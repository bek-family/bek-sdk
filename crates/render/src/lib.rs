//! Drawing the system's screens: boxes with rounded corners, gradients,
//! borders and soft shadows; text in Manrope, plain or rich; icons from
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
mod contrast;
mod geometry;
mod icons;
mod layer;
mod lens;
mod more;
mod outline;
mod paragraph;
mod roll;
mod shadow;
mod shapes;
mod shown;
mod span;
mod spin;
mod stretched;
mod text;
mod through;

pub use bands::on_drawing_thread;
pub use bitmap::Bitmap;
pub use canvas::{Canvas, Cells};
pub use card::Card;
pub use caret::CaretPlace;
pub use color::Color;
pub use geometry::Rect;
pub use icons::{Icon, IconStyle, Icons, icon_char};
pub use lens::Lens;
pub use outline::{Outline, Pen};
pub use paragraph::{Backing, Face, Flow, Paragraph, Sizing, Span, SpanStyle};
pub use roll::Roll;
pub use shadow::Shadow;
pub use shapes::{Corners, Gradient};
pub use shown::{Memory, Order, Turn};
pub use spin::Spin;
pub use text::{Align, FontWeight, Fonts, TextStyle};
pub use through::{Ground, Laid};
