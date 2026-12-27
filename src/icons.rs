//! The sun. Its rays grow with the brightness, so it tells the level even without a number.

use barkit::gfx::{Canvas, Color};
use barkit::raster::Piece;

/// The shapes are drawn on a square of this size.
const GRID: f32 = 24.0;
const RAYS: usize = 8;

/// `level` from 0 to 1. `center` is the middle of a square with the side `size`.
pub fn sun(c: &mut Canvas, (x, y): (f32, f32), size: f32, level: f32, color: Color) {
    let level = level.clamp(0.0, 1.0);
    let between = |from: f32, to: f32| from + (to - from) * level;
    let (core, gap, long, thick) = (between(3.7, 4.9), between(3.1, 2.3), between(0.0, 2.6), between(1.9, 2.1));
    let middle = GRID / 2.0;
    let pieces: [Piece; RAYS + 1] = std::array::from_fn(|i| {
        if i == RAYS {
            return Piece::oval(middle, middle, 2.0 * core, 2.0 * core);
        }
        let turn = i as f32 * 360.0 / RAYS as f32;
        let (sin, cos) = turn.to_radians().sin_cos();
        // At the lowest level a ray is only a dot.
        let away = core + gap + (long + thick) / 2.0;
        Piece::block(middle + cos * away, middle + sin * away, long + thick, thick, thick / 2.0).turn(turn)
    });
    c.shape(&pieces, (x - size / 2.0, y - size / 2.0), size / GRID, None, color);
}
