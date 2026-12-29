//! Everything about the languages of the keyboard: the strip, the light over the letters on the taskbar, the settings.

use super::*;
use crate::layouts::Layout;

/// Around the panel, for its shadow.
pub const AIR: f32 = 12.0;
const SHADOW: f32 = 0.022;
const CODE: Font = Font::text(13.0).bold();
/// Under a round button, for its name.
const UNDER_ROUND: f32 = 30.0;

/// Goes from the small strip to the large one.
fn between(small: f32, large: f32, grown: f32) -> f32 {
    small + (large - small) * grown
}

/// The languages side by side, each of them always at the same place. A quick press shows a small capsule with their
/// letters. It grows into round buttons with names, like the ones of the main page, for those who stay to choose.
#[derive(Clone, Copy)]
pub struct Strip<'a> {
    pub layouts: &'a [Layout],
    /// Where the mark is, it may be between two languages.
    pub mark: f32,
    /// From 0, the capsule, to 1, the round buttons.
    pub grown: f32,
    /// How wide the strip may be.
    pub room: f32,
    /// The side it stays at while it grows, from 0 to 1 in both directions.
    pub hug: (f32, f32),
}

impl Strip<'_> {
    fn cell(&self, grown: f32) -> f32 {
        let room = (self.room - 2.0 * self.edge(grown)) / self.layouts.len().max(1) as f32;
        between(50.0, CELL, grown).min(room)
    }

    /// Between the panel and what is in it.
    fn edge(&self, grown: f32) -> f32 {
        between(4.0, 10.0, grown)
    }

    fn panel_size(&self, grown: f32) -> (f32, f32) {
        let wide = self.cell(grown) * self.layouts.len().max(1) as f32 + 2.0 * self.edge(grown);
        (wide, between(40.0, 12.0 + ROUND + UNDER_ROUND, grown))
    }

    /// The size of the window, which doesn't change while the strip grows.
    pub fn size(&self) -> (f32, f32) {
        let (w, h) = self.panel_size(1.0);
        (w + 2.0 * AIR, h + 2.0 * AIR)
    }

    /// What is seen of the window now.
    pub fn panel(&self) -> Rect {
        let ((w, h), (most_w, most_h)) = (self.panel_size(self.grown), self.panel_size(1.0));
        Rect::new(AIR + (most_w - w) * self.hug.0, AIR + (most_h - h) * self.hug.1, w, h)
    }
}

pub fn strip(c: &mut Canvas, sheet: Sheet, s: &Strip) -> Vec<Hit> {
    let (t, grown) = (sheet.theme, s.grown);
    let mut p = Page::new(c, sheet);
    let panel = s.panel();
    let radius = between(20.0, 26.0, grown);
    if contrast(t) {
        p.c.fill(panel, radius, t.sheet);
        p.c.stroke(panel, radius, 1.0, t.line);
    } else {
        for i in (1..AIR as i32).step_by(2) {
            let shadow = Rect { y: panel.y + 2.0, ..panel }.inflate(i as f32 - 2.0);
            p.c.fill(shadow, radius + i as f32 - 2.0, Color::hex(0x000000, SHADOW));
        }
        // A thin edge tells it from a window of the same color.
        p.c.fill(panel.inflate(1.0), radius + 1.0, t.text.fade(0.10));
        p.c.fill(panel, radius, t.sheet);
    }
    let wide = s.cell(grown);
    let cell = |i: f32| Rect::new(panel.x + s.edge(grown) + i * wide, panel.y, wide, panel.h);
    let (w, h) = (between(wide, ROUND.min(wide), grown), between(32.0, ROUND, grown));
    let shape = |i: f32| {
        let cell = cell(i);
        Rect::new(cell.x + (wide - w) / 2.0, cell.y + between(4.0, 12.0, grown), w, h)
    };
    let round = w.min(h) / 2.0;
    let near = |i: usize| (1.0 - (s.mark - i as f32).abs()).max(0.0);
    // The mark slides along the capsule, and round buttons light up like everywhere else.
    let slides = grown < 0.5;
    for i in 0..s.layouts.len() {
        let action = Action::Layout(i);
        p.hits.push(Hit { rect: cell(i as f32), action });
        let (hover, press) = p.lit(action);
        let r = shape(i as f32).inflate(-GIVE * press);
        let on = if slides { 0.0 } else { near(i) };
        p.c.fill(r, round, off(t).fade(grown).mix(t.accent, on));
        if contrast(t) {
            p.c.stroke(r, round, 1.0, t.line.fade(grown));
            p.shine(r, round, action, 1.0 - on);
        } else {
            p.c.fill(r, round, t.text.fade((0.06 + 0.04 * press) * hover * (1.0 - on)));
        }
    }
    let codes = |c: &mut Canvas, color: &dyn Fn(usize) -> Color| {
        for (i, layout) in s.layouts.iter().enumerate() {
            let r = shape(i as f32);
            c.text(&layout.code, CODE, r.x + r.w / 2.0, r.y + r.h / 2.0, Align::Center, color(i));
        }
    };
    if slides {
        codes(p.c, &|_| t.text);
        // The mark covers the letters, and on it they have another color: they change exactly at its edge.
        let mark = shape(s.mark);
        p.c.fill(mark, round, t.accent);
        p.c.clipped(mark, |c| codes(c, &|_| t.on_accent));
    } else {
        codes(p.c, &|i| t.text.mix(t.on_accent, near(i)));
    }
    // The names come when there is room for them.
    let seen = (grown * 4.0 - 3.0).max(0.0);
    if seen > 0.0 {
        for (i, layout) in s.layouts.iter().enumerate() {
            let r = shape(i as f32);
            let name = shortened(p.c.gfx(), &layout.name, TINY, wide - 6.0);
            let color = t.muted.mix(t.text, near(i)).fade(seen);
            p.c.text(&name, TINY, r.x + r.w / 2.0, r.y + r.h + 12.0, Align::Center, color);
        }
    }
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
        let width = |count, grown| {
            let layouts = layouts(count);
            Strip { layouts: &layouts, mark: 0.0, grown, room: 600.0, hug: (0.5, 1.0) }.panel().w
        };
        assert_eq!((width(4, 0.0), width(4, 1.0)), (208.0, 4.0 * CELL + 20.0));
        assert!(width(20, 0.0) <= 600.1 && width(20, 1.0) <= 600.1);
    }

    #[test]
    fn a_strip_grows_away_from_the_taskbar() {
        let layouts = vec![Layout::default(); 4];
        let panel = |grown| Strip { layouts: &layouts, mark: 0.0, grown, room: 900.0, hug: (0.5, 1.0) }.panel();
        let (small, large) = (panel(0.0), panel(1.0));
        assert_eq!(small.y + small.h, large.y + large.h);
        assert_eq!(small.x + small.w / 2.0, large.x + large.w / 2.0);
        assert!(small.w < large.w && small.h < large.h);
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
