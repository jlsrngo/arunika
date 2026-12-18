#[derive(Copy, Clone, Eq, PartialEq, Ord, PartialOrd, Hash, Debug)]
#[repr(transparent)]
pub struct NormalizedF32(tiny_skia_path::NormalizedF32);

impl NormalizedF32 {

    pub const ZERO: Self = NormalizedF32(tiny_skia_path::NormalizedF32::ZERO);

    pub const ONE: Self = NormalizedF32(tiny_skia_path::NormalizedF32::ONE);

    pub fn new(num: f32) -> Option<Self> {
        Some(Self(tiny_skia_path::NormalizedF32::new(num)?))
    }

    #[inline]
    pub const fn get(self) -> f32 {
        self.0.get()
    }
}
