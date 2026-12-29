//! What an app's page shows of a call with pictures: the image that is what
//! this phone's camera sees, and the one that is what the other shows, the
//! same two for every call, put in their places by the embedder, the app
//! not run for it.

use page::Images;
use render::Bitmap;

/// The two images, once there are any.
#[derive(Default)]
pub struct Views {
    own: Option<u32>,
    other: Option<u32>,
    /// The line the other's picture is of, once some of it came.
    of: Option<u32>,
}

/// A picture of nothing.
fn black() -> Option<Bitmap> {
    Bitmap::from_rgba(1, 1, vec![0, 0, 0, 255])
}

impl Views {
    /// The number of what the camera sees, black until it sees something.
    pub fn own(&mut self, images: &mut Images) -> Option<u32> {
        if self.own.is_none() {
            self.own = black().map(|black| images.insert(black));
        }
        self.own
    }

    /// What the camera sees now, if it is shown.
    pub fn put_own(&self, images: &mut Images, bitmap: Bitmap) -> bool {
        self.own.is_some_and(|own| images.replace(own, bitmap))
    }

    /// The number of what the other shows on `line`; none until they did.
    pub fn other(&self, line: u32) -> Option<u32> {
        self.other.filter(|_| self.of == Some(line))
    }

    /// Whether it is the first of the line's.
    pub fn put_other(&mut self, images: &mut Images, line: u32, bitmap: Bitmap) -> bool {
        match self.other {
            Some(other) => _ = images.replace(other, bitmap),
            None => self.other = Some(images.insert(bitmap)),
        }
        self.of.replace(line) != Some(line)
    }

    /// Whether what the other shows on `line` is seen, of the images `seen`,
    /// or waited for.
    pub fn sees_other(&self, line: u32, seen: &[u32]) -> bool {
        self.other(line).is_none_or(|other| seen.contains(&other))
    }

    /// Nothing kept of what was seen on any line but `of`.
    pub fn keep(&mut self, of: Option<u32>, images: &mut Images) {
        if self.of.is_some() && self.of != of {
            self.of = None;
            darken(self.other, images);
        }
        if of.is_none() {
            self.darken_own(images);
        }
    }

    /// What the camera saw last let go.
    pub fn darken_own(&self, images: &mut Images) {
        darken(self.own, images);
    }
}

/// The image `at` made one of nothing, unless it is.
fn darken(at: Option<u32>, images: &mut Images) {
    let large = at.filter(|at| images.size(*at).is_some_and(|size| size != (1.0, 1.0)));
    if let Some((at, black)) = large.zip(black()) {
        images.replace(at, black);
    }
}
