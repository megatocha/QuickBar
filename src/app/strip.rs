//! The strip with the languages of the keyboard. It never takes the focus: the language changes in the window that
//! has it. The strip lives in a window of its own, because the main one may be open at the same time.

use super::*;
use crate::keys::{Pair, Press, Wanted};
use crate::layouts::{self, Choice, Layouts};
use barkit::gfx::Color;
use barkit::shell::Edge;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

pub(super) const STRIP_CLASS: PCWSTR = w!("QuickBar.Strip");

/// It has to be there before the key goes up.
const SHOW_MS: f32 = 160.0;
const HIDE_MS: f32 = 140.0;
const MARK_MS: f32 = 160.0;
const GROW_MS: f32 = 200.0;
/// How long the new language is seen once it is chosen.
const SEEN_MS: u32 = 650;
/// While a key holds the strip, it looks this often whether the key is still down: Windows doesn't tell when
/// the lock screen has taken it. If there was no press for so long, the strip grows: somebody is choosing.
const HOLDER_MS: u32 = 350;
/// Caps Lock is taken from everybody, and nobody knows whether it is down. After so many looks it is not.
const PATIENCE: u32 = 30;
/// Right after a change the window with the focus may still tell the old language.
const TRUST: Duration = Duration::from_millis(300);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    Closed,
    /// A key holds it, and nothing is changed until it goes up.
    Held {
        holder: VIRTUAL_KEY,
        looks: u32,
    },
    /// Opened with the mouse, waits for a click.
    Loose,
    /// The choice is made, a moment to see it.
    Done,
}

pub(super) struct Strip {
    pub window: HWND,
    source: Layouts,
    pub choice: Choice,
    pub pair: Option<Pair>,
    stage: Stage,
    at: usize,
    changed: Option<Instant>,
    home: Option<(Taskbar, i32)>,
    canvas: Option<Canvas>,
    open: Tween,
    mark: Tween,
    grown: Tween,
    pointer: Pointer,
    glow: Vec<(Action, Tween, Tween)>,
    hits: Vec<Hit>,
    stale: bool,
    /// It moved in the last frame, and the next one puts everything exactly in its place.
    moved: bool,
}

impl Strip {
    pub fn new(window: HWND, notify: impl Fn() + Send + 'static) -> Self {
        let source = Layouts::new(notify);
        source.look();
        Self {
            window,
            source,
            choice: Choice::default(),
            pair: Pair::current(),
            stage: Stage::Closed,
            at: 0,
            changed: None,
            home: None,
            canvas: None,
            open: Tween::at(0.0),
            mark: Tween::at(0.0),
            grown: Tween::at(0.0),
            pointer: Pointer::default(),
            glow: Vec::new(),
            hits: Vec::new(),
            stale: false,
            moved: false,
        }
    }

    /// Opened with the mouse.
    pub fn loose(&self) -> bool {
        self.stage == Stage::Loose
    }

    pub fn shown(&self) -> bool {
        self.canvas.is_some()
    }

    fn moving(&self) -> bool {
        let glow = self.glow.iter().any(|(_, hover, press)| hover.running() || press.running());
        [self.open, self.mark, self.grown].iter().any(Tween::running) || glow
    }

    pub fn animating(&self) -> bool {
        self.shown() && (self.stale || self.moved || self.moving() || self.open.target() == 0.0)
    }

    /// The language that is on now.
    fn now(&self) -> usize {
        let fresh = self.changed.is_some_and(|at| at.elapsed() < TRUST);
        let told = if fresh { None } else { self.choice.place(layouts::current()) };
        // Old consoles don't tell the truth or tell nothing.
        told.unwrap_or_else(|| self.choice.latest())
    }

    fn page(&self) -> ui::Strip<'_> {
        let room = self
            .home
            .map_or(ui::WIDTH, |(bar, _)| (bar.monitor.right - bar.monitor.left) as f32 / bar.scale - 2.0 * MARGIN);
        let hug = self.home.map_or((0.5, 1.0), |(bar, _)| match bar.edge {
            Edge::Bottom => (0.5, 1.0),
            Edge::Top => (0.5, 0.0),
            Edge::Left => (0.0, 0.5),
            Edge::Right => (1.0, 0.5),
        });
        ui::Strip { layouts: &self.choice.list, mark: self.mark.value(), grown: self.grown.value(), room, hug }
    }
}

