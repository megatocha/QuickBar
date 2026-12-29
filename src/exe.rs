//! What a program calls itself and what its icon looks like.

use crate::audio::{file_name, path_of};
use barkit::gfx::Image;
use std::ffi::c_void;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, SIZE};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, w};

pub fn look(path: &str, size: i32) -> (String, Option<Image>) {
    // A program that says nothing about itself may still have a name in the Start menu.
    let name = description(path).filter(|name| !name.is_empty()).or_else(|| Some(listed(path, 0)?.0));
    (name.unwrap_or_else(|| file_name(path)), icon(path, size))
}

/// The path of a running program by the name of its exe.
pub fn running(name: &str) -> Option<String> {
    let mut entry = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
    unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut path = None;
        let mut more = Process32FirstW(all, &mut entry);
        while path.is_none() && more.is_ok() {
            let length = entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(entry.szExeFile.len());
            if String::from_utf16_lossy(&entry.szExeFile[..length]).eq_ignore_ascii_case(name) {
                path = path_of(entry.th32ProcessID);
            }
            more = Process32NextW(all, &mut entry);
        }
        let _ = CloseHandle(all);
        path
    }
}

/// What opens a program the way the Start menu does it.
pub fn link(id: &str) -> HSTRING {
    HSTRING::from(format!(r"shell:AppsFolder\{id}"))
}

/// The name and the icon of a program from the Start menu, by its identifier.
pub fn listed(id: &str, size: i32) -> Option<(String, Option<Image>)> {
    unsafe {
        let item: IShellItem2 = SHCreateItemFromParsingName(&link(id), None).ok()?;
        let text = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let name = text.to_string().unwrap_or_default();
        CoTaskMemFree(Some(text.0 as _));
        Some((name, picture(&item, size)))
    }
}

unsafe fn picture(item: &IShellItem2, size: i32) -> Option<Image> {
    if size <= 0 {
        return None;
    }
    unsafe {
        let factory: IShellItemImageFactory = windows::core::Interface::cast(item).ok()?;
        let bitmap = factory.GetImage(SIZE { cx: size, cy: size }, SIIGBF_ICONONLY).ok()?;
        let mut pixels = vec![[0u8; 4]; (size * size) as usize];
        let mut info = header(size);
        let dc = CreateCompatibleDC(None);
        let to = Some(pixels.as_mut_ptr() as *mut c_void);
        let lines = GetDIBits(dc, bitmap, 0, size as u32, to, &mut info, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bitmap.into());
        (lines == size).then_some(Image { width: size as usize, height: size as usize, pixels })
    }
}

/// The window of a program that is already running: the one that tells about `title`, or else the last one used.
/// A browser may have many windows.
pub fn window(path: &str, title: &str) -> Option<HWND> {
    let mut all: Vec<(HWND, String)> = Vec::new();
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut all as _)) };
    all.retain(|(window, _)| {
        let mut process = 0;
        unsafe { GetWindowThreadProcessId(*window, Some(&mut process)) };
        path_of(process).is_some_and(|p| p.eq_ignore_ascii_case(path))
    });
    let told = all.iter().position(|(_, name)| !title.is_empty() && name.contains(title));
    all.get(told.unwrap_or(0)).map(|(window, _)| *window)
}

/// Windows that a person can switch to, from the top one down.
unsafe extern "system" fn collect(window: HWND, all: LPARAM) -> BOOL {
    unsafe {
        let (mut name, mut cloaked) = ([0u16; 512], 0u32);
        let length = GetWindowTextW(window, &mut name) as usize;
        let _ = DwmGetWindowAttribute(window, DWMWA_CLOAKED, &raw mut cloaked as _, 4);
        let owned = GetWindow(window, GW_OWNER).is_ok_and(|owner| !owner.is_invalid());
        let tool = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 != 0;
        if IsWindowVisible(window).as_bool() && length > 0 && cloaked == 0 && !owned && !tool {
            let all = &mut *(all.0 as *mut Vec<(HWND, String)>);
            all.push((window, String::from_utf16_lossy(&name[..length])));
        }
    }
    BOOL(1)
}

fn description(path: &str) -> Option<String> {
    let path = HSTRING::from(path);
    unsafe {
        let size = GetFileVersionInfoSizeW(&path, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&path, None, size, data.as_mut_ptr() as _).ok()?;
        let (mut at, mut length) = (std::ptr::null_mut::<c_void>(), 0);
        if !VerQueryValueW(data.as_ptr() as _, w!(r"\VarFileInfo\Translation"), &mut at, &mut length).as_bool()
            || length < 4
        {
            return None;
        }
        let [language, page] = *(at as *const [u16; 2]);
        let name = HSTRING::from(format!(r"\StringFileInfo\{language:04x}{page:04x}\FileDescription"));
        if !VerQueryValueW(data.as_ptr() as _, &name, &mut at, &mut length).as_bool() || length < 2 {
            return None;
        }
        let text = std::slice::from_raw_parts(at as *const u16, length as usize);
        let end = text.iter().position(|c| *c == 0).unwrap_or(text.len());
        Some(String::from_utf16_lossy(&text[..end]).trim().to_owned())
    }
}

fn icon(path: &str, size: i32) -> Option<Image> {
    let mut name = [0u16; 260];
    // The last one stays zero.
    path.encode_utf16().take(259).zip(&mut name).for_each(|(from, to)| *to = from);
    let mut icons = [HICON::default()];
    unsafe {
        let found = PrivateExtractIconsW(&name, 0, size, size, Some(&mut icons), None, 0);
        if found == 0 || found == u32::MAX || icons[0].is_invalid() {
            return None;
        }
        let image = draw(icons[0], size);
        let _ = DestroyIcon(icons[0]);
        image
    }
}

/// 32 bits per pixel, rows from the top down.
fn header(size: i32) -> BITMAPINFO {
    BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: size,
            biHeight: -size,
            biPlanes: 1,
            biBitCount: 32,
            ..Default::default()
        },
        ..Default::default()
    }
}

unsafe fn draw(icon: HICON, size: i32) -> Option<Image> {
    unsafe {
        let info = header(size);
        let mut bits = std::ptr::null_mut::<c_void>();
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut bits, None, 0).ok()?;
        let dc = CreateCompatibleDC(None);
        let previous = SelectObject(dc, bitmap.into());
        // Onto a transparent black bitmap it draws colors multiplied by the alpha already.
        let drawn = DrawIconEx(dc, 0, 0, icon, size, size, 0, None, DI_NORMAL);
        let _ = GdiFlush();
        let count = (size * size) as usize;
        let mut pixels = std::slice::from_raw_parts(bits as *const [u8; 4], count).to_vec();
        SelectObject(dc, previous);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bitmap.into());
        drawn.ok()?;
        // Very old icons have no alpha at all.
        if pixels.iter().all(|p| p[3] == 0) {
            pixels.iter_mut().filter(|p| **p != [0; 4]).for_each(|p| p[3] = 255);
        }
        Some(Image { width: size as usize, height: size as usize, pixels })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Looks for the windows that are open now, touches none of them.
    #[test]
    #[ignore = "asks the real windows"]
    fn live() {
        let mut all: Vec<(HWND, String)> = Vec::new();
        let _ = unsafe { EnumWindows(Some(collect), LPARAM(&raw mut all as _)) };
        for (window, title) in &all {
            let mut process = 0;
            unsafe { GetWindowThreadProcessId(*window, Some(&mut process)) };
            let Some(path) = path_of(process) else { continue };
            println!("{}: found by title {}", file_name(&path), super::window(&path, title) == Some(*window));
        }
    }
}
