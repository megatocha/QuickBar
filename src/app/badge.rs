//! An almost invisible window over the letters of the language on the taskbar: a click opens our strip.

use super::*;
use crate::tray::Zone;
use barkit::gfx::Color;

const BADGE_CLASS: PCWSTR = w!("QuickBar.Badge");

pub(super) struct Badge {
    pub window: HWND,
    bar: Taskbar,
    zone: Option<Zone>,
    canvas: Option<Canvas>,
    hover: Tween,
    press: Tween,
    pressed: bool,
    inside: bool,
    /// The window in front while the mouse is over the letters. A click on anything inside the taskbar takes the focus
    /// from it, whatever we answer to WM_MOUSEACTIVATE, and there would be nobody to change the language of.
    front: HWND,
    drawn: Option<(f32, f32)>,
}

impl Drop for Badge {
    fn drop(&mut self) {
        // After a crash of explorer there is no window any more.
        unsafe {
            if IsWindow(Some(self.window)).as_bool() {
                let _ = DestroyWindow(self.window);
            }
        }
    }
}

impl Badge {
    pub fn moving(&self) -> bool {
        self.hover.running() || self.press.running()
    }

    fn remember_front(&mut self) {
        let front = unsafe { GetForegroundWindow() };
        if !front.is_invalid() && front != self.bar.window {
            self.front = front;
        }
    }

    fn give_focus_back(&self) {
        unsafe {
            if IsWindow(Some(self.front)).as_bool() && GetForegroundWindow() != self.front {
                let _ = SetForegroundWindow(self.front);
            }
        }
    }
}

pub(super) fn register(instance: HINSTANCE, cursor: HCURSOR) {
    unsafe {
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(badge_proc),
            hInstance: instance,
            hCursor: cursor,
            lpszClassName: BADGE_CLASS,
            ..Default::default()
        });
    }
}

/// A child of the taskbar, like the one over the network and the sound.
fn attach(bar: Taskbar) -> Option<Badge> {
    let window = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
            BADGE_CLASS,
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
    let still = Tween::at(0.0);
    let (zone, canvas, drawn) = (None, None, None);
    Some(Badge {
        window: window.ok()?,
        bar,
        zone,
        canvas,
        hover: still,
        press: still,
        pressed: false,
        inside: false,
        front: HWND::default(),
        drawn,
    })
}

impl App {
    /// The letters are here now, or there are none.
    pub(super) fn place_badge(&mut self, bar: Taskbar, zone: Option<Zone>) {
        let zone = zone.filter(|_| self.store.settings.badge && !bar.vertical());
        let alive = |b: &Badge| b.bar.window == bar.window && unsafe { IsWindow(Some(b.window)) }.as_bool();
        if zone.is_none() || !self.badge.as_ref().is_some_and(alive) {
            self.badge = None;
        }
        let Some(zone) = zone else { return };
        if self.badge.is_none() {
            self.badge = attach(bar);
        }
        let Some(badge) = &mut self.badge else { return };
        (badge.bar, badge.zone, badge.drawn) = (bar, Some(zone), None);
        let (w, h) = (zone.end - zone.start, bar.thickness());
        if badge.canvas.as_ref().is_none_or(|c| (c.width, c.height, c.scale) != (w, h, bar.scale)) {
            badge.canvas = Canvas::new(&self.gfx, w, h, bar.scale).ok();
        }
        let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let _ = unsafe { SetWindowPos(badge.window, Some(HWND_TOP), zone.start, 0, w, h, flags) };
        self.paint_badge();
    }

    pub(super) fn paint_badge(&mut self) {
        let opened = self.strip.loose();
        let Some(badge) = &mut self.badge else { return };
        let lit = badge.inside || opened;
        badge.hover.go(lit as u8 as f32, if lit { HOVER_MS } else { LEAVE_MS });
        badge.press.go(badge.pressed as u8 as f32, if badge.pressed { HOVER_MS } else { LEAVE_MS });
        let now = (badge.hover.value(), badge.press.value());
        let Some(canvas) = badge.canvas.as_mut().filter(|_| badge.drawn != Some(now)) else { return };
        badge.drawn = Some(now);
        // The mouse goes through what is fully transparent.
        canvas.paint(Color::hex(0x000000, 1.5 / 255.0), |c| ui::badge(c, &self.theme, now.0, now.1));
        let _ = canvas.present_layered(badge.window);
    }

    /// The colors have changed.
    pub(super) fn redraw_badge(&mut self) {
        self.badge.iter_mut().for_each(|b| b.drawn = None);
        self.paint_badge();
    }

    /// The taskbar and the middle of the letters on it.
    pub(super) fn badge_place(&self) -> Option<(Taskbar, i32)> {
        let badge = self.badge.as_ref()?;
        badge.zone.map(|zone| (badge.bar, (zone.start + zone.end) / 2))
    }
}

unsafe extern "system" fn badge_proc(window: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let on_badge = |f: &dyn Fn(&mut App)| {
        with(|app| {
            f(app);
            app.paint_badge();
        });
        LRESULT(0)
    };
    let touch = |app: &mut App, inside: bool, pressed: bool| {
        app.badge.as_mut().is_some_and(|b| {
            b.inside = inside;
            std::mem::replace(&mut b.pressed, pressed)
        })
    };
    match msg {
        // The language changes in the window that has the focus, so it must stay there.
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_MOUSEMOVE => {
            track_leave(window);
            return on_badge(&|app| {
                let Some(badge) = &mut app.badge else { return };
                let pressed = badge.pressed;
                badge.remember_front();
                touch(app, true, pressed);
            });
        }
        WM_MOUSELEAVE => {
            return on_badge(&|app| {
                touch(app, false, false);
                app.wait_for_mouse();
            });
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN => {
            return on_badge(&|app| {
                app.badge.iter().for_each(Badge::give_focus_back);
                touch(app, true, msg == WM_LBUTTONDOWN);
            });
        }
        WM_LBUTTONUP => {
            return on_badge(&|app| {
                if touch(app, true, false) {
                    app.click_badge();
                }
            });
        }
        // Straight to its settings, like over the other icons.
        WM_RBUTTONUP => {
            return on_badge(&|app| {
                app.close_strip();
                app.toggle(Page::Typing);
            });
        }
        _ => {}
    }
    unsafe { DefWindowProcW(window, msg, wparam, lparam) }
}
