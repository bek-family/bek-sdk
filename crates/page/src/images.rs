//! The pictures a page shows, by the handles its app was given for them.

use std::collections::HashMap;

use render::Bitmap;

/// An app's decoded pictures.
#[derive(Default)]
pub struct Images {
    bitmaps: HashMap<u32, Bitmap>,
    next: u32,
}

impl Images {
    /// Keeps a picture; the handle the app shows it by.
    pub fn insert(&mut self, bitmap: Bitmap) -> u32 {
        self.next += 1;
        self.bitmaps.insert(self.next, bitmap);
        self.next
    }

    #[must_use]
    pub fn get(&self, handle: u32) -> Option<&Bitmap> {
        self.bitmaps.get(&handle)
    }

    /// The picture's natural size, for layout.
    #[must_use]
    pub fn size(&self, handle: u32) -> Option<(f32, f32)> {
        self.get(handle).map(|bitmap| (bitmap.width() as f32, bitmap.height() as f32))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_picture_gets_a_handle_of_its_own() {
        let mut images = Images::default();
        let one = images.insert(Bitmap::from_rgba(1, 2, vec![0; 8]).unwrap());
        let two = images.insert(Bitmap::from_rgba(3, 1, vec![0; 12]).unwrap());
        assert_ne!(one, two);
        assert_eq!(images.size(one), Some((1.0, 2.0)));
        assert_eq!(images.size(two), Some((3.0, 1.0)));
        assert!(images.get(99).is_none());
    }
}
