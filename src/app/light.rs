//! The brightness: monitors, the schedule and a widget on every taskbar.

use super::*;
use crate::monitors::{Answer, Monitor, Monitors, Talk, stepped};
use crate::schedule::{DAY, GRID, LEVELS, Point};
use crate::screens::{Event, Screens};
use crate::settings::{Look, Settings};
use crate::ui::{Bar, Charge, Face, Press};
use barkit::neighbors::{self, Button, Guest, Moves, Neighbors, Rank, Watch};
use std::time::Duration;
use windows::Win32::System::Power::{POWERBROADCAST_SETTING, RegisterPowerSettingNotification};
use windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE;

const WIDGET_CLASS: PCWSTR = w!("QuickBar.Widget");

/// Taskbar buttons appear with an animation, measure them once it is over.
const BARS_MS: u32 = 500;
/// Windows tells about a new monitor before it is ready to talk.
const LOOK_MS: u32 = 700;
/// For those that were silent: some need more time to wake up.
const LOOK_AGAIN_MS: u32 = 6_000;
/// Moving the mouse over the widget back and forth must not ask the monitor every time.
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
    neighbors: Neighbors,
    pub widgets: Vec<Widget>,
}

/// A widget on one of the taskbars.
pub(super) struct Widget {
    bar: Taskbar,
    window: HWND,
    buttons: Vec<Button>,
    /// Where the clock begins, for a taskbar that doesn't tell it by itself.
    clock: Option<i32>,
    guests: Vec<Guest>,
    /// Learns that they or the clock have moved.
    watch: Option<Watch>,
    /// The look that has fit.
    look: Look,
    place: RECT,
    canvas: Option<Canvas>,
    hover: Tween,
    pressed: bool,
    /// What it shows now, to draw only what has changed.
    drawn: Option<(Option<f32>, f32, bool)>,
}

impl Widget {
    /// The middle of the widget along the taskbar: the window opens above it.
    fn center(&self) -> i32 {
        let RECT { left, top, right, bottom } = self.place;
        if self.bar.vertical() { (top + bottom) / 2 } else { (left + right) / 2 }
    }
}

impl Drop for Widget {
    fn drop(&mut self) {
        unsafe {
            // After a crash of explorer there is no window any more.
            if IsWindow(Some(self.window)).as_bool() {
                let _ = DestroyWindow(self.window);
            }
        }
    }
}

pub(super) fn register(instance: HINSTANCE, cursor: HCURSOR) {
    unsafe {
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(widget_proc),
            hInstance: instance,
            hCursor: cursor,
            lpszClassName: WIDGET_CLASS,
            ..Default::default()
        });
    }
}

impl Lights {
    pub fn new(hub: HWND, notify: impl Fn() + Clone + Send + 'static) -> Self {
        unsafe {
            // Tells about windows being opened and closed: that changes the number of taskbar buttons.
            let _ = RegisterShellHookWindow(hub);
            let hub = HANDLE(hub.0);
            let _ = RegisterPowerSettingNotification(hub, &GUID_CONSOLE_DISPLAY_STATE, DEVICE_NOTIFY_WINDOW_HANDLE);
        }
        let screens = Screens::new(notify.clone());
        screens.look();
        Self {
            screens,
            monitors: Monitors::default(),
            by_hand: None,
            waking: false,
            display_off: false,
            tries: 2,
            checked: None,
            neighbors: Neighbors::new(notify),
            widgets: Vec::new(),
        }
    }

    pub fn hovering(&self) -> bool {
        self.widgets.iter().any(|w| w.hover.running())
    }
}

impl App {
    // ------------------------------------------------------------ monitors

