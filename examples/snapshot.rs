//! Draws every state of the interface into files, to check the design without live windows.
//!   cargo run --example snapshot -- <folder> [language]
//!   cargo run --example snapshot -- docs readme          pictures for README files

#[path = "shared/mod.rs"]
mod shared;

use barkit::gfx::{Align, Canvas, Color, Font, Gfx, Image, Rect};
use barkit::theme::Theme;
use barkit::update::News;
use quickbar::audio::{self, App, Device as Output, Form, Sound, Volume};
use quickbar::battery::Battery;
use quickbar::bluetooth::{self, Bluetooth, Device, Kind as DeviceKind, Link};
use quickbar::keys::Pair;
use quickbar::lang::Lang;
use quickbar::layouts::Layout;
use quickbar::media::{Cover, Other, Program, Repeat, Track};
use quickbar::monitors::Monitors;
use quickbar::network::{Network, Reach};
use quickbar::screens::{Dial, Screen};
use quickbar::settings::{Kind, Settings};
use quickbar::tray::Zone;
use quickbar::ui::{
    self, Action, Change, Charge, Desk, Flag, Held, Hit, Knob, Patch, Picker, Pointer, Sheet, Side, Sign, Speaker,
    State, Strip, Veil,
};
use shared::{Picture, save};
use std::path::Path;
use std::sync::Arc;

const SCALE: f32 = 2.0;
const FOUR: [(&str, &str); 4] = [("ENG", "English"), ("DEU", "Deutsch"), ("УКР", "Українська"), ("РУС", "Русский")];

fn cover() -> Cover {
    let sizes = ui::cover_pixels(SCALE);
    Cover::new(hills(sizes.small), hills(sizes.large), sizes.back)
}

fn output(name: &str, form: Form) -> Output {
    Output { id: name.into(), name: name.into(), form, look: audio::look(form, name) }
}

/// Something that looks like a cover: a sun over the hills.
fn hills(size: u32) -> Image {
    let n = size as usize;
    let mix = |a: [f32; 3], b: [f32; 3], t: f32| std::array::from_fn::<f32, 3, _>(|i| a[i] + (b[i] - a[i]) * t);
    let mut pixels = Vec::with_capacity(n * n);
    for y in 0..n {
        for x in 0..n {
            let (u, v) = ((x as f32 + 0.5) / n as f32, (y as f32 + 0.5) / n as f32);
            let mut color = mix([72.0, 40.0, 120.0], [245.0, 120.0, 90.0], v * 1.3);
            let sun = ((u - 0.62).powi(2) + (v - 0.42).powi(2)).sqrt();
            color = mix(color, [255.0, 214.0, 140.0], ((0.2 - sun) * n as f32).clamp(0.0, 1.0));
            for (level, wave, phase, hill) in
                [(0.62, 0.07, 1.0, [150.0, 60.0, 110.0]), (0.78, 0.06, 3.4, [60.0, 28.0, 78.0])]
            {
                let top = level + wave * (u * 7.0 + phase).sin();
                color = mix(color, hill, ((v - top) * n as f32).clamp(0.0, 1.0));
            }
            let [r, g, b] = color.map(|c| c.clamp(0.0, 255.0) as u8);
            pixels.push([b, g, r, 255]);
        }
    }
    Image { width: n, height: n, pixels }
}

/// An icon of a program: a square with round corners.
fn icon(gfx: &Gfx, color: u32, size: i32) -> Option<Image> {
    let mut c = Canvas::new(gfx, size, size, 1.0).ok()?;
    let side = size as f32;
    c.paint(Color(0.0, 0.0, 0.0, 0.0), |c| {
        c.fill(Rect::new(0.0, 0.0, side, side), side * 0.25, Color::hex(color, 1.0));
        c.fill(Rect::new(side * 0.3, side * 0.3, side * 0.4, side * 0.4), side * 0.2, Color::hex(0xFFFFFF, 1.0));
    });
    let pixels = c.pixels().as_chunks::<4>().0.to_vec();
    Some(Image { width: size as usize, height: size as usize, pixels })
}

