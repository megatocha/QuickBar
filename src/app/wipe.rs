//! Wipes the icons of Windows off the taskbar, so that ours can stand in their place.
//!
//! The taskbar changes its color all the time: another window comes to the front, and it melts through gray into
//! another shade. A patch of a measured color is always late. So nothing is measured here: the compositor of Windows
//! takes what is under this window, blurs it and keeps the lighter of the two, or the darker one in the dark theme.
//! The lines of an icon are thin and sink into the background after a few such passes, and the background itself
//! stays alive and changes in the same frame as the taskbar.

use super::*;
use crate::tray::Zone;
use windows::Foundation::Numerics::{Vector2, Vector3};
use windows::Foundation::{IPropertyValue, PropertyValue};
use windows::Graphics::Effects::*;
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows::Win32::System::Com::CoIncrementMTAUsage;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::Graphics::Direct2D::*;
use windows::Win32::System::WinRT::*;
use windows::core::{GUID, Interface, h, implement};

const WIPE_CLASS: PCWSTR = w!("QuickBar.Wipe");

/// Every pass leaves about a third of an icon.
const PASSES: usize = 6;
/// Wider than a line of an icon, in units.
const BLUR: f32 = 3.0;
/// The icons are 16 units high.
const TALL: f32 = 22.0;

const GAUSSIAN_BLUR: GUID = GUID::from_u128(0x1feb6d69_2fe6_4ac9_8c58_1d7f93e7a6a5);
const BLEND: GUID = GUID::from_u128(0x81c5b77b_13f8_4cdd_ad20_c890547ac65d);
/// The numbers of Direct2D.
const DARKEN: u32 = 2;
const LIGHTEN: u32 = 3;
const BALANCED: u32 = 1;
const HARD_EDGE: u32 = 1;

pub(super) struct Wipe {
    window: HWND,
    compositor: Compositor,
    /// The picture lives as long as this does.
    _target: DesktopWindowTarget,
    root: ContainerVisual,
    /// Over the network icon and over the sound icon, pass over pass.
    passes: [Vec<SpriteVisual>; 2],
    seen: [f32; 2],
    /// What the passes were made for: height, scale, icons, theme.
    made: Option<(i32, f32, [Option<Zone>; 2], bool)>,
}

impl Drop for Wipe {
    fn drop(&mut self) {
        // After a crash of explorer there is no window any more.
        unsafe {
            if IsWindow(Some(self.window)).as_bool() {
                let _ = DestroyWindow(self.window);
            }
        }
    }
}

pub(super) fn register(instance: HINSTANCE) {
    unsafe {
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(plain_proc),
            hInstance: instance,
            lpszClassName: WIPE_CLASS,
            ..Default::default()
        });
    }
}

impl Wipe {
    /// It has no place yet, so nobody sees it.
    pub fn new(bar: &Taskbar) -> Result<Self> {
        let compositor = compositor()?;
        let look = WS_EX_NOREDIRECTIONBITMAP | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_TRANSPARENT;
        let window = unsafe {
            let instance = GetModuleHandleW(None).ok().map(Into::into);
            let style = WS_CHILD | WS_CLIPSIBLINGS;
            CreateWindowExW(look, WIPE_CLASS, w!(""), style, 0, 0, 0, 0, Some(bar.window), None, instance, None)?
        };
        let picture = || {
            let desktop: ICompositorDesktopInterop = compositor.cast()?;
            let target = unsafe { desktop.CreateDesktopWindowTarget(window, false) }?;
            let root = compositor.CreateContainerVisual()?;
            target.SetRoot(&root)?;
            Ok((target, root))
        };
        match picture() {
            Ok((_target, root)) => {
                Ok(Self { window, compositor, _target, root, passes: Default::default(), seen: [0.0; 2], made: None })
            }
            Err(error) => {
                let _ = unsafe { DestroyWindow(window) };
                Err(error)
            }
        }
    }

    pub fn hide(&self) {
        let _ = unsafe { ShowWindow(self.window, SW_HIDE) };
    }

    /// Goes right under the window with our icons. The zones are counted from its beginning.
    pub fn place(&mut self, over: HWND, area: Zone, bar: &Taskbar, icons: [Option<Zone>; 2], dark: bool) -> Result<()> {
        let (width, height) = (area.end - area.start, bar.thickness());
        let made = Some((height, bar.scale, icons, dark));
        if self.made != made {
            self.make(height, bar.scale, icons, dark)?;
            self.made = made;
        }
        let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        unsafe { SetWindowPos(self.window, Some(over), area.start, 0, width, height, flags) }
    }

