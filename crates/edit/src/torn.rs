//! Flaws of layers that are easy to miss: specks beside the drawing, and pieces
//! that hang on it by pixels that can hardly be seen. Both mostly come from
//! cutting a picture into layers. The reference has nothing like it; the limits
//! are our own.

use crate::{Editor, Error};

/// Pixels with less alpha than this look like holes,
const SOLID: u8 = 128;
/// and with less than this they are not there.
const SEEN: u8 = 8;
/// The least size of a piece that looks torn off, in pixels.
const TORN: usize = 24;

/// A connected piece of a layer.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Piece {
    pixels: usize,
    /// The first pixel in reading order.
    first: usize,
    /// The sums of the columns and rows.
    sums: [usize; 2],
}

/// The pieces of what has at least some alpha, and the piece of every pixel,
/// from 1. Pixels that touch at a corner hang together.
fn pieces(alpha: &[u8], width: usize, least: u8) -> (Vec<Piece>, Vec<u32>) {
    let height = alpha.len() / width.max(1);
    let mut owner = vec![0u32; alpha.len()];
    let (mut out, mut open) = (Vec::new(), Vec::new());
    for first in 0..alpha.len() {
        if alpha[first] < least || owner[first] != 0 {
            continue;
        }
        let number = out.len() as u32 + 1;
        let mut piece = Piece {
            pixels: 0,
            first,
            sums: [0; 2],
        };
        owner[first] = number;
        open.push(first);
        while let Some(i) = open.pop() {
            let (x, y) = (i % width, i / width);
            piece.pixels += 1;
            piece.sums = [piece.sums[0] + x, piece.sums[1] + y];
            for v in y.saturating_sub(1)..(y + 2).min(height) {
                for u in x.saturating_sub(1)..(x + 2).min(width) {
                    let j = v * width + u;
                    if alpha[j] >= least && owner[j] == 0 {
                        owner[j] = number;
                        open.push(j);
                    }
                }
            }
        }
        out.push(piece);
    }
    (out, owner)
}

/// Middles of specks, and of pieces that look torn off.
fn flaws(alpha: &[u8], width: usize) -> [Vec<[f64; 2]>; 2] {
    let middle = |p: &Piece| p.sums.map(|s| s as f64 / p.pixels as f64 + 0.5);
    let (seen, owner) = pieces(alpha, width, SEEN);
    let most = seen.iter().map(|p| p.pixels).max().unwrap_or(0);
    let is_speck = |p: &&Piece| p.pixels < 100 && p.pixels * 1000 < most;
    let specks = seen.iter().filter(is_speck).map(middle).collect();
    let (solid, _) = pieces(alpha, width, SOLID);
    let Some(main) = solid.iter().max_by_key(|p| p.pixels) else {
        return [specks, Vec::new()];
    };
    // A blush or a shadow is faint all over.
    let count = |all: &[Piece]| all.iter().map(|p| p.pixels).sum::<usize>();
    if count(&solid) * 2 < count(&seen) {
        return [specks, Vec::new()];
    }
    let hangs_on = |p: &&Piece| {
        p.first != main.first && owner[p.first] == owner[main.first] && p.pixels >= TORN
    };
    [specks, solid.iter().filter(hangs_on).map(middle).collect()]
}

impl Editor {
    /// What looks like a mistake in the pictures of meshes, in words.
    pub fn torn_layers(&self, meshes: &[String]) -> Result<Vec<String>, Error> {
        let mut out = Vec::new();
        for id in meshes {
            let (_, image, place) = self.image_of(self.thing(id)?)?;
            let picture = self.picture(self.need(image, "_filteredImage")?)?;
            let alpha: Vec<u8> = picture.pixels.iter().map(|p| p[3]).collect();
            let [specks, torn] = flaws(&alpha, picture.width);
            for (all, what) in [
                (specks, "specks beside the drawing"),
                (
                    torn,
                    "places where a piece hangs on by faint pixels and looks torn off",
                ),
            ] {
                if all.is_empty() {
                    continue;
                }
                let places = all.iter().take(3).map(|p| {
                    let [x, y] = place.apply_f64(*p);
                    format!("{x:.0},{y:.0}")
                });
                let places = places.collect::<Vec<_>>().join(" ");
                let more = if all.len() > 3 { " ..." } else { "" };
                out.push(format!("{id}: {what}: {}, at {places}{more}", all.len()));
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specks_and_faint_bridges_are_found() {
        let width = 200;
        let mut alpha = vec![0; width * 300];
        let mut fill = |x: std::ops::Range<usize>, y: std::ops::Range<usize>, a: u8| {
            y.for_each(|y| alpha[y * width + x.start..y * width + x.end].fill(a));
        };
        fill(20..180, 10..120, 255);
        assert!(flaws(&alpha, width).iter().all(Vec::is_empty));

        let mut fill = |x: std::ops::Range<usize>, y: std::ops::Range<usize>, a: u8| {
            y.for_each(|y| alpha[y * width + x.start..y * width + x.end].fill(a));
        };
        // A strand on a faint bridge, one on a solid one, one on its own, a speck.
        fill(40..42, 120..140, 60);
        fill(36..46, 140..200, 255);
        fill(80..90, 120..200, 255);
        fill(120..130, 140..200, 255);
        fill(190..193, 280..283, 200);
        let [specks, torn] = flaws(&alpha, width);
        assert_eq!(specks, [[191.5, 281.5]]);
        assert_eq!(torn, [[41.0, 170.0]]);
    }
}