    pub(super) fn receive_lights(&mut self) {
        let events: Vec<_> = self.lights.screens.events().collect();
        if !events.is_empty() {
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
        }
        self.neighbors_changed();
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
    fn check(&mut self, i: Option<usize>) {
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
        self.moved(&Taskbar::all());
        self.look_for_bars_soon();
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
                }
            }
            _ => {}
        }
    }

    fn woke_up(&mut self) {
        (self.lights.waking, self.lights.tries) = (true, 2);
        self.set_timer(TIMER_LOOK, LOOK_MS);
    }

    /// The monitor of a taskbar.
    fn monitor_of(&self, bar: &Taskbar) -> Option<usize> {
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

    // ------------------------------------------------------------ widgets

    /// Finds all taskbars and what stands on them. Also called after explorer restarts.
    pub(super) fn look_for_bars(&mut self) {
        self.stop_timer(TIMER_BARS);
        if !self.store.settings.widget {
            return self.lights.widgets.clear();
        }
        let bars = Taskbar::all();
        let alive = |w: &Widget| unsafe { IsWindow(Some(w.window)) }.as_bool();
        self.lights.widgets.retain(|w| alive(w) && bars.iter().any(|b| b.window == w.bar.window));
        let rank = self.rank();
        for bar in &bars {
            if !self.lights.widgets.iter().any(|w| w.bar.window == bar.window) {
                self.lights.widgets.extend(attach(*bar, rank));
            }
        }
        self.moved(&bars);
        for widget in &self.lights.widgets {
            self.lights.neighbors.ask(&widget.bar);
        }
    }

    /// Something has changed on the taskbar. Many events in a row make one question.
    pub(super) fn look_for_bars_soon(&self) {
        if self.store.settings.widget {
            self.set_timer(TIMER_BARS, BARS_MS);
        }
    }

    fn rank(&self) -> Rank {
        let Settings { order, corner, .. } = self.store.settings;
        Rank { order, corner }
    }

    /// Tells the widgets of other programs where the ones of this program stand in the row.
    pub(super) fn tell_rank(&self) {
        for widget in &self.lights.widgets {
            neighbors::set_rank(widget.window, self.rank());
            neighbors::tell_guests(&widget.bar);
        }
    }

    /// Another program could have changed places with this one. Returns whether it has.
    fn take_rank(&mut self) -> bool {
        let order = self.store.settings.order;
        let mut ranks = self.lights.widgets.iter().filter_map(|w| neighbors::rank(w.window));
        let Some(rank) = ranks.find(|r| r.order != order) else { return false };
        self.store.settings.order = rank.order;
        self.store.save();
        self.tell_rank();
        true
    }

    /// The widget next to the open window.
    fn widget_here(&self) -> Option<&Widget> {
        let home = self.home?;
        self.lights.widgets.iter().find(|w| w.bar.window == home.window)
    }

    /// Whom it can change places with.
    pub(super) fn moves(&self) -> Option<Moves> {
        let widget = self.widget_here()?;
        neighbors::moves(&widget.bar, widget.window, &widget.guests)
    }

    /// Changes places with the widget of another program.
    pub(super) fn change_places(&mut self, right: bool) {
        let Some(widget) = self.widget_here() else { return };
        if let Some(with) = neighbors::sides(widget.window, &widget.guests)[right as usize] {
            neighbors::swap(widget.window, &with);
            self.moved(&Taskbar::all());
        }
    }

    pub(super) fn moved(&mut self, bars: &[Taskbar]) {
        let ranked = self.take_rank();
        for i in 0..self.lights.widgets.len() {
            let widget = &mut self.lights.widgets[i];
            let Some(bar) = bars.iter().find(|b| b.window == widget.bar.window) else { continue };
            let guests = neighbors::guests(bar);
            if ranked || *bar != widget.bar || guests != widget.guests || widget.canvas.is_none() {
                // They move often, and there is no need to listen anew every time.
                let windows = |guests: &[Guest]| guests.iter().map(|g| g.window).collect::<Vec<_>>();
                let same = *bar == widget.bar && windows(&guests) == windows(&widget.guests);
                if !same || widget.watch.is_none() {
                    // The old one goes first: two of them would tell everything twice.
                    widget.watch = None;
                    widget.watch = Some(Watch::new(bar, &guests, Some(on_guest_moved)));
                }
                (widget.bar, widget.guests) = (*bar, guests);
                self.layout(i);
                // The arrows may be of no use now, or the other way round.
                self.stale = true;
            }
        }
    }

    fn neighbors_changed(&mut self) {
        let answers: Vec<_> = self.lights.neighbors.answers().collect();
        for answer in answers {
            let place = self.lights.widgets.iter().position(|w| w.bar.window.0 as isize == answer.taskbar);
            let Some(i) = place else { continue };
            let widget = &mut self.lights.widgets[i];
            if (&widget.buttons, widget.clock) != (&answer.buttons, answer.clock) {
                (widget.buttons, widget.clock) = (answer.buttons, answer.clock);
                self.layout(i);
            }
        }
    }

    fn layout(&mut self, i: usize) {
        let (gfx, lang, settings) = (&self.gfx, self.store.settings.lang(), &self.store.settings);
        let Some(widget) = self.lights.widgets.get_mut(i) else { return };
        let bar = widget.bar;
        let looks = ui::fits(settings.look, units(&bar));
        let length = |look: &Look| (ui::widget_length(gfx, lang, *look, units(&bar)) * bar.scale).ceil() as i32;
        let lengths: Vec<_> = looks.iter().map(length).collect();
        let (margin, spare) = ((4.0 * bar.scale) as i32, (44.0 * bar.scale) as i32);
        // The main taskbar tells where its clock is, the others only through UI Automation.
        let tray_at = if bar.tray == bar.window { widget.clock.unwrap_or(bar.tray_at) } else { bar.tray_at };
        let earlier = widget.guests.iter().filter(|g| g.earlier(settings.order, widget.window));
        let all = neighbors::among(&widget.buttons, &earlier.copied().collect::<Vec<_>>(), spare);
        let (fit, end) = match settings.corner {
            true => neighbors::far_slot(&all, tray_at, &lengths, margin, spare),
            false => neighbors::slot(&all, tray_at, &lengths, margin),
        };
        widget.look = looks[fit];
        let (length, thickness) = (lengths[fit], bar.thickness());
        let place = match bar.vertical() {
            true => RECT { left: 0, top: end - length, right: thickness, bottom: end },
            false => RECT { left: end - length, top: 0, right: end, bottom: thickness },
        };
        let (width, height) = (place.right - place.left, place.bottom - place.top);
        if widget.canvas.as_ref().is_none_or(|c| (c.width, c.height, c.scale) != (width, height, bar.scale)) {
            widget.canvas = Canvas::new(gfx, width, height, bar.scale).ok();
        }
        let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let _ = unsafe { SetWindowPos(widget.window, Some(HWND_TOP), place.left, place.top, width, height, flags) };
        widget.drawn = None;
        if std::mem::replace(&mut widget.place, place) != place {
            neighbors::tell_guests(&bar);
        }
        self.paint_widgets();
    }

    pub(super) fn layout_all(&mut self) {
        (0..self.lights.widgets.len()).for_each(|i| self.layout(i));
    }

    /// A canvas writes in one language only.
    pub(super) fn forget_widgets(&mut self) {
        self.lights.widgets.iter_mut().for_each(|w| w.canvas = None);
    }

    /// The colors have changed.
    pub(super) fn redraw_widgets(&mut self) {
        self.lights.widgets.iter_mut().for_each(|w| w.drawn = None);
        self.stale = true;
    }

    /// Draws the widgets that don't show what they have to.
    pub(super) fn paint_widgets(&mut self) {
        let lang = self.store.settings.lang();
        let home = self.home.filter(|_| self.anchor.is_some() && self.whole());
        for widget in &mut self.lights.widgets {
            let Some(canvas) = &mut widget.canvas else { continue };
            let monitors = &self.lights.monitors;
            let level = monitors.at(widget.bar.screen.0 as isize).and_then(|i| monitors.list()[i].face());
            // The button stays highlighted while the window is open.
            let opened = home.is_some_and(|h| h.window == widget.bar.window);
            let press = Press { hover: if opened { 1.0 } else { widget.hover.value() }, down: widget.pressed };
            let now = Some((level, press.hover, press.down));
            if widget.drawn == now {
                continue;
            }
            let said = |drawn: Option<(Option<f32>, f32, bool)>| drawn.map(|d| d.0.map(|l| lang.percentage(l)));
            if said(widget.drawn) != said(now) {
                let title = match level {
                    Some(level) => format!("{}: {}", lang.brightness, lang.percentage(level)),
                    None => format!("{}: {}", lang.brightness, lang.silent),
                };
                let _ = unsafe { SetWindowTextW(widget.window, &HSTRING::from(title)) };
            }
            widget.drawn = now;
            let face = Face { level, look: widget.look, accent: self.store.settings.accent };
            canvas.paint(Color(0.0, 0.0, 0.0, 0.0), |c| {
                ui::widget(c, &self.theme, lang, face, units(&widget.bar), press);
            });
            let _ = canvas.present_layered(widget.window);
        }
    }

    fn wheel_on_widget(&mut self, i: usize, delta: i32) {
        let (bar, center) = (self.lights.widgets[i].bar, self.lights.widgets[i].center());
        let Some(monitor) = self.monitor_of(&bar) else { return };
        let notches = self.turned(delta);
        if notches != 0 {
            // Mirrored monitors share one place and one widget.
            self.step_light(monitor, notches, true);
            self.peek(Page::Glow, Some((bar, center)));
        }
    }

    fn click_widget(&mut self, i: usize, page: Page) {
        let widget = &self.lights.widgets[i];
        self.toggle(page, Some((widget.bar, widget.center())));
    }
}