/// The taskbar of the monitor where the person works. If it has none, the bottom edge of the screen will do.
fn bar_in_front() -> Option<Taskbar> {
    let screen = unsafe { MonitorFromWindow(GetForegroundWindow(), MONITOR_DEFAULTTOPRIMARY) };
    if let Some(bar) = Taskbar::all().into_iter().find(|bar| bar.screen == screen) {
        return Some(bar);
    }
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let (mut dpi, mut same) = (96, 96);
    unsafe {
        GetMonitorInfoW(screen, &mut info).ok().ok()?;
        let _ = GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
    }
    let monitor = info.rcMonitor;
    Some(Taskbar {
        window: HWND_TOPMOST,
        tray: HWND_TOPMOST,
        rect: RECT { top: monitor.bottom, ..monitor },
        monitor,
        screen,
        edge: Edge::Bottom,
        tray_at: 0,
        scale: dpi as f32 / 96.0,
    })
}

impl App {
    /// The keys as the settings say. Windows may have got other ones for the language meanwhile.
    pub(super) fn catch_keys(&mut self) {
        self.strip.pair = Pair::current();
        let s = &self.store.settings;
        let pair = self.strip.pair.filter(|_| s.pair);
        let wanted = Wanted { settings: s.keys, space: s.space, pair, caps: s.caps };
        if self.keys.as_ref().map_or(Wanted::default(), |k| k.wanted) != wanted {
            // The old ones have to go first.
            self.keys = None;
            self.keys = Keys::new(self.hub, WM_KEYS, wanted);
        }
    }

    pub(super) fn pressed(&mut self, press: Press, holder: VIRTUAL_KEY) {
        let walking = matches!(self.strip.stage, Stage::Held { .. });
        match press {
            Press::Settings => self.toggle(Page::Main),
            Press::Next | Press::Back if walking => {
                let to = self.strip.choice.beside(self.strip.at, press == Press::Back);
                self.mark(to);
                // Quick presses one after another keep it small.
                self.strip.stage = Stage::Held { holder, looks: 0 };
                self.set_timer(TIMER_STRIP, HOLDER_MS);
            }
            Press::Next | Press::Back => self.hold_strip(holder, press == Press::Back),
            Press::Pick(n) if walking && n as usize <= self.strip.choice.list.len() => self.mark(n as usize - 1),
            Press::Done if walking => self.choose_layout(self.strip.at),
            Press::Cancel => self.close_strip(),
            Press::Pick(_) | Press::Done => {}
        }
    }

    /// The first press: the mark goes from the language that is on to the next one, like in Windows.
    fn hold_strip(&mut self, holder: VIRTUAL_KEY, back: bool) {
        self.strip.source.look();
        if self.strip.choice.list.len() < 2 {
            return;
        }
        let now = self.strip.now();
        self.strip.choice.used(now);
        let to = self.strip.choice.beside(now, back);
        self.strip.stage = Stage::Held { holder, looks: 0 };
        let home = bar_in_front().map(|bar| {
            let length = if bar.vertical() { bar.rect.bottom - bar.rect.top } else { bar.rect.right - bar.rect.left };
            (bar, length / 2)
        });
        self.show_strip(home, now, false);
        self.mark(to);
        self.set_timer(TIMER_STRIP, HOLDER_MS);
    }

    pub(super) fn click_badge(&mut self) {
        if self.strip.loose() {
            return self.close_strip();
        }
        self.strip.source.look();
        let now = self.strip.now();
        self.strip.choice.used(now);
        self.strip.stage = Stage::Loose;
        // Of two there is nothing to choose from.
        let two = self.strip.choice.list.len() == 2;
        self.show_strip(self.badge_place(), now, !two);
        if two {
            self.choose_layout(1 - now.min(1));
        }
        keys::loose(self.strip.loose());
    }

