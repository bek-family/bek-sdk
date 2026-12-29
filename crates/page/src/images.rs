//! The pictures a page shows, by the handles its app was given for them.

use std::collections::HashMap;

use bek_dom::paint::Item;
use render::Bitmap;

/// An app's decoded pictures.
#[derive(Default)]
pub struct Images {
    bitmaps: HashMap<u32, Bitmap>,
    next: u32,
    /// How many times a picture was put in the place of another: a camera's
    /// view is another picture of the same number.
    replaced: u64,
    /// How many times one had been as each that was, was last.
    turns: HashMap<u32, u64>,
}

impl Images {
    /// Keeps a picture; the handle the app shows it by.
    pub fn insert(&mut self, bitmap: Bitmap) -> u32 {
        self.next += 1;
        self.bitmaps.insert(self.next, bitmap);
        self.next
    }

    /// The picture `handle` shows put in the place of the one it showed;
    /// whether it was one: a camera's view, new each frame.
    pub fn replace(&mut self, handle: u32, bitmap: Bitmap) -> bool {
        match self.bitmaps.get_mut(&handle) {
            Some(kept) => {
                *kept = bitmap;
                self.replaced += 1;
                self.turns.insert(handle, self.replaced);
                true
            }
            None => false,
        }
    }

    /// The picture `handle` shows let go: it shows none.
    pub fn remove(&mut self, handle: u32) {
        self.bitmaps.remove(&handle);
        self.turns.remove(&handle);
    }

    /// What is another number once `item`, or what is in it, shows another
    /// picture by the same handle.
    pub(crate) fn turn_of(&self, item: &Item) -> u64 {
        match item {
            Item::Image { handle, .. } => self.turns.get(handle).copied().unwrap_or_default(),
            Item::Layer { items, .. } => self.turn_of_all(items),
            _ => 0,
        }
    }

    pub(crate) fn turn_of_all(&self, items: &[Item]) -> u64 {
        if self.turns.is_empty() {
            return 0;
        }
        items.iter().map(|item| self.turn_of(item)).max().unwrap_or_default()
    }

    /// What changes whenever a number shows another picture.
    #[must_use]
    pub fn replaced(&self) -> u64 {
        self.replaced
    }

    /// How many pixels the pictures kept hold, all told.
    #[must_use]
    pub fn pixels(&self) -> u64 {
        let size = |bitmap: &Bitmap| u64::from(bitmap.width()) * u64::from(bitmap.height());
        self.bitmaps.values().map(size).sum()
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

    #[test]
    fn a_picture_is_replaced_under_its_handle_only() {
        let mut images = Images::default();
        let one = images.insert(Bitmap::from_rgba(1, 1, vec![0; 4]).unwrap());
        assert!(images.replace(one, Bitmap::from_rgba(2, 2, vec![0; 16]).unwrap()));
        assert_eq!(images.size(one), Some((2.0, 2.0)));
        assert_eq!(images.pixels(), 4);
        assert!(!images.replace(7, Bitmap::from_rgba(1, 1, vec![0; 4]).unwrap()));
    }
}