/// Creates the widget on a taskbar.
fn attach(bar: Taskbar, rank: Rank) -> Option<Widget> {
    // A child window hides, slides and gets covered together with the taskbar by itself.
    let window = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            WIDGET_CLASS,
            w!("QuickBar"),
            WS_CHILD | WS_CLIPSIBLINGS,
            0,
            0,
            0,
            0,
            Some(bar.window),
            None,
            GetModuleHandleW(None).ok().map(Into::into),
            None,
        )
    };
    let window = window.ok()?;
    neighbors::set_rank(window, rank);
    Some(Widget {
        bar,
        window,
        buttons: Vec::new(),
        clock: None,
        guests: Vec::new(),
        watch: None,
        look: Look::default(),
        place: RECT::default(),
        canvas: None,
        hover: Tween::at(0.0),
        pressed: false,
        drawn: None,
    })
}

/// The taskbar as the drawing code sees it: no coordinates, units that don't depend on the scale.
fn units(bar: &Taskbar) -> Bar {
    Bar { thickness: bar.thickness() as f32 / bar.scale, vertical: bar.vertical() }
}

unsafe extern "system" fn on_guest_moved(_: HWINEVENTHOOK, _: u32, window: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 {
        return;
    }
    with(|app| {
        let guest = |w: &Widget| w.guests.iter().any(|g| g.window == window.0 as isize);
        if app.lights.widgets.iter().any(|w| window == w.bar.tray || window == w.bar.window || guest(w)) {
            let _ = unsafe { PostMessageW(Some(app.hub), WM_GUESTS, WPARAM(0), LPARAM(0)) };
        }
    });
}