    fn mark(&mut self, to: usize) {
        self.strip.at = to;
        self.strip.mark.go(to as f32, MARK_MS);
        self.strip.stale = true;
    }

    fn choose_layout(&mut self, i: usize) {
        self.mark(i);
        let strip = &mut self.strip;
        if let Some(layout) = strip.choice.list.get(i) {
            if strip.now() != i {
                layouts::switch(layout.handle);
                strip.changed = Some(Instant::now());
            }
            strip.choice.used(i);
        }
        strip.stage = Stage::Done;
        keys::loose(false);
        self.set_timer(TIMER_STRIP, SEEN_MS);
        self.paint_badge();
    }

    pub(super) fn close_strip(&mut self) {
        self.stop_timer(TIMER_STRIP);
        keys::loose(false);
        self.strip.stage = Stage::Closed;
        self.strip.open.go(0.0, HIDE_MS);
        self.paint_badge();
    }

    pub(super) fn strip_timer(&mut self) {
        match self.strip.stage {
            Stage::Held { holder, looks } => {
                let gone = if holder == VK_CAPITAL { looks > PATIENCE } else { !keys::held(holder) };
                if gone {
                    return self.close_strip();
                }
                self.strip.grown.go(1.0, GROW_MS);
                self.strip.stage = Stage::Held { holder, looks: looks + 1 };
                self.set_timer(TIMER_STRIP, HOLDER_MS);
            }
            _ => self.close_strip(),
        }
    }

    /// The mouse has left the strip or the letters. It gets some time to come back or to go from one to the other.
    pub(super) fn wait_for_mouse(&self) {
        if self.strip.loose() {
            self.set_timer(TIMER_STRIP, PEEK_STAYS.as_millis() as u32);
        }
    }

    pub(super) fn receive_layouts(&mut self) {
        let Some(list) = self.strip.source.news() else { return };
        self.strip.choice.list = list;
        // The places have changed, and what was chosen may be somewhere else.
        if self.strip.shown() {
            self.close_strip();
        }
    }

    // ------------------------------------------------------------ the window

    fn show_strip(&mut self, home: Option<(Taskbar, i32)>, now: usize, large: bool) {
        self.stop_timer(TIMER_STRIP);
        let Some((bar, center)) = home else { return };
        let strip = &mut self.strip;
        // It is still there after the last time: only the mark moves then.
        let same = strip.home.is_some_and(|(b, c)| (b.window, b.rect, c) == (bar.window, bar.rect, center));
        if !(strip.shown() && same) {
            strip.home = Some((bar, center));
            (strip.open, strip.mark) = (Tween::at(0.0), Tween::at(now as f32));
            strip.grown = Tween::at(large as u8 as f32);
        } else if large {
            strip.grown.go(1.0, GROW_MS);
        }
        (strip.pointer, strip.at) = (Pointer::default(), now);
        strip.glow.clear();
        strip.mark.go(now as f32, MARK_MS);
        let (w, h) = strip.page().size();
        let size = |v: f32| (v * bar.scale).round() as i32;
        let (w, h) = (size(w), size(h));
        if strip.canvas.as_ref().is_none_or(|c| (c.width, c.height, c.scale) != (w, h, bar.scale)) {
            strip.canvas = Canvas::new(&self.gfx, w, h, bar.scale).ok();
        }
        strip.open.go(1.0, SHOW_MS);
        self.paint_strip();
        self.place_strip();
    }

    /// Slides out from behind the taskbar, like the main window.
    fn place_strip(&self) {
        let (Some((bar, center)), Some(canvas)) = (self.strip.home, &self.strip.canvas) else { return };
        let (w, h) = (canvas.width, canvas.height);
        // The air around the panel is a part of the window. It goes only as far as it is seen.
        let margin = ((MARGIN - ui::AIR) * bar.scale) as i32;
        let (panel, air) = (self.strip.page().panel(), ui::AIR * bar.scale);
        let share = if bar.vertical() {
            (panel.w * bar.scale + air) / w as f32
        } else {
            (panel.h * bar.scale + air) / h as f32
        };
        let (x, y) = bar.place((w, h), center, margin, share * (1.0 - self.strip.open.value()));
        let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let _ = unsafe { SetWindowPos(self.strip.window, Some(bar.window), x, y, w, h, flags) };
    }

