//! A hand on a slider. The slider shows a piece of itself larger once the mouse stands still.

/// An experiment: one of them stays, the rest go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Way {
    /// The slider is always right under the mouse.
    Direct,
    /// Held still, it opens a scale. The wheel over it moves by one percent.
    #[default]
    Loupe,
    /// The same, and two buttons for one percent beside it.
    Buttons,
}

impl Way {
    pub const ALL: [Self; 3] = [Self::Direct, Self::Loupe, Self::Buttons];
}

/// Closer than this to the end of the filled part, the mouse takes it without a jump.
const TAKES: f32 = 16.0;
/// A catch-up with the mouse is spread over this way.
const CATCH: f32 = 60.0;
/// How many percent the loupe shows.
const SEEN: f32 = 24.0;
/// The fastest the scale goes on, in percent a second, and how long it takes to gather speed.
const FASTEST: f32 = 34.0;
const GATHER_MS: f32 = 220.0;

/// The mouse on the slider: along it from 0 to 100, and behind its edge.
#[derive(Clone, Copy, Debug, Default)]
pub struct Place {
    pub x: f32,
    pub at: f32,
    pub over: f32,
}

/// The mouse holds a slider.
#[derive(Clone, Copy, Debug)]
pub struct Hand {
    /// Exact, the slider gets a whole number.
    pub level: f32,
    place: Place,
    /// Where it stopped the last time.
    pub still: f32,
    /// What the loupe shows, from and to.
    pub window: Option<(f32, f32)>,
    /// How fast the scale goes on, in percent a second.
    speed: f32,
}

impl Hand {
    /// `span` is how many units there are from 0 to 100.
    pub fn new(level: f32, place: Place, span: f32) -> Self {
        let near = (place.at - level).abs() * span / 100.0 < TAKES && place.over == 0.0;
        Self { level: if near { level } else { place.at }, place, still: place.x, window: None, speed: 0.0 }
    }

    pub fn moved(&mut self, place: Place, span: f32) {
        let dx = place.x - self.place.x;
        self.place = place;
        if self.window.is_some() {
            return self.read();
        }
        self.level += dx / span * 100.0;
        let gap = place.at - self.level;
        // Only the way the mouse goes, or it would run away from the hand.
        if gap * dx > 0.0 {
            self.level += gap * (dx.abs() / CATCH).min(1.0);
        }
        // Behind the edge there is nothing but the end.
        if place.over != 0.0 {
            self.level = place.at;
        }
        self.level = self.level.clamp(0.0, 100.0);
    }

    /// The level on the scale under the mouse.
    fn read(&mut self) {
        if let Some((from, to)) = self.window {
            self.level = (from + (to - from) * self.place.at / 100.0).clamp(0.0, 100.0);
        }
    }

    /// Shows a piece of the slider larger. What is under the mouse stays there.
    pub fn look_closer(&mut self) {
        self.level = self.level.round();
        let from = (self.level - self.place.at / 100.0 * SEEN).clamp(0.0, 100.0 - SEEN);
        self.window = Some((from, from + SEEN));
    }

    /// The scale goes on in the direction of the mouse.
    pub fn at_edge(&self) -> bool {
        self.window.is_some_and(|(from, to)| self.place.at >= 100.0 && to < 100.0 || self.place.at <= 0.0 && from > 0.0)
    }

    /// A frame of that: it starts softly and slows down before the end.
    pub fn scroll(&mut self, ms: f32) {
        let Some((from, _)) = self.window.filter(|_| self.at_edge()) else {
            self.speed = 0.0;
            return;
        };
        let (last, up) = (100.0 - SEEN, self.place.at >= 100.0);
        let left = if up { last - from } else { from };
        let wanted = (left * 7.0 + 3.0).min(FASTEST);
        self.speed = (self.speed + (wanted - self.speed) * (1.0 - (-ms / GATHER_MS).exp())).min(wanted);
        let by = (self.speed * ms / 1000.0).min(left);
        let from = (if up { from + by } else { from - by }).clamp(0.0, last);
        self.window = Some((from, from + SEEN));
        self.read();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPAN: f32 = 292.0;

    fn place(x: f32) -> Place {
        let over = if x < -22.0 { x + 22.0 } else { (x - SPAN - 22.0).max(0.0) };
        Place { x, at: (x / SPAN * 100.0).clamp(0.0, 100.0), over }
    }

    #[test]
    fn the_loupe_keeps_what_is_under_the_mouse() {
        let mut hand = Hand::new(30.0, place(200.0), SPAN);
        hand.look_closer();
        let level = hand.level;
        hand.moved(place(200.0), SPAN);
        assert!((hand.level - level).abs() < 0.01);
        hand.moved(place(212.0), SPAN);
        assert!((hand.level - level - 1.0).abs() < 0.05);
    }

    #[test]
    fn the_scale_goes_on_to_the_very_end() {
        let mut hand = Hand::new(90.0, place(263.0), SPAN);
        hand.look_closer();
        hand.moved(place(300.0), SPAN);
        assert!(hand.at_edge() && hand.level < 95.0);
        let (mut frames, mut level, mut fastest) = (0, hand.level, 0.0f32);
        while hand.at_edge() {
            hand.scroll(16.0);
            frames += 1;
            // Always onward, and never by a jump that can be seen.
            assert!(hand.level > level && hand.level - level < 0.6, "{level} {}", hand.level);
            fastest = fastest.max(hand.level - level);
            level = hand.level;
        }
        assert_eq!((hand.level, hand.window), (100.0, Some((76.0, 100.0))));
        assert!(frames < 100 && fastest > 0.2, "{frames} {fastest}");
    }

    #[test]
    fn it_jumps_only_to_a_far_place() {
        assert_eq!(Hand::new(52.0, place(146.0), SPAN).level, 52.0);
        assert_eq!(Hand::new(90.0, place(146.0), SPAN).level, 50.0);
        // An offset is made up for on the way.
        let mut hand = Hand::new(46.0, place(146.0), SPAN);
        (147..=292).for_each(|x| hand.moved(place(x as f32), SPAN));
        assert!(hand.level > 99.0);
    }
}
