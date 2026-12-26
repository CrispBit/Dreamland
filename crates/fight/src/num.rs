//! The same answers on every machine: the platform's own sine may differ in the last digit, and a
//! replay would drift apart.

pub trait Trig: Sized {
    fn sine(self) -> f32;
    fn cosine(self) -> f32;
    fn both(self) -> (f32, f32);
    fn power(self, p: f32) -> f32;
}

impl Trig for f32 {
    fn sine(self) -> f32 {
        libm::sinf(self)
    }
    fn cosine(self) -> f32 {
        libm::cosf(self)
    }
    fn both(self) -> (f32, f32) {
        libm::sincosf(self)
    }
    fn power(self, p: f32) -> f32 {
        libm::powf(self, p)
    }
}
