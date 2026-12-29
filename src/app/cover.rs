//! An almost invisible window over the network and sound icons. The brightness is drawn in place of the network.

use super::*;
use crate::monitors::Talk;
use crate::network::Reach;
use crate::tray::{Icons, Zone};
use crate::ui::{Patch, Sign, Veil};
use barkit::gfx::Color;
use windows::Win32::Graphics::Gdi::*;

const COVER_CLASS: PCWSTR = w!("QuickBar.Cover");

/// Windows move with an animation, and the taskbar shows a blurred picture of what is behind it.
const BEHIND_MS: u32 = 400;
/// One icon turns into another.
const TURN_MS: f32 = 200.0;
/// How many places of the icons are remembered.
const PLACES: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Half {
    Light,
    Sound,
}

pub(super) struct Cover {
    pub bar: Taskbar,
    pub window: HWND,
    /// In pixels from the beginning of this window.
    icons: Option<Icons>,
    start: i32,
    hooks: Vec<HWINEVENTHOOK>,
    canvas: Option<Canvas>,
    hover: Tween,
    press: Tween,
    sun: Tween,
    low: Tween,
    silence: Tween,
    pressed: bool,
    /// The mouse is over it.
    inside: bool,
    /// Where the icons were for every place of the clock area. A bell or a program that hides moves them back
    /// and forth, and the way back is known at once.
    places: Vec<(i32, Icons)>,
    /// The colors of the taskbar on both sides of the network icon and of the sound icon.
    behind: Option<[[Color; 2]; 2]>,
    /// What it shows now, to draw only what has changed.
    drawn: Option<([f32; 5], ui::Speaker)>,
}

impl Drop for Cover {
    fn drop(&mut self) {
        unsafe {
            for hook in self.hooks.drain(..) {
                let _ = UnhookWinEvent(hook);
            }
            // After a crash of explorer there is no window any more.
            if IsWindow(Some(self.window)).as_bool() {
                let _ = DestroyWindow(self.window);
            }
        }
    }
}

impl Cover {
    pub fn moving(&self) -> bool {
        [self.hover, self.press, self.sun, self.low, self.silence].iter().any(Tween::running)
    }

    /// Where the half with the brightness ends.
    fn split(&self) -> i32 {
        match self.icons {
            Some(Icons { network: Some(network), sound, .. }) => (network.end + sound.start) / 2 - self.start,
            _ => 0,
        }
    }

    fn touch(&mut self, hover: bool, pressed: bool) {
        self.pressed = pressed;
        self.hover.go(hover as u8 as f32, if hover { HOVER_MS } else { LEAVE_MS });
        self.press.go(pressed as u8 as f32, if pressed { HOVER_MS } else { LEAVE_MS });
    }
}

pub(super) fn register(instance: HINSTANCE, cursor: HCURSOR) {
    unsafe {
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(cover_proc),
            hInstance: instance,
            hCursor: cursor,
            lpszClassName: COVER_CLASS,
            ..Default::default()
        });
    }
}

impl App {
    /// UI Automation has answered where the icons are.
    pub(super) fn found(&mut self, icons: Option<Icons>) {
        let Some(cover) = &mut self.cover else { return };
        let moved = cover.icons != icons;
        if self.settling {
            // The answer may be from the middle of the way.
            if moved {
                self.tray.ask(&cover.bar);
            }
        } else if let Some(icons) = icons {
            cover.places.retain(|(at, _)| *at != cover.bar.tray_at);
            cover.places.insert(0, (cover.bar.tray_at, icons));
            cover.places.truncate(PLACES);
        }
        self.place_cover(icons);
    }

    /// The icons go where they were the last time, without waiting for the answer.
    pub(super) fn recall_place(&mut self) {
        let Some(bar) = Taskbar::find() else { return };
        let Some(cover) = self.cover.as_mut().filter(|c| c.bar.window == bar.window) else { return };
        cover.bar = bar;
        let known = cover.places.iter().find(|(at, _)| *at == bar.tray_at).map(|(_, icons)| *icons);
        if known.is_some() && known != cover.icons {
            self.place_cover(known);
        }
    }

