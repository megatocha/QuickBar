//! Everything about the brightness: the icon on the taskbar, the sliders, the schedule and the settings of it.

use super::*;
use crate::monitors::{Monitor, Talk};
use crate::schedule::{Curve, DAY, GRID, LEVELS, Point};
use crate::tray::Zone;

// ---------------------------------------------------------------- over the icons of Windows

/// The icons of Windows are this big.
const ICON: f32 = 16.0;
/// How strong an icon of Windows is drawn again. At full strength its soft edges get too heavy.
const AGAIN: f32 = 0.85;

/// What lies over the network and sound icons.
#[derive(Clone, Copy)]
pub struct Veil {
    /// From 0 to 1: under the mouse, and pressed.
    pub hover: f32,
    pub press: f32,
    pub patches: [Option<Patch>; 2],
    /// The sound icon of Windows, in pixels.
    pub sound: Zone,
    pub speaker: Speaker,
}

/// A picture in place of an icon of Windows.
#[derive(Clone, Copy)]
pub struct Patch {
    pub sign: Sign,
    /// From 0 to 1.
    pub seen: f32,
    /// The icon under it, in pixels.
    pub icon: Zone,
    /// The taskbar on both sides of the icon.
    pub behind: [Color; 2],
}

#[derive(Clone, Copy)]
pub enum Sign {
    /// With short rays for the lower half of the brightness: from 0 to 1.
    Sun(f32),
    /// Windows shows the volume turned down to zero as pale waves, as if something could be heard.
    Silence,
}

/// The size of the sun. A ray one pixel thick needs its middle in the middle of a pixel, or it spreads over two
/// and turns gray. So with odd rays the size in pixels is odd too.
fn sharp(scale: f32) -> f32 {
    let (size, ray) = ((ICON * scale).round() as i32, scale.round() as i32);
    (size + (size + ray) % 2) as f32 / scale
}

pub fn veil(c: &mut Canvas, t: &Theme, v: Veil) {
    let scale = c.scale;
    let (w, h) = (c.width as f32 / scale, c.height as f32 / scale);
    let patches = v.patches.iter().flatten().filter(|p| p.seen > 0.0);
    for p in patches.clone() {
        // The icon of Windows can't be taken away, so the color of the taskbar covers it.
        // It lives its own life behind the blur, and soft edges hide a small difference.
        let (left, right) = (p.icon.start + 1, p.icon.end - 1);
        for (inset, share) in [(0.0, 0.35), (1.0, 0.5), (2.0, 1.0)] {
            let edge = (inset * scale).round() as i32;
            let (top, tall) = (h / 2.0 - 11.0 + edge as f32 / scale, 22.0 - 2.0 * edge as f32 / scale);
            for x in left + edge..right - edge {
                let part = (x - left) as f32 / (right - left).max(1) as f32;
                let column = Rect::new(x as f32 / scale, top, 1.0 / scale, tall);
                c.fill(column, 0.0, p.behind[0].mix(p.behind[1], part).fade(p.seen * share));
            }
        }
    }
    if v.hover > 0.0 {
        c.fill(Rect::new(0.0, 4.0, w, h - 8.0), 4.0, t.hover.mix(t.pressed, v.press).fade(v.hover));
        // The highlight lies over the icon of Windows and makes a dark one pale next to the sun: draw it again.
        if !t.dark || contrast(t) {
            let silence = v.patches[1].map_or(0.0, |p| p.seen);
            let color = t.text.fade(AGAIN * v.hover * (1.0 - silence));
            let x = (v.sound.start + v.sound.end) as f32 / 2.0 / scale;
            for (icon, share) in v.speaker.layers().into_iter().filter(|(_, share)| *share > 0.0) {
                c.text(icon, Font::icon(ICON), x, h / 2.0, Align::Center, color.fade(share));
            }
        }
    }
    for p in patches {
        let at = ((p.icon.start + p.icon.end) as f32 / 2.0 / scale, h / 2.0);
        let color = t.text.fade(p.seen);
        match p.sign {
            // From the font of Windows: next to the sound any other sun looks blurred and heavy.
            Sign::Sun(low) => switch(c, [glyph::SUN, glyph::LOW_SUN], low, Font::icon(sharp(scale)), at, color),
            Sign::Silence => switch(c, [glyph::MUTED; 2], 1.0, Font::icon(ICON), at, color),
        }
    }
}

