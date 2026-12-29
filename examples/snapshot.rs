//! Draws every state of the interface into files, to check the design without live windows.
//!   cargo run --example snapshot -- <folder> [language]
//!   cargo run --example snapshot -- docs readme          pictures for README files
//!   cargo run --example snapshot -- <file.mp4> turns     the ways to turn pages side by side, needs ffmpeg

#[path = "shared/mod.rs"]
mod shared;

use barkit::gfx::{Align, Canvas, Color, Font, Gfx, Image, Rect};
use barkit::theme::Theme;
use barkit::turn::{self, Place, Way};
use quickbar::audio::{App, Device as Output, Form, Sound, Volume};
use quickbar::bluetooth::{Bluetooth, Device, Kind as DeviceKind, Link};
use quickbar::lang::Lang;
use quickbar::media::{Cover, Other, Program, Repeat, Track};
use quickbar::monitors::Monitors;
use quickbar::network::{Network, Reach};
use quickbar::screens::{Dial, Screen};
use quickbar::settings::{Kind, Settings};
use quickbar::tray::Zone;
use quickbar::ui::{
    self, Action, Change, Charge, Desk, Flag, Held, Hit, Knob, Patch, Pointer, Sheet, Sign, Speaker, State, Veil,
};
use shared::{Picture, save};
use std::path::Path;
use std::sync::Arc;

const SCALE: f32 = 2.0;

fn cover() -> Cover {
    let sizes = ui::cover_pixels(SCALE);
    Cover::new(hills(sizes.small), hills(sizes.large), sizes.back)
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
    monitors: Monitors,
    charge: Charge,
    room: f32,
    flags: [f32; Flag::COUNT],
}

