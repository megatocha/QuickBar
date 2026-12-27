//! What a program calls itself and what its icon looks like.

use crate::audio::file_name;
use barkit::gfx::Image;
use std::ffi::c_void;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::UI::WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx, HICON, PrivateExtractIconsW};
use windows::core::{HSTRING, w};

pub fn look(path: &str, size: i32) -> (String, Option<Image>) {
    (description(path).filter(|name| !name.is_empty()).unwrap_or_else(|| file_name(path)), icon(path, size))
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

unsafe fn draw(icon: HICON, size: i32) -> Option<Image> {
    unsafe {
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: size,
                biHeight: -size,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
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