    pub(super) fn place_cover(&mut self, icons: Option<Icons>) {
        let Some(cover) = &mut self.cover else { return };
        cover.icons = icons;
        let bar = cover.bar;
        self.place_badge(bar, icons.and_then(|i| i.language));
        let Some(cover) = &mut self.cover else { return };
        // Without the icons there is nothing to cover, and their own clicks must go through.
        let Some(icons) = icons.filter(|_| !bar.vertical() && self.store.settings.tray) else {
            cover.canvas = None;
            let _ = unsafe { ShowWindow(cover.window, SW_HIDE) };
            return;
        };
        cover.start = icons.button.start;
        let (w, h) = (icons.button.end - icons.button.start, cover.bar.thickness());
        if cover.canvas.as_ref().is_none_or(|c| (c.width, c.height, c.scale) != (w, h, cover.bar.scale)) {
            cover.canvas = Canvas::new(&self.gfx, w, h, cover.bar.scale).ok();
        }
        // The colors of the old place do until the new ones are known.
        cover.drawn = None;
        let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let _ = unsafe { SetWindowPos(cover.window, Some(HWND_TOP), cover.start, 0, w, h, flags) };
        self.paint_cover();
        self.look_behind_soon();
    }

    /// The monitor whose brightness the left half changes. None gives the whole button to the sound.
    fn sunny(&self) -> Option<usize> {
        let cover = self.cover.as_ref().filter(|_| self.store.settings.sun)?;
        cover.icons?.network?;
        let i = self.monitor_of(&cover.bar)?;
        self.lights.monitors.list().get(i).filter(|m| m.state != Talk::Silent).map(|_| i)
    }

    fn half(&self, x: i32) -> Half {
        let light = self.cover.as_ref().is_some_and(|c| x < c.split()) && self.sunny().is_some();
        if light { Half::Light } else { Half::Sound }
    }

    /// The colors have changed.
    pub(super) fn redraw_cover(&mut self) {
        self.cover.iter_mut().for_each(|c| c.drawn = None);
        self.paint_cover();
    }

    pub(super) fn paint_cover(&mut self) {
        // Trouble with the network has to be seen: then Windows shows its own icon.
        let online = self.network.reach == Reach::Internet;
        let level = self.sunny().filter(|_| online).and_then(|i| self.lights.monitors.list()[i].face());
        let silent = self.sound.volume.is_some_and(|v| v.silent() && !v.muted);
        let opened = self.whole();
        let speaker = ui::Speaker::new(&self.flags.map(|t| t.value()));
        let Some(cover) = &mut self.cover else { return };
        let (Some(canvas), Some(icons)) = (&mut cover.canvas, cover.icons) else { return };
        let known = cover.behind.is_some();
        cover.sun.go((known && level.is_some()) as u8 as f32, TURN_MS);
        cover.silence.go((known && silent) as u8 as f32, TURN_MS);
        if let Some(level) = level {
            cover.low.go((level < 50.0) as u8 as f32, TURN_MS);
        }
        // The button stays highlighted while the window is open.
        if opened {
            cover.hover.go(1.0, HOVER_MS);
        } else if !cover.inside {
            cover.hover.go(0.0, LEAVE_MS);
        }
        let now = [cover.hover, cover.press, cover.sun, cover.low, cover.silence].map(|t| t.value());
        if cover.drawn == Some((now, speaker)) {
            return;
        }
        cover.drawn = Some((now, speaker));
        let [hover, press, sun, low, silence] = now;
        let here = |icon: Zone| Zone { start: icon.start - cover.start, end: icon.end - cover.start };
        let patch = |sign, seen, icon: Option<Zone>, side: usize| {
            Some(Patch { sign, seen, icon: here(icon?), behind: cover.behind?[side] })
        };
        let patches =
            [patch(Sign::Sun(low), sun, icons.network, 0), patch(Sign::Silence, silence, Some(icons.sound), 1)];
        // The mouse goes through what is fully transparent, so there is always a little of something.
        canvas.paint(Color::hex(0x000000, 1.5 / 255.0), |c| {
            ui::veil(c, &self.theme, Veil { hover, press, patches, sound: here(icons.sound), speaker });
        });
        let _ = canvas.present_layered(cover.window);
    }

    /// Many events in a row make one look.
    pub(super) fn look_behind_soon(&self) {
        if self.cover.as_ref().is_some_and(|c| c.canvas.is_some()) {
            self.set_timer(TIMER_BEHIND, BEHIND_MS);
        }
    }

