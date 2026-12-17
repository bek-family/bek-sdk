//! Drawing the system's screens: boxes with rounded corners, gradients,
//! borders and soft shadows; text in Inter, plain or rich; icons from
//! Material Symbols; pictures; all on a canvas of RGBA pixels the screen
//! shows, within a clip.

mod bands;
mod bitmap;
mod blend;
mod blur;
mod canvas;
mod card;
mod caret;
mod color;
mod geometry;
mod icons;
mod paragraph;
mod shadow;
mod shapes;
mod text;

pub use bitmap::Bitmap;
pub use canvas::{Canvas, Cells};
pub use caret::CaretPlace;
pub use color::Color;
pub use geometry::Rect;
pub use icons::{Icon, IconStyle, Icons, icon_char};
pub use paragraph::{Face, Flow, Paragraph, Span, SpanStyle};
pub use shadow::Shadow;
pub use shapes::{Corners, Gradient};
pub use text::{Align, FontWeight, Fonts, TextStyle};