/// A program that plays, with the same name as in the mixer.
fn program(gfx: &Gfx, name: &str, color: u32) -> Arc<Program> {
    let icon = icon(gfx, color, ui::cover_pixels(SCALE).icon);
    Arc::new(Program { id: name.into(), name: name.into(), icon, listed: true })
}

/// Monitors with these levels, from left to right. One without a level doesn't answer.
fn monitors(all: &[(&str, Option<f32>)]) -> Monitors {
    let mut monitors = Monitors::default();
    let screen = |(i, (name, _)): (usize, &(&str, Option<f32>))| Screen {
        token: i as u32,
        id: format!("{i}"),
        name: (*name).into(),
        built_in: false,
        monitor: i as isize,
        dial: Dial::default(),
    };
    monitors.replace(all.iter().enumerate().map(screen).collect(), false, |_| None);
    for (i, (_, level)) in all.iter().enumerate() {
        monitors.answered(i as u32, *level, None);
    }
    monitors
}

/// What there is on an imaginary computer.
struct World {
    settings: Settings,
    sound: Sound,
    track: Option<Track>,
    position: f64,
    network: Network,
    bluetooth: Bluetooth,
    battery: Option<Battery>,
    monitors: Monitors,
    charge: Charge,
    room: f32,
    flags: [f32; Flag::COUNT],
}

impl World {
    fn new(gfx: &Gfx) -> Self {
        let app = |name: &str, level, muted, color| App {
            path: name.into(),
            name: name.into(),
            volume: Volume { level, muted },
            icon: icon(gfx, color, ui::icon_pixels(SCALE)),
        };
        let paired = |name: &str, class, link, battery| Device {
            address: 0,
            name: name.into(),
            kind: DeviceKind::of(class),
            look: bluetooth::look(class, name),
            link,
            battery,
        };
        let mut flags = [0.0; Flag::COUNT];
        for on in [
            Flag::Bluetooth,
            Flag::Network,
            Flag::Playing,
            Flag::Player,
            Flag::Captions,
            Flag::Keys,
            Flag::Tray,
            Flag::Update,
            Flag::Button(Kind::Night),
            Flag::Light,
            Flag::Sun,
            Flag::Louder,
            Flag::Shuffle,
            Flag::Space,
            Flag::Pair,
            Flag::Badge,
        ] {
            flags[on.index()] = 1.0;
        }
        Self {
            settings: Settings::default(),
            sound: Sound {
                outputs: vec![
                    output("Galaxy Buds2 Pro", Form::Headphones),
                    output("Speakers", Form::Speakers),
                    output("DELL U2723QE", Form::Screen),
                ],
                inputs: vec![
                    output("Podcast Microphone", Form::Microphone),
                    output("Galaxy Buds2 Pro", Form::Microphone),
                ],
                output: Some(0),
                input: Some(0),
                volume: Some(Volume { level: 64.0, muted: false }),
                microphone: Some(Volume { level: 80.0, muted: false }),
                apps: vec![
                    app("Browser", 100.0, false, 0x3A7BD5),
                    app("Music", 72.0, false, 0xD5533A),
                    app("Messenger", 40.0, true, 0x3AB57B),
                    App { volume: Volume { level: 8.0, muted: false }, ..App::default() },
                ],
            },
            track: Some(Track {
                program: program(gfx, "Music", 0xD5533A),
                title: "Evening Hills".into(),
                artist: "The Quiet Coast".into(),
                album: "Long Way Home".into(),
                number: Some((3, 11)),
                genre: "Indie".into(),
                cover: Some(Arc::new(cover())),
                playing: true,
                previous: true,
                next: true,
                shuffle: Some(true),
                repeat: Some(Repeat::Off),
                length: Some(214.0),
                seekable: true,
                others: vec![Other {
                    program: program(gfx, "Browser", 0x3A7BD5),
                    title: "How Mountains Grow".into(),
                    artist: "Field Notes".into(),
                    playing: false,
                }],
                ..Track::default()
            }),
            position: 83.0,
            network: Network {
                name: "Home".into(),
                reach: Reach::Internet,
                bars: Some(5),
                wifi: Some(true),
                hotspot: Some(false),
            },
            bluetooth: Bluetooth {
                on: Some(true),
                devices: vec![
                    paired("Galaxy Buds2 Pro", 0x240404, Link::On, Some(82)),
                    paired("Keyboard K3", 0x000540, Link::On, None),
                    paired("Xbox Controller", 0x000508, Link::Off, None),
                    paired("JBL Flip 6", 0x240414, Link::Busy, None),
                ],
            },
            battery: Some(Battery { percent: 76, plugged: false, saver: false }),
            monitors: monitors(&[("DELL U2723QE", Some(72.0))]),
            charge: Charge::Hand,
            room: ui::MOST,
            flags,
        }
    }

