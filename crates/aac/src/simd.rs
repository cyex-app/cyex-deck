//! Four floats at a time in plain Rust. Written so that the compiler keeps
//! each value in one SSE or NEON register.
pub type V = [f32; 4];

/// Four complex numbers.
#[derive(Clone, Copy, Default)]
pub struct C {
    pub r: V,
    pub i: V,
}

#[inline(always)]
pub fn add([a, b, c, d]: V, [e, f, g, h]: V) -> V {
    [a + e, b + f, c + g, d + h]
}

#[inline(always)]
pub fn sub([a, b, c, d]: V, [e, f, g, h]: V) -> V {
    [a - e, b - f, c - g, d - h]
}

#[inline(always)]
pub fn mul([a, b, c, d]: V, [e, f, g, h]: V) -> V {
    [a * e, b * f, c * g, d * h]
}

#[inline(always)]
pub fn neg([a, b, c, d]: V) -> V {
    [-a, -b, -c, -d]
}

#[inline(always)]
pub fn rev([a, b, c, d]: V) -> V {
    [d, c, b, a]
}

impl C {
    #[inline(always)]
    pub fn add(self, o: C) -> C {
        C {
            r: add(self.r, o.r),
            i: add(self.i, o.i),
        }
    }

    #[inline(always)]
    pub fn sub(self, o: C) -> C {
        C {
            r: sub(self.r, o.r),
            i: sub(self.i, o.i),
        }
    }

    #[inline(always)]
    pub fn mul(self, o: C) -> C {
        C {
            r: sub(mul(self.r, o.r), mul(self.i, o.i)),
            i: add(mul(self.r, o.i), mul(self.i, o.r)),
        }
    }
}
