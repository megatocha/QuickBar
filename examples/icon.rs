//! Builds the icon of the program from two switches.
//!   cargo run --example icon

#[path = "shared/mod.rs"]
mod shared;

use barkit::gfx::{Canvas, Color, Gfx, Rect};
use shared::save;
use windows::core::Result;

fn main() -> Result<()> {
    let gfx = Gfx::new("en")?;
    save(&badge(&gfx, 256)?, "assets", "logo");
    let mut images = Vec::new();
    for size in [16, 20, 24, 32, 40] {
        images.push((size, bitmap(&badge(&gfx, size)?)));
    }
    // As bitmaps these two would take 27 KB of the exe.
    let folder = std::env::temp_dir();
    for size in [48, 64] {
        let name = format!("quickbar-{size}");
        save(&badge(&gfx, size)?, &folder.to_string_lossy(), &name);
        let file = folder.join(name + ".png");
        images.push((size, std::fs::read(&file)?));
        std::fs::remove_file(file)?;
    }
    images.push((256, std::fs::read("assets/logo.png")?));

    let mut ico = Vec::new();
    ico.extend([0u8, 0, 1, 0]);
    ico.extend((images.len() as u16).to_le_bytes());
    let mut offset = 6 + 16 * images.len();
    for (size, data) in &images {
        ico.extend([*size as u8, *size as u8, 0, 0, 1, 0, 32, 0]); // 256 is written as 0
        ico.extend((data.len() as u32).to_le_bytes());
        ico.extend((offset as u32).to_le_bytes());
        offset += data.len();
    }
    images.iter().for_each(|(_, data)| ico.extend(data));
    std::fs::write("assets/quickbar.ico", ico)?;
    Ok(())
}

/// A dark square with two switches: one is on, the other is off.
fn badge(gfx: &Gfx, size: i32) -> Result<Canvas> {
    let mut c = Canvas::new(gfx, size, size, 1.0)?;
    let k = size as f32 / 24.0;
    c.paint(Color(0.0, 0.0, 0.0, 0.0), |c| {
        c.fill(Rect::new(0.0, 0.0, 24.0 * k, 24.0 * k), 6.0 * k, Color::hex(0x1F2328, 1.0));
        for (y, on) in [(4.6, true), (12.8, false)] {
            let track = Rect::new(4.6 * k, y * k, 14.8 * k, 6.6 * k);
            c.fill(track, 3.3 * k, if on { Color::hex(0x60CDFF, 1.0) } else { Color::hex(0xFFFFFF, 0.28) });
            let x = if on { 14.0 } else { 5.8 };
            let knob = Rect::new(x * k, (y + 1.2) * k, 4.2 * k, 4.2 * k);
            c.fill(knob, 2.1 * k, if on { Color::hex(0x1F2328, 1.0) } else { Color::hex(0xFFFFFF, 1.0) });
        }
    });
    Ok(c)
}

/// A picture inside an ico: bitmap header, rows from the bottom up and an empty mask.
fn bitmap(c: &Canvas) -> Vec<u8> {
    let size = c.width;
    let mut out = Vec::new();
    out.extend(40u32.to_le_bytes());
    out.extend(size.to_le_bytes());
    out.extend((size * 2).to_le_bytes());
    out.extend([1u8, 0, 32, 0]);
    out.extend([0u8; 24]);
    for row in c.pixels().chunks((size * 4) as usize).rev() {
        for p in row.chunks(4) {
            // In an ico the color is not multiplied by the alpha.
            let a = p[3] as u32;
            let un = |v: u8| (v as u32 * 255).checked_div(a).unwrap_or(0).min(255) as u8;
            out.extend([un(p[0]), un(p[1]), un(p[2]), p[3]]);
        }
    }
    let mask_row = (size as usize).div_ceil(32) * 4;
    out.resize(out.len() + mask_row * size as usize, 0);
    out
}
