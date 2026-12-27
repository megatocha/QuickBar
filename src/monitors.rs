//! What is known about every monitor and what is wanted from it. No Windows API here.

use crate::lang::Lang;
use crate::screens::{Dial, Pace, Screen};

use barkit::anim::Tween;

/// A read level may differ this much from a written one: not every monitor counts to 100.
const CLOSE: f32 = 1.5;
/// How long the slider moves when the brightness was changed by somebody else.
const NEWS_MS: f32 = 300.0;
/// How long it catches up with the mouse that has pressed far away.
const CATCH_UP_MS: f32 = 80.0;

/// How much is known about a monitor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Talk {
    Asking,
    Ready,
    Silent,
}

pub struct Monitor {
    token: u32,
    pub id: String,
    pub name: String,
    /// There are several of the same model, this is the number from the left.
    number: Option<usize>,
    built_in: bool,
    /// The place on the desktop. The taskbar there has the same.
    pub place: isize,
    pub state: Talk,
    /// Where the brightness has to be, from 0 to 100.
    pub level: f32,
    /// What the slider shows on its way there.
    pub shown: Tween,
    /// The level without the limits: monitors that move together keep the distance after one has reached the end.
    aim: f32,
    /// The level was at least read from the settings.
    known: bool,
    /// Waits for an answer, and nothing has been ordered since the question.
    asked: bool,
    /// After sleep a monitor may come back with a level of its own.
    restore: bool,
    dial: Dial,
}

impl Monitor {
    pub fn name(&self, lang: Lang) -> String {
        let name = match &self.name {
            _ if self.built_in => lang.built_in,
            name if name.is_empty() => self.id.split('#').next().unwrap_or_default(),
            name => name,
        };
        self.number.map_or_else(|| name.into(), |number| format!("{name} ({number})"))
    }

    /// What the widget shows. None when there is nothing to tell.
    pub fn face(&self) -> Option<f32> {
        (self.known && self.state != Talk::Silent).then(|| self.shown.value())
    }

    fn turns(&self) -> bool {
        self.known && self.state != Talk::Silent
    }

    fn go(&mut self, level: f32, ms: f32, pace: Pace) {
        if level != self.level {
            self.level = level;
            (self.asked, self.restore) = (false, false);
            self.dial.set(level, pace);
        }
        if ms > 0.0 || self.shown.running() {
            self.shown.go(level, ms.max(CATCH_UP_MS));
        } else {
            self.shown = Tween::at(level);
        }
    }
}

/// What an answer of a monitor means.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// It has just been found.
    Found,
    Same,
    /// Somebody has changed the brightness with the buttons of the monitor.
    Changed,
    Silent,
}

#[derive(Default)]
pub struct Monitors {
    list: Vec<Monitor>,
    started: bool,
}

impl Monitors {
    pub fn list(&self) -> &[Monitor] {
        &self.list
    }

    /// The first monitor that stands on this place.
    pub fn at(&self, place: isize) -> Option<usize> {
        self.list.iter().position(|m| m.place == place)
    }

    /// Takes the monitors that are connected now. `waking` after sleep: then every level has to be put back.
    /// `remembered` gives the levels of those that were here some time ago.
    pub fn replace(&mut self, screens: Vec<Screen>, waking: bool, remembered: impl Fn(&str) -> Option<u32>) {
        // At the first start the monitors are right, not the settings.
        let first = !std::mem::replace(&mut self.started, true);
        let mut old = std::mem::take(&mut self.list);
        for screen in screens {
            let Screen { token, id, name, built_in, monitor: place, dial } = screen;
            let before = old.iter().position(|m| m.id == id).map(|i| old.swap_remove(i));
            self.list.push(match before {
                Some(m) => {
                    let restore = m.restore || waking;
                    Monitor { token, name, built_in, place, dial, restore, asked: true, ..m }
                }
                None => {
                    let known = remembered(&id);
                    let level = known.unwrap_or(0) as f32;
                    Monitor {
                        token,
                        id,
                        name,
                        number: None,
                        built_in,
                        place,
                        state: Talk::Asking,
                        level,
                        shown: Tween::at(level),
                        aim: level,
                        known: known.is_some(),
                        asked: true,
                        restore: !first,
                        dial,
                    }
                }
            });
        }
        let names: Vec<_> = self.list.iter().map(|m| (m.built_in, m.name.clone())).collect();
        for (i, monitor) in self.list.iter_mut().enumerate() {
            let several = names.iter().filter(|name| **name == names[i]).count() > 1;
            monitor.number = several.then(|| names[..=i].iter().filter(|name| **name == names[i]).count());
        }
    }

