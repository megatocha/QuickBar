//! Everything about the brightness: the widget on the taskbar, the sliders, the schedule and the settings of it.

use super::*;
use crate::icons;
use crate::monitors::{Monitor, Talk};
use crate::schedule::{Curve, DAY, GRID, LEVELS, Point};
use crate::settings::Look;

// ---------------------------------------------------------------- the widget on the taskbar

const PERCENT: Font = Font::text(14.0).bold();
const SIDE: f32 = 9.0;
const APART: f32 = 7.0;
const SUN: f32 = 22.0;
const PILL: (f32, f32) = (74.0, 22.0);
/// The taskbar can be made thin in Windows 11.
const THIN: f32 = 42.0;

/// The taskbar under the widget: thickness and direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bar {
    pub thickness: f32,
    pub vertical: bool,
}

/// From what was chosen to what still fits when there is little room.
pub fn fits(look: Look, bar: Bar) -> &'static [Look] {
    match look {
        Look::Icon => &[Look::Icon],
        // A slider can't stand across a vertical taskbar.
        Look::Slider if !bar.vertical => &[Look::Slider, Look::Icon],
        _ => &[Look::Percent, Look::Icon],
    }
}

/// Length of the widget along the taskbar.
pub fn widget_length(gfx: &Gfx, lang: Lang, look: Look, bar: Bar) -> f32 {
    match look {
        Look::Icon => 2.0 * SIDE + SUN,
        Look::Slider => 2.0 * SIDE + PILL.0,
        Look::Percent if bar.vertical => 2.0 * SIDE + SUN + 4.0 + 15.0,
        // Room for two wide digits, so that the widget doesn't twitch on every percent.
        Look::Percent => 2.0 * SIDE + SUN + APART + gfx.width(&lang.percentage(88.0), PERCENT).ceil(),
    }
}

/// What the button looks like under the mouse now.
#[derive(Clone, Copy, Default)]
pub struct Press {
    pub hover: f32,
    pub down: bool,
}

/// What the widget has to show.
#[derive(Clone, Copy)]
pub struct Face {
    /// None when the monitor doesn't answer.
    pub level: Option<f32>,
    pub look: Look,
    pub accent: bool,
}

pub fn widget(c: &mut Canvas, t: &Theme, lang: Lang, face: Face, bar: Bar, press: Press) {
    let Face { level, look, accent } = face;
    let length = widget_length(c.gfx(), lang, look, bar);
    let (w, h) = if bar.vertical { (bar.thickness, length) } else { (length, bar.thickness) };
    // An almost transparent base: fully transparent pixels let clicks through.
    c.fill(Rect::new(0.0, 0.0, w, h), 0.0, Color(0.0, 0.0, 0.0, 0.005));
    let inset = if bar.thickness >= THIN { 4.0 } else { 2.0 };
    let button = match bar.vertical {
        true => Rect::new(inset, 0.0, w - 2.0 * inset, h),
        false => Rect::new(0.0, inset, w, h - 2.0 * inset),
    };
    c.fill(button, 4.0, if press.down { t.pressed } else { t.hover }.fade(press.hover));
    c.stroke(button, 4.0, 1.0, t.line.fade(press.hover * 0.8));

    let color = if level.is_some() { t.text } else { t.muted.fade(0.6) };
    let shown = level.unwrap_or(0.0);
    if look == Look::Slider {
        let r = Rect::new(SIDE, c.snap((h - PILL.1) / 2.0), PILL.0, PILL.1);
        let (filled, on_filled) = ink(t, accent);
        let radius = r.h / 2.0;
        c.fill(r, radius, t.faint.fade(0.62));
        let part = r.h + (r.w - r.h) * (shown / 100.0).clamp(0.0, 1.0);
        c.fill(Rect { w: part, ..r }, radius, if level.is_some() { filled } else { t.faint });
        return icons::sun(c, (r.x + radius, r.y + radius), r.h * 0.56, shown / 100.0, on_filled);
    }
    let sun = if bar.vertical { (w / 2.0, SIDE + SUN / 2.0) } else { (SIDE + SUN / 2.0, h / 2.0) };
    icons::sun(c, sun, SUN, shown / 100.0, color);
    if look == Look::Percent {
        let text = level.map_or("–".into(), |level| lang.percentage(level));
        match bar.vertical {
            true => c.text(&text, PERCENT, w / 2.0, SIDE + SUN + 4.0 + 7.5, Align::Center, color),
            false => c.text(&text, PERCENT, SIDE + SUN + APART, h / 2.0, Align::Left, color),
        };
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
            number: monitor.level,
            muted: (monitor.state == Talk::Asking) as u8 as f32,
            accent: s.settings.accent,
            held: s.held,
            action: Action::Light(i),
            mute: Action::Sun(i),
        },
    );
}