unsafe extern "system" fn widget_proc(window: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let on_widget = |f: &dyn Fn(&mut App, usize)| {
        with(|app| {
            if let Some(i) = app.lights.widgets.iter().position(|w| w.window == window) {
                f(app, i);
                app.paint_widgets();
            }
        });
        LRESULT(0)
    };
    match msg {
        // A click doesn't take the focus from what is open.
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            return on_widget(&|app, i| {
                if app.lights.widgets[i].hover.target() == 0.0 {
                    track_leave(window);
                    app.lights.widgets[i].hover.go(1.0, HOVER_MS);
                    let monitor = app.monitor_of(&app.lights.widgets[i].bar);
                    if monitor.is_some() {
                        app.check(monitor);
                    }
                }
            });
        }
        WM_MOUSELEAVE => {
            return on_widget(&|app, i| {
                app.lights.widgets[i].pressed = false;
                app.lights.widgets[i].hover.go(0.0, HOVER_MS);
            });
        }
        WM_LBUTTONDOWN => return on_widget(&|app, i| app.lights.widgets[i].pressed = true),
        WM_LBUTTONUP => {
            return on_widget(&|app, i| {
                if std::mem::take(&mut app.lights.widgets[i].pressed) {
                    app.click_widget(i, Page::Main);
                }
            });
        }
        // The right button goes straight to the settings of the brightness.
        WM_RBUTTONUP => return on_widget(&|app, i| app.click_widget(i, Page::Light)),
        WM_MOUSEWHEEL => return on_widget(&|app, i| app.wheel_on_widget(i, wheel_delta(wparam))),
        _ if msg == neighbors::moved_message() => return on_widget(&|app, _| app.moved(&Taskbar::all())),
        _ => {}
    }
    unsafe { DefWindowProcW(window, msg, wparam, lparam) }
}
