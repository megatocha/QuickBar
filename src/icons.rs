//! The sun and the battery. Both tell the level even without a number. The batteries in the font of Windows are half
//! as thick and as tall as the other icons.

use crate::battery::Battery;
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

/// How wide and how tall a battery is.
pub const BATTERY: (f32, f32) = (22.0, 11.0);

/// Plugged in it has a bolt, and a plus while it saves energy. `x`, `y` is the middle of its left edge.
pub fn battery(c: &mut Canvas, (x, y): (f32, f32), battery: Battery, color: Color) {
    // Thin lines blur between two pixels, so everything here is a whole number of them.
    let (body, height, thin) = (c.snap(20.0), c.snap(BATTERY.1), c.snap(1.0));
    let (inset, middle, y) = (2.0 * thin, height / 2.0, c.snap(y - height / 2.0));
    // The last percent is still seen.
    let level = ((body - 2.0 * inset) * battery.percent as f32 / 100.0).max(1.0);
    let mut pieces = vec![
        Piece::block(body / 2.0, middle, body, height, 3.5),
        Piece::block(body / 2.0, middle, body - 2.0 * thin, height - 2.0 * thin, 2.5).cut(),
        Piece::block(inset + level / 2.0, middle, level, height - 2.0 * inset, 1.5),
        Piece::block(body + 1.25, middle, 1.5, 4.0, 0.75),
    ];
    let line = |(ax, ay): (f32, f32), (bx, by): (f32, f32), thick: f32| {
        let (dx, dy) = (bx - ax, by - ay);
        let at = (body / 2.0 + (ax + bx) / 2.0, middle + (ay + by) / 2.0);
        Piece::block(at.0, at.1, dx.hypot(dy) + thick, thick, thick / 2.0).turn(dy.atan2(dx).to_degrees())
    };
    let sign: &[_] = if battery.plugged {
        &[((1.4, -5.6), (-2.6, 0.7)), ((-2.6, 0.7), (2.6, -0.7)), ((2.6, -0.7), (-1.4, 5.6))]
    } else if battery.saver {
        &[((-2.5, 0.0), (2.5, 0.0)), ((0.0, -2.5), (0.0, 2.5))]
    } else {
        &[]
    };
    // Air around the sign, then the sign itself: it is seen on a full battery and on an empty one.
    pieces.extend(sign.iter().map(|(from, to)| line(*from, *to, 4.2).cut()));
    pieces.extend(sign.iter().map(|(from, to)| line(*from, *to, 1.5)));
    c.shape(&pieces, (x, y), 1.0, None, color);
}
