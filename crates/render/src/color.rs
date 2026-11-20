//! Colors, written as their hexadecimal ARGB.

/// A color, straight (not premultiplied) alpha.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub red: u8,
    pub green: u8,
    pub blue: u8,
    pub alpha: u8,
}

impl Color {
    pub const WHITE: Self = Self::rgb(0xFF_FF_FF);
    pub const BLACK: Self = Self::rgb(0x00_00_00);
    pub const TRANSPARENT: Self = Self::argb(0x00_00_00_00);

    /// An opaque color from `0xRRGGBB`.
    #[must_use]
    pub const fn rgb(rgb: u32) -> Self {
        Self::argb(0xFF00_0000 | rgb)
    }

    /// A color from `0xAARRGGBB`.
    #[must_use]
    pub const fn argb(argb: u32) -> Self {
        let [alpha, red, green, blue] = argb.to_be_bytes();
        Self { red, green, blue, alpha }
    }

    /// The same color, `alpha` opaque.
    #[must_use]
    pub const fn with_alpha(self, alpha: u8) -> Self {
        Self { alpha, ..self }
    }

    /// `self` mixed toward `other` by `amount`, 0 for `self` and 1 for
    /// `other`.
    #[must_use]
    pub fn mix(self, other: Self, amount: f32) -> Self {
        let amount = amount.clamp(0.0, 1.0);
        let channel = |from: u8, to: u8| {
            (f32::from(from) + (f32::from(to) - f32::from(from)) * amount).round() as u8
        };
        Self {
            red: channel(self.red, other.red),
            green: channel(self.green, other.green),
            blue: channel(self.blue, other.blue),
            alpha: channel(self.alpha, other.alpha),
        }
    }

    /// How light the color looks, 0 to 1 (Rec. 601 luma).
    #[must_use]
    pub fn luma(self) -> f32 {
        (0.299 * f32::from(self.red) + 0.587 * f32::from(self.green) + 0.114 * f32::from(self.blue))
            / 255.0
    }

    pub(crate) fn to_skia(self) -> tiny_skia::Color {
        tiny_skia::Color::from_rgba8(self.red, self.green, self.blue, self.alpha)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hexadecimal_argb_reads_as_its_channels() {
        let color = Color::argb(0x80_12_34_56);
        assert_eq!(color, Color { red: 0x12, green: 0x34, blue: 0x56, alpha: 0x80 });
        assert_eq!(Color::rgb(0x12_34_56).alpha, 0xFF);
    }

    #[test]
    fn mixing_halfway_meets_in_the_middle() {
        let grey = Color::BLACK.mix(Color::WHITE, 0.5);
        assert_eq!(grey, Color::rgb(0x80_80_80));
    }

    #[test]
    fn white_is_light_and_black_is_dark() {
        assert!(Color::WHITE.luma() > 0.99);
        assert!(Color::BLACK.luma() < 0.01);
    }
}