    fn state(&self) -> State<'_> {
        State {
            settings: &self.settings,
            sound: &self.sound,
            track: self.track.as_ref(),
            change: None,
            position: self.position,
            updates: true,
            news: None,
            network: &self.network,
            bluetooth: &self.bluetooth,
            battery: self.battery,
            level: self.sound.volume.map_or(0.0, |v| v.level),
            microphone: self.sound.microphone.map_or(0.0, |v| v.level),
            apps: &[],
            pickers: [Picker::CLOSED; 2],
            monitors: self.monitors.list(),
            own: 0,
            charge: self.charge,
            clock: 15.4 * 60.0,
            tell: |minute| format!("{}:{:02}", minute / 60, minute % 60),
            pair: Some(Pair::AltShift),
            room: self.room,
            on: &self.flags,
            held: Held::default(),
            carried: None,
            desk: None,
        }
    }
}

/// The icons of Windows with what lies over them.
fn veil(gfx: &Gfx, theme: &Theme, blur: u32, (hover, sun, silence): (f32, f32, f32)) -> Canvas {
    let size = |v: f32| (v * SCALE) as i32;
    let mut c = Canvas::new(gfx, size(60.0), size(48.0), SCALE).unwrap();
    c.paint(Color::hex(blur, 1.0), |c| {
        // On the real taskbar the compositor takes them away.
        for (glyph, x, gone) in [("\u{E839}", 16.0, sun), ("\u{E995}", 44.0, silence)] {
            c.text(glyph, Font::icon(16.0), x, 24.0, Align::Center, theme.text.fade(1.0 - gone));
        }
        let zone = |from, to| Zone { start: size(from), end: size(to) };
        let patches = [
            Some(Patch { sign: Sign::Sun(0.0), seen: sun, icon: zone(4.0, 28.0) }),
            Some(Patch { sign: Sign::Silence, seen: silence, icon: zone(32.0, 56.0) }),
        ];
        let speaker = Speaker::new(&std::array::from_fn(|i| {
            [Flag::Louder, Flag::Loudest].iter().any(|flag| flag.index() == i) as u8 as f32
        }));
        ui::veil(c, theme, Veil { hover, press: 0.0, patches, sound: zone(32.0, 56.0), speaker });
    });
    c
}

/// The languages of the keyboard, with the mark at `mark`.
fn strip(gfx: &Gfx, theme: &Theme, back: Color, all: &[Layout], look: (f32, f32, Pointer)) -> Canvas {
    let (mark, grown, pointer) = look;
    let strip = Strip { layouts: all, mark, grown, room: 900.0, hug: (0.5, 1.0) };
    let (theme, (w, h)) = (theme.solid(), strip.size());
    let mut c = Canvas::new(gfx, (w * SCALE) as i32, (h * SCALE) as i32, SCALE).unwrap();
    let sheet = Sheet { theme: &theme, lang: Lang::ENGLISH, pointer, glow: &[], height: h, scroll: 0.0 };
    c.paint(back, |c| drop(ui::strip(c, sheet, &strip)));
    c
}

fn layouts(all: &[(&str, &str)]) -> Vec<Layout> {
    all.iter().map(|(code, name)| Layout { handle: 0, code: (*code).into(), name: (*name).into() }).collect()
}

/// The letters of Windows on the taskbar with the light over them.
fn badge(gfx: &Gfx, theme: &Theme, blur: u32, hover: f32) -> Canvas {
    let size = |v: f32| (v * SCALE) as i32;
    let mut c = Canvas::new(gfx, size(44.0), size(48.0), SCALE).unwrap();
    c.paint(Color::hex(blur, 1.0), |c| {
        c.text("ENG", Font::small(12.0), 22.0, 24.0, Align::Center, theme.text);
        ui::badge(c, theme, hover, 0.0);
    });
    c
}

