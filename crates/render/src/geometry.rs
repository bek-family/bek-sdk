//! Places and boxes on the screen, in pixels.

/// A box, its top-left corner and its size.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    #[must_use]
    pub const fn new(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self { x, y, width, height }
    }

    /// A square box `size` across around a middle point.
    #[must_use]
    pub fn centered(center_x: f32, center_y: f32, size: f32) -> Self {
        Self::new(center_x - size / 2.0, center_y - size / 2.0, size, size)
    }

    #[must_use]
    pub fn right(&self) -> f32 {
        self.x + self.width
    }

    #[must_use]
    pub fn bottom(&self) -> f32 {
        self.y + self.height
    }

    #[must_use]
    pub fn center_x(&self) -> f32 {
        self.x + self.width / 2.0
    }

    #[must_use]
    pub fn center_y(&self) -> f32 {
        self.y + self.height / 2.0
    }

    /// Whether the point is inside the box.
    #[must_use]
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }

    /// Whether the box covers no area.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }

    /// The part both boxes cover; an empty box where they do not meet.
    #[must_use]
    pub fn intersection(&self, other: &Self) -> Self {
        let x = self.x.max(other.x);
        let y = self.y.max(other.y);
        let right = self.right().min(other.right());
        let bottom = self.bottom().min(other.bottom());
        Self::new(x, y, (right - x).max(0.0), (bottom - y).max(0.0))
    }

    /// The box grown by `amount` on every side; shrunk when it is negative.
    #[must_use]
    pub fn outset(&self, amount: f32) -> Self {
        Self::new(
            self.x - amount,
            self.y - amount,
            (self.width + 2.0 * amount).max(0.0),
            (self.height + 2.0 * amount).max(0.0),
        )
    }

    /// The box moved by (`dx`, `dy`).
    #[must_use]
    pub fn translated(&self, dx: f32, dy: f32) -> Self {
        Self::new(self.x + dx, self.y + dy, self.width, self.height)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_box_holds_its_top_left_but_not_its_bottom_right() {
        let rect = Rect::new(10.0, 20.0, 30.0, 40.0);
        assert!(rect.contains(10.0, 20.0));
        assert!(!rect.contains(40.0, 60.0));
    }

    #[test]
    fn boxes_meet_where_both_cover_and_not_where_neither_does() {
        let a = Rect::new(0.0, 0.0, 10.0, 10.0);
        let b = Rect::new(5.0, 5.0, 10.0, 10.0);
        assert_eq!(a.intersection(&b), Rect::new(5.0, 5.0, 5.0, 5.0));
        assert!(a.intersection(&Rect::new(20.0, 20.0, 5.0, 5.0)).is_empty());
    }

    #[test]
    fn a_box_grows_and_shrinks_on_every_side() {
        let rect = Rect::new(10.0, 10.0, 20.0, 20.0);
        assert_eq!(rect.outset(2.0), Rect::new(8.0, 8.0, 24.0, 24.0));
        assert_eq!(rect.outset(-20.0), Rect::new(30.0, 30.0, 0.0, 0.0));
    }

    #[test]
    fn a_centered_square_is_around_its_middle() {
        let rect = Rect::centered(50.0, 50.0, 20.0);
        assert_eq!(rect, Rect::new(40.0, 40.0, 20.0, 20.0));
        assert!((rect.center_x() - 50.0).abs() < f32::EPSILON);
    }
}