    /// `goal` is the level by the schedule, if it is in charge.
    pub fn answered(&mut self, token: u32, level: Option<f32>, goal: Option<f32>) -> Option<Answer> {
        let m = self.list.iter_mut().find(|m| m.token == token)?;
        let Some(read) = level else {
            m.state = Talk::Silent;
            return Some(Answer::Silent);
        };
        let found = std::mem::replace(&mut m.state, Talk::Ready) != Talk::Ready;
        let usual = if found { Answer::Found } else { Answer::Same };
        // It already has a newer order, and this level is the past.
        if !std::mem::take(&mut m.asked) {
            return Some(usual);
        }
        let known = std::mem::replace(&mut m.known, true);
        let restore = std::mem::take(&mut m.restore);
        if !known {
            (m.level, m.aim, m.shown) = (read, read, Tween::at(read));
        }
        if let Some(goal) = goal.or(known.then_some(m.level)).filter(|_| restore) {
            // The monitor is where it wants, not where it is thought to be.
            m.level = read;
            m.go(goal, NEWS_MS, Pace::Now);
            m.aim = goal;
            return Some(usual);
        }
        if (read - m.level).abs() < CLOSE {
            return Some(usual);
        }
        (m.level, m.aim) = (read, read);
        m.shown.go(read, NEWS_MS);
        Some(if found { Answer::Found } else { Answer::Changed })
    }

    /// Changes one monitor, and those that go `with` it by as much. `ms` is how long the slider moves,
    /// 0 when it follows the mouse. Returns whether something has changed.
    pub fn turn(&mut self, i: usize, level: f32, ms: f32, with: impl Fn(&Monitor) -> bool) -> bool {
        let Some(m) = self.list.get_mut(i).filter(|m| m.turns()) else { return false };
        let level = level.clamp(0.0, 100.0);
        let by = level - m.level;
        m.aim = level;
        m.go(level, ms, Pace::Now);
        if by == 0.0 {
            return false;
        }
        for (_, m) in self.list.iter_mut().enumerate().filter(|(j, m)| *j != i && m.turns() && with(m)) {
            m.aim += by;
            m.go(m.aim.clamp(0.0, 100.0), ms, Pace::Now);
        }
        true
    }

    /// Brings all of them to one level without a hurry.
    pub fn glide(&mut self, level: f32, ms: f32) {
        for m in self.list.iter_mut().filter(|m| m.state == Talk::Ready && m.level.round() != level.round()) {
            m.aim = level;
            m.go(level, ms, Pace::Glide);
        }
    }

    /// The distance between monitors that have reached the end is forgotten.
    pub fn settle(&mut self) {
        self.list.iter_mut().for_each(|m| m.aim = m.level);
    }

    /// Asks what the level is now. None asks everybody.
    pub fn check(&mut self, i: Option<usize>) {
        for (_, m) in self.list.iter_mut().enumerate().filter(|(j, m)| i.is_none_or(|i| i == *j) && m.turns()) {
            m.asked = true;
            m.dial.check();
        }
    }

    pub fn moving(&self) -> bool {
        self.list.iter().any(|m| m.shown.running())
    }
}

