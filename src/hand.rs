//! Ways to move a slider precisely. An experiment: one of them stays, the rest go.

use std::time::Instant;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Way {
    /// The slider is always right under the mouse.
    #[default]
    Direct,
    /// The slower the mouse, the finer the step.
    Slow,
    /// The farther the mouse is above or below, the finer the step.
    Away,
    /// Held still, the slider shows a piece of itself larger.
    Loupe,
    /// Buttons for one percent, and the wheel over the slider moves by one as well.
    Buttons,
}

impl Way {
    pub const ALL: [Self; 5] = [Self::Direct, Self::Slow, Self::Away, Self::Loupe, Self::Buttons];
}

/// Closer than this to the end of the filled part, the mouse takes it without a jump.
const TAKES: f32 = 16.0;
/// A catch-up with the mouse is spread over this way.
const CATCH: f32 = 60.0;
/// How many percent the loupe shows.
const SEEN: f32 = 24.0;

/// The mouse on the slider: along it from 0 to 100, behind its edge, and away from it across.
#[derive(Clone, Copy, Debug, Default)]
pub struct Place {
    pub x: f32,
    pub at: f32,
    pub over: f32,
    pub away: f32,
}

/// The mouse holds a slider.
#[derive(Clone, Copy, Debug)]
pub struct Hand {
    way: Way,
    /// Exact, the slider gets a whole number.
    pub level: f32,
    x: f32,
    speed: f32,
    time: Instant,
    /// Where it stopped the last time.
    pub still: f32,
    /// What the loupe shows, from and to.
    pub window: Option<(f32, f32)>,
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Hand {
    /// `span` is how many units there are from 0 to 100.
    pub fn new(way: Way, level: f32, place: Place, span: f32) -> Self {
        let near = (place.at - level).abs() * span / 100.0 < TAKES && place.over == 0.0;
        let level = if near { level } else { place.at };
        Self { way, level, x: place.x, speed: 0.0, time: Instant::now(), still: place.x, window: None }
    }

    pub fn moved(&mut self, place: Place, span: f32) -> f32 {
        let ms = self.time.elapsed().as_secs_f32() * 1000.0;
        self.time = Instant::now();
        self.step(place, span, ms)
    }

    fn step(&mut self, place: Place, span: f32, ms: f32) -> f32 {
        let dx = place.x - self.x;
        self.x = place.x;
        if let Some((from, to)) = self.window {
            self.level = (from + (to - from) * place.at / 100.0).clamp(0.0, 100.0);
            return self.level;
        }
        let now = dx.abs() / ms.max(1.0) * 1000.0;
        self.speed += (now - self.speed) * (1.0 - (-ms / 40.0).exp());
        // `share` is how much it obeys the mouse, `free` is how much it may catch up with it.
        let (share, free) = match self.way {
            Way::Slow => {
                let fast = smooth((self.speed - 80.0) / 420.0);
                (0.22 + 0.78 * fast, fast)
            }
            Way::Away => {
                let far = (place.away - 12.0).max(0.0);
                (1.0 / (1.0 + far / 25.0), (far == 0.0) as u8 as f32)
            }
            _ => (1.0, 1.0),
        };
        self.level += dx / span * 100.0 * share;
        let gap = place.at - self.level;
        // Only the way the mouse goes, or it would run away from the hand.
        if gap * dx > 0.0 {
            self.level += gap * free * (dx.abs() / CATCH).min(1.0);
        }
        // Behind the edge there is nothing but the end.
        if place.over != 0.0 && (self.way != Way::Away || free > 0.0) {
            self.level = if place.over > 0.0 { 100.0 } else { 0.0 };
        }
        self.level = self.level.clamp(0.0, 100.0);
        self.level
    }

    /// Shows a piece of the slider larger. What is under the mouse stays there.
    pub fn look_closer(&mut self, at: f32) {
        self.level = self.level.round();
        let from = self.level - at / 100.0 * SEEN;
        self.window = Some((from, from + SEEN));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SPAN: f32 = 292.0;

    fn place(x: f32, away: f32) -> Place {
        let at = (x / SPAN * 100.0).clamp(0.0, 100.0);
        let over = if x < -22.0 { x + 22.0 } else { (x - SPAN - 22.0).max(0.0) };
        Place { x, at, over, away }
    }

    /// Moves by `by` in steps of one unit, each `ms` long.
    fn drag(hand: &mut Hand, from: f32, by: i32, ms: f32, away: f32) -> f32 {
        for i in 1..=by.abs() {
            hand.step(place(from + (i * by.signum()) as f32, away), SPAN, ms);
        }
        hand.level
    }

    #[test]
    fn a_slow_hand_is_precise_and_a_fast_one_reaches_the_end() {
        let start = Hand::new(Way::Slow, 50.0, place(146.0, 0.0), SPAN);
        let slow = drag(&mut start.clone(), 146.0, 30, 25.0, 0.0);
        assert!((52.0..53.0).contains(&slow), "{slow}");
        let fast = drag(&mut start.clone(), 146.0, 100, 1.0, 0.0);
        assert!((fast - place(246.0, 0.0).at).abs() < 3.0, "{fast}");
        assert_eq!(drag(&mut start.clone(), 146.0, 180, 25.0, 0.0), 100.0);
        assert_eq!(drag(&mut start.clone(), 146.0, -180, 25.0, 0.0), 0.0);
    }

    #[test]
    fn far_away_is_finer() {
        let start = Hand::new(Way::Away, 50.0, place(146.0, 0.0), SPAN);
        let [near, far] = [0.0, 87.0].map(|away| drag(&mut start.clone(), 146.0, 60, 8.0, away) - 50.0);
        assert!((near - 20.5).abs() < 0.2 && (far * 4.0 - near).abs() < 0.2, "{near} {far}");
    }

    #[test]
    fn the_loupe_keeps_what_is_under_the_mouse() {
        let mut hand = Hand::new(Way::Loupe, 30.0, place(200.0, 0.0), SPAN);
        hand.look_closer(place(200.0, 0.0).at);
        let level = hand.level;
        assert!((hand.step(place(200.0, 0.0), SPAN, 8.0) - level).abs() < 0.01);
        assert!((drag(&mut hand, 200.0, 12, 8.0, 0.0) - level - 1.0).abs() < 0.05);
    }

    #[test]
    fn it_jumps_only_to_a_far_place() {
        for way in Way::ALL {
            assert_eq!(Hand::new(way, 52.0, place(146.0, 0.0), SPAN).level, 52.0);
            assert_eq!(Hand::new(way, 90.0, place(146.0, 0.0), SPAN).level, 50.0);
        }
    }
}