type Draw<'a> = &'a dyn Fn(&mut Canvas, Sheet) -> Vec<Hit>;

fn page(gfx: &Gfx, theme: &Theme, blur: u32, lang: Lang, height: f32, pointer: Pointer, draw: Draw) -> Canvas {
    // The color on the screen once the sheet lies on the blurred background.
    let sheet = theme.sheet;
    let back = Color::hex(blur, 1.0).mix(Color(sheet.0, sheet.1, sheet.2, 1.0), sheet.3);
    let size = |v: f32| (v * SCALE).round() as i32;
    let height = height.min(ui::MOST);
    let mut c = Canvas::new(gfx, size(ui::WIDTH), size(height), SCALE).unwrap();
    c.paint(back, |c| drop(draw(c, Sheet { theme, lang, pointer, glow: &[], height, scroll: 0.0 })));
    c
}

fn main() -> windows::core::Result<()> {
    let dir = std::env::args().nth(1).unwrap_or(".".into());
    if std::env::args().nth(2).as_deref() == Some("readme") {
        return ["en", "ru"].into_iter().try_for_each(|tag| readme(&dir, Lang::find(tag).unwrap()));
    }
    let lang = std::env::args().nth(2).map_or(Lang::ENGLISH, |tag| Lang::find(&tag).expect("a language from src/lang"));
    let gfx = Gfx::new(lang.tag)?;
    let contrast = Theme::contrast(
        Color::hex(0x000000, 1.0),
        Color::hex(0xFFFFFF, 1.0),
        Color::hex(0x1AEBFF, 1.0),
        Color::hex(0x000000, 1.0),
        Color::hex(0xFFFF00, 1.0),
    );
    let whole = World::new(&gfx);
    let with = |change: &dyn Fn(&mut World)| {
        let mut world = World::new(&gfx);
        change(&mut world);
        world
    };
    let bare = with(&|w| {
        w.track = None;
        w.settings.captions = false;
        w.flags = [0.0; Flag::COUNT];
        w.flags[Flag::Accent.index()] = 1.0;
        w.flags[Flag::Muted.index()] = 1.0;
        w.network = Network::default();
        w.battery = Some(Battery { percent: 4, plugged: false, saver: true });
        w.bluetooth.on = Some(false);
        w.sound.volume = Some(Volume { level: 0.0, muted: false });
    });
    let full = with(&|w| {
        w.settings.microphone = true;
        w.settings.buttons = Kind::ALL.to_vec();
        w.monitors = monitors(&[("DELL U2723QE", Some(72.0)), ("LG ULTRAGEAR", Some(40.0)), ("HP 24es", Some(5.0))]);
        w.charge = Charge::HandUntil(18 * 60);
        w.battery = Some(Battery { percent: 100, plugged: true, saver: false });
        w.sound.outputs[0].name = "Speakers with a very long name (High Definition Audio)".into();
        w.flags = [1.0; Flag::COUNT];
        w.flags[Flag::Accent.index()] = 0.0;
        w.flags[Flag::Playing.index()] = 0.0;
        w.sound.volume = Some(Volume { level: 100.0, muted: true });
        w.network = Network { name: "Ethernet 2".into(), reach: Reach::Local, bars: None, wifi: None, hotspot: None };
        let track = w.track.as_mut().unwrap();
        track.title = "A very long name of a track that nobody has enough room for".into();
        (track.cover, track.length, track.playing) = (None, None, false);
        (track.shuffle, track.repeat, track.next) = (None, Some(Repeat::One), false);
    });
    let small = with(&|w| {
        w.monitors = monitors(&[("DELL U2723QE", Some(72.0)), ("LG ULTRAGEAR", Some(40.0))]);
        w.room = 420.0;
        w.settings.microphone = true;
    });
    let few = with(&|w| {
        w.monitors = monitors(&[("DELL U2723QE", None)]);
        w.settings.tray = false;
        w.battery = None;
        w.network.bars = Some(3);
        w.flags[Flag::Tray.index()] = 0.0;
        w.settings.buttons = vec![Kind::Dark, Kind::Capture, Kind::Awake];
        w.sound.volume = None;
        w.bluetooth = Bluetooth::default();
        // A long video in a browser.
        let track = w.track.as_mut().unwrap();
        track.program = program(&gfx, "Browser", 0x3A7BD5);
        (track.artist, track.album, track.genre) = (String::new(), String::new(), String::new());
        (track.video, track.length, track.number) = (true, Some(5025.0), None);
        (track.speed, track.paced, track.previous) = (Some(1.5), true, false);
        track.others.clear();
    });

    // Headphones that differ: wide and narrow, with stems and with a headband, and ones that nobody knows.
    let models = with(&|w| {
        let names = ["Galaxy Buds2 Pro #3", "Galaxy Buds4 Pro", "AirPods Pro", "AirPods Max", "WH-1000XM5", "Realtek"];
        w.sound.outputs = names.map(|n| output(n, Form::Headphones)).into();
        w.sound.outputs.push(output("Speakers", Form::Speakers));
    });

    for (suffix, theme, blur) in [
        ("light", Theme::new(false, None), 0xE0E0E0),
        ("dark", Theme::new(true, None), 0x2C2C2C),
        ("contrast", contrast, 0x000000),
    ] {
        let none = Pointer::default();
        let draw = |height, pointer, f: Draw| page(&gfx, &theme, blur, lang, height, pointer, f);
        let mut all: Vec<(String, Canvas)> = Vec::new();
        for (name, world) in [("main", &whole), ("bare", &bare), ("full", &full), ("few", &few), ("small", &small)] {
            let s = world.state();
            all.push((name.into(), draw(ui::main_height(&s), none, &|c, sheet| ui::main_page(c, sheet, &s))));
        }
        for (name, world) in [("light", &whole), ("light-full", &full), ("light-few", &few)] {
            let s = world.state();
            all.push((name.into(), draw(ui::light_height(&s), none, &|c, sheet| ui::light_page(c, sheet, &s))));
        }
        for (name, world, hover) in [
            ("schedule", &whole, None),
            ("schedule-on", &full, None),
            ("schedule-point", &full, Some(Action::Point(1))),
        ] {
            let (s, pointer) = (world.state(), Pointer { hover, ..none });
            all.push((name.into(), draw(ui::SCHEDULE_HEIGHT, pointer, &|c, sheet| ui::schedule_page(c, sheet, &s))));
        }
        for (name, world, hover) in
            [("player", &whole, None), ("player-full", &full, None), ("player-few", &few, Some(Action::Seek))]
        {
            let (s, pointer) = (world.state(), Pointer { hover, ..none });
            let height = ui::player_page_height(&s);
            all.push((name.into(), draw(height, pointer, &|c, sheet| ui::player_page(c, sheet, &s))));
        }
        // Another player is chosen: the window is on its way from a card with fewer lines.
        let (s, before) = (
            whole.state(),
            whole.track.clone().map(|t| Track { album: "".into(), genre: "".into(), number: None, ..t }),
        );
        let before = before.map(|t| Track { title: "Morning News".into(), ..t });
        let change = State { change: Some(Change { before: before.as_ref(), done: 0.8, same: false }), ..s };
        let height = ui::player_page_height(&s) - 10.0;
        all.push(("player-change".into(), draw(height, none, &|c, sheet| ui::player_page(c, sheet, &change))));
        let s = State { charge: Charge::Schedule, ..whole.state() };
        all.push(("glow".into(), draw(ui::PEEK, none, &|c, sheet| ui::glow_page(c, sheet, &s))));
        for (name, look) in [
            ("icons", (0.0, 1.0, 0.0)),
            ("icons-hover", (1.0, 1.0, 0.0)),
            ("icons-silent", (0.0, 1.0, 1.0)),
            ("icons-offline", (0.0, 0.0, 0.0)),
        ] {
            all.push((name.into(), veil(&gfx, &theme, blur, look)));
        }
        let s = whole.state();
        all.push(("peek".into(), draw(ui::PEEK, none, &|c, sheet| ui::peek_page(c, sheet, &s))));
        let held = State {
            held: Held { action: Some(Action::Level), grip: 1.0, pull: 0.8, ..Held::default() },
            level: 100.0,
            ..s
        };
        all.push(("pulled".into(), draw(ui::PEEK, none, &|c, sheet| ui::peek_page(c, sheet, &held))));
        for (level, from, seen) in [
            (64.0, 49.0, 1.0),
            (64.0, 49.0, 0.5),
            (77.0, 61.0, 1.0),
            (99.0, 76.0, 1.0),
            (4.0, 0.0, 1.0),
            (1.0, 0.0, 1.0),
            (100.0, 76.0, 1.0),
        ] {
            let window = (from, from + 24.0);
            let held =
                Held { action: Some(Action::Level), grip: 1.0, loupe: seen, exact: level, window, ..Held::default() };
            let loupe = State { held, level, ..s };
            let page = draw(ui::PEEK, none, &|c, sheet| ui::peek_page(c, sheet, &loupe));
            all.push((format!("loupe-{level}-{seen}"), page));
        }
        for level in [64.0, 98.0] {
            let settings = Settings { fine: true, ..whole.settings.clone() };
            let fine = State { settings: &settings, level, ..s };
            let over = Pointer { hover: Some(Action::Finer(Knob::Level, true)), ..none };
            let page = draw(ui::PEEK, over, &|c, sheet| ui::peek_page(c, sheet, &fine));
            all.push((format!("fine-{level}"), page));
        }
        let focus = Pointer { hover: Some(Action::Networks), pressed: false, focus: Some(Action::Mute) };
        all.push(("focus".into(), draw(ui::main_height(&s), focus, &|c, sheet| ui::main_page(c, sheet, &s))));
        // The track in the middle of a change, with a button pressed.
        let before = full.track.as_ref();
        let change = State { change: Some(Change { before, done: 0.4, same: false }), ..s };
        let press = Pointer { hover: Some(Action::Button(Kind::Night)), pressed: true, focus: None };
        all.push(("change".into(), draw(ui::main_height(&s), press, &|c, sheet| ui::main_page(c, sheet, &change))));
        all.push(("sound".into(), draw(ui::sound_height(&s), none, &|c, sheet| ui::sound_page(c, sheet, &s))));
        // The lists of devices: open, on the way there, and closing with another device chosen.
        let half = |open| Picker { seen: 0.5, open, ..Picker::CLOSED };
        let chosen = Picker { before: Some(0), mark: 0.7, ..half(false) };
        for (name, output, pickers, hover) in [
            ("sound-over", 1, [Picker::CLOSED; 2], Some(Action::Unfold(Side::Output))),
            ("sound-open", 1, [Picker::OPEN, Picker::CLOSED], Some(Action::Output(2))),
            ("sound-half", 1, [half(true), Picker::CLOSED], None),
            ("sound-chosen", 2, [chosen, Picker::CLOSED], None),
            ("sound-input", 0, [Picker::CLOSED, Picker::OPEN], None),
        ] {
            let sound = Sound { output: Some(output), ..whole.sound.clone() };
            let (s, pointer) = (State { sound: &sound, pickers, ..s }, Pointer { hover, focus: hover, ..none });
            all.push((name.into(), draw(ui::sound_height(&s), pointer, &|c, sheet| ui::sound_page(c, sheet, &s))));
        }
        let known = State { sound: &models.sound, pickers: [Picker::OPEN, Picker::CLOSED], ..s };
        all.push(("models".into(), draw(ui::sound_height(&known), none, &|c, sheet| ui::sound_page(c, sheet, &known))));
        all.push(("devices".into(), draw(ui::devices_height(&s), none, &|c, sheet| ui::devices_page(c, sheet, &s))));
        all.push(("settings".into(), draw(ui::SETTINGS_HEIGHT, none, &|c, sheet| ui::settings_page(c, sheet, &s))));
        // A version that could not be installed, on a screen that is too low for the page.
        let newer = State { news: Some(&News::Available("99.0.0".into())), ..s };
        all.push(("settings-low".into(), draw(300.0, none, &|c, sheet| ui::settings_page(c, sheet, &newer))));
        for (name, news) in
            [("looking", News::Looking), ("latest", News::Latest), ("silent", News::Failed), ("ready", News::Installed)]
        {
            let told = State { news: Some(&news), ..s };
            let page = draw(ui::SETTINGS_HEIGHT, none, &|c, sheet| ui::settings_page(c, sheet, &told));
            all.push((format!("settings-{name}"), page));
        }
        // The mark on its way to the other option.
        let mut flags = whole.flags;
        flags[Flag::Accent.index()] = 0.5;
        let half = State { on: &flags, ..s };
        let page = draw(ui::sliders_height(), none, &|c, sheet| ui::sliders_page(c, sheet, &half));
        all.push(("sliders-half".into(), page));
        all.push(("sliders".into(), draw(ui::sliders_height(), none, &|c, sheet| ui::sliders_page(c, sheet, &s))));
        all.push(("window".into(), draw(ui::window_height(), none, &|c, sheet| ui::window_page(c, sheet, &s))));
        all.push(("system".into(), draw(ui::system_height(true), none, &|c, sheet| ui::system_page(c, sheet, &s))));
        let height = ui::buttons_page_height(s.settings);
        let carried = State { carried: Some((Kind::Night, (190.0, 118.0))), ..s };
        all.push(("buttons".into(), draw(height, none, &|c, sheet| ui::buttons_page(c, sheet, &carried))));
        // A button leaves the window, and the rest take its place.
        let mut less = whole.settings.clone();
        less.switch(less.buttons[1]);
        let from = Desk::new(s.settings);
        let moving = State { settings: &less, desk: Some((&from, 0.5)), ..s };
        let height = ui::buttons_page_height(&less);
        all.push(("buttons-half".into(), draw(height, none, &|c, sheet| ui::buttons_page(c, sheet, &moving))));
        all.push((
            "languages".into(),
            draw(ui::languages_height(), none, &|c, sheet| ui::languages_page(c, sheet, &s)),
        ));
        all.push(("typing".into(), draw(ui::typing_height(&s), none, &|c, sheet| ui::typing_page(c, sheet, &s))));
        let twins = [("ENG", "United States-International"), ("ENG", "United Kingdom"), ("日本語", "日本語")];
        let over = Pointer { hover: Some(Action::Layout(1)), ..none };
        for (name, all_of_them, look) in [
            ("strip-small", &FOUR[..], (3.0, 0.0, none)),
            ("strip-small-half", &FOUR, (0.4, 0.0, none)),
            ("strip-growing", &FOUR, (1.0, 0.8, none)),
            ("strip", &FOUR, (3.0, 1.0, none)),
            ("strip-half", &FOUR, (0.4, 1.0, none)),
            ("strip-mouse", &FOUR, (3.0, 1.0, over)),
            ("strip-twins", &twins, (0.0, 1.0, none)),
        ] {
            all.push((name.into(), strip(&gfx, &theme, Color::hex(blur, 1.0), &layouts(all_of_them), look)));
        }
        for (name, hover) in [("badge", 0.0), ("badge-hover", 1.0)] {
            all.push((name.into(), badge(&gfx, &theme, blur, hover)));
        }
        all.iter().for_each(|(name, c)| save(c, &dir, &format!("{name}-{suffix}")));

        // All of them on one sheet, to look at once.
        let (gap, columns) = (24, 6);
        let width = (ui::WIDTH * SCALE) as usize + gap;
        let mut tops = vec![gap; columns];
        let places: Vec<_> = all
            .iter()
            .map(|(_, c)| {
                let column = (0..columns).min_by_key(|i| tops[*i]).unwrap();
                let place = (gap + column * width, tops[column]);
                tops[column] += c.height as usize + gap;
                place
            })
            .collect();
        let back = if theme.dark { [0x10, 0x10, 0x10, 255] } else { [0xB8, 0xB0, 0xA8, 255] };
        let (w, h) = (gap + columns * width, *tops.iter().max().unwrap());
        let mut sheet = Picture { width: w, height: h, pixels: vec![back; w * h] };
        all.iter().zip(places).for_each(|((_, c), (x, y))| sheet.place(&Picture::from(c), x, y));
        sheet.save(&Path::new(&dir).join(format!("all-{suffix}.png")))?;
    }
    Ok(())
}