/// Only the brightness, over the widget.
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
    Widget,
    Look,
    Position,
    Order,
}

fn rows(s: &State) -> Vec<Row> {
    let all = [
        (Row::Trouble, sliders(s).is_empty()),
        (Row::Schedule, true),
        (Row::Slider, true),
        (Row::Together, s.monitors.len() > 1),
        (Row::Widget, true),
        (Row::Look, s.settings.widget),
        (Row::Position, s.settings.widget),
        // There is somebody to change places with.
        (Row::Order, s.settings.widget && s.moves.is_some()),
    ];
    all.into_iter().filter(|(_, there)| *there).map(|(row, _)| row).collect()
}

pub fn light_height(s: &State) -> f32 {
    HEADER + rows(s).len() as f32 * STEP + PAD
}

/// The widget changes on the taskbar right away, so there is no preview here.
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
            Row::Widget => toggle(lang.widget, Flag::Widget, Action::Widget),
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
            Row::Look => {
                p.c.text(lang.look, BODY, MARGIN, y, Align::Left, t.text);
                let names = [lang.look_percent, lang.look_icon, lang.look_slider];
                let chosen = s.settings.look;
                let looks: [_; 3] =
                    std::array::from_fn(|i| (names[i], Action::Look(Look::ALL[i]), chosen == Look::ALL[i]));
                p.segments(y, &looks);
            }
            Row::Position => {
                p.c.text(lang.position, BODY, MARGIN, y, Align::Left, t.text);
                let corner = s.settings.corner;
                let left = (lang.on_the_left, Action::Corner(true), corner);
                p.segments(y, &[left, (lang.by_the_clock, Action::Corner(false), !corner)]);
            }
            Row::Order => {
                p.c.text(lang.order, BODY, MARGIN, y, Align::Left, t.text);
                let Some(Moves { sides, vertical }) = s.moves else { continue };
                let arrows = if vertical { [glyph::UP, glyph::DOWN] } else { [glyph::BACK, glyph::RIGHT] };
                for (i, x) in [RIGHT - 48.0, RIGHT - 8.0].into_iter().enumerate() {
                    let color = if sides[i] { t.text } else { t.faint };
                    p.icon_button(arrows[i], (x, y), Action::Move(i == 1), color);
                }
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
        let r = if chosen == Some(i) { 7.0 } else { 5.5 };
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
            [lang.light_slider, lang.together, lang.widget].iter().for_each(|text| check(text, BODY, whole - 52.0));
            check(lang.chart_hint, CAPTION, whole);
            check(lang.order, BODY, whole - 80.0);
            let of = |names: &[&str]| names.iter().map(|name| segment(&gfx, name)).sum::<f32>();
            let looks = of(&[lang.look_percent, lang.look_icon, lang.look_slider]);
            check(lang.look, BODY, whole - looks - 14.0);
            check(lang.position, BODY, whole - of(&[lang.on_the_left, lang.by_the_clock]) - 14.0);
        }
        assert!(wide.is_empty(), "{wide:#?}");
    }

    #[test]
    fn widget_falls_back_to_the_icon() {
        let bar = |vertical| Bar { thickness: 48.0, vertical };
        assert_eq!(fits(Look::Slider, bar(false)), [Look::Slider, Look::Icon]);
        assert_eq!(fits(Look::Slider, bar(true)), [Look::Percent, Look::Icon]);
        assert_eq!(fits(Look::Icon, bar(false)), [Look::Icon]);
    }
}
