//! Minimal PCM16 WAV reader/writer (the fixtures are all 16 kHz mono PCM16).

use std::path::Path;

pub struct Wav {
    pub rate: u32,
    pub channels: u16,
    pub samples: Vec<i16>,
}

fn u16le(b: &[u8], i: usize) -> u16 {
    u16::from_le_bytes([b[i], b[i + 1]])
}

fn u32le(b: &[u8], i: usize) -> u32 {
    u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]])
}

pub fn parse(b: &[u8]) -> Result<Wav, String> {
    if b.len() < 12 || &b[0..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err("not a RIFF/WAVE file".into());
    }
    let (mut pos, mut fmt, mut data) = (12usize, None, None);
    while pos + 8 <= b.len() {
        let id = &b[pos..pos + 4];
        let len = u32le(b, pos + 4) as usize;
        let body = pos + 8;
        let end = (body + len).min(b.len());
        if id == b"fmt " && len >= 16 {
            fmt = Some((
                u16le(b, body),
                u16le(b, body + 2),
                u32le(b, body + 4),
                u16le(b, body + 14),
            ));
        } else if id == b"data" {
            data = Some(&b[body..end]);
        }
        pos = body + len + (len & 1);
    }
    let (format, channels, rate, bits) = fmt.ok_or("no fmt chunk")?;
    let data = data.ok_or("no data chunk")?;
    let samples = match (format, bits) {
        (1, 16) => data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| i16::from_le_bytes(*c))
            .collect(),
        // FLEURS ships IEEE float32: rounded to PCM16 the same way as every fixture.
        (3, 32) => {
            let f: Vec<f32> = data
                .as_chunks::<4>()
                .0
                .iter()
                .map(|c| f32::from_le_bytes(*c))
                .collect();
            to_i16(&f)
        }
        _ => return Err(format!("unsupported WAV: format {format}, {bits} bits")),
    };
    Ok(Wav {
        rate,
        channels,
        samples,
    })
}

pub fn read(p: &Path) -> Result<Wav, String> {
    let b = std::fs::read(p).map_err(|e| format!("{}: {e}", p.display()))?;
    parse(&b).map_err(|e| format!("{}: {e}", p.display()))
}

/// Mono 16 kHz samples as f32, downmixing if needed. Errors on other rates.
pub fn read_mono16k(p: &Path) -> Result<Vec<f32>, String> {
    let w = read(p)?;
    if w.rate != 16_000 {
        return Err(format!("{}: {} Hz, 16000 expected", p.display(), w.rate));
    }
    let ch = usize::from(w.channels.max(1));
    Ok(w.samples
        .chunks_exact(ch)
        .map(|f| f.iter().map(|&s| f32::from(s)).sum::<f32>() / (ch as f32 * 32_768.0))
        .collect())
}

pub fn encode(rate: u32, samples: &[i16]) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut b = Vec::with_capacity(44 + samples.len() * 2);
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        b.extend_from_slice(&s.to_le_bytes());
    }
    b
}

/// f32 (-1..1) to i16 with rounding and clamping.
pub fn to_i16(x: &[f32]) -> Vec<i16> {
    x.iter()
        .map(|&v| (v * 32_768.0).round().clamp(-32_768.0, 32_767.0) as i16)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_roundtrip() {
        let s: Vec<i16> = (0..1000).map(|i| ((i * 37) % 65_536 - 32_768) as i16).collect();
        let w = parse(&encode(16_000, &s)).unwrap();
        assert_eq!((w.rate, w.channels), (16_000, 1));
        assert_eq!(w.samples, s);
    }
}
