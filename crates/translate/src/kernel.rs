//! The dense layers, where nearly all the time goes: AVX-512, AVX2 or plain Rust.
//!
//! All three add up in the same order, eight running sums per output. The two vector kernels
//! round once per step and give the same bits; the plain one rounds twice, because a fused
//! step without the instruction is a slow library call.

/// Outputs that are computed together, and stored interleaved in the pack.
const TILE: usize = 16;

/// The instructions to compute with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kernel {
    Avx512,
    /// AVX2 with FMA.
    Avx2,
    /// Works everywhere, about fifteen times slower.
    Portable,
}

impl Kernel {
    /// Whether this CPU can run it.
    pub fn available(self) -> bool {
        #[cfg(target_arch = "x86_64")]
        {
            let avx2 = is_x86_feature_detected!("avx2") && is_x86_feature_detected!("fma");
            match self {
                Self::Avx512 => avx2 && is_x86_feature_detected!("avx512f"),
                Self::Avx2 => avx2,
                Self::Portable => true,
            }
        }
        #[cfg(not(target_arch = "x86_64"))]
        {
            self == Self::Portable
        }
    }

    pub fn best() -> Self {
        [Self::Avx512, Self::Avx2]
            .into_iter()
            .find(|k| k.available())
            .unwrap_or(Self::Portable)
    }
}

/// A kernel this CPU has. It is only made here, after the check, and the unsafe calls rely on
/// that.
#[derive(Clone, Copy)]
pub struct Cpu(Kernel);

impl Cpu {
    pub fn new(kernel: Kernel) -> Option<Self> {
        kernel.available().then_some(Self(kernel))
    }

    pub fn best() -> Self {
        Self(Kernel::best())
    }
}

/// A dense layer in the pack.
#[derive(Clone, Copy)]
pub struct Dense<'a> {
    weights: &'a [i8],
    scale: &'a [f32],
    bias: &'a [f32],
    n: usize,
    d: usize,
}

impl<'a> Dense<'a> {
    pub fn new(weights: &'a [i8], scale: &'a [f32], bias: &'a [f32], d: usize) -> Self {
        let n = scale.len();
        // Fixed by the model's shape, never by a file.
        assert!(d.is_multiple_of(8) && weights.len() == n * d && bias.len() == n);
        Self {
            weights,
            scale,
            bias,
            n,
            d,
        }
    }

    /// How many numbers [`Dense::run`] writes for `x`.
    pub fn outputs(&self, x: &[f32]) -> usize {
        x.len() / self.d * self.n
    }

    /// The weights of one output, scaled and multiplied by `by`.
    pub fn row(&self, row: usize, by: f32, out: &mut [f32]) {
        let tiled = self.n / TILE * TILE;
        let (from, step) = if row < tiled {
            (row / TILE * TILE * self.d + row % TILE, TILE)
        } else {
            (row * self.d, 1)
        };
        for (o, w) in out.iter_mut().zip(self.weights[from..].iter().step_by(step)) {
            *o = f32::from(*w) * self.scale[row] * by;
        }
    }

    /// Runs the layer on each row of `x`.
    pub fn run(&self, cpu: Cpu, x: &[f32], out: &mut [f32]) {
        let (n, d) = (self.n, self.d);
        assert!(self.outputs(x) == out.len() && x.len().is_multiple_of(d));
        let (scales, scale_rest) = self.scale.as_chunks::<TILE>();
        let (biases, bias_rest) = self.bias.as_chunks::<TILE>();
        let (tiled, rest) = self.weights.split_at(scales.len() * TILE * d);
        // One tile for all rows, then the next, so a tile's weights stay in the cache.
        for (j, weights) in tiled.chunks_exact(TILE * d).enumerate() {
            for (x, out) in x.chunks_exact(d).zip(out.chunks_exact_mut(n)) {
                let sums = tile(cpu, weights, x, &scales[j], &biases[j]);
                out[j * TILE..][..TILE].copy_from_slice(&sums);
            }
        }
        for (j, weights) in rest.chunks_exact(d).enumerate() {
            for (x, out) in x.chunks_exact(d).zip(out.chunks_exact_mut(n)) {
                out[scales.len() * TILE + j] = dot(cpu, weights, x) * scale_rest[j] + bias_rest[j];
            }
        }
    }
}