    /// Looks what color the taskbar has now next to the icons.
    pub(super) fn look_behind(&mut self) {
        self.stop_timer(TIMER_BEHIND);
        let opened = self.whole();
        let Some(cover) = &mut self.cover else { return };
        let Some(icons) = cover.icons else { return };
        // The highlight would get into the picture.
        if opened || cover.hover.value() > 0.0 {
            return;
        }
        let Some(sound) = beside(cover, icons.sound) else { return };
        let behind = [icons.network.and_then(|icon| beside(cover, icon)).unwrap_or(sound), sound];
        if cover.behind != Some(behind) {
            (cover.behind, cover.drawn) = (Some(behind), None);
            self.paint_cover();
        }
    }

    fn wheel_on_cover(&mut self, half: Half, delta: i32) {
        let notches = self.turned(delta);
        if notches == 0 {
            return;
        }
        match self.sunny().filter(|_| half == Half::Light) {
            // Mirrored monitors share one place.
            Some(i) => {
                self.step_light(i, notches, true);
                self.peek(Page::Glow);
            }
            None => {
                self.nudge(notches);
                self.peek(Page::Peek);
            }
        }
    }
}

/// The color of the taskbar on both sides of an icon. None while something else is there: a game or a film.
fn beside(cover: &Cover, icon: Zone) -> Option<[Color; 2]> {
    let (origin, unit) = (cover.bar.rect.left, cover.bar.scale);
    let side = (2.0 * unit).round() as i32;
    // Right outside of the icon: inside lies our own patch, and it would see its old color.
    let (w, h) = (icon.end - icon.start + 2 * side, (16.0 * unit) as i32);
    let (x, y) = (origin + icon.start - side, (cover.bar.rect.top + cover.bar.rect.bottom - h) / 2);
    let ours = |x| unsafe { WindowFromPoint(POINT { x, y: y + h / 2 }) } == cover.window;
    if !ours(x) || !ours(x + w - 1) {
        return None;
    }
    let mut pixels = vec![[0u8; 4]; (w * h) as usize];
    unsafe {
        let screen = GetDC(None);
        let memory = CreateCompatibleDC(Some(screen));
        let picture = CreateCompatibleBitmap(screen, w, h);
        let before = SelectObject(memory, picture.into());
        let taken = BitBlt(memory, 0, 0, w, h, Some(screen), x, y, SRCCOPY).is_ok();
        SelectObject(memory, before);
        let header = BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: w,
            biHeight: -h,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        };
        let mut info = BITMAPINFO { bmiHeader: header, ..Default::default() };
        let to = Some(pixels.as_mut_ptr() as _);
        let lines = GetDIBits(memory, picture, 0, h as u32, to, &mut info, DIB_RGB_COLORS);
        let _ = DeleteObject(picture.into());
        let _ = DeleteDC(memory);
        ReleaseDC(None, screen);
        if !taken || lines != h {
            return None;
        }
    }
    let average = |from: i32| {
        let columns = pixels.chunks(w as usize).flat_map(|row| &row[from as usize..(from + side) as usize]);
        let sum = columns.fold([0u32; 3], |sum, p| std::array::from_fn(|i| sum[i] + p[2 - i] as u32));
        let [r, g, b] = sum.map(|v| (v as f32 / (side * h) as f32).round() as u32);
        Color::hex(r << 16 | g << 8 | b, 1.0)
    };
    Some([average(0), average(w - side)])
}

/// Creates the window over the icons. It has no place yet, so nobody sees it.
pub(super) fn attach(bar: Taskbar) -> Option<Cover> {
    // A child window hides, slides and gets covered together with the taskbar by itself.
    let window = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            COVER_CLASS,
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
    // Tells without polling that the clock area has moved: the icons move together with it.
    let hooks = unsafe {
        let mut explorer = 0;
        let thread = GetWindowThreadProcessId(bar.tray, Some(&mut explorer));
        let hook = |event, call, process, thread| {
            SetWinEventHook(event, event, None, Some(call), process, thread, WINEVENT_OUTOFCONTEXT)
        };
        // The windows of others, because the taskbar shines with what is behind it.
        [
            hook(
                EVENT_OBJECT_LOCATIONCHANGE,
                on_moved as unsafe extern "system" fn(_, _, _, _, _, _, _),
                explorer,
                thread,
            ),
            hook(EVENT_SYSTEM_FOREGROUND, on_behind, 0, 0),
            hook(EVENT_SYSTEM_MOVESIZEEND, on_behind, 0, 0),
            // Another tab or another page.
            hook(EVENT_OBJECT_NAMECHANGE, on_behind, 0, 0),
        ]
    };
    Some(Cover {
        bar,
        window: window.ok()?,
        icons: None,
        start: 0,
        hooks: hooks.into_iter().filter(|h| !h.is_invalid()).collect(),
        canvas: None,
        hover: Tween::at(0.0),
        press: Tween::at(0.0),
        sun: Tween::at(0.0),
        low: Tween::at(0.0),
        silence: Tween::at(0.0),
        pressed: false,
        inside: false,
        places: Vec::new(),
        behind: None,
        drawn: None,
    })
}

