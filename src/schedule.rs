//! Brightness over the day: a smooth curve through a few points. No Windows API here.

/// Minutes in a day.
pub const DAY: u32 = 24 * 60;
/// More of them would not fit on the chart.
pub const MOST: usize = 10;
/// Points stand on a grid: it is easier to hit a round time with the mouse.
pub const GRID: u32 = 15;
pub const LEVELS: u32 = 5;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Point {
    /// Minutes since midnight.
    pub minute: u32,
    pub level: u32,
}

/// Always has at least one point, in the order of time, one for a minute.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Curve(Vec<Point>);

impl Default for Curve {
    fn default() -> Self {
        Self(
            [(7 * 60, 30), (9 * 60, 80), (18 * 60, 80), (22 * 60, 30)]
                .map(|(minute, level)| Point { minute, level })
                .into(),
        )
    }
}

impl Curve {
    /// Reads what `Display` has written. Garbage is skipped, and without a single good point it is None.
    pub fn parse(text: &str) -> Option<Self> {
        let point = |part: &str| {
            let (minute, level) = part.split_once(':')?;
            let (minute, level) = (minute.trim().parse().ok()?, level.trim().parse().ok()?);
            (minute < DAY && level <= 100).then_some(Point { minute, level })
        };
        let mut points: Vec<_> = text.split(',').filter_map(point).collect();
        points.sort();
        points.dedup_by_key(|p| p.minute);
        points.truncate(MOST);
        (!points.is_empty()).then_some(Self(points))
    }

    pub fn points(&self) -> &[Point] {
        &self.0
    }

    /// The level at this minute. Goes through every point and never above or below its neighbors.
    /// The day has no edges: midnight lies between the last point and the first one.
    pub fn at(&self, minute: f32) -> f32 {
        let points = &self.0;
        let count = points.len();
        if count == 1 {
            return points[0].level as f32;
        }
        let minute = minute.rem_euclid(DAY as f32);
        let next = points.iter().position(|p| p.minute as f32 > minute).unwrap_or(0);
        let from = (next + count - 1) % count;
        let width = self.width(from);
        let t = (minute - points[from].minute as f32).rem_euclid(DAY as f32) / width;
        let (a, b) = (points[from].level as f32, points[next].level as f32);
        let (into, out) = (self.slope(from) * width, self.slope(next) * width);
        let (t2, t3) = (t * t, t * t * t);
        a * (2.0 * t3 - 3.0 * t2 + 1.0) + into * (t3 - 2.0 * t2 + t) + b * (3.0 * t2 - 2.0 * t3) + out * (t3 - t2)
    }

    /// Minutes from a point to the next one.
    fn width(&self, i: usize) -> f32 {
        let next = (i + 1) % self.0.len();
        let width = (self.0[next].minute + DAY - self.0[i].minute) % DAY;
        if width == 0 { DAY as f32 } else { width as f32 }
    }

    /// How steep the curve is in a point: flat on tops and bottoms, otherwise the harmonic mean of both sides.
    /// This is what keeps it from overshooting.
    fn slope(&self, i: usize) -> f32 {
        let count = self.0.len();
        let before = (i + count - 1) % count;
        let rise = |i: usize| (self.0[(i + 1) % count].level as f32 - self.0[i].level as f32) / self.width(i);
        let (a, b) = (rise(before), rise(i));
        if a * b <= 0.0 { 0.0 } else { 2.0 * a * b / (a + b) }
    }

    /// In how many minutes the whole percent changes. None if it never does.
    pub fn next_change(&self, minute: f32) -> Option<f32> {
        const STEP: f32 = 0.5;
        let now = self.at(minute).round();
        (1..=(DAY as f32 / STEP) as u32).map(|i| i as f32 * STEP).find(|ahead| self.at(minute + ahead).round() != now)
    }

    /// The minute of the next point after this one.
    pub fn next_point(&self, minute: f32) -> u32 {
        self.0.iter().find(|p| p.minute as f32 > minute).unwrap_or(&self.0[0]).minute
    }

