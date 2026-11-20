//! bek-host's colors as `render`'s.

use render::Color;

/// A page's color, RGBA, as the canvas takes it.
#[must_use]
pub fn of(color: bek_dom::values::Color) -> Color {
    let [red, green, blue, alpha] = color.0;
    Color { red, green, blue, alpha }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn channels_keep_their_places() {
        let page = bek_dom::values::Color([1, 2, 3, 4]);
        assert_eq!(of(page), Color { red: 1, green: 2, blue: 3, alpha: 4 });
    }
}
