//! Everything about the languages of the keyboard: the strip, the light over the letters on the taskbar, the settings.

use super::*;
use crate::layouts::Layout;

/// Between the edge of the strip and its tiles.
const EDGE: f32 = 8.0;
const TILE_WIDTH: f32 = 92.0;
const TILE_HEIGHT: f32 = 60.0;
const TILE_RADIUS: f32 = 12.0;
const CODE: Font = Font::text(18.0).bold();

/// The languages side by side, each of them always at the same place.
#[derive(Clone, Copy)]
pub struct Strip<'a> {
    pub layouts: &'a [Layout],
    /// Where the mark is, it may be between two tiles.
    pub mark: f32,
    /// The keys are held, and a number chooses a language.
    pub numbers: bool,
    /// How wide the strip may be.
    pub room: f32,
}

impl Strip<'_> {
    fn tile(&self) -> f32 {
        let count = self.layouts.len().max(1) as f32;
        ((self.room - 2.0 * EDGE) / count).min(TILE_WIDTH)
    }

    pub fn size(&self) -> (f32, f32) {
        (self.tile() * self.layouts.len().max(1) as f32 + 2.0 * EDGE, TILE_HEIGHT + 2.0 * EDGE)
    }
}

pub fn strip(c: &mut Canvas, sheet: Sheet, s: &Strip) -> Vec<Hit> {
    let t = sheet.theme;
    let mut p = Page::new(c, sheet);
    let wide = s.tile();
    let place = |i: f32| Rect::new(EDGE + i * wide, EDGE, wide, TILE_HEIGHT);
    let mark = place(s.mark);
    for i in 0..s.layouts.len() {
        let (r, action) = (place(i as f32), Action::Layout(i));
        if (s.mark - i as f32).abs() < 0.5 {
            p.hits.push(Hit { rect: r, action });
        } else {
            p.button(r, TILE_RADIUS, action);
        }
    }
    let words = |c: &mut Canvas, strong: Color, quiet: Color| {
        for (i, layout) in s.layouts.iter().enumerate() {
            let r = place(i as f32);
            let middle = r.x + r.w / 2.0;
            c.text(&layout.code, CODE, middle, r.y + 24.0, Align::Center, strong);
            let name = shortened(c.gfx(), &layout.name, TINY, r.w - 8.0);
            c.text(&name, TINY, middle, r.y + 44.0, Align::Center, quiet);
            if s.numbers && i < 9 {
                let number = (i + 1).to_string();
                c.text(&number, Font::small(10.0), r.x + 11.0, r.y + 11.0, Align::Center, quiet.fade(0.8));
            }
        }
    };
    words(p.c, t.text, t.muted);
    // The mark covers the letters, and on it they have another color: they change exactly at its edge.
    p.c.fill(mark, TILE_RADIUS, t.accent);
    p.c.clipped(mark, |c| words(c, t.on_accent, t.on_accent));
    p.hits
}

/// The light over the letters of the language on the taskbar. It lies on top of them, so it must not make them pale.
pub fn badge(c: &mut Canvas, t: &Theme, hover: f32, press: f32) {
    let r = Rect::new(0.0, 4.0, c.width as f32 / c.scale, c.height as f32 / c.scale - 8.0);
    if contrast(t) {
        c.stroke(r, 4.0, 1.0, t.accent.fade(hover));
    } else {
        c.fill(r, 4.0, t.text.fade((0.08 - 0.03 * press) * hover));
    }
}

// ---------------------------------------------------------------- settings

/// The two lines about the keys.
const ABOUT: f32 = 44.0;
/// The line under Caps Lock.
const UNDER: f32 = 20.0;

pub fn typing_height(s: &State) -> f32 {
    HEADER + ABOUT + (3 + s.pair.is_some() as usize) as f32 * STEP + UNDER + 6.0 + FOOTER
}

pub fn typing_page(c: &mut Canvas, sheet: Sheet, s: &State) -> Vec<Hit> {
    let (t, lang) = (sheet.theme, sheet.lang);
    let mut p = Page::new(c, sheet);
    p.header(lang.typing);
    for (i, text) in [lang.typing_press, lang.typing_hold].into_iter().enumerate() {
        p.c.text(text, CAPTION, MARGIN, HEADER + 9.0 + 18.0 * i as f32, Align::Left, t.muted);
    }
    let mut y = HEADER + ABOUT;
    let mut row = |text: &str, flag, action| {
        let middle = y + STEP / 2.0;
        p.c.text(text, BODY, MARGIN, middle, Align::Left, t.text);
        p.toggle(Rect::new(PAD, y, INNER, STEP), middle, s.on(flag), action);
        y += STEP;
        if action == Action::CapsKey {
            p.c.text(lang.caps_hint, CAPTION, MARGIN, y + 2.0, Align::Left, t.muted);
            y += UNDER;
        }
    };
    row(lang.win_space, Flag::Space, Action::SpaceKeys);
    if let Some(pair) = s.pair {
        row(pair.name(), Flag::Pair, Action::PairKeys);
    }
    row("Caps Lock", Flag::Caps, Action::CapsKey);
    row(lang.badge, Flag::Badge, Action::Badge);
    p.footer_link(lang.windows_languages, Action::WindowsLanguages);
    p.hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strip_fits_on_the_screen() {
        let layouts = |count| vec![Layout::default(); count];
        let width = |count, room| Strip { layouts: &layouts(count), mark: 0.0, numbers: true, room }.size().0;
        assert_eq!(width(2, 1900.0), 2.0 * TILE_WIDTH + 2.0 * EDGE);
        assert_eq!(width(12, 600.0), 600.0);
    }

    #[test]
    fn every_language_fits() {
        let gfx = Gfx::new("en").unwrap();
        if !gfx.has_font(BODY) {
            return;
        }
        let whole = RIGHT - MARGIN;
        let mut wide = Vec::new();
        for lang in Lang::all() {
            let mut check = |text: &str, font: Font, room: f32| {
                let width = gfx.width(text, font);
                if width > room {
                    wide.push(format!("{} {width:.0} > {room:.0}: {text}", lang.tag));
                }
            };
            [lang.typing_press, lang.typing_hold, lang.caps_hint].iter().for_each(|text| check(text, CAPTION, whole));
            [lang.win_space, lang.badge].iter().for_each(|text| check(text, BODY, whole - 52.0));
            check(lang.windows_languages, SMALL, whole);
            check(lang.typing, TITLE, 200.0);
            check(lang.typing, BODY, whole - 30.0);
        }
        assert!(wide.is_empty(), "{wide:#?}");
    }
}
