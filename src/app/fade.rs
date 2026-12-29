//! One frame turns into another. Names, icons and marks change at once, and the eye sees a jump. So whenever
//! the window tells something new, the frame before it stays for a moment and melts into the new ones.
//! Nothing on the pages has to know about it.

use super::*;
use crate::monitors::Talk;
use crate::ui::Charge;
use barkit::gfx::{Color, Image, Rect};

/// How tall the edge is where the old frame begins.
const SOFT: f32 = 14.0;

pub(super) struct Fade {
    before: Vec<[u8; 4]>,
    /// How tall the window was.
    pub height: f32,
    pub done: Tween,
}

impl Fade {
    fn new(canvas: &Canvas, height: f32) -> Self {
        let mut done = Tween::at(0.0);
        done.go(1.0, FADE_MS);
        Self { before: canvas.pixels().as_chunks().0.to_vec(), height, done }
    }

    /// Lays the old frame over a new one, `down` tells how far the page has moved on the canvas since then.
    /// Above the line `from` of the canvas something else is moving, and there the old frame isn't seen.
    pub fn over(&self, canvas: &mut Canvas, down: f32, from: Option<f32>) {
        let (part, width) = (1.0 - self.done.value(), canvas.width as usize);
        if part <= 0.0 || self.before.len() != canvas.pixels().len() / 4 {
            return;
        }
        let down = (down * canvas.scale).round() as isize * width as isize;
        let mut pixels = canvas.pixels().as_chunks::<4>().0.to_vec();
        let rows = |y: f32| (y * canvas.scale).round();
        // The line is soft: the colors behind the names and under them change at different speeds.
        let seen = |y: usize| from.map_or(1.0, |from| ((y as f32 - rows(from - SOFT)) / rows(SOFT)).clamp(0.0, 1.0));
        for (y, row) in pixels.chunks_mut(width).enumerate() {
            let part = (part * seen(y) * 256.0) as i32;
            if part > 0 {
                melt(row, &self.before, down - (y * width) as isize, part);
            }
        }
        let image = Image { width, height: canvas.height as usize, pixels };
        let whole = Rect::new(0.0, 0.0, width as f32 / canvas.scale, canvas.height as f32 / canvas.scale);
        canvas.drop = 0.0;
        canvas.paint(Color(0.0, 0.0, 0.0, 0.0), |c| c.image(&image, whole, 0.0));
    }
}

/// `part` of 256 is the old picture, shifted by `down` pixels. Where it has nothing, the new one stays.
fn melt(new: &mut [[u8; 4]], old: &[[u8; 4]], down: isize, part: i32) {
    for (i, pixel) in new.iter_mut().enumerate() {
        let Some(before) = i.checked_add_signed(-down).and_then(|i| old.get(i)) else { continue };
        if pixel != before {
            *pixel = std::array::from_fn(|k| {
                let (from, to) = (before[k] as i32, pixel[k] as i32);
                (to + (((from - to) * part + 128) >> 8)) as u8
            });
        }
    }
}

impl App {
    /// Starts to melt when the next frame tells something else than the last one.
    pub(super) fn compare(&mut self) {
        let told = Some(self.told());
        let before = std::mem::replace(&mut self.told, told);
        // A page that slides and a list that opens move everything anyway.
        if before.is_none() || before == told || self.turning() || self.folds.iter().any(|f| f.seen.running()) {
            return;
        }
        if let Some(canvas) = &self.canvas {
            self.fade = Some(Fade::new(canvas, self.size.1 as f32 / canvas.scale));
        }
    }

    /// What is written and drawn on the pages, except for what moves by itself.
    fn told(&self) -> u64 {
        let mut h = DefaultHasher::new();
        let n = &self.network;
        (&n.name, n.reach as u8, n.bars, n.wifi).hash(&mut h);
        self.bluetooth.on.hash(&mut h);
        for d in &self.bluetooth.devices {
            (&d.name, d.link as u8, d.battery).hash(&mut h);
        }
        let sound = &self.sound;
        for d in sound.outputs.iter().chain(&sound.inputs) {
            d.name.hash(&mut h);
        }
        (sound.output, sound.input, sound.volume.is_some()).hash(&mut h);
        for app in &sound.apps {
            (&app.path, app.volume.silent()).hash(&mut h);
        }
        for m in self.lights.monitors.list() {
            (m.state == Talk::Silent, m.state == Talk::Asking).hash(&mut h);
        }
        match self.charge() {
            Charge::Hand => 0,
            Charge::Schedule => 1,
            Charge::HandUntil(minute) => 2 + minute,
        }
        .hash(&mut h);
        if let Some(t) = &self.track {
            (t.length.is_some(), t.shuffle.is_some(), t.repeat.is_some(), t.moves()).hash(&mut h);
            (t.previous, t.next, t.paced, t.speed.map(f64::to_bits)).hash(&mut h);
            for o in &t.others {
                (&o.program.id, &o.title, &o.artist, o.playing).hash(&mut h);
            }
        }
        let s = &self.store.settings;
        s.fine.hash(&mut h);
        let point = |a: &Option<Action>| matches!(a, Some(Action::Point(_)));
        let chosen = [self.pointer.hover, self.pointer.focus].into_iter().find(point).flatten();
        let chosen = chosen.map(|a| if let Action::Point(i) = a { i } else { 0 });
        (self.track.is_some(), s.step, s.lang().tag, s.curve.points().len(), chosen).hash(&mut h);
        let t = &self.theme;
        [t.sheet, t.text, t.accent].map(|c| [c.0, c.1, c.2, c.3].map(f32::to_bits)).hash(&mut h);
        h.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frames_melt() {
        let (old, new) = ([[0; 4], [100; 4], [200; 4]], [[40; 4]; 3]);
        let melted = |down, part| {
            let mut pixels = new;
            melt(&mut pixels, &old, down, part);
            pixels.map(|p| p[0])
        };
        assert_eq!(melted(0, 256), [0, 100, 200]);
        assert_eq!(melted(0, 0), [40; 3]);
        assert_eq!(melted(0, 128), [20, 70, 120]);
        // Moved one pixel down, the old one leaves the first place empty.
        assert_eq!(melted(1, 256), [40, 0, 100]);
        assert_eq!(melted(-1, 256), [100, 200, 40]);
    }
}