/// The level after so many notches of the wheel. Stops at whole steps: 69 goes to 70 and then to 75.
pub fn stepped(level: f32, notches: i32, step: u32) -> f32 {
    let (level, step) = (level.round() as i32, step.max(1) as i32);
    let from = if notches > 0 { level / step } else { (level + step - 1) / step };
    ((from + notches) * step).clamp(0, 100) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn screen(token: u32, id: &str, place: isize) -> Screen {
        let name = id.split('#').next().unwrap().into();
        Screen { token, id: id.into(), name, built_in: false, monitor: place, dial: Dial::default() }
    }

    fn two(first: f32, second: f32) -> Monitors {
        let mut m = Monitors::default();
        m.replace(vec![screen(0, "HP#1", 1), screen(1, "LG#2", 2)], false, |_| Some(50));
        assert_eq!(m.answered(0, Some(first), None), Some(Answer::Found));
        assert_eq!(m.answered(1, Some(second), None), Some(Answer::Found));
        m
    }

    fn levels(m: &Monitors) -> Vec<f32> {
        m.list.iter().map(|m| m.level).collect()
    }

    #[test]
    fn wheel_stops_at_whole_steps() {
        let up = [(69.0, 5), (70.0, 5), (98.0, 5), (69.0, 1), (0.0, 10)].map(|(level, step)| stepped(level, 1, step));
        assert_eq!(up, [70.0, 75.0, 100.0, 70.0, 10.0]);
        let down = [(69.0, 5), (70.0, 5), (3.0, 5), (69.0, 1)].map(|(level, step)| stepped(level, -1, step));
        assert_eq!(down, [65.0, 65.0, 0.0, 68.0]);
        assert_eq!(stepped(69.0, 3, 5), 80.0);
    }

    #[test]
    fn believes_the_monitor_at_the_start_and_itself_after_sleep() {
        let mut m = two(69.0, 20.0);
        assert_eq!(levels(&m), [69.0, 20.0]);
        // Both came back with levels of their own.
        m.replace(vec![screen(2, "HP#1", 1), screen(3, "LG#2", 2)], true, |_| None);
        assert_eq!(m.answered(2, Some(100.0), None), Some(Answer::Same));
        assert_eq!(m.answered(3, Some(100.0), Some(30.0)), Some(Answer::Same), "the schedule has the last word");
        assert_eq!(levels(&m), [69.0, 30.0]);
        assert_eq!(m.answered(0, None, None), None, "a late answer from before the sleep");
    }

    #[test]
    fn a_monitor_that_returns_gets_its_level_back() {
        let mut m = two(69.0, 20.0);
        m.replace(vec![screen(2, "HP#1", 1)], false, |_| None);
        m.replace(vec![screen(3, "HP#1", 1), screen(4, "LG#2", 2)], false, |id| (id == "LG#2").then_some(20));
        m.answered(3, Some(69.0), None);
        m.answered(4, Some(75.0), None);
        assert_eq!(levels(&m), [69.0, 20.0]);
    }

    #[test]
    fn tells_a_change_by_hand_from_rounding() {
        let mut m = two(69.0, 20.0);
        m.check(None);
        assert_eq!(m.answered(0, Some(70.0), None), Some(Answer::Same));
        assert_eq!(m.answered(1, Some(40.0), None), Some(Answer::Changed));
        assert_eq!(levels(&m), [69.0, 40.0]);
        // The answer came after a new order.
        m.check(None);
        m.turn(0, 10.0, 0.0, |_| false);
        assert_eq!(m.answered(0, Some(69.0), None), Some(Answer::Same));
        assert_eq!(levels(&m)[0], 10.0);
    }

    #[test]
    fn keep_the_distance_when_together() {
        let mut m = two(50.0, 10.0);
        m.turn(0, 30.0, 0.0, |_| true);
        assert_eq!(levels(&m), [30.0, 0.0]);
        m.turn(0, 50.0, 0.0, |_| true);
        assert_eq!(levels(&m), [50.0, 10.0]);
        m.turn(0, 30.0, 0.0, |_| true);
        m.settle();
        m.turn(0, 50.0, 0.0, |_| true);
        assert_eq!(levels(&m), [50.0, 20.0]);
        m.turn(0, 60.0, 0.0, |_| false);
        assert_eq!(levels(&m), [60.0, 20.0]);
        assert!(!m.turn(0, 60.0, 0.0, |_| true));
    }

    #[test]
    fn silent_ones_stay_where_they_are() {
        let mut m = two(50.0, 10.0);
        assert_eq!(m.answered(1, None, None), Some(Answer::Silent));
        m.turn(0, 60.0, 0.0, |_| true);
        assert!(!m.turn(1, 60.0, 0.0, |_| true));
        m.glide(20.0, 0.0);
        assert_eq!(levels(&m), [20.0, 10.0]);
        assert_eq!(m.list[1].face(), None);
    }

    #[test]
    fn same_models_have_numbers() {
        let mut m = Monitors::default();
        m.replace(vec![screen(0, "HP#1", 1), screen(1, "LG#2", 2), screen(2, "HP#3", 3)], false, |_| None);
        let names: Vec<_> = m.list.iter().map(|m| m.name(Lang::ENGLISH)).collect();
        assert_eq!(names, ["HP (1)", "LG", "HP (2)"]);
    }
}
