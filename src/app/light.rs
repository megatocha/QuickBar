//! The brightness: monitors and the schedule.

use super::*;
use crate::monitors::{Answer, Monitor, Monitors, Talk, stepped};
use crate::schedule::{DAY, GRID, LEVELS, Point};
use crate::screens::{Event, Screens};
use crate::ui::Charge;
use std::time::Duration;
use windows::Win32::System::Power::{POWERBROADCAST_SETTING, RegisterPowerSettingNotification};
use windows::Win32::System::SystemServices::{GUID_BATTERY_PERCENTAGE_REMAINING, GUID_CONSOLE_DISPLAY_STATE};

/// Windows tells about a new monitor before it is ready to talk.
const LOOK_MS: u32 = 700;
/// For those that were silent: some need more time to wake up.
const LOOK_AGAIN_MS: u32 = 6_000;
/// Moving the mouse over the icon back and forth must not ask the monitor every time.
const CHECK_EVERY: Duration = Duration::from_secs(3);
const SCHEDULE_MS: f32 = 900.0;

/// Brightness set by hand: the schedule waits until its next point.
#[derive(Clone, Copy)]
struct ByHand {
    /// Seconds since 1970.
    until: f64,
    /// The same as a minute of the day.
    minute: u32,
}

pub(super) struct Lights {
    screens: Screens,
    pub monitors: Monitors,
    by_hand: Option<ByHand>,
    /// The computer or the screen has just woken up: levels have to be put back.
    waking: bool,
    display_off: bool,
    /// How many more times to look for monitors that are silent.
    tries: u32,
    checked: Option<Instant>,
}

impl Lights {
    pub fn new(hub: HWND, notify: impl Fn() + Clone + Send + 'static) -> Self {
        unsafe {
            let hub = HANDLE(hub.0);
            // The rest about the battery comes without asking, but not every percent and not the energy saver.
            for what in [GUID_CONSOLE_DISPLAY_STATE, GUID_BATTERY_PERCENTAGE_REMAINING, switches::saver_status()] {
                let _ = RegisterPowerSettingNotification(hub, &what, DEVICE_NOTIFY_WINDOW_HANDLE);
            }
        }
        let screens = Screens::new(notify);
        screens.look();
        Self {
            screens,
            monitors: Monitors::default(),
            by_hand: None,
            waking: false,
            display_off: false,
            tries: 2,
            checked: None,
        }
    }
}

impl App {
    // ------------------------------------------------------------ monitors

    pub(super) fn receive_lights(&mut self) {
        let events: Vec<_> = self.lights.screens.events().collect();
        if events.is_empty() {
            return;
        }
        for event in events {
            match event {
                Event::Screens(screens) => {
                    // Some of them may be gone now, and they will want their level back.
                    self.note_levels();
                    let store = &self.store;
                    let waking = std::mem::take(&mut self.lights.waking);
                    self.lights.monitors.replace(screens, waking, |id| store.level(id));
                }
                Event::Level(token, level) => {
                    let on = self.store.settings.scheduled && self.lights.by_hand.is_none();
                    let goal = on.then(|| self.store.settings.curve.at(shell::clock()));
                    match self.lights.monitors.answered(token, level, goal) {
                        Some(Answer::Changed) => self.turned_by_hand(),
                        Some(Answer::Silent) if self.lights.tries > 0 => self.set_timer(TIMER_LOOK, LOOK_AGAIN_MS),
                        _ => {}
                    }
                }
            }
        }
        self.tick();
        // There may be a sun on the taskbar now.
        self.paint_cover();
    }

    /// Does what the schedule wants and sleeps until it wants something else.
    pub(super) fn tick(&mut self) {
        self.stop_timer(TIMER_SCHEDULE);
        self.stale = true;
        if !self.store.settings.scheduled {
            self.lights.by_hand = None;
            return;
        }
        // The clock is behind the timer a little sometimes, and a timer that is set again must not run in circles.
        let wait = |minutes: f32| (minutes.max(0.0) * 60_000.0) as u32 + 1_000;
        if let Some(ByHand { until, .. }) = self.lights.by_hand {
            let left = until - shell::now();
            // The clock may have been turned back.
            if left > 0.0 && left <= DAY as f64 * 60.0 {
                return self.set_timer(TIMER_SCHEDULE, wait(left as f32 / 60.0));
            }
            self.lights.by_hand = None;
            self.restart_soon();
        }
        let clock = shell::clock();
        self.lights.monitors.glide(self.store.settings.curve.at(clock), SCHEDULE_MS);
        if let Some(minutes) = self.store.settings.curve.next_change(clock) {
            self.set_timer(TIMER_SCHEDULE, wait(minutes));
        }
    }

    /// The person knows better than the schedule, until its next point.
    fn turned_by_hand(&mut self) {
        self.stale = true;
        if self.store.settings.scheduled {
            let clock = shell::clock();
            let minute = self.store.settings.curve.next_point(clock);
            let left = (minute as f32 - clock).rem_euclid(DAY as f32);
            self.lights.by_hand = Some(ByHand { until: shell::now() + left as f64 * 60.0, minute });
            self.tick();
        }
    }

    pub(super) fn by_hand(&self) -> bool {
        self.lights.by_hand.is_some()
    }