// ---------------------------------------------------------------- sliders

/// Who is in charge of the brightness.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Charge {
    Hand,
    Schedule,
    /// By hand until this minute of the day.
    HandUntil(u32),
}

impl Charge {
    fn text(self, s: &State, lang: Lang) -> String {
        match self {
            Self::Hand => String::new(),
            Self::Schedule => lang.by_schedule.into(),
            Self::HandUntil(minute) => fill(lang.by_hand_until, [("time", &(s.tell)(minute))]),
        }
    }
}

/// The monitors that have a slider in the window, from the bottom up: the one with the window comes first, it is
/// the closest to the mouse, and the rest stand in their order on the desk.
pub(super) fn sliders(s: &State) -> Vec<usize> {
    let obeys = |i: &usize| s.monitors.get(*i).is_some_and(|m| m.state != Talk::Silent);
    let others = (0..s.monitors.len()).rev().filter(|i| *i != s.own);
    [s.own].into_iter().chain(others).filter(obeys).collect()
}

pub(super) fn slider(p: &mut Page, s: &State, i: usize, y: f32) {
    let r = Rect::new(PAD, y, INNER, SLIDER);
    let monitor: &Monitor = match s.monitors.get(i) {
        Some(monitor) if monitor.state != Talk::Silent => monitor,
        other => {
            let text = if other.is_some() { p.lang.silent } else { p.lang.no_monitors };
            p.c.fill(r, SLIDER / 2.0, off(p.t));
            p.c.text(text, SMALL, WIDTH / 2.0, y + SLIDER / 2.0, Align::Center, p.t.muted);
            return;
        }
    };
    // A single one needs no name, and there is room to tell who is in charge.
    let name = if s.monitors.len() > 1 { monitor.name(p.lang) } else { s.charge.text(s, p.lang) };
    let shown = monitor.shown.value();
    p.slider(
        r,
        Slide {
            icon: Icon::Sun(shown),
            name: &name,
            level: shown,
            muted: (monitor.state == Talk::Asking) as u8 as f32,
            accent: s.on(Flag::Accent),
            held: s.held,
            fine: s.settings.way == Way::Buttons,
            action: Action::Light(i),
            mute: Action::Sun(i),
        },
    );
}

/// Only the brightness, while the wheel turns over the sun.
pub fn glow_page(c: &mut Canvas, sheet: Sheet, s: &State) -> Vec<Hit> {
    let mut p = Page::new(c, sheet);
    let y = p.height - PAD - SLIDER;
    slider(&mut p, s, s.own, y);
    p.hits
}

// ---------------------------------------------------------------- the settings

#[derive(Clone, Copy, PartialEq)]
enum Row {
    /// Nothing answers, and that is why there are no sliders.
    Trouble,
    Schedule,
    Slider,
    Together,
    Sun,
}

fn rows(s: &State) -> Vec<Row> {
    let all = [
        (Row::Trouble, sliders(s).is_empty()),
        (Row::Schedule, true),
        (Row::Slider, true),
        (Row::Together, s.monitors.len() > 1),
        // Without the icons there is nothing to put it over.
        (Row::Sun, s.settings.tray),
    ];
    all.into_iter().filter(|(_, there)| *there).map(|(row, _)| row).collect()
}

pub fn light_height(s: &State) -> f32 {
    HEADER + rows(s).len() as f32 * STEP + PAD
}

