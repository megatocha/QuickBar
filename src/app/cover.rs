//! An almost invisible window over the network and sound icons. The brightness is drawn in place of the network.

use super::*;
use crate::monitors::Talk;
use crate::network::Reach;
use crate::tray::{Icons, Zone};
use crate::ui::{Sun, Veil};
use barkit::gfx::Color;
use windows::Win32::Graphics::Gdi::*;

const COVER_CLASS: PCWSTR = w!("QuickBar.Cover");

/// Windows move with an animation, and the taskbar shows a blurred picture of what is behind it.
const BEHIND_MS: u32 = 400;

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
    hover: [Tween; 2],
    pressed: bool,
    /// The color of the taskbar on both sides of the network icon.
    behind: Option<[Color; 2]>,
    /// What it shows now, to draw only what has changed.
    drawn: Option<([f32; 2], bool, Option<bool>)>,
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
        self.hover.iter().any(Tween::running)
    }

    /// Where the half with the brightness ends.
    fn split(&self) -> i32 {
        match self.icons {
            Some(Icons { network: Some(network), sound, .. }) => (network.end + sound.start) / 2 - self.start,
            _ => 0,
        }
    }

    fn turn(&mut self, half: Option<Half>) {
        for (tween, of) in self.hover.iter_mut().zip([Half::Light, Half::Sound]) {
            let to = (half == Some(of)) as u8 as f32;
            if tween.target() != to {
                tween.go(to, HOVER_MS);
            }
        }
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
    pub(super) fn place_cover(&mut self, icons: Option<Icons>) {
        let Some(cover) = &mut self.cover else { return };
        let same = cover.icons == icons;
        cover.icons = icons;
        // Without the icons there is nothing to cover, and their own clicks must go through.
        let Some(icons) = icons.filter(|_| !cover.bar.vertical()) else {
            let _ = unsafe { ShowWindow(cover.window, SW_HIDE) };
            return;
        };
        cover.start = icons.button.start;
        let (w, h) = (icons.button.end - icons.button.start, cover.bar.thickness());
        if cover.canvas.as_ref().is_none_or(|c| (c.width, c.height, c.scale) != (w, h, cover.bar.scale)) {
            cover.canvas = Canvas::new(&self.gfx, w, h, cover.bar.scale).ok();
        }
        if !same {
            cover.behind = None;
        }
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
        let light = self.sunny();
        // Trouble with the network has to be seen: then Windows shows its own icon.
        let online = self.network.reach == Reach::Internet;
        let level = light.filter(|_| online).and_then(|i| self.lights.monitors.list()[i].face());
        let low = level.map(|level| level < 50.0);
        let opened = self.whole();
        let Some(cover) = &mut self.cover else { return };
        let split = if light.is_some() { cover.split() } else { 0 };
        let Some(canvas) = &mut cover.canvas else { return };
        // The button stays highlighted while the window is open.
        let hover = if opened { [1.0; 2] } else { cover.hover.map(|t| t.value()) };
        let low = low.filter(|_| cover.behind.is_some());
        let now = Some((hover, cover.pressed, low));
        if cover.drawn == now {
            return;
        }
        cover.drawn = now;
        let icon = cover.icons.and_then(|i| i.network);
        let sun = low.zip(icon).zip(cover.behind).map(|((low, icon), behind)| {
            let icon = Zone { start: icon.start - cover.start, end: icon.end - cover.start };
            Sun { low, icon, behind }
        });
        let veil = Veil { hover, pressed: cover.pressed, split, sun };
        // The mouse goes through what is fully transparent, so there is always a little of something.
        canvas.paint(Color::hex(0x000000, 1.5 / 255.0), |c| ui::veil(c, &self.theme, veil));
        let _ = canvas.present_layered(cover.window);
    }

    /// Many events in a row make one look.
    pub(super) fn look_behind_soon(&self) {
        if self.sunny().is_some() {
            self.set_timer(TIMER_BEHIND, BEHIND_MS);
        }
    }

    /// Looks what color the taskbar has now next to the network icon.
    pub(super) fn look_behind(&mut self) {
        self.stop_timer(TIMER_BEHIND);
        let opened = self.whole();
        let Some(cover) = &mut self.cover else { return };
        let Some(icon) = cover.icons.and_then(|i| i.network) else { return };
        // The highlight would get into the picture.
        if opened || cover.hover.iter().any(|t| t.value() > 0.0) {
            return;
        }
        let Some(behind) = beside(cover, icon) else { return };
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
    let (w, h) = (icon.end - icon.start, (16.0 * unit) as i32);
    let (x, y) = (origin + icon.start, (cover.bar.rect.top + cover.bar.rect.bottom - h) / 2);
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
        ]
    };
    Some(Cover {
        bar,
        window: window.ok()?,
        icons: None,
        start: 0,
        hooks: hooks.into_iter().filter(|h| !h.is_invalid()).collect(),
        canvas: None,
        hover: [Tween::at(0.0); 2],
        pressed: false,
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

unsafe extern "system" fn on_behind(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    with(|app| {
        let _ = unsafe { PostMessageW(Some(app.hub), WM_BEHIND, WPARAM(0), LPARAM(0)) };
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
    let press = |app: &mut App, down: bool| app.cover.as_mut().is_some_and(|c| std::mem::replace(&mut c.pressed, down));
    match msg {
        // A click doesn't take the focus from what is open.
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            return on_cover(&|app, half| {
                let Some(cover) = &mut app.cover else { return };
                if cover.hover.iter().all(|t| t.target() == 0.0) {
                    track_leave(window);
                    // The buttons of the monitor could have been used.
                    if let Some(i) = app.sunny() {
                        app.check(Some(i));
                    }
                }
                app.cover.iter_mut().for_each(|c| c.turn(Some(half)));
            });
        }
        WM_MOUSELEAVE => {
            return on_cover(&|app, _| {
                if let Some(cover) = &mut app.cover {
                    cover.pressed = false;
                    cover.turn(None);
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
