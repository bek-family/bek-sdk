//! What a camera's picture has written in it for phones: a QR code found
//! and read, for an app whose `camera` reads the codes in its view. The
//! embedder looks for one in a frame now and then, off the shell's thread,
//! as it takes some milliseconds.

use rqrr::PreparedImage;

/// The longest side a picture is looked at in: a code that fills a fifth of
/// the view still has a few pixels to each of its squares.
const LOOKED_AT: u32 = 720;
/// The longest text taken, in bytes: the most a code holds is some 3 KB.
const LONGEST: usize = 4096;

/// What the code in the picture `rgba`, `width` by `height`, says; none when
/// there is none, or it cannot be read.
#[must_use]
pub fn code_in(width: u32, height: u32, rgba: &[u8]) -> Option<String> {
    if width == 0 || height == 0 || rgba.len() < width as usize * height as usize * 4 {
        return None;
    }
    let every = (width.max(height).div_ceil(LOOKED_AT)) as usize;
    let grey = |across: usize, down: usize| {
        let at = (down * every * width as usize + across * every) * 4;
        let [red, green, blue] = [0, 1, 2].map(|channel| u32::from(rgba[at + channel]));
        ((77 * red + 150 * green + 29 * blue) >> 8) as u8
    };
    let (across, down) = (width as usize / every, height as usize / every);
    let mut picture = PreparedImage::prepare_from_greyscale(across, down, grey);
    let read = picture.detect_grids().into_iter().find_map(|grid| grid.decode().ok());
    read.map(|(_, text)| text).filter(|text| !text.trim().is_empty() && text.len() <= LONGEST)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A code that says "BEK", its rows as they are printed.
    const BEK: [&str; 21] = [
        "#######....#..#######",
        "#.....#..#..#.#.....#",
        "#.###.#..#..#.#.###.#",
        "#.###.#...#.#.#.###.#",
        "#.###.#.#...#.#.###.#",
        "#.....#..#.##.#.....#",
        "#######.#.#.#.#######",
        "........#..#.........",
        "..##..###...###.#....",
        "####.#.##.....#..###.",
        "#####.###.#..#.....#.",
        ".#.#.#.##.##..###...#",
        "..##.####...##.#..###",
        "........#..#.##..#.##",
        "#######.##.##..#...##",
        "#.....#..#.#.####.##.",
        "#.###.#...##.#####..#",
        "#.###.#.##.##..#####.",
        "#.###.#.##...###.....",
        "#.....#..##.####..#..",
        "#######..####.#.#..#.",
    ];

    /// The code eight pixels to a square, on a white page with `beside` it.
    fn page(beside: u32) -> (u32, Vec<u8>) {
        let side = 21 * 8 + 2 * beside;
        let dark = |at: u32| at.checked_sub(beside).map(|at| (at / 8) as usize);
        let mut rgba = Vec::new();
        for y in 0..side {
            for x in 0..side {
                let square = dark(y).zip(dark(x)).and_then(|(row, column)| {
                    BEK.get(row).and_then(|row| row.as_bytes().get(column))
                });
                let level = if square == Some(&b'#') { 20 } else { 235 };
                rgba.extend([level, level, level, 255]);
            }
        }
        (side, rgba)
    }

    #[test]
    fn a_code_is_read_and_a_page_without_one_says_nothing() {
        let (side, rgba) = page(40);
        assert_eq!(code_in(side, side, &rgba).as_deref(), Some("BEK"));
        let bare = vec![200; 64 * 64 * 4];
        assert_eq!(code_in(64, 64, &bare), None);
        assert_eq!(code_in(64, 64, &[]), None, "no picture");
    }

    #[test]
    fn a_large_picture_is_looked_at_smaller() {
        let (side, rgba) = page(400);
        assert_eq!(code_in(side, side, &rgba).as_deref(), Some("BEK"));
    }
}