    fn make(&mut self, height: i32, scale: f32, icons: [Option<Zone>; 2], dark: bool) -> Result<()> {
        self.root.Children()?.RemoveAll()?;
        self.passes = Default::default();
        let brush = self.brush(BLUR * scale, dark)?;
        for (icon, passes) in icons.iter().zip(&mut self.passes) {
            let Some(icon) = icon else { continue };
            let tall = (TALL * scale).round();
            let size = Vector2 { x: (icon.end - icon.start) as f32, y: tall };
            let at = Vector3 { x: icon.start as f32, y: ((height as f32 - tall) / 2.0).round(), z: 0.0 };
            for _ in 0..PASSES {
                let pass = self.compositor.CreateSpriteVisual()?;
                pass.SetSize(size)?;
                pass.SetOffset(at)?;
                pass.SetBrush(&brush)?;
                pass.SetIsVisible(false)?;
                self.root.Children()?.InsertAtTop(&pass)?;
                passes.push(pass);
            }
        }
        let seen = std::mem::take(&mut self.seen);
        self.show(seen);
        Ok(())
    }

    /// How much of every icon is gone, from 0 to 1.
    pub fn show(&mut self, seen: [f32; 2]) {
        for ((passes, before), seen) in self.passes.iter().zip(&mut self.seen).zip(seen) {
            if std::mem::replace(before, seen) == seen {
                continue;
            }
            for pass in passes {
                let _ = pass.SetOpacity(seen);
                // What is not visible costs nothing.
                let _ = pass.SetIsVisible(seen > 0.0);
            }
        }
    }

    fn brush(&self, blur: f32, dark: bool) -> Result<CompositionEffectBrush> {
        let under =
            || -> Result<IGraphicsEffectSource> { CompositionEffectSourceParameter::Create(h!("under"))?.cast() };
        let number = |v: u32| -> Result<IPropertyValue> { PropertyValue::CreateUInt32(v)?.cast() };
        let blurred: IGraphicsEffect = Effect {
            id: GAUSSIAN_BLUR,
            name: h!("blurred"),
            values: Free(vec![PropertyValue::CreateSingle(blur)?.cast()?, number(BALANCED)?, number(HARD_EDGE)?]),
            sources: Free(vec![under()?]),
        }
        .into();
        let mixed: IGraphicsEffect = Effect {
            id: BLEND,
            name: h!("mixed"),
            values: Free(vec![number(if dark { DARKEN } else { LIGHTEN })?]),
            sources: Free(vec![under()?, blurred.cast()?]),
        }
        .into();
        let brush = self.compositor.CreateEffectFactory(&mixed)?.CreateBrush()?;
        brush.SetSourceParameter(h!("under"), &self.compositor.CreateBackdropBrush()?)?;
        Ok(brush)
    }
}

thread_local! {
    /// The compositor needs a queue on its thread, and there can be only one: it stays until the end.
    static QUEUE: RefCell<Option<windows::System::DispatcherQueueController>> = const { RefCell::new(None) };
}

fn compositor() -> Result<Compositor> {
    QUEUE.with_borrow_mut(|queue| {
        if queue.is_none() {
            let options = DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                // An apartment of its own would let messages in while the interface is busy with a call.
                apartmentType: DQTAT_COM_NONE,
            };
            unsafe {
                CoIncrementMTAUsage()?;
                *queue = Some(CreateDispatcherQueueController(options)?);
            }
        }
        Compositor::new()
    })
}

/// The compositor describes effects with the words of Direct2D, but wants them in objects of ours.
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Effect {
    id: GUID,
    name: &'static HSTRING,
    values: Free<Vec<IPropertyValue>>,
    sources: Free<Vec<IGraphicsEffectSource>>,
}

/// These objects belong to no thread, but their types don't say so.
struct Free<T>(T);
unsafe impl<T> Send for Free<T> {}
unsafe impl<T> Sync for Free<T> {}

impl IGraphicsEffectSource_Impl for Effect_Impl {}

impl IGraphicsEffect_Impl for Effect_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok(self.name.clone())
    }

    fn SetName(&self, _: &HSTRING) -> Result<()> {
        Ok(())
    }
}

impl IGraphicsEffectD2D1Interop_Impl for Effect_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(self.id)
    }

    fn GetNamedPropertyMapping(&self, _: &PCWSTR, _: *mut u32, _: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING) -> Result<()> {
        Err(E_INVALIDARG.into())
    }

    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(self.values.0.len() as u32)
    }

    fn GetProperty(&self, index: u32) -> Result<IPropertyValue> {
        self.values.0.get(index as usize).cloned().ok_or(E_BOUNDS.into())
    }

    fn GetSource(&self, index: u32) -> Result<IGraphicsEffectSource> {
        self.sources.0.get(index as usize).cloned().ok_or(E_BOUNDS.into())
    }

    fn GetSourceCount(&self) -> Result<u32> {
        Ok(self.sources.0.len() as u32)
    }
}

unsafe extern "system" fn plain_proc(window: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(window, msg, wparam, lparam) }
}
