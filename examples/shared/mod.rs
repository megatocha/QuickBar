//! What several examples need: pictures.
#![allow(dead_code)]

use barkit::gfx::Canvas;
use std::path::Path;
use windows::Win32::Foundation::GENERIC_WRITE;
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::core::Result;

/// A 32-bit picture, BGRA with premultiplied alpha, rows from the top down.
pub struct Picture {
    pub width: usize,
    pub height: usize,
    pub pixels: Vec<[u8; 4]>,
}

impl From<&Canvas> for Picture {
    fn from(c: &Canvas) -> Self {
        let pixels = c.pixels().as_chunks::<4>().0.to_vec();
        Self { width: c.width as usize, height: c.height as usize, pixels }
    }
}

impl Picture {
    /// Puts another picture on top.
    pub fn place(&mut self, other: &Picture, left: usize, top: usize) {
        for (y, row) in other.pixels.chunks(other.width).enumerate() {
            for (x, over) in row.iter().enumerate() {
                let under = &mut self.pixels[(top + y) * self.width + left + x];
                let rest = 255 - over[3] as u32;
                *under = std::array::from_fn(|i| (over[i] as u32 + (under[i] as u32 * rest + 127) / 255) as u8);
            }
        }
    }

    /// Keeps only what the mask covers.
    pub fn cut_out(&mut self, mask: &Canvas) {
        for (pixel, mask) in self.pixels.iter_mut().zip(mask.pixels().as_chunks::<4>().0) {
            *pixel = pixel.map(|v| ((v as u32 * mask[3] as u32 + 127) / 255) as u8);
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let plain = |p: &[u8; 4]| {
            let a = p[3] as u32;
            let v = |v: u8| ((v as u32 * 255 + a / 2).checked_div(a).unwrap_or(0)).min(255) as u8;
            [v(p[0]), v(p[1]), v(p[2]), p[3]]
        };
        let bytes: Vec<u8> = self.pixels.iter().flat_map(plain).collect();
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder)?;
        }
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let stream = wic.CreateStream()?;
            stream.InitializeFromFilename(&windows::core::HSTRING::from(path), GENERIC_WRITE.0)?;
            let encoder = wic.CreateEncoder(&GUID_ContainerFormatPng, std::ptr::null())?;
            encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let mut frame = None;
            encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
            let frame: IWICBitmapFrameEncode = frame.unwrap();
            frame.Initialize(None)?;
            frame.SetSize(self.width as u32, self.height as u32)?;
            frame.SetPixelFormat(&mut GUID_WICPixelFormat32bppBGRA.clone())?;
            frame.WritePixels(self.height as u32, self.width as u32 * 4, &bytes)?;
            frame.Commit()?;
            encoder.Commit()?;
        }
        std::fs::write(path, plain_colors(&std::fs::read(path)?))?;
        Ok(())
    }
}

/// Windows writes a gamma into every PNG, and browsers then change the colors by one step: a picture stops
/// matching the page behind it. This leaves only the pixels.
fn plain_colors(png: &[u8]) -> Vec<u8> {
    let (mut out, mut rest) = (png[..8].to_vec(), &png[8..]);
    while let Some((size, _)) = rest.split_first_chunk::<4>() {
        let (chunk, tail) = rest.split_at(12 + u32::from_be_bytes(*size) as usize);
        if !matches!(&chunk[4..8], b"gAMA" | b"cHRM" | b"sRGB" | b"pHYs") {
            out.extend(chunk);
        }
        rest = tail;
    }
    out
}

pub fn save(c: &Canvas, folder: &str, name: &str) {
    Picture::from(c).save(&Path::new(folder).join(format!("{name}.png"))).unwrap();
}