    fn paint_strip(&mut self) {
        let Some(mut canvas) = self.strip.canvas.take() else { return };
        let theme = self.theme.solid();
        let glow = lights(&self.strip.glow);
        let sheet = ui::Sheet {
            theme: &theme,
            lang: self.store.settings.lang(),
            pointer: self.strip.pointer,
            glow: &glow,
            height: canvas.height as f32 / canvas.scale,
            scroll: 0.0,
        };
        let mut hits = Vec::new();
        canvas.paint(Color(0.0, 0.0, 0.0, 0.0), |c| hits = ui::strip(c, sheet, &self.strip.page()));
        let _ = canvas.present_layered(self.strip.window);
        self.strip.hits = hits;
        self.strip.canvas = Some(canvas);
    }

    pub(super) fn redraw_strip(&mut self) {
        self.strip.stale = true;
    }

    pub(super) fn strip_frame(&mut self) {
        if !self.strip.shown() {
            return;
        }
        let moving = self.strip.moving();
        let moved = std::mem::replace(&mut self.strip.moved, moving);
        let stale = std::mem::take(&mut self.strip.stale);
        if self.strip.open.target() == 0.0 && !self.strip.open.running() {
            let _ = unsafe { ShowWindow(self.strip.window, SW_HIDE) };
            (self.strip.canvas, self.strip.home, self.strip.moved) = (None, None, false);
            if self.canvas.is_none() {
                self.gfx.forget();
                shell::give_memory_back();
            }
            return self.restart_soon();
        }
        if moving || moved || stale {
            self.place_strip();
            self.paint_strip();
        }
        if !moving {
            self.strip.glow.retain(|(_, hover, _)| hover.target() > 0.0);
        }
    }

    // ------------------------------------------------------------ the mouse

    fn strip_hit(&self, lparam: LPARAM) -> Option<Action> {
        let scale = self.strip.home.map_or(1.0, |(bar, _)| bar.scale);
        let (x, y) = (lparam.0 as i16 as f32 / scale, (lparam.0 >> 16) as i16 as f32 / scale);
        self.strip.hits.iter().find(|h| h.rect.contains(x, y)).map(|h| h.action)
    }

    fn strip_hover(&mut self, hover: Option<Action>, pressed: bool) {
        let strip = &mut self.strip;
        (strip.pointer.hover, strip.pointer.pressed) = (hover, pressed);
        light_up(&mut strip.glow, hover, pressed);
        strip.stale = true;
    }
}

pub(super) unsafe extern "system" fn strip_proc(window: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_ERASEBKGND => return LRESULT(1),
        WM_MOUSEMOVE => {
            with(|app| {
                track_leave(window);
                let hover = app.strip_hit(lparam);
                if hover != app.strip.pointer.hover {
                    app.strip_hover(hover, false);
                }
                if app.strip.loose() {
                    app.stop_timer(TIMER_STRIP);
                }
            });
        }
        WM_MOUSELEAVE => {
            with(|app| {
                app.strip_hover(None, false);
                app.wait_for_mouse();
            });
        }
        WM_LBUTTONDOWN => {
            with(|app| app.strip_hover(app.strip_hit(lparam), true));
        }
        WM_LBUTTONUP => {
            with(|app| {
                let hit = app.strip_hit(lparam);
                let pressed = app.strip.pointer.pressed && app.strip.pointer.hover == hit;
                app.strip_hover(hit, false);
                if let Some(Action::Layout(i)) = hit.filter(|_| pressed) {
                    app.choose_layout(i);
                }
            });
        }
        _ => {}
    }
    unsafe { DefWindowProcW(window, msg, wparam, lparam) }
}