pub fn light_page(c: &mut Canvas, sheet: Sheet, s: &State) -> Vec<Hit> {
    let (t, lang) = (sheet.theme, sheet.lang);
    let mut p = Page::new(c, sheet);
    p.header(lang.brightness);
    for (i, row) in rows(s).into_iter().enumerate() {
        let y = HEADER + (i as f32 + 0.5) * STEP;
        let whole = Rect::new(PAD, y - STEP / 2.0, INNER, STEP);
        let mut toggle = |text: &str, flag, action| {
            p.c.text(text, BODY, MARGIN, y, Align::Left, t.text);
            p.toggle(whole, y, s.on(flag), action);
        };
        match row {
            Row::Slider => toggle(lang.light_slider, Flag::Light, Action::LightSlider),
            Row::Together => toggle(lang.together, Flag::Together, Action::Together),
            Row::Sun => toggle(lang.sun, Flag::Sun, Action::SunIcon),
            Row::Trouble => {
                let text = if s.monitors.is_empty() { lang.no_monitors } else { lang.silent };
                p.c.text(text, SMALL, MARGIN, y, Align::Left, t.muted);
            }
            Row::Schedule => {
                p.button(whole, 12.0, Action::OpenSchedule);
                p.c.text(lang.schedule, BODY, MARGIN, y, Align::Left, t.text);
                p.c.text(glyph::NEXT, Font::icon(12.0), RIGHT - 6.0, y, Align::Center, t.muted);
                let state = match s.charge {
                    Charge::Hand => lang.schedule_off.to_owned(),
                    Charge::Schedule => lang.schedule_on.to_owned(),
                    until => until.text(s, lang),
                };
                p.c.text(&state, SMALL, RIGHT - 22.0, y, Align::Right, t.muted);
            }
        }
    }
    p.hits
}

// ---------------------------------------------------------------- the schedule

const CHART_CARD: Rect = Rect::new(PAD, HEADER, INNER, 172.0);
/// The area of the chart: the whole day across, from 0 to 100% up.
const CHART: Rect = Rect::new(PAD + 20.0, HEADER + 20.0, INNER - 74.0, 116.0);
pub const SCHEDULE_HEIGHT: f32 = HEADER + CHART_CARD.h + 46.0;

fn chart_x(minute: f32) -> f32 {
    CHART.x + CHART.w * minute / DAY as f32
}

fn chart_y(level: f32) -> f32 {
    CHART.y + CHART.h * (1.0 - level / 100.0)
}

/// The point of the grid under the mouse.
pub fn chart_at((x, y): (f32, f32)) -> Point {
    let minute = ((x - CHART.x) / CHART.w).clamp(0.0, 1.0) * DAY as f32;
    let level = (1.0 - (y - CHART.y) / CHART.h).clamp(0.0, 1.0) * 100.0;
    let to = |value: f32, grid: u32| (value / grid as f32).round() as u32 * grid;
    Point { minute: to(minute, GRID).min(DAY - GRID), level: to(level, LEVELS) }
}

