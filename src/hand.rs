//! A hand on a slider. The slider shows a piece of itself larger once the mouse stands still.

/// Closer than this to the end of the filled part, the mouse takes it without a jump.
const TAKES: f32 = 16.0;
/// A catch-up with the mouse is spread over this way.
const CATCH: f32 = 60.0;
/// The same on the scale, where the way is short.
const SLIP: f32 = 30.0;
/// How many percent the loupe shows.
const SEEN: f32 = 24.0;
/// How fast the scale goes on, in percent a second: right behind the edge, where every percent can be caught, and
/// `FAR` units behind it. The window stands about that far from the side of the screen.
const SLOWEST: f32 = 4.0;
const FASTEST: f32 = 16.0;
const FAR: f32 = 24.0;
/// How long it takes to gather speed.
const GATHER_MS: f32 = 220.0;

/// The mouse on the slider: along it from 0 to 100, how far behind its edge.
#[derive(Clone, Copy, Debug, Default)]
pub struct Place {
    pub x: f32,
    pub at: f32,
    pub over: f32,
    /// The same from one edge to the other: the scale has no round end to keep free.
    pub across: f32,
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
    /// How far the level is from the mouse on the scale. Not zero only near 0 and 100.
    slip: f32,
}

impl Hand {
    /// `span` is how many units there are from 0 to 100.
    pub fn new(level: f32, place: Place, span: f32) -> Self {
        let near = (place.at - level).abs() * span / 100.0 < TAKES && place.over == 0.0;
        let level = if near { level } else { place.at };
        Self { level, place, still: place.x, window: None, speed: 0.0, slip: 0.0 }
    }

    pub fn moved(&mut self, place: Place, span: f32) {
        let dx = place.x - self.place.x;
        self.place = place;
        if self.window.is_some() {
            // Also only the way the mouse goes.
            if self.slip * dx < 0.0 {
                self.slip *= 1.0 - (dx.abs() / SLIP).min(1.0);
            }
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
            self.level = (from + (to - from) * self.place.across / 100.0 + self.slip).clamp(0.0, 100.0);
        }
    }

    /// Shows a piece of the slider larger. What is under the mouse stays there.
    pub fn look_closer(&mut self) {
        self.level = self.level.round();
        let under = self.place.across / 100.0 * SEEN;
        let from = (self.level - under).clamp(0.0, 100.0 - SEEN);
        // The scale has nothing behind 0 and 100, so there the level doesn't get under the mouse at once.
        self.slip = self.level - from - under;
        self.window = Some((from, from + SEEN));
    }

    /// The scale goes on in the direction of the mouse.
    pub fn at_edge(&self) -> bool {
        self.window.is_some_and(|(from, to)| {
            self.place.across >= 100.0 && to < 100.0 || self.place.across <= 0.0 && from > 0.0
        })
    }

    /// A frame of that: it starts softly and slows down before the end.
    pub fn scroll(&mut self, ms: f32) {
        let Some((from, _)) = self.window.filter(|_| self.at_edge()) else {
            self.speed = 0.0;
            return;
        };
        let (last, up) = (100.0 - SEEN, self.place.across >= 100.0);
        let left = if up { last - from } else { from };
        let far = (self.place.over.abs() / FAR).min(1.0);
        let wanted = (left * 7.0 + 3.0).min(SLOWEST + (FASTEST - SLOWEST) * far);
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
        let across = ((x + 22.0) / (SPAN + 44.0) * 100.0).clamp(0.0, 100.0);
        Place { x, at: (x / SPAN * 100.0).clamp(0.0, 100.0), over, across }
    }

    #[test]
    fn the_loupe_keeps_what_is_under_the_mouse() {
        let mut hand = Hand::new(30.0, place(200.0), SPAN);
        hand.look_closer();
        let level = hand.level;
        hand.moved(place(200.0), SPAN);
        assert!((hand.level - level).abs() < 0.01);
        hand.moved(place(214.0), SPAN);
        assert!((hand.level - level - 1.0).abs() < 0.05);
    }

    #[test]
    fn the_loupe_opens_without_a_jump_at_the_ends() {
        for x in [-15.0, 0.0, 2.0, 146.0, 290.0, 292.0, 310.0] {
            let mut hand = Hand::new(50.0, place(x), SPAN);
            hand.look_closer();
            let level = hand.level;
            hand.moved(place(x), SPAN);
            assert!((hand.level - level).abs() < 0.01 && !hand.at_edge(), "{x}: {level} {}", hand.level);
            // After a short way it is under the mouse.
            let way = if x < 146.0 { 1.0 } else { -1.0 };
            (1..=80).for_each(|i| hand.moved(place(x + way * i as f32), SPAN));
            let (from, to) = hand.window.unwrap();
            let edge = (hand.level - from) / (to - from) * 336.0 - 22.0;
            assert!((edge - x - way * 80.0).abs() < 2.0, "{x}: {edge}");
        }
    }

    #[test]
    fn the_scale_goes_on_to_the_very_end() {
        let mut hand = Hand::new(90.0, place(263.0), SPAN);
        hand.look_closer();
        hand.moved(place(SPAN + 22.0 + FAR), SPAN);
        assert!(hand.at_edge() && hand.level < 98.0);
        let (mut frames, mut level) = (0, hand.level);
        while hand.at_edge() {
            hand.scroll(16.0);
            frames += 1;
            // Always onward, and never by a jump that can be seen.
            assert!(hand.level > level && hand.level - level < 0.3, "{level} {}", hand.level);
            level = hand.level;
        }
        assert_eq!((hand.level, hand.window), (100.0, Some((76.0, 100.0))));
        assert!(frames < 100, "{frames}");
    }

    #[test]
    fn the_farther_the_mouse_the_faster_the_scale() {
        let after_a_second = |behind: f32| {
            let mut hand = Hand::new(50.0, place(146.0), SPAN);
            hand.look_closer();
            hand.moved(place(SPAN + 22.0 + behind), SPAN);
            let level = hand.level;
            (0..60).for_each(|_| hand.scroll(1000.0 / 60.0));
            hand.level - level
        };
        let [near, middle, far] = [0.0, FAR / 2.0, FAR].map(after_a_second);
        assert!((2.5..4.0).contains(&near) && near < middle && middle < far && far < FASTEST, "{near} {middle} {far}");
        assert_eq!(after_a_second(500.0), far);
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