    /// Adds a point and returns its number. None when there are too many or the place is taken.
    pub fn add(&mut self, point: Point) -> Option<usize> {
        if self.0.len() >= MOST || self.0.iter().any(|p| p.minute.abs_diff(point.minute) < GRID) {
            return None;
        }
        let at = self.0.partition_point(|p| p.minute < point.minute);
        self.0.insert(at, point);
        Some(at)
    }

    /// Moves a point. It can't jump over its neighbors, so its number stays the same.
    pub fn shift(&mut self, i: usize, to: Point) {
        let Some(&point) = self.0.get(i) else { return };
        let first = if i == 0 { 0 } else { self.0[i - 1].minute + GRID };
        let last = self.0.get(i + 1).map_or(DAY - GRID, |next| next.minute.saturating_sub(GRID));
        // Points from a file edited by hand may stand closer than that.
        let minute = if first <= last { to.minute.clamp(first, last) } else { point.minute };
        self.0[i] = Point { minute, level: to.level.min(100) };
    }

    /// The last point can't be removed.
    pub fn remove(&mut self, i: usize) {
        if self.0.len() > 1 && i < self.0.len() {
            self.0.remove(i);
        }
    }
}

impl std::fmt::Display for Curve {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let points: Vec<_> = self.0.iter().map(|p| format!("{}:{}", p.minute, p.level)).collect();
        f.write_str(&points.join(","))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn curve(text: &str) -> Curve {
        Curve::parse(text).unwrap()
    }

    #[test]
    fn goes_through_points_and_stays_between_them() {
        let c = Curve::default();
        for p in c.points() {
            assert!((c.at(p.minute as f32) - p.level as f32).abs() < 0.01, "{p:?}");
        }
        for minute in 0..DAY {
            assert!((29.99..=80.01).contains(&c.at(minute as f32)), "{minute}: {}", c.at(minute as f32));
        }
        // The plateau is flat, the night too, and the evening only goes down.
        assert!((c.at(12.0 * 60.0) - 80.0).abs() < 0.01 && (c.at(60.0) - 30.0).abs() < 0.01);
        assert!((18 * 60..22 * 60).all(|m| c.at(m as f32 + 1.0) <= c.at(m as f32) + 0.001));
    }

    #[test]
    fn midnight_is_not_an_edge() {
        let c = curve("60:20,1380:80");
        assert!((c.at(0.0) - 50.0).abs() < 0.5, "{}", c.at(0.0));
        assert!((c.at(1439.9) - c.at(0.0)).abs() < 0.2);
        assert_eq!(c.at(-60.0), c.at(1380.0));
        assert_eq!(c.next_point(1400.0), 60);
    }

    #[test]
    fn tells_when_to_wake_up() {
        let c = Curve::default();
        // At noon nothing happens until the evening.
        let ahead = c.next_change(12.0 * 60.0).unwrap();
        assert!((360.0..420.0).contains(&ahead), "{ahead}");
        let evening = c.next_change(20.0 * 60.0).unwrap();
        assert!(evening < 5.0, "{evening}");
        assert_eq!(curve("600:50").next_change(0.0), None);
    }

    #[test]
    fn garbage_is_skipped() {
        assert_eq!(curve("x,420:30, 540:80,2000:10,600:300,420:50").to_string(), "420:30,540:80");
        assert_eq!(Curve::parse("nothing"), None);
        assert_eq!(curve(&Curve::default().to_string()), Curve::default());
    }

    #[test]
    fn points_keep_their_order() {
        let mut c = Curve::default();
        c.shift(1, Point { minute: 23 * 60, level: 130 });
        assert_eq!(c.points()[1], Point { minute: 18 * 60 - GRID, level: 100 });
        c.shift(0, Point { minute: 0, level: 0 });
        assert_eq!(c.points()[0], Point { minute: 0, level: 0 });
        assert_eq!(c.add(Point { minute: 12 * 60, level: 50 }), Some(1));
        assert_eq!(c.add(Point { minute: 12 * 60 + 5, level: 50 }), None);
        for _ in 0..20 {
            c.remove(0);
        }
        assert_eq!(c.points().len(), 1);
    }

    #[test]
    fn hand_made_neighbors_do_not_panic() {
        let mut c = curve("10:10,11:20,12:30");
        c.shift(1, Point { minute: 700, level: 50 });
        assert_eq!(c.points()[1], Point { minute: 11, level: 50 });
    }
}