pub fn schedule_page(c: &mut Canvas, sheet: Sheet, s: &State) -> Vec<Hit> {
    let (t, lang, pointer) = (sheet.theme, sheet.lang, sheet.pointer);
    let curve: &Curve = &s.settings.curve;
    let mut p = Page::new(c, sheet);
    p.header(lang.schedule);
    let scheduled = Kind::Schedule;
    let on = s.on(Flag::Button(scheduled));
    p.toggle(Rect::new(RIGHT - 50.0, 10.0, 58.0, 32.0), HEADER / 2.0, on, Action::Button(scheduled));
    p.card(CHART_CARD);
    p.hits.push(Hit { rect: CHART.inflate(8.0), action: Action::Chart });

    let bottom = CHART.y + CHART.h;
    for level in [100.0, 50.0, 0.0] {
        let y = p.c.snap(chart_y(level));
        p.c.fill(Rect::new(CHART.x, y, CHART.w, 1.0), 0.0, if level == 0.0 { t.faint } else { t.line });
        p.c.text(&lang.percentage(level), TINY, RIGHT, y, Align::Right, t.muted);
    }
    for hour in [0, 6, 12, 18, 24] {
        let x = chart_x(hour as f32 * 60.0);
        p.c.text(&hour.to_string(), TINY, x, bottom + 17.0, Align::Center, t.muted);
    }

    // Turned off, the curve is still there to be edited, only gray.
    let color = t.muted.mix(t.accent, on);
    let height = |x: f32| chart_y(curve.at((x - CHART.x) / CHART.w * DAY as f32));
    p.c.under(CHART, height, color.fade(0.16));
    p.c.trace(CHART, height, 2.5, color);

    let x = p.c.snap(chart_x(s.clock));
    let y = height(x);
    p.c.fill(Rect::new(x, y, 1.0, bottom - y), 0.0, t.muted.fade(0.8));

    let chosen = [pointer.hover, pointer.focus].into_iter().flatten().find_map(|a| match a {
        Action::Point(i) => Some(i),
        _ => None,
    });
    for (i, point) in curve.points().iter().enumerate() {
        let (x, y) = (chart_x(point.minute as f32), chart_y(point.level as f32));
        let dot = |r: f32| Rect::new(x - r, y - r, 2.0 * r, 2.0 * r);
        let near = if pointer.focus == Some(Action::Point(i)) { 1.0 } else { p.lit(Action::Point(i)).0 };
        let r = 5.5 + 1.5 * near;
        p.c.fill(dot(r + 2.0), r + 2.0, t.popup());
        p.c.fill(dot(r), r, color);
        p.hits.push(Hit { rect: dot(11.0), action: Action::Point(i) });
        if pointer.focus == Some(Action::Point(i)) {
            p.c.stroke(dot(r + 4.0), r + 4.0, 2.0, t.text);
        }
    }

    let y = CHART_CARD.y + CHART_CARD.h + 23.0;
    if let Some(point) = chosen.and_then(|i| curve.points().get(i)) {
        let level = lang.percentage(point.level as f32);
        let text = fill(lang.chart_point, [("time", &(s.tell)(point.minute)), ("percent", &level)]);
        p.c.text(&text, CAPTION.bold(), MARGIN, y, Align::Left, t.text);
    } else if let Charge::HandUntil(_) = s.charge {
        p.c.text(&s.charge.text(s, lang), CAPTION, MARGIN, y, Align::Left, t.muted);
        p.icon_button(glyph::RESUME, (RIGHT - 7.0, y), Action::Resume, t.text);
    } else {
        p.c.text(lang.chart_hint, CAPTION, MARGIN, y, Align::Left, t.muted);
    }
    p.hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chart_answers_with_its_own_points() {
        for point in Curve::default().points() {
            let there = (chart_x(point.minute as f32), chart_y(point.level as f32));
            assert_eq!(chart_at(there), *point);
        }
        assert_eq!(chart_at((-100.0, 1000.0)), Point { minute: 0, level: 0 });
        assert_eq!(chart_at((1000.0, -100.0)), Point { minute: DAY - GRID, level: 100 });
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
            let until = fill(lang.by_hand_until, [("time", "10:00 PM")]);
            check(&until, SMALL, INNER - SLIDER - 60.0);
            check(&until, SMALL, whole - 34.0 - gfx.width(lang.schedule, BODY));
            [lang.silent, lang.no_monitors].iter().for_each(|text| check(text, SMALL, INNER - 24.0));
            [lang.light_slider, lang.together, lang.sun].iter().for_each(|text| check(text, BODY, whole - 52.0));
            check(lang.chart_hint, CAPTION, whole);
        }
        assert!(wide.is_empty(), "{wide:#?}");
    }

    #[test]
    fn rays_of_the_sun_fall_on_whole_pixels() {
        for (scale, pixels) in [(1.0, 17.0), (1.25, 21.0), (1.5, 24.0), (2.0, 32.0), (3.0, 49.0)] {
            assert_eq!((sharp(scale) * scale).round(), pixels, "{scale}");
        }
    }
}