    /// The schedule takes over at once.
    pub(super) fn resume(&mut self) {
        self.lights.by_hand = None;
        self.tick();
    }

    pub(super) fn charge(&self) -> Charge {
        match self.lights.by_hand {
            _ if !self.store.settings.scheduled => Charge::Hand,
            Some(by_hand) => Charge::HandUntil(by_hand.minute),
            None => Charge::Schedule,
        }
    }

    fn note_levels(&mut self) {
        for m in self.lights.monitors.list().iter().filter(|m| m.state == Talk::Ready) {
            self.store.remember(&m.id, &m.name, m.level.round() as u32);
        }
    }

    /// Writes down the levels for the next start.
    pub(super) fn remember(&mut self) {
        self.note_levels();
        self.store.save();
    }

    /// The buttons of the monitor could have been used. It answers before the wheel gets turned.
    pub(super) fn check(&mut self, i: Option<usize>) {
        if self.lights.checked.is_none_or(|at| at.elapsed() > CHECK_EVERY) {
            self.lights.checked = Some(Instant::now());
            self.lights.monitors.check(i);
        }
    }

    /// Somebody has opened the window.
    pub(super) fn check_monitors(&mut self) {
        if self.lights.monitors.list().iter().any(|m| m.state == Talk::Silent) {
            self.lights.screens.look();
        } else {
            self.check(None);
        }
    }

    pub(super) fn screens_changed(&mut self) {
        self.lights.tries = self.lights.tries.max(1);
        self.set_timer(TIMER_LOOK, LOOK_MS);
    }

    pub(super) fn look_for_screens(&mut self) {
        self.stop_timer(TIMER_LOOK);
        self.lights.tries = self.lights.tries.saturating_sub(1);
        self.lights.screens.look();
    }

    pub(super) fn power(&mut self, event: u32, lparam: LPARAM) {
        match event {
            PBT_APMSUSPEND => self.remember(),
            PBT_APMRESUMEAUTOMATIC => self.woke_up(),
            PBT_POWERSETTINGCHANGE => {
                let setting = unsafe { &*(lparam.0 as *const POWERBROADCAST_SETTING) };
                if setting.PowerSetting == GUID_CONSOLE_DISPLAY_STATE {
                    // 0 is off, 1 is on, 2 is dimmed.
                    let off = setting.Data[0] == 0;
                    if std::mem::replace(&mut self.lights.display_off, off) && !off {
                        self.woke_up();
                    }
                } else {
                    if setting.PowerSetting == switches::saver_status() {
                        self.saver = setting.Data[0] != 0;
                        self.sync_flags(TOGGLE_MS);
                        self.stale |= self.canvas.is_some();
                    }
                    self.charged();
                }
            }
            PBT_APMPOWERSTATUSCHANGE => self.charged(),
            _ => {}
        }
    }

    /// Something about the battery is new. A closed window asks when it opens.
    fn charged(&mut self) {
        let now = battery::now(self.saver);
        if self.canvas.is_some() && self.battery != now {
            self.battery = now;
            self.stale = true;
        }
    }

    fn woke_up(&mut self) {
        (self.lights.waking, self.lights.tries) = (true, 2);
        self.set_timer(TIMER_LOOK, LOOK_MS);
    }

    /// The monitor of a taskbar.
    pub(super) fn monitor_of(&self, bar: &Taskbar) -> Option<usize> {
        self.lights.monitors.at(bar.screen.0 as isize)
    }

    /// The monitor with the window.
    pub(super) fn own(&self) -> usize {
        self.home.and_then(|bar| self.monitor_of(&bar)).unwrap_or(0)
    }

    /// `mirrored` moves those that show the same picture as well.
    pub(super) fn turn_light(&mut self, i: usize, level: f32, ms: f32, mirrored: bool) {
        let Some(place) = self.lights.monitors.list().get(i).map(|m| m.place) else { return };
        let together = self.store.settings.together;
        let with = |m: &Monitor| together || mirrored && m.place == place;
        if self.lights.monitors.turn(i, level, ms, with) {
            self.turned_by_hand();
        }
        self.stale = true;
    }

    pub(super) fn step_light(&mut self, i: usize, notches: i32, mirrored: bool) {
        if let Some(monitor) = self.lights.monitors.list().get(i).filter(|_| notches != 0) {
            let level = stepped(monitor.level, notches, self.store.settings.step);
            self.turn_light(i, level, WHEEL_MS, mirrored);
        }
    }

    /// Moves a point of the schedule with the arrows.
    pub(super) fn shift_point(&mut self, i: usize, (right, up): (i32, i32)) {
        let curve = &mut self.store.settings.curve;
        if let Some(point) = curve.points().get(i).copied() {
            let minute = point.minute.saturating_add_signed(right * GRID as i32);
            let level = point.level.saturating_add_signed(up * LEVELS as i32);
            curve.shift(i, Point { minute, level });
            self.act(Action::Point(i));
        }
    }

    pub(super) fn remove_point(&mut self, i: usize) {
        self.store.settings.curve.remove(i);
        let last = self.store.settings.curve.points().len() - 1;
        self.pointer.hover = None;
        self.pointer.focus = self.pointer.focus.map(|_| Action::Point(i.min(last)));
        self.act(Action::Point(i));
    }
}