type Tile = [f32; TILE];

fn tile(cpu: Cpu, weights: &[i8], x: &[f32], scale: &Tile, bias: &Tile) -> Tile {
    match cpu.0 {
        #[cfg(target_arch = "x86_64")]
        // SAFETY: a `Cpu` is only made after finding avx512f, avx2 and fma.
        Kernel::Avx512 => unsafe { x86::tile_512(weights, x, scale, bias) },
        #[cfg(target_arch = "x86_64")]
        // SAFETY: a `Cpu` is only made after finding avx2 and fma.
        Kernel::Avx2 => unsafe { x86::tile_256(weights, x, scale, bias) },
        _ => plain::tile(weights, x, scale, bias),
    }
}

fn dot(cpu: Cpu, weights: &[i8], x: &[f32]) -> f32 {
    match cpu.0 {
        #[cfg(target_arch = "x86_64")]
        // SAFETY: a `Cpu` is only made after finding avx2 and fma, for AVX-512 too.
        Kernel::Avx512 | Kernel::Avx2 => unsafe { x86::dot(weights, x) },
        _ => plain::dot(weights, x),
    }
}

mod plain {
    use super::{TILE, Tile};

    pub fn tile(weights: &[i8], x: &[f32], scale: &Tile, bias: &Tile) -> Tile {
        let mut sums = [[0f32; TILE]; 8];
        for (weights, x) in weights
            .as_chunks::<{ 8 * TILE }>()
            .0
            .iter()
            .zip(x.as_chunks::<8>().0)
        {
            for ((sum, w), x) in sums.iter_mut().zip(weights.as_chunks::<TILE>().0).zip(x) {
                for (s, w) in sum.iter_mut().zip(w) {
                    *s += x * f32::from(*w);
                }
            }
        }
        std::array::from_fn(|i| {
            let s = |k: usize| sums[k][i] + sums[k + 4][i];
            ((s(0) + s(1)) + (s(2) + s(3))) * scale[i] + bias[i]
        })
    }

    pub fn dot(weights: &[i8], x: &[f32]) -> f32 {
        let mut sums = [0f32; 8];
        for (w, x) in weights.as_chunks::<8>().0.iter().zip(x.as_chunks::<8>().0) {
            for ((s, w), x) in sums.iter_mut().zip(w).zip(x) {
                *s += x * f32::from(*w);
            }
        }
        let s = |k: usize| sums[k] + sums[k + 4];
        (s(0) + s(1)) + (s(2) + s(3))
    }
}

#[cfg(target_arch = "x86_64")]
mod x86 {
    use std::arch::x86_64::*;

    use super::{TILE, Tile};

    #[target_feature(enable = "avx512f,avx2,fma")]
    pub fn tile_512(weights: &[i8], x: &[f32], scale: &Tile, bias: &Tile) -> Tile {
        let mut sums = [_mm512_setzero_ps(); 8];
        for (weights, x) in weights
            .as_chunks::<{ 8 * TILE }>()
            .0
            .iter()
            .zip(x.as_chunks::<8>().0)
        {
            for u in 0..8 {
                // SAFETY: `u * 16 + 16 <= 128`, the length of `weights`; any alignment.
                let w = unsafe { _mm_loadu_si128(weights.as_ptr().add(u * TILE).cast()) };
                let w = _mm512_cvtepi32_ps(_mm512_cvtepi8_epi32(w));
                sums[u] = _mm512_fmadd_ps(_mm512_set1_ps(x[u]), w, sums[u]);
            }
        }
        for k in 0..4 {
            sums[k] = _mm512_add_ps(sums[k], sums[k + 4]);
        }
        let sum = _mm512_add_ps(_mm512_add_ps(sums[0], sums[1]), _mm512_add_ps(sums[2], sums[3]));
        let mut out = [0f32; TILE];
        // SAFETY: all three are arrays of sixteen floats; any alignment.
        unsafe {
            let sum = _mm512_fmadd_ps(
                sum,
                _mm512_loadu_ps(scale.as_ptr()),
                _mm512_loadu_ps(bias.as_ptr()),
            );
            _mm512_storeu_ps(out.as_mut_ptr(), sum);
        }
        out
    }

