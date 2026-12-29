//! A drawing that moves (Lottie, JSON), each of its moments made a picture:
//! as much of the format as the stickers of messengers use.

mod draw;
mod moves;
mod read;

use std::collections::BTreeMap;

use tiny_skia::{Pixmap, Transform};

use read::Layer;

/// A drawing that moves.
pub struct Drawing {
    side: f32,
    /// Its frames: how many a second, its first, and the one after its last.
    rate: f32,
    from: f32,
    to: f32,
    layers: Vec<Layer>,
    /// Drawings within it, by their names.
    parts: BTreeMap<String, Vec<Layer>>,
}

impl Drawing {
    /// How long it is before it begins anew, in ms.
    #[must_use]
    pub fn lasts(&self) -> u32 {
        round((self.to - self.from) / self.rate * 1000.0)
    }

    /// It at `ms` from its beginning, `side` pixels a side: its pixels, red,
    /// green, blue and opacity, premultiplied.
    #[must_use]
    pub fn at(&self, ms: u32, side: u32) -> Option<Vec<u8>> {
        let mut page = Pixmap::new(side, side)?;
        let scale = side as f32 / self.side;
        let frame = self.from + (ms % self.lasts().max(1)) as f32 * self.rate / 1000.0;
        let painter = draw::Painter { parts: &self.parts, rate: self.rate };
        painter.layers(&self.layers, frame, draw::Seen::new(scale), &mut page);
        Some(page.take())
    }
}

fn round(value: f32) -> u32 {
    value.max(0.0).round() as u32
}

/// `one` after `other`, as each is applied to a point.
fn after(one: Transform, other: Transform) -> Transform {
    other.pre_concat(one)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square of 100: a red box 40 a side that goes from its left to its
    /// right in a second, `more` said of its layer, and `others` under it.
    fn drawing(more: &str, others: &str) -> Drawing {
        let json = format!(
            r#"{{"w":100,"h":100,"fr":30,"ip":0,"op":30,"layers":[{others}{{"ty":4,"ind":1,"ip":0,
            "op":30,"ks":{{"p":{{"k":[{{"t":0,"s":[20,50],"o":{{"x":0.3,"y":0.3}},
            "i":{{"x":0.7,"y":0.7}}}},{{"t":30,"s":[80,50]}}]}}}}{more},
            "shapes":[{{"ty":"rc","p":{{"k":[0,0]}},"s":{{"k":[40,40]}}}},
            {{"ty":"fl","c":{{"k":[1,0,0,1]}},"o":{{"k":100}}}}]}}]}}"#
        );
        Drawing::read(json.as_bytes()).unwrap()
    }

    /// The pixels of its middle row that are drawn, at `ms`: from, to.
    fn row(drawing: &Drawing, ms: u32) -> (usize, usize) {
        let pixels = drawing.at(ms, 100).unwrap();
        let row = &pixels[50 * 400..51 * 400];
        let drawn = |at: &usize| row[at * 4 + 3] > 127;
        let (first, last) = ((0..100).find(drawn), (0..100).rfind(drawn));
        (first.unwrap(), last.unwrap() + 1)
    }

    #[test]
    fn a_shape_goes_from_side_to_side_and_begins_again() {
        let drawing = drawing("", "");
        assert_eq!(drawing.lasts(), 1000);
        assert_eq!((row(&drawing, 0), row(&drawing, 500)), ((0, 40), (30, 70)));
        assert_eq!(row(&drawing, 1000), (0, 40));
        let red = drawing.at(500, 50).unwrap();
        assert_eq!(red[(25 * 50 + 25) * 4..][..4], [255, 0, 0, 255]);
        assert_eq!(red[..4], [0; 4]);
    }

    #[test]
    fn a_masked_shape_is_what_its_mask_leaves_of_it() {
        // From 0 to 10, as the layer's own places are: right of its middle.
        let mask = r#","masksProperties":[{"mode":"a","o":{"k":100},"pt":{"k":{"c":true,
            "v":[[0,-20],[10,-20],[10,20],[0,20]],"i":[[0,0],[0,0],[0,0],[0,0]],
            "o":[[0,0],[0,0],[0,0],[0,0]]}}}]"#;
        let drawing = drawing(mask, "");
        assert_eq!((row(&drawing, 0), row(&drawing, 500)), ((20, 30), (50, 60)));
    }

    #[test]
    fn a_shape_seen_through_another_is_where_both_are_or_only_where_that_is_not() {
        let matte = |kind: u8| {
            let still = r#"{"ty":4,"ind":2,"td":1,"ip":0,"op":30,"ks":{"p":{"k":[50,50]}},
                "shapes":[{"ty":"rc","p":{"k":[0,0]},"s":{"k":[20,90]}},
                {"ty":"fl","c":{"k":[0,0,0,1]},"o":{"k":100}}]},"#;
            drawing(&format!(r#","tt":{kind}"#), still)
        };
        assert_eq!(row(&matte(1), 500), (40, 60));
        assert_eq!(row(&matte(2), 0), (0, 40), "none of it is behind the other");
        assert_eq!(row(&matte(2), 250), (15, 40));
        assert!(matte(1).at(0, 100).unwrap().iter().all(|byte| *byte == 0), "they do not meet");
    }

    #[test]
    fn what_is_no_drawing_is_not_read() {
        for not in ["", "[]", "{}", r#"{"w":0,"fr":30,"ip":0,"op":30}"#] {
            assert!(Drawing::read(not.as_bytes()).is_none(), "{not:?}");
        }
    }
}