unsafe extern "system" fn on_moved(_: HWINEVENTHOOK, _: u32, window: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 {
        return;
    }
    with(|app| {
        if app.cover.as_ref().is_some_and(|c| window == c.bar.tray || window == c.bar.window) {
            let _ = unsafe { PostMessageW(Some(app.hub), WM_LAYOUT, WPARAM(0), LPARAM(0)) };
        }
    });
}

unsafe extern "system" fn on_behind(_: HWINEVENTHOOK, event: u32, window: HWND, object: i32, _: i32, _: u32, _: u32) {
    // Names change all the time, only the title of the window in front matters.
    if event == EVENT_OBJECT_NAMECHANGE && (object != OBJID_WINDOW.0 || window != unsafe { GetForegroundWindow() }) {
        return;
    }
    with(|app| {
        let front = WPARAM((event == EVENT_SYSTEM_FOREGROUND) as usize);
        let _ = unsafe { PostMessageW(Some(app.hub), WM_BEHIND, front, LPARAM(0)) };
    });
}

unsafe extern "system" fn cover_proc(window: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let on_cover = |f: &dyn Fn(&mut App, Half)| {
        with(|app| {
            let half = app.half(lparam.0 as i16 as i32);
            f(app, half);
            app.paint_cover();
        });
        LRESULT(0)
    };
    let press = |app: &mut App, down: bool| {
        app.cover.as_mut().is_some_and(|c| {
            let before = c.pressed;
            c.touch(c.hover.target() > 0.0, down);
            before
        })
    };
    match msg {
        // A click doesn't take the focus from what is open.
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            return on_cover(&|app, _| {
                // The last chance before the highlight: the person looks here now.
                if app.cover.as_ref().is_some_and(|c| !c.inside) {
                    app.look_behind();
                }
                let Some(cover) = &mut app.cover else { return };
                cover.touch(true, cover.pressed);
                if !std::mem::replace(&mut cover.inside, true) {
                    track_leave(window);
                    // The buttons of the monitor could have been used.
                    if let Some(i) = app.sunny() {
                        app.check(Some(i));
                    }
                }
            });
        }
        WM_MOUSELEAVE => {
            return on_cover(&|app, _| {
                if let Some(cover) = &mut app.cover {
                    cover.inside = false;
                    cover.touch(false, false);
                }
                app.look_behind_soon();
            });
        }
        WM_LBUTTONDOWN => return on_cover(&|app, _| _ = press(app, true)),
        WM_LBUTTONUP => {
            return on_cover(&|app, _| {
                if press(app, false) {
                    app.toggle(Page::Main);
                }
            });
        }
        // The right button goes straight to what is under it, the middle one mutes.
        WM_RBUTTONUP => {
            return on_cover(&|app, half| app.toggle(if half == Half::Light { Page::Light } else { Page::Sound }));
        }
        WM_MBUTTONUP => {
            return on_cover(&|app, half| {
                if half == Half::Sound {
                    app.act(Action::Mute);
                    app.peek(Page::Peek);
                }
            });
        }
        WM_MOUSEWHEEL => {
            // These coordinates are of the screen.
            let mut point = POINT { x: lparam.0 as i16 as i32, y: (lparam.0 >> 16) as i16 as i32 };
            let _ = unsafe { ScreenToClient(window, &mut point) };
            with(|app| app.wheel_on_cover(app.half(point.x), wheel_delta(wparam)));
            return LRESULT(0);
        }
        _ => {}
    }
    unsafe { DefWindowProcW(window, msg, wparam, lparam) }
}