    #[target_feature(enable = "avx2,fma")]
    pub fn tile_256(weights: &[i8], x: &[f32], scale: &Tile, bias: &Tile) -> Tile {
        let mut out = [0f32; TILE];
        for side in [0, 8] {
            let mut sums = [_mm256_setzero_ps(); 8];
            for (weights, x) in weights
                .as_chunks::<{ 8 * TILE }>()
                .0
                .iter()
                .zip(x.as_chunks::<8>().0)
            {
                for u in 0..8 {
                    // SAFETY: `u * 16 + side + 8 <= 128`, the length of `weights`; any alignment.
                    let w = unsafe { _mm_loadl_epi64(weights.as_ptr().add(u * TILE + side).cast()) };
                    let w = _mm256_cvtepi32_ps(_mm256_cvtepi8_epi32(w));
                    sums[u] = _mm256_fmadd_ps(_mm256_set1_ps(x[u]), w, sums[u]);
                }
            }
            for k in 0..4 {
                sums[k] = _mm256_add_ps(sums[k], sums[k + 4]);
            }
            let sum = _mm256_add_ps(_mm256_add_ps(sums[0], sums[1]), _mm256_add_ps(sums[2], sums[3]));
            // SAFETY: `side + 8 <= 16`, the length of all three arrays; any alignment.
            unsafe {
                let scale = _mm256_loadu_ps(scale.as_ptr().add(side));
                let bias = _mm256_loadu_ps(bias.as_ptr().add(side));
                _mm256_storeu_ps(out.as_mut_ptr().add(side), _mm256_fmadd_ps(sum, scale, bias));
            }
        }
        out
    }

    #[target_feature(enable = "avx2,fma")]
    pub fn dot(weights: &[i8], x: &[f32]) -> f32 {
        let mut sum = _mm256_setzero_ps();
        for (w, x) in weights.as_chunks::<8>().0.iter().zip(x.as_chunks::<8>().0) {
            // SAFETY: `w` is eight bytes and `x` eight floats; any alignment.
            let (w, x) = unsafe { (_mm_loadl_epi64(w.as_ptr().cast()), _mm256_loadu_ps(x.as_ptr())) };
            sum = _mm256_fmadd_ps(x, _mm256_cvtepi32_ps(_mm256_cvtepi8_epi32(w)), sum);
        }
        let v = _mm_add_ps(_mm256_extractf128_ps(sum, 1), _mm256_castps256_ps128(sum));
        let v = _mm_hadd_ps(v, v);
        _mm_cvtss_f32(_mm_hadd_ps(v, v))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two full tiles and three loose rows.
    #[test]
    fn kernels_give_the_right_sums() {
        let (n, d, rows) = (2 * TILE + 3, 24, 2);
        let weight = |row: usize, k: usize| ((row * 37 + k * 91) % 255) as i32 - 127;
        let mut weights = vec![0i8; n * d];
        for row in 0..n {
            for k in 0..d {
                let tiled = row < 2 * TILE;
                let at = if tiled {
                    row / TILE * TILE * d + k * TILE + row % TILE
                } else {
                    row * d + k
                };
                weights[at] = weight(row, k) as i8;
            }
        }
        let scale: Vec<f32> = (0..n).map(|i| 0.5 + i as f32).collect();
        let bias: Vec<f32> = (0..n).map(|i| i as f32 - 9.0).collect();
        let x: Vec<f32> = (0..rows * d).map(|i| (i % 7) as f32 - 3.0).collect();
        let layer = Dense::new(&weights, &scale, &bias, d);
        for kernel in [Kernel::Avx512, Kernel::Avx2, Kernel::Portable] {
            let Some(cpu) = Cpu::new(kernel) else { continue };
            let mut out = vec![0.0; layer.outputs(&x)];
            layer.run(cpu, &x, &mut out);
            for i in 0..rows {
                for row in 0..n {
                    // Whole numbers and halves, so exact.
                    let sum: f32 = (0..d).map(|k| x[i * d + k] * weight(row, k) as f32).sum();
                    assert_eq!(out[i * n + row], sum * scale[row] + bias[row], "{kernel:?} {row}");
                }
            }
        }
        for row in [0, 17, 33] {
            let mut out = vec![0.0; d];
            layer.row(row, 2.0, &mut out);
            assert!((0..d).all(|k| out[k] == weight(row, k) as f32 * scale[row] * 2.0));
        }
    }
}