impl World {
    fn new(gfx: &Gfx) -> Self {
        let device = |name: &str, form| Output { id: name.into(), name: name.into(), form };
        let app = |name: &str, level, muted, color| App {
            path: name.into(),
            name: name.into(),
            volume: Volume { level, muted },
            icon: icon(gfx, color, ui::icon_pixels(SCALE)),
        };
        let paired = |name: &str, kind, link, battery| Device { address: 0, name: name.into(), kind, link, battery };
        let mut flags = [0.0; Flag::COUNT];
        for on in [
            Flag::Bluetooth,
            Flag::Network,
            Flag::Playing,
            Flag::Player,
            Flag::Captions,
            Flag::Keys,
            Flag::Tray,
            Flag::Button(Kind::Night),
            Flag::Light,
            Flag::Sun,
            Flag::Louder,
            Flag::Shuffle,
        ] {
            flags[on.index()] = 1.0;
        }
        Self {
            settings: Settings::default(),
            sound: Sound {
                outputs: vec![
                    device("Galaxy Buds2 Pro", Form::Headphones),
                    device("Speakers", Form::Speakers),
                    device("DELL U2723QE", Form::Screen),
                ],
                inputs: vec![
                    device("Podcast Microphone", Form::Microphone),
                    device("Galaxy Buds2 Pro", Form::Microphone),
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
            network: Network { name: "Home".into(), reach: Reach::Internet, bars: Some(5), wifi: Some(true) },
            bluetooth: Bluetooth {
                on: Some(true),
                devices: vec![
                    paired("Galaxy Buds2 Pro", DeviceKind::Headphones, Link::On, Some(82)),
                    paired("Keyboard K3", DeviceKind::Keyboard, Link::On, None),
                    paired("Xbox Controller", DeviceKind::Gamepad, Link::Off, None),
                    paired("JBL Flip 6", DeviceKind::Headphones, Link::Busy, None),
                ],
            },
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
            network: &self.network,
            bluetooth: &self.bluetooth,
            level: self.sound.volume.map_or(0.0, |v| v.level),
            microphone: self.sound.microphone.map_or(0.0, |v| v.level),
            apps: &[],
            monitors: self.monitors.list(),
            own: 0,
            charge: self.charge,
            clock: 15.4 * 60.0,
            tell: |minute| format!("{}:{:02}", minute / 60, minute % 60),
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
    let behind = [Color::hex(blur, 1.0); 2];
    c.paint(behind[0], |c| {
        for (glyph, x) in [("\u{E839}", 16.0), ("\u{E995}", 44.0)] {
            c.text(glyph, Font::icon(16.0), x, 24.0, Align::Center, theme.text);
        }
        let zone = |from, to| Zone { start: size(from), end: size(to) };
        let patches = [
            Some(Patch { sign: Sign::Sun(0.0), seen: sun, icon: zone(4.0, 28.0), behind }),
            Some(Patch { sign: Sign::Silence, seen: silence, icon: zone(32.0, 56.0), behind }),
        ];
        let speaker = Speaker::new(&std::array::from_fn(|i| {
            [Flag::Louder, Flag::Loudest].iter().any(|flag| flag.index() == i) as u8 as f32
        }));
        ui::veil(c, theme, Veil { hover, press: 0.0, patches, sound: zone(32.0, 56.0), speaker });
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
    if std::env::args().nth(2).as_deref() == Some("turns") {
        turns(&dir);
        return Ok(());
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
        w.bluetooth.on = Some(false);
        w.sound.volume = Some(Volume { level: 0.0, muted: false });
    });
    let full = with(&|w| {
        w.settings.microphone = true;
        w.settings.buttons = Kind::ALL.to_vec();
        w.monitors = monitors(&[("DELL U2723QE", Some(72.0)), ("LG ULTRAGEAR", Some(40.0)), ("HP 24es", Some(5.0))]);
        w.charge = Charge::HandUntil(18 * 60);
        w.flags = [1.0; Flag::COUNT];
        w.flags[Flag::Accent.index()] = 0.0;
        w.flags[Flag::Playing.index()] = 0.0;
        w.sound.volume = Some(Volume { level: 100.0, muted: true });
        w.network = Network { name: "Ethernet 2".into(), reach: Reach::Local, bars: None, wifi: None };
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
        all.push(("devices".into(), draw(ui::devices_height(&s), none, &|c, sheet| ui::devices_page(c, sheet, &s))));
        all.push(("settings".into(), draw(ui::SETTINGS_HEIGHT, none, &|c, sheet| ui::settings_page(c, sheet, &s))));
        // The mark on its way to the other option.
        let mut flags = whole.flags;
        flags[Flag::Accent.index()] = 0.5;
        let half = State { on: &flags, ..s };
        let page = draw(ui::SETTINGS_HEIGHT, none, &|c, sheet| ui::settings_page(c, sheet, &half));
        all.push(("settings-half".into(), page));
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
    const GAP: f32 = 20.0;
    const RADIUS: f32 = 8.0;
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
        let pages = [
            draw(ui::main_height(&s), &|c, sheet| ui::main_page(c, sheet, &s)),
            draw(ui::player_page_height(&s), &|c, sheet| ui::player_page(c, sheet, &s)),
            draw(ui::sound_height(&s), &|c, sheet| ui::sound_page(c, sheet, &s)),
            draw(ui::SCHEDULE_HEIGHT, &|c, sheet| ui::schedule_page(c, sheet, &scheduled)),
        ];
        let gap = (GAP * SCALE) as usize;
        let (wide, tall) = (pages[0].width as usize, pages.iter().map(|c| c.height).max().unwrap_or(0) as usize);
        let width = pages.len() * wide + (pages.len() - 1) * gap;
        let mut out = Picture { width, height: tall, pixels: vec![[0; 4]; width * tall] };
        for (i, c) in pages.iter().enumerate() {
            let mut mask = Canvas::new(&gfx, c.width, c.height, SCALE)?;
            let r = Rect::new(0.0, 0.0, c.width as f32 / SCALE, c.height as f32 / SCALE);
            mask.paint(Color(0.0, 0.0, 0.0, 0.0), |m| m.fill(r, RADIUS, Color::hex(0xFFFFFF, 1.0)));
            let mut picture = Picture::from(c);
            picture.cut_out(&mask);
            out.place(&picture, i * (wide + gap), tall - c.height as usize);
        }
        out.save(&Path::new(dir).join(format!("windows-{}-{suffix}.png", lang.tag)))?;
    }
    Ok(())
}

/// Every way to turn pages, side by side: a few pages there and back, then the first of them five times slower.
fn turns(file: &str) {
    use std::io::Write;
    use std::process::{Command, Stdio};
    const FPS: usize = 60;
    let lang = Lang::find("ru").unwrap();
    let gfx = Gfx::new(lang.tag).unwrap();
    let world = World::new(&gfx);
    let s = world.state();
    let ways =
        [("1  Сдвиг", Way::Slide), ("2  Лист", Way::Push), ("3  Из кнопки", Way::Grow), ("4  Глубина", Way::Depth)];
    let px = |v: f32| (v * SCALE).round() as usize;
    let heights = [ui::main_height(&s), ui::SETTINGS_HEIGHT, ui::buttons_page_height(s.settings)];
    let tall = heights.into_iter().fold(0.0, f32::max);
    let (wide, high) = (px(ui::WIDTH), px(tall));
    let (gap, head) = (px(28.0), px(56.0));
    let size = (gap + ways.len() * (wide + gap), (head + high + gap).next_multiple_of(2));
    let mut film = Command::new("ffmpeg")
        .args(["-v", "error", "-y", "-f", "rawvideo", "-pix_fmt", "bgra", "-s", &format!("{}x{}", size.0, size.1)])
        .args(["-r", &FPS.to_string(), "-i", "-", "-c:v", "libx264", "-preset", "veryfast", "-crf", "17"])
        .args(["-pix_fmt", "yuv420p", "-movflags", "+faststart", file])
        .stdin(Stdio::piped())
        .spawn()
        .expect("ffmpeg");
    let mut pipe = film.stdin.take().unwrap();

    for (theme, blur, wall) in [
        (Theme::new(false, None), 0xE0E0E0, [0xC4, 0xAE, 0x9A, 255]),
        (Theme::new(true, None), 0x2C2C2C, [0x50, 0x3C, 0x30, 255]),
    ] {
        let ground = Color::hex(blur, 1.0).mix(Color(theme.sheet.0, theme.sheet.1, theme.sheet.2, 1.0), theme.sheet.3);
        let sheet = |height| Sheet { theme: &theme, lang, pointer: Pointer::default(), glow: &[], height, scroll: 0.0 };
        let draw = |i: usize| {
            let mut c = Canvas::new(&gfx, wide as i32, high as i32, SCALE).unwrap();
            let mut hits = Vec::new();
            c.drop = tall - heights[i];
            c.paint(ground, |c| {
                hits = match i {
                    0 => ui::main_page(c, sheet(heights[i]), &s),
                    1 => ui::settings_page(c, sheet(heights[i]), &s),
                    _ => ui::buttons_page(c, sheet(heights[i]), &s),
                }
            });
            (c.pixels().as_chunks::<4>().0.to_vec(), hits, c.drop)
        };
        let pages = [0, 1, 2].map(draw);
        let mut words = Canvas::new(&gfx, size.0 as i32, head as i32, SCALE).unwrap();
        words.paint(Color(0.0, 0.0, 0.0, 0.0), |c| {
            for (i, (name, _)) in ways.iter().enumerate() {
                let x = (gap + i * (wide + gap)) as f32 / SCALE;
                c.text(name, Font::display(20.0), x, 30.0, Align::Left, theme.text);
            }
        });
        let words = Picture::from(&words);

        // One frame with all the windows, `d` of the way from a page to the next one.
        let shot = |upper: usize, ms: f32, back: bool, slow: f32| {
            let mut out = Picture { width: size.0, height: size.1, pixels: vec![wall; size.0 * size.1] };
            out.place(&words, 0, 0);
            for (i, (_, way)) in ways.iter().enumerate() {
                let done = barkit::anim::spring((ms / slow / way.ms()).clamp(0.0, 1.0));
                let d = if back { 1.0 - done } else { done };
                let (a, b) = (&pages[upper], &pages[upper + 1]);
                let opener = [Action::OpenSettings, Action::OpenButtons][upper];
                let opener = a.1.iter().find(|h| h.action == opener).unwrap().rect;
                let height = heights[upper] + (heights[upper + 1] - heights[upper]) * d;
                let height = (height * SCALE).round() / SCALE;
                let place = Place {
                    ground,
                    line: theme.line,
                    height,
                    deeper: heights[upper + 1],
                    footer: if upper == 0 { ui::FOOTER } else { 0.0 },
                    opener: Rect { y: opener.y + a.2, ..opener },
                };
                let mut c = Canvas::new(&gfx, wide as i32, high as i32, SCALE).unwrap();
                let begun = std::time::Instant::now();
                turn::frame(&mut c, *way, d, [&a.0, &b.0], &place);
                if std::env::var_os("TIMES").is_some() && d > 0.4 && d < 0.6 {
                    eprintln!("{way:?} {:?}", begun.elapsed());
                }
                let mut mask = Canvas::new(&gfx, wide as i32, high as i32, SCALE).unwrap();
                let window = Rect::new(0.0, tall - height, ui::WIDTH, height);
                mask.paint(Color(0.0, 0.0, 0.0, 0.0), |m| m.fill(window, 8.0, Color::hex(0xFFFFFF, 1.0)));
                let mut window = Picture::from(&c);
                window.cut_out(&mask);
                out.place(&window, gap + i * (wide + gap), head);
            }
            out.pixels
        };
        for (upper, back, slow, stay) in [
            (0, false, 1.0, 700.0),
            (1, false, 1.0, 700.0),
            (1, true, 1.0, 700.0),
            (0, true, 1.0, 700.0),
            (0, false, 1.0, 700.0),
            (0, true, 1.0, 900.0),
            (0, false, 6.0, 500.0),
            (0, true, 6.0, 700.0),
        ] {
            let frames = ((400.0 * slow + stay) * FPS as f32 / 1000.0) as usize;
            let mut last = Vec::new();
            for i in 0..frames {
                let ms = i as f32 * 1000.0 / FPS as f32;
                // Nothing moves any more.
                if ms < 420.0 * slow {
                    last = shot(upper, ms, back, slow);
                }
                pipe.write_all(last.as_flattened()).unwrap();
            }
        }
    }
    drop(pipe);
    assert!(film.wait().unwrap().success());
}