/// The window, the player, the sound and the schedule of the brightness, side by side with round corners.
fn readme(dir: &str, lang: Lang) -> windows::core::Result<()> {
    let gfx = Gfx::new(lang.tag)?;
    let world = World::new(&gfx);
    let mut night = World::new(&gfx);
    night.flags[Flag::Button(Kind::Schedule).index()] = 1.0;
    night.charge = Charge::Schedule;
    let (s, scheduled) = (world.state(), night.state());
    for (suffix, theme, blur) in
        [("light", Theme::new(false, None), 0xE0E0E0), ("dark", Theme::new(true, None), 0x2C2C2C)]
    {
        let none = Pointer::default();
        let draw = |height, f: Draw| page(&gfx, &theme, blur, lang, height, none, f);
        let main = draw(ui::main_height(&s), &|c, sheet| ui::main_page(c, sheet, &s));
        let held = Held {
            action: Some(Action::Level),
            grip: 1.0,
            loupe: 1.0,
            exact: 64.0,
            window: (49.0, 73.0),
            ..Held::default()
        };
        let loupe = State { held, ..s };
        let wheel = [
            draw(ui::PEEK, &|c, sheet| ui::glow_page(c, sheet, &s)),
            draw(ui::PEEK, &|c, sheet| ui::peek_page(c, sheet, &s)),
            draw(ui::PEEK, &|c, sheet| ui::peek_page(c, sheet, &loupe)),
        ];
        let pages = [
            draw(ui::player_page_height(&s), &|c, sheet| ui::player_page(c, sheet, &s)),
            draw(ui::sound_height(&s), &|c, sheet| ui::sound_page(c, sheet, &s)),
            draw(ui::SCHEDULE_HEIGHT, &|c, sheet| ui::schedule_page(c, sheet, &scheduled)),
        ];
        for (name, row) in [("hero", &[main][..]), ("wheel", &wheel), ("windows", &pages)] {
            let file = Path::new(dir).join("images").join(lang.tag).join(format!("{name}-{suffix}.png"));
            in_a_row(&gfx, row)?.save(&file)?;
        }
        let languages = layouts(&FOUR);
        let clear = Color(0.0, 0.0, 0.0, 0.0);
        let [small, large] =
            [0.0, 1.0].map(|grown| Picture::from(&strip(&gfx, &theme, clear, &languages, (1.0, grown, none))));
        let (width, height) = (small.width + large.width, large.height);
        let mut both = Picture { width, height, pixels: vec![[0; 4]; width * height] };
        both.place(&small, 0, 0);
        both.place(&large, small.width, 0);
        both.save(&Path::new(dir).join("images").join(lang.tag).join(format!("languages-{suffix}.png")))?;
    }
    Ok(())
}

/// Windows side by side on one line, with their round corners.
fn in_a_row(gfx: &Gfx, windows: &[Canvas]) -> windows::core::Result<Picture> {
    const GAP: f32 = 20.0;
    const RADIUS: f32 = 8.0;
    let gap = (GAP * SCALE) as usize;
    let (wide, tall) = (windows[0].width as usize, windows.iter().map(|c| c.height).max().unwrap_or(0) as usize);
    let width = windows.len() * wide + (windows.len() - 1) * gap;
    let mut out = Picture { width, height: tall, pixels: vec![[0; 4]; width * tall] };
    for (i, c) in windows.iter().enumerate() {
        let mut mask = Canvas::new(gfx, c.width, c.height, SCALE)?;
        let r = Rect::new(0.0, 0.0, c.width as f32 / SCALE, c.height as f32 / SCALE);
        mask.paint(Color(0.0, 0.0, 0.0, 0.0), |m| m.fill(r, RADIUS, Color::hex(0xFFFFFF, 1.0)));
        let mut picture = Picture::from(c);
        picture.cut_out(&mask);
        out.place(&picture, i * (wide + gap), tall - c.height as usize);
    }
    Ok(out)
}
