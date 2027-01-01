//! What everything looks like. Draws on a canvas and returns clickable areas, knows nothing about windows.

mod light;
mod strip;

pub use light::*;
pub use strip::*;

use crate::PROGRAM;
use crate::audio::{self, Form, Sound};
use crate::battery::Battery;
use crate::bluetooth::{Bluetooth, Kind as DeviceKind, Link};
use crate::icons;
use crate::keys::Pair;
use crate::lang::{Lang, fill};
use crate::media::{Cover, Program, Sizes, Track};
use crate::monitors::Monitor;
use crate::network::{Network, Reach};
use crate::settings::{Kind, STEPS, Settings};
use barkit::gfx::{Align, Canvas, Color, Font, Gfx, Image, Rect};
use barkit::headphones::looks::Look;
use barkit::headphones::{self, Fill};
use barkit::theme::Theme;
use barkit::update::News;
use std::borrow::Cow;
use std::ops::Range;
use std::sync::Arc;

pub const WIDTH: f32 = 360.0;
/// Between the edge of the window and the cards.
const PAD: f32 = 12.0;
/// Between the cards.
const GAP: f32 = 8.0;
const INNER: f32 = WIDTH - 2.0 * PAD;
/// Where a text begins that is not on a card.
const MARGIN: f32 = 22.0;
const RIGHT: f32 = WIDTH - MARGIN;
const RADIUS: f32 = 18.0;
pub const FOOTER: f32 = 46.0;
const HEADER: f32 = 52.0;
const STEP: f32 = 38.0;

/// The card of the player: the cover with the names, the line with the position and the buttons.
const SONG_TOP: f32 = 112.0;
const TIMELINE: f32 = 26.0;
const CONTROLS: f32 = 56.0;
const COVER: f32 = 84.0;
/// The same on the page of the player, where the names stand under the cover.
const LARGE_COVER: f32 = 160.0;
const DETAILS: f32 = 20.0;
const MARK: f32 = 18.0;
/// The button in the middle of the player.
const PLAY: f32 = 44.0;
const TILE: f32 = 62.0;
const SLIDER: f32 = 44.0;
const ROUND: f32 = 44.0;
const COLUMNS: usize = 4;
const CELL: f32 = (INNER - 16.0) / COLUMNS as f32;
const NAME: f32 = 20.0;
const ROW: f32 = 40.0;
const APP: f32 = 34.0;
const APP_ICON: f32 = 20.0;
/// The buttons for one percent beside a slider.
const FINE: f32 = 68.0;
const DEVICE: f32 = 54.0;
const LABEL: f32 = 28.0;

/// Only a slider, for a moment, while the wheel turns over the taskbar.
pub const PEEK: f32 = SLIDER + 2.0 * PAD;
/// No page is taller than this, a longer one scrolls.
pub const TALLEST: f32 = 600.0;
/// The main page doesn't scroll, and with several monitors it may need more.
pub const MOST: f32 = 800.0;

const BODY: Font = Font::text(14.0);
const TITLE: Font = Font::text(15.0).bold();
const HEADLINE: Font = Font::text(16.0).bold();
const SMALL: Font = Font::text(13.0);
const CAPTION: Font = Font::small(12.0);
const TINY: Font = Font::small(11.0);
/// How much a pressed button shrinks on each side.
const GIVE: f32 = 1.5;
/// How far a track slides when it changes.
const SONG: f32 = 16.0;
const GLYPH: Font = Font::icon(16.0);
/// The room for the sign after the version.
const SIGN: f32 = 18.0;
const LARGE: Font = Font::icon(18.0);
/// The height of drawn headphones, and how wide a pair may be.
const WORN: (f32, f32) = (16.0, 22.0);

mod glyph {
    use barkit::sound::Form;

    pub const SUN: &str = "\u{E706}";
    pub const LOW_SUN: &str = "\u{EC8A}";
    pub const SETTINGS: &str = "\u{E713}";
    pub const BACK: &str = "\u{E72B}";
    pub const NEXT: &str = "\u{E76C}";
    pub const UNFOLD: &str = "\u{E70D}";
    pub const MINUS: &str = "\u{E738}";
    pub const PLUS: &str = "\u{E710}";
    pub const CHECK: &str = "\u{E73E}";
    pub const LANGUAGE: &str = "\u{E774}";
    pub const SHUFFLE: &str = "\u{E8B1}";
    pub const REPEAT: &str = "\u{E8EE}";
    pub const REPEAT_ONE: &str = "\u{E8ED}";
    pub const BACK_10: &str = "\u{ED3C}";
    pub const FORWARD_30: &str = "\u{ED3D}";
    pub const PREVIOUS: &str = "\u{F8AC}";
    pub const PLAY: &str = "\u{F5B0}";
    pub const PAUSE: &str = "\u{F8AE}";
    pub const SKIP: &str = "\u{F8AD}";
    pub const MUSIC: &str = "\u{EC4F}";
    pub const MUTED: &str = "\u{E74F}";
    pub const VOLUME: [&str; 3] = ["\u{E993}", "\u{E994}", "\u{E995}"];
    pub const MONITOR: &str = Form::Screen.icon();
    pub const MICROPHONE: &str = Form::Microphone.icon();
    pub const MICROPHONE_OFF: &str = "\u{F781}";
    pub const SYSTEM: &str = "\u{E770}";
    pub const ETHERNET: &str = "\u{E839}";
    pub const WIFI: [&str; 4] = ["\u{E872}", "\u{E873}", "\u{E874}", "\u{E701}"];
    pub const GLOBE: &str = "\u{E774}";
    pub const BLUETOOTH: &str = "\u{E702}";
    pub const QUIET: &str = "\u{E7ED}";
    pub const NIGHT: &str = "\u{F08C}";
    pub const CAPTURE: &str = "\u{F7ED}";
    pub const DARK: &str = "\u{E708}";
    pub const AWAKE: &str = "\u{EC32}";
    pub const PROJECT: &str = "\u{EBC6}";
    pub const SAVER: &str = "\u{EC0A}";
    pub const AIRPLANE: &str = "\u{E709}";
    pub const HOTSPOT: &str = "\u{E88A}";
    pub const COMPUTER: &str = "\u{E977}";
    pub const PHONE: &str = "\u{E8EA}";
    pub const KEYBOARD: &str = "\u{E765}";
    pub const WINDOW: &str = "\u{E737}";
    pub const SLIDERS: &str = "\u{E9E9}";
    pub const MOUSE: &str = "\u{E962}";
    pub const GAMEPAD: &str = "\u{E7FC}";
    pub const CLOCK: &str = "\u{E823}";
    pub const RESUME: &str = "\u{E72C}";
    pub const LOOKING: &str = "\u{E895}";
    pub const LATEST: &str = "\u{E73E}";
    pub const NO_ANSWER: &str = "\u{E7BA}";
    pub const RESTART: &str = "\u{E777}";
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Action {
    Level,
    Mute,
    MicrophoneLevel,
    MuteMicrophone,
    App(usize),
    MuteApp(usize),
    Output(usize),
    Input(usize),
    /// Opens and closes the list of devices.
    Unfold(Side),
    /// The brightness of a monitor.
    Light(usize),
    /// The sun on its slider.
    Sun(usize),
    PlayPause,
    Previous,
    Next,
    Seek,
    Shuffle,
    Repeat,
    /// By so many seconds.
    Jump(i32),
    Speed,
    /// Another program that plays: shows it in place of this one, or only starts and stops it.
    Choose(usize),
    Toggle(usize),
    /// The window of the program that plays.
    ShowPlayer,
    /// Turns Wi-Fi on and off, if there is one.
    Network,
    /// The list of networks of Windows.
    Networks,
    Bluetooth,
    Device(usize),
    AddDevice,
    Button(Kind),
    SoundSettings,
    /// Where Windows keeps everything about the battery.
    PowerSettings,
    // Pages.
    OpenPlayer,
    OpenSound,
    OpenDevices,
    OpenSettings,
    OpenWindow,
    OpenSliders,
    OpenSystem,
    OpenButtons,
    OpenLanguages,
    OpenLight,
    OpenSchedule,
    OpenTyping,
    Back,
    // Settings.
    Edit(Kind),
    Player,
    Microphone,
    Captions,
    Accent(bool),
    /// The ways to move a slider.
    Fine,
    /// One percent up or down.
    Finer(Knob, bool),
    SmallerStep,
    LargerStep,
    Keys,
    Tray,
    Autostart,
    AutoUpdate,
    // The languages of the keyboard.
    /// One of them on the strip.
    Layout(usize),
    SpaceKeys,
    PairKeys,
    CapsKey,
    Badge,
    WindowsLanguages,
    // The brightness.
    LightSlider,
    Together,
    /// The sun in place of the network icon.
    SunIcon,
    /// Gives the brightness back to the schedule.
    Resume,
    /// The chart: a click adds a point.
    Chart,
    /// A point on it.
    Point(usize),
    /// None follows Windows.
    Language(Option<Lang>),
    /// Looks for a new version of the program.
    Version,
    Quit,
}

impl Action {
    /// It follows the mouse while it is held.
    pub fn slides(self) -> bool {
        matches!(self, Self::Level | Self::MicrophoneLevel | Self::App(_) | Self::Light(_) | Self::Seek)
    }
}

/// The two lists of devices on the page with the sound.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Side {
    Output,
    Input,
}

impl Side {
    pub const ALL: [Self; 2] = [Self::Output, Self::Input];

    pub fn list(self, sound: &Sound) -> (&[audio::Device], Option<usize>) {
        let (list, chosen) = match self {
            Self::Output => (&sound.outputs, sound.output),
            Self::Input => (&sound.inputs, sound.input),
        };
        (list, chosen.filter(|i| *i < list.len()))
    }

    pub fn device(self, i: usize) -> Action {
        match self {
            Self::Output => Action::Output(i),
            Self::Input => Action::Input(i),
        }
    }
}

/// A list of devices. Closed, it is a row with the chosen one.
#[derive(Clone, Copy, Debug)]
pub struct Picker {
    /// From 0 to 1: how much of the list is seen.
    pub seen: f32,
    /// It is open or on its way there.
    pub open: bool,
    /// The device that was chosen before, and how far the mark is on its way from it.
    pub before: Option<usize>,
    pub mark: f32,
}

impl Picker {
    pub const CLOSED: Self = Self { seen: 0.0, open: false, before: None, mark: 1.0 };
    pub const OPEN: Self = Self { seen: 1.0, open: true, ..Self::CLOSED };
}

/// The sliders with a level.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Knob {
    Level,
    Microphone,
    App(usize),
    Light(usize),
}

impl Knob {
    pub fn slider(self) -> Action {
        match self {
            Self::Level => Action::Level,
            Self::Microphone => Action::MicrophoneLevel,
            Self::App(i) => Action::App(i),
            Self::Light(i) => Action::Light(i),
        }
    }

    fn of(slider: Action) -> Self {
        match slider {
            Action::MicrophoneLevel => Self::Microphone,
            Action::App(i) => Self::App(i),
            Action::Light(i) => Self::Light(i),
            _ => Self::Level,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub rect: Rect,
    pub action: Action,
}

/// What is under the mouse and under the keyboard now.
#[derive(Clone, Copy, Default)]
pub struct Pointer {
    pub hover: Option<Action>,
    pub pressed: bool,
    pub focus: Option<Action>,
}

/// How much an area is lit by the mouse, on its way in and out. Both from 0 to 1.
#[derive(Clone, Copy, Debug)]
pub struct Glow {
    pub action: Action,
    pub hover: f32,
    pub press: f32,
}

/// One track gives its place to another.
#[derive(Clone, Copy)]
pub struct Change<'a> {
    pub before: Option<&'a Track>,
    /// From 0 to 1.
    pub done: f32,
    /// Only the cover is new.
    pub same: bool,
}

/// Everything that can be on and off. The window animates each of them from 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flag {
    /// The round buttons take the first places, in the order of `Kind::ALL`.
    Button(Kind),
    Bluetooth,
    Network,
    Muted,
    Playing,
    Player,
    Microphone,
    Captions,
    Keys,
    Tray,
    Autostart,
    Update,
    Light,
    Together,
    Sun,
    /// One more wave at the speaker, and one more.
    Louder,
    Loudest,
    /// The sliders have the color of Windows.
    Accent,
    Shuffle,
    Repeat,
    /// Only this track again and again.
    RepeatOne,
    /// The buttons for one percent.
    Fine,
    /// What changes the language of the keyboard.
    Space,
    Pair,
    Caps,
    Badge,
}

impl Flag {
    pub const COUNT: usize = Kind::ALL.len() + 25;

    pub fn index(self) -> usize {
        let after = |i| Kind::ALL.len() + i;
        match self {
            Self::Button(kind) => kind as usize,
            Self::Bluetooth => after(0),
            Self::Network => after(1),
            Self::Muted => after(2),
            Self::Playing => after(3),
            Self::Player => after(4),
            Self::Microphone => after(5),
            Self::Captions => after(6),
            Self::Keys => after(7),
            Self::Tray => after(8),
            Self::Autostart => after(9),
            Self::Light => after(10),
            Self::Together => after(11),
            Self::Sun => after(12),
            Self::Louder => after(13),
            Self::Loudest => after(14),
            Self::Accent => after(15),
            Self::Shuffle => after(16),
            Self::Repeat => after(17),
            Self::RepeatOne => after(18),
            Self::Fine => after(19),
            Self::Update => after(20),
            Self::Space => after(21),
            Self::Pair => after(22),
            Self::Caps => after(23),
            Self::Badge => after(24),
        }
    }
}

/// The slider that is held or was held the last.
#[derive(Clone, Copy, Debug, Default)]
pub struct Held {
    pub action: Option<Action>,
    /// From 0 to 1: held with the mouse.
    pub grip: f32,
    /// From -1 to 1: pulled over the edge.
    pub pull: f32,
    /// From 0 to 1: how much the loupe is open, and what it shows.
    pub loupe: f32,
    /// The level under it, with a part of a percent.
    pub exact: f32,
    pub window: (f32, f32),
}

/// What the window tells about.
#[derive(Clone, Copy)]
pub struct State<'a> {
    pub settings: &'a Settings,
    pub sound: &'a Sound,
    pub track: Option<&'a Track>,
    pub change: Option<Change<'a>>,
    /// Seconds.
    pub position: f64,
    /// This exe can update itself.
    pub updates: bool,
    /// What is known about a new version.
    pub news: Option<&'a News>,
    pub network: &'a Network,
    pub bluetooth: &'a Bluetooth,
    /// None on a computer without one.
    pub battery: Option<Battery>,
    /// Levels that the sliders show on their way to the real ones.
    pub level: f32,
    pub microphone: f32,
    /// Of the programs, in their order.
    pub apps: &'a [f32],
    /// The lists of devices, in the order of `Side::ALL`.
    pub pickers: [Picker; 2],
    pub monitors: &'a [Monitor],
    /// The monitor with the window.
    pub own: usize,
    pub charge: Charge,
    /// The minute of the day, and how Windows writes one.
    pub clock: f32,
    pub tell: fn(u32) -> String,
    /// The keys that change the language in Windows besides Win+Space.
    pub pair: Option<Pair>,
    /// The tallest the window may be.
    pub room: f32,
    pub on: &'a [f32; Flag::COUNT],
    pub held: Held,
    /// A round button that is carried to another place, and where its middle is.
    pub carried: Option<(Kind, (f32, f32))>,
    /// Where the round buttons were before the last change, and how far they are on their way from there.
    pub desk: Option<(&'a Desk, f32)>,
}

impl State<'_> {
    fn on(&self, flag: Flag) -> f32 {
        self.on[flag.index()]
    }
}

/// The window under a page.
#[derive(Clone, Copy)]
pub struct Sheet<'a> {
    pub theme: &'a Theme,
    pub lang: Lang,
    pub pointer: Pointer,
    pub glow: &'a [Glow],
    /// While the window goes from one page to another, it is not as tall as the page wants.
    pub height: f32,
    pub scroll: f32,
}

/// A frame of the window: draws and collects the areas for clicks along the way.
struct Page<'a> {
    c: &'a mut Canvas,
    t: &'a Theme,
    lang: Lang,
    pointer: Pointer,
    glow: &'a [Glow],
    height: f32,
    scroll: f32,
    hits: Vec<Hit>,
}

/// A color a bit away from the sheet: cards and buttons that are off.
fn card(t: &Theme) -> Color {
    match (contrast(t), t.dark) {
        (true, _) => t.sheet,
        (_, true) => Color::hex(0xFFFFFF, 0.055),
        (_, false) => Color::hex(0xFFFFFF, 0.62),
    }
}

/// The person has chosen the colors, and nothing may be added to them.
fn contrast(t: &Theme) -> bool {
    t.line.3 == 1.0
}

fn off(t: &Theme) -> Color {
    if contrast(t) { t.sheet } else { t.text.fade(if t.dark { 0.10 } else { 0.08 }) }
}

/// The filled part of a slider and what lies on it.
fn ink(t: &Theme, accent: f32) -> (Color, Color) {
    if contrast(t) {
        return (t.accent, t.on_accent);
    }
    let sheet = t.solid().sheet;
    let neutral = Color(t.text.0, t.text.1, t.text.2, 1.0).mix(sheet, 0.06);
    (neutral.mix(t.accent, accent), sheet.mix(t.on_accent, accent))
}

impl<'a> Page<'a> {
    fn new(c: &'a mut Canvas, sheet: Sheet<'a>) -> Self {
        let Sheet { theme: t, lang, pointer, glow, height, scroll } = sheet;
        Self { c, t, lang, pointer, glow, height, scroll, hits: Vec::new() }
    }

    /// The icon of a device, or the headphones themselves if it is known what they look like.
    fn device(&mut self, icon: &str, look: Option<&'static Look>, (x, y): (f32, f32), color: Color) {
        let Some(look) = look else {
            self.c.text(icon, GLYPH, x, y, Align::Center, color);
            return;
        };
        let wide = headphones::whole_width(look);
        let k = (WORN.0 / headphones::HEIGHT).min(WORN.1 / wide);
        let at = (self.c.snap(x - wide * k / 2.0), self.c.snap(y - headphones::HEIGHT * k / 2.0));
        let fill = Fill { level: 1.0, color, empty: color.fade(0.45) };
        headphones::whole(self.c, look, at, k, [fill; 2]);
    }

    /// How much an area is under the mouse and how much it is pressed.
    fn lit(&self, action: Action) -> (f32, f32) {
        match self.glow.iter().find(|g| g.action == action) {
            Some(glow) => (glow.hover, glow.press),
            None => {
                let here = self.pointer.hover == Some(action);
                (here as u8 as f32, (here && self.pointer.pressed) as u8 as f32)
            }
        }
    }

    /// Highlights an area under the mouse and takes the clicks. Pressed, it gives way a little.
    fn button(&mut self, rect: Rect, radius: f32, action: Action) {
        self.hits.push(Hit { rect, action });
        self.shine(rect, radius, action, 1.0);
        self.focus(rect, radius, action);
    }

    /// The light under the mouse. `share` from 0 to 1 makes it weaker.
    fn shine(&mut self, rect: Rect, radius: f32, action: Action, share: f32) {
        let (hover, press) = self.lit(action);
        if hover * share > 0.0 {
            let give = GIVE * press;
            let color = self.t.hover.mix(self.t.pressed, press).fade(hover * share);
            self.c.fill(rect.inflate(-give), radius - give, color);
        }
    }

    fn focus(&mut self, rect: Rect, radius: f32, action: Action) {
        if self.pointer.focus == Some(action) {
            self.c.stroke(rect.inflate(2.0), radius + 2.0, 2.0, self.t.text);
        }
    }

    fn icon_button(&mut self, icon: &str, at: (f32, f32), action: Action, color: Color) {
        self.icon_switch([icon; 2], 1.0, at, action, color);
    }

    /// A button whose picture changes. `turned` from 0 to 1.
    fn icon_switch(&mut self, icons: [&str; 2], turned: f32, (x, y): (f32, f32), action: Action, color: Color) {
        self.button(Rect::new(x - 17.0, y - 17.0, 34.0, 34.0), 17.0, action);
        switch(self.c, icons, turned, GLYPH, (x, y), color);
    }

    /// Draws a part of the page in other colors.
    fn toned(&mut self, t: &Theme, draw: impl FnOnce(&mut Page)) {
        let (lang, pointer, glow, height, scroll) = (self.lang, self.pointer, self.glow, self.height, self.scroll);
        let mut p = Page { c: &mut *self.c, t, lang, pointer, glow, height, scroll, hits: Vec::new() };
        draw(&mut p);
        let hits = p.hits;
        self.hits.extend(hits);
    }

    fn card(&mut self, rect: Rect) {
        self.c.fill(rect, RADIUS, card(self.t));
        if contrast(self.t) {
            self.c.stroke(rect, RADIUS, 1.0, self.t.line);
        }
    }

    /// A round button. `on` from 0 to 1.
    fn round(&mut self, icons: [&str; 2], (x, y): (f32, f32), size: f32, on: f32, action: Action) {
        let t = self.t;
        let rect = Rect::new(x - size / 2.0, y - size / 2.0, size, size);
        let shape = rect.inflate(-GIVE * self.lit(action).1);
        self.c.fill(shape, shape.h / 2.0, off(t).mix(t.accent, on));
        if contrast(t) {
            self.c.stroke(shape, shape.h / 2.0, 1.0, t.line);
        }
        self.button(rect, size / 2.0, action);
        switch(self.c, icons, on, LARGE, (x, y), t.text.mix(t.on_accent, on));
    }

    fn line(&mut self, text: &str, font: Font, (x, y): (f32, f32), room: f32, color: Color) -> f32 {
        let text = shortened(self.c.gfx(), text, font, room);
        self.c.text(&text, font, x, y, Align::Left, color)
    }

    fn header(&mut self, title: &str) -> f32 {
        self.icon_button(glyph::BACK, (MARGIN + 7.0, HEADER / 2.0), Action::Back, self.t.text);
        self.c.text(title, TITLE, MARGIN + 34.0, HEADER / 2.0, Align::Left, self.t.text) + MARGIN + 34.0
    }

    /// A thin line and a darker strip under the page, like in the panels of Windows 11.
    fn footer(&mut self) -> f32 {
        // Wider and taller than the window: no edges show up while the pages slide and the window grows.
        let bar = Rect::new(-WIDTH, self.height - FOOTER, 3.0 * WIDTH, 4.0 * FOOTER);
        self.c.fill(bar, 0.0, self.t.footer);
        self.c.fill(Rect { h: 1.0, ..bar }, 0.0, self.t.line);
        self.height - FOOTER / 2.0
    }

    /// A text in the footer that opens something.
    fn footer_link(&mut self, text: &str, action: Action) {
        let y = self.footer();
        let wide = self.c.measure(text, SMALL).ceil();
        self.button(Rect::new(MARGIN - 10.0, y - 16.0, wide + 20.0, 32.0), 16.0, action);
        self.c.text(text, SMALL, MARGIN, y, Align::Left, self.t.text);
    }

    fn toggle(&mut self, rect: Rect, y: f32, on: f32, action: Action) {
        let t = *self.t;
        let track = Rect::new(RIGHT - 42.0, y - 12.0, 42.0, 24.0);
        self.hits.push(Hit { rect, action });
        self.c.fill(track, 12.0, off(&t).mix(t.accent, on));
        if contrast(&t) {
            self.c.stroke(track, 12.0, 1.0, t.line);
        }
        let (hover, press) = self.lit(action);
        let r = 8.0 + hover;
        let x = track.x + 12.0 + 18.0 * on;
        // Pressed, the knob reaches for the other side.
        let (left, right) = (x - r - 3.0 * press * on, x + r + 3.0 * press * (1.0 - on));
        self.c.fill(Rect::new(left, y - r, right - left, 2.0 * r), r, t.muted.mix(t.on_accent, on));
        self.focus(track, 12.0, action);
    }

    /// One of two. `second` from 0 to 1: the mark slides from the first one.
    fn segments(&mut self, y: f32, options: [(&str, Action); 2], second: f32) {
        let t = *self.t;
        let [w0, w1] = options.map(|o| segment(self.c.gfx(), o.0));
        let x = RIGHT - w0 - w1 - 2.0;
        self.c.fill(Rect::new(x - 2.0, y - 15.0, w0 + w1 + 4.0, 30.0), 15.0, off(&t));
        let mark = Rect::new(x + w0 * second, y - 13.0, w0 + (w1 - w0) * second, 26.0);
        self.c.fill(mark, 13.0, if t.dark { t.text.fade(0.18) } else { t.on_accent.fade(0.95) });
        if contrast(&t) {
            self.c.stroke(mark, 13.0, 1.0, t.line);
        }
        let places = [(Rect { x, w: w0, ..mark }, 1.0 - second), (Rect { x: x + w0, w: w1, ..mark }, second)];
        for ((name, action), (rect, chosen)) in options.into_iter().zip(places) {
            if chosen > 0.5 {
                self.hits.push(Hit { rect, action });
                self.focus(rect, 13.0, action);
            } else {
                self.button(rect, 13.0, action);
            }
            self.c.text(name, SMALL, rect.x + rect.w / 2.0, y, Align::Center, t.muted.mix(t.text, chosen));
        }
    }

    /// Draws only what is inside of the area.
    fn clipped(&mut self, area: Rect, draw: impl FnOnce(&mut Page)) {
        // The canvas is taken out for a moment to be handed to the closure as a part of the page.
        let (t, lang, pointer, glow) = (self.t, self.lang, self.pointer, self.glow);
        let (height, scroll) = (self.height, self.scroll);
        let mut inner = Vec::new();
        self.c.clipped(area, |c| {
            let mut p = Page { c, t, lang, pointer, glow, height, scroll, hits: Vec::new() };
            draw(&mut p);
            inner = p.hits;
        });
        // Only what is seen can be clicked.
        self.hits.extend(inner.into_iter().filter_map(|h| {
            let (top, end) = (h.rect.y.max(area.y), (h.rect.y + h.rect.h).min(area.y + area.h));
            (top < end).then_some(Hit { rect: Rect { y: top, h: end - top, ..h.rect }, ..h })
        }));
    }

    /// Draws what may be taller than the room between the header and `bottom`. `whole` is how tall it is.
    fn scrolled(&mut self, bottom: f32, whole: f32, draw: impl FnOnce(&mut Page, f32)) {
        let area = Rect::new(0.0, HEADER, WIDTH, (bottom - HEADER).max(0.0));
        let scroll = self.scroll;
        self.clipped(area, |p| draw(p, HEADER - scroll));
        if whole > area.h + 1.0 {
            let long = (area.h * area.h / whole).max(24.0);
            let at = area.y + (area.h - long) * (scroll / (whole - area.h)).clamp(0.0, 1.0);
            self.c.fill(Rect::new(WIDTH - 6.0, at, 3.0, long), 1.5, self.t.faint);
        }
    }

    /// A thick slider. The filled part never gets shorter than a circle: the icon always lies on it.
    fn slider(&mut self, r: Rect, s: Slide) {
        let t = self.t;
        let radius = r.h / 2.0;
        let r = if s.fine { self.fine_buttons(r, &s) } else { r };
        // Held, it is a bit thicker. Pulled, it gets longer and thinner, like rubber.
        let held = s.held.action == Some(s.action);
        let (grip, pull) = if held { (s.held.grip, s.held.pull) } else { (0.0, 0.0) };
        let loupe = if held { s.held.loupe } else { 0.0 };
        let (grow, longer) = (2.0 * (grip + loupe) - 2.0 * pull.abs(), 9.0 * pull);
        let shape = Rect::new(r.x + longer.min(0.0), r.y - grow, r.w + longer.abs(), r.h + 2.0 * grow);
        self.hits.push(Hit { rect: r, action: s.action });
        self.hits.push(Hit { rect: Rect { w: r.h, ..r }, action: s.mute });
        self.c.fill(shape, shape.h / 2.0, t.faint.fade(0.62));
        // The loupe has its own color: it is another scale.
        let (color, on_color) = ink(t, s.accent.max(loupe));
        // A muted one keeps its level, only pale.
        let color = color.mix(Color(color.0, color.1, color.2, 0.45), s.muted * (1.0 - loupe));
        // Under the loupe a piece of it takes the whole width.
        let (from, to) = (s.held.window.0 * loupe, 100.0 + (s.held.window.1 - 100.0) * loupe);
        let right = shape.x + shape.w;
        // The scale moves by whole pixels, or its marks and numbers tremble against each other.
        // The round end stays behind the mouse, the edge on the scale is right under it.
        let knob = shape.h * (1.0 - loupe);
        let unit = (shape.w - knob) / (to - from) * self.c.scale;
        let shift = if loupe == 1.0 { (from * unit).round() / unit - from } else { 0.0 };
        let (from, to) = (from + shift, to + shift);
        let level = if loupe > 0.0 { s.held.exact + shift } else { s.level };
        // Where the filled part ends at this level.
        let along = |level: f32| shape.x + knob + (shape.w - knob) * (level - from) / (to - from);
        let end = along(level).clamp(shape.x + knob, right);
        let part = Rect { w: end - shape.x, ..shape };
        let round = shape.h / 2.0;
        if loupe == 1.0 {
            // A straight edge points at the scale.
            self.c.clipped(part, |c| c.fill(shape, round, color));
        } else if loupe > 0.0 {
            // On the way to it. Near the end of the slider it has to stay inside of it.
            let sharp = (round + (2.0 - round) * loupe).max(round - (right - end)).min(round);
            let half = self.c.snap(shape.x + round) - shape.x;
            self.c.clipped(Rect { w: half, ..shape }, |c| c.fill(part, round, color));
            let rest = Rect { x: shape.x + half, w: shape.w - half, ..shape };
            self.c.clipped(rest, |c| c.fill(part, sharp, color));
        } else {
            self.c.fill(part, round, color);
        }
        if contrast(t) {
            self.c.stroke(shape, round, 1.0, t.line);
        }
        let middle = r.y + radius;
        let whole = self.c.opacity;
        // First the old texts go, then the scale comes: they stand in the same places.
        let (old, new) = ((1.0 - 2.5 * loupe).max(0.0), ((loupe - 0.4) / 0.6).max(0.0));
        self.c.opacity = whole * old;
        match s.icon {
            Icon::Glyph(icon) => {
                let font = if r.h > 40.0 { LARGE } else { GLYPH };
                self.c.text(icon, font, r.x + radius, middle, Align::Center, on_color);
            }
            Icon::Layers(layers) => {
                for (icon, share) in layers.into_iter().filter(|(_, share)| *share > 0.0) {
                    self.c.text(icon, LARGE, r.x + radius, middle, Align::Center, on_color.fade(share));
                }
            }
            Icon::Image(image) => {
                let size = image.width as f32 / self.c.scale;
                let place =
                    Rect::new(self.c.snap(r.x + radius - size / 2.0), self.c.snap(middle - size / 2.0), size, size);
                self.c.image(image, place, 0.0);
            }
            Icon::Sun(level) => icons::sun(self.c, (r.x + radius, middle), r.h * 0.56, level / 100.0, on_color),
        }
        self.c.opacity = whole;
        let number = self.lang.percentage(s.level);
        let room = r.w - r.h - 14.0 - 12.0 - self.c.measure(&number, SMALL);
        let name = shortened(self.c.gfx(), s.name, SMALL, room).into_owned();
        // The texts are half on the filled part and half beside it, and each half needs its own color.
        for (clip, color) in
            [(Rect { w: part.w, ..shape }, on_color), (Rect { x: end, w: (right - end).max(0.0), ..shape }, t.text)]
        {
            self.c.clipped(clip, |c| {
                if old > 0.0 {
                    let color = color.fade(old);
                    c.text(&name, SMALL, r.x + r.h, middle, Align::Left, color);
                    c.text(&number, SMALL, r.x + r.w - 14.0, middle, Align::Right, color);
                }
                if new > 0.0 {
                    scale(c, shape, from.max(0.0)..to.min(100.0), &along, color.fade(new));
                    // The number takes the place of the icon, the scale needs all the rest.
                    c.text(&number, SMALL.bold(), r.x + radius + 2.0, middle, Align::Center, color.fade(new));
                }
            });
        }
        self.focus(shape, round, s.action);
    }

    /// Two buttons on the right, always there: nothing moves under the mouse. Returns what is left for the slider.
    fn fine_buttons(&mut self, r: Rect, s: &Slide) -> Rect {
        let (t, knob) = (self.t, Knob::of(s.action));
        let y = r.y + r.h / 2.0;
        for (more, icon, x) in [(false, glyph::MINUS, 46.0), (true, glyph::PLUS, 14.0)] {
            let (x, action) = (r.x + r.w - x, Action::Finer(knob, more));
            let circle = Rect::new(x - 14.0, y - 14.0, 28.0, 28.0);
            let (hover, press) = self.lit(action);
            let shape = circle.inflate(-GIVE * press);
            // The usual highlight is as light as the sheet, a button without a card would be lost on it.
            let lit = if contrast(t) { t.hover } else { t.text.fade(0.17) };
            self.c.fill(shape, shape.h / 2.0, off(t).mix(lit, hover));
            if contrast(t) {
                self.c.stroke(shape, shape.h / 2.0, 1.0, t.line);
            }
            self.c.text(icon, Font::icon(12.0), x, y, Align::Center, t.text);
            // The whole height answers, a small circle is easy to miss.
            self.hits.push(Hit { rect: Rect::new(x - 16.0, r.y, 32.0, r.h), action });
            self.focus(circle, 14.0, action);
        }
        Rect { w: r.w - FINE, ..r }
    }
}

/// A mark for every percent and a number for every fifth one.
fn scale(c: &mut Canvas, r: Rect, levels: Range<f32>, along: &impl Fn(f32) -> f32, color: Color) {
    let (left, right) = (r.x + r.h + 1.0, r.x + r.w);
    // At both ends they fade: there are the number and the round corner.
    let seen = |x: f32, near: f32, far: f32| ((x - left - near).min(right - far - x) / 12.0).clamp(0.0, 1.0);
    for level in levels.start.ceil() as i32..=levels.end.floor() as i32 {
        let (x, fifth) = (along(level as f32), level % 5 == 0);
        let tall = if fifth { 11.0 } else { 6.0 };
        let mark = Rect::new(c.snap(x - 0.5), r.y + r.h - tall, 1.0, tall);
        c.fill(mark, 0.0, color.fade(seen(x, -6.0, 6.0) * if fifth { 0.9 } else { 0.45 }));
        if fifth {
            let color = color.fade(seen(x, 6.0, 9.0));
            c.text(&level.to_string(), CAPTION, x, r.y + r.h / 2.0 - 4.0, Align::Center, color);
        }
    }
}

enum Icon<'a> {
    Glyph(&'a str),
    /// Pictures on top of each other and how much of each is seen.
    Layers([(&'a str, f32); 4]),
    Image(&'a Image),
    Sun(f32),
}

struct Slide<'a> {
    icon: Icon<'a>,
    name: &'a str,
    level: f32,
    muted: f32,
    /// From 0 to 1: the color of Windows.
    accent: f32,
    held: Held,
    /// Has buttons for one percent.
    fine: bool,
    action: Action,
    mute: Action,
}

/// One picture goes, another comes. In the middle both are whole: what they share doesn't blink.
fn leaving(t: f32) -> f32 {
    (2.0 - 2.0 * t).min(1.0)
}

fn coming(t: f32) -> f32 {
    (2.0 * t).min(1.0)
}

fn switch(c: &mut Canvas, icons: [&str; 2], turned: f32, font: Font, (x, y): (f32, f32), color: Color) {
    let shares = if icons[0] == icons[1] { [0.0, 1.0] } else { [leaving(turned), coming(turned)] };
    for (icon, share) in icons.into_iter().zip(shares).filter(|(_, share)| *share > 0.0) {
        c.text(icon, font, x, y, Align::Center, color.fade(share));
    }
}

fn segment(gfx: &Gfx, name: &str) -> f32 {
    gfx.width(name, SMALL).ceil() + 24.0
}

/// A long name ends with an ellipsis.
fn shortened<'a>(gfx: &Gfx, name: &'a str, font: Font, room: f32) -> Cow<'a, str> {
    if gfx.width(name, font) <= room {
        return name.into();
    }
    // Halving finds the place in a few steps: a track may have a very long name.
    let ends: Vec<usize> = name.char_indices().map(|(i, _)| i).collect();
    let cut = |end: usize| format!("{}…", name[..ends[end]].trim_end());
    let fits = ends.partition_point(|end| gfx.width(&format!("{}…", name[..*end].trim_end()), font) <= room);
    cut(fits.saturating_sub(1)).into()
}

// ---------------------------------------------------------------- where the mouse is on a slider

fn along(x: f32, left: f32, width: f32, knob: f32) -> (f32, f32) {
    let part = (x - left - knob / 2.0) / (width - knob) * 100.0;
    let over = if x < left { x - left } else { (x - left - width).max(0.0) };
    (part.clamp(0.0, 100.0), over)
}

/// The level under the mouse and how far the mouse is behind the edge: negative on the left.
pub fn level_at(action: Action, x: f32, fine: bool) -> (f32, f32) {
    let knob = if let Action::App(_) = action { APP } else { SLIDER };
    along(x, PAD, span(action, fine) + knob, knob)
}

/// Where the mouse is from one edge of a slider to the other, from 0 to 100.
pub fn across(action: Action, x: f32, fine: bool) -> f32 {
    along(x, PAD, span(action, fine) + if let Action::App(_) = action { APP } else { SLIDER }, 0.0).0
}

/// How many units there are between 0 and 100.
pub fn span(action: Action, fine: bool) -> f32 {
    let knob = if let Action::App(_) = action { APP } else { SLIDER };
    INNER - knob - if fine { FINE } else { 0.0 }
}

/// Which part of the track is under the mouse, from 0 to 1. `line` is the area for clicks.
pub fn seek_at(line: Rect, x: f32) -> f32 {
    along(x, line.x + AROUND, line.w - 2.0 * AROUND, 0.0).0 / 100.0
}

/// Rubber: the farther it is pulled, the less it gives.
pub fn pull(over: f32) -> f32 {
    over.signum() * (1.0 - (-over.abs() / 60.0).exp())
}

// ---------------------------------------------------------------- the main page

#[derive(Clone, Copy, PartialEq)]
enum Block {
    Player,
    Tiles,
    Buttons,
    Microphone,
    /// The slider of a monitor.
    Light(usize),
    Volume,
}

fn buttons_height(count: usize, captions: bool) -> f32 {
    let rows = count.div_ceil(COLUMNS) as f32;
    let name = if captions { NAME } else { 0.0 };
    rows * (ROUND + name) + (rows - 1.0).max(0.0) * 10.0 + 24.0
}

/// What stands in the window, from the top down.
fn blocks(s: &State) -> Vec<(Block, f32)> {
    let mut all = Vec::with_capacity(6);
    if let Some(track) = s.track.filter(|_| s.settings.player) {
        all.push((Block::Player, player_height(track)));
    }
    all.push((Block::Tiles, TILE));
    if !s.settings.buttons.is_empty() {
        all.push((Block::Buttons, buttons_height(s.settings.buttons.len(), s.settings.captions)));
    }
    if s.settings.microphone && s.sound.microphone.is_some() {
        all.push((Block::Microphone, SLIDER));
    }
    if s.settings.light {
        all.extend(sliders(s).into_iter().rev().map(|i| (Block::Light(i), SLIDER)));
    }
    all.push((Block::Volume, SLIDER));
    // On a small screen something has to go: other monitors first.
    let spare = |(block, _): &(Block, f32)| match block {
        Block::Light(i) => *i != s.own,
        _ => false,
    };
    while tall(&all) > s.room {
        let place = |wanted| all.iter().position(|(block, _)| *block == wanted);
        let Some(i) = all.iter().position(spare).or(place(Block::Microphone)).or(place(Block::Player)) else { break };
        all.remove(i);
    }
    all
}

fn tall(blocks: &[(Block, f32)]) -> f32 {
    PAD + blocks.iter().map(|(_, h)| h + GAP).sum::<f32>() - GAP + PAD + FOOTER
}

pub fn main_height(s: &State) -> f32 {
    tall(&blocks(s))
}

pub fn main_page(c: &mut Canvas, sheet: Sheet, s: &State) -> Vec<Hit> {
    let mut p = Page::new(c, sheet);
    let footer = p.footer();
    let room = match s.battery {
        Some(battery) => battery_link(&mut p, battery, footer),
        None => RIGHT - 24.0,
    };
    device_link(&mut p, s, footer, room);
    p.icon_button(glyph::SETTINGS, (RIGHT - 7.0, footer), Action::OpenSettings, p.t.text);
    // From the bottom up: the slider stays under the mouse while the window grows.
    let mut y = p.height - FOOTER - PAD;
    let spare = p.height - main_height(s).min(MOST).min(s.room);
    for (block, height) in blocks(s).into_iter().rev() {
        let height = if block == Block::Player { on_the_way(s.change, height, spare, player_height) } else { height };
        y -= height;
        match block {
            Block::Player => player(&mut p, s, y, height),
            Block::Tiles => tiles(&mut p, s, y),
            Block::Buttons => buttons(&mut p, s, y, height),
            Block::Microphone => microphone(&mut p, s, y),
            Block::Light(i) => slider(&mut p, s, i, y),
            Block::Volume => volume(&mut p, s, y),
        }
        y -= GAP;
    }
    p.hits
}

/// Only the volume. When the window opens, it stays where it was.
pub fn peek_page(c: &mut Canvas, sheet: Sheet, s: &State) -> Vec<Hit> {
    let mut p = Page::new(c, sheet);
    let y = p.height - PAD - SLIDER;
    volume(&mut p, s, y);
    p.hits
}

/// The speaker and its waves. All from 0 to 1.
#[derive(Clone, Copy, PartialEq)]
pub struct Speaker {
    muted: f32,
    louder: f32,
    loudest: f32,
}

impl Speaker {
    pub fn new(on: &[f32; Flag::COUNT]) -> Self {
        let on = |flag: Flag| on[flag.index()];
        Self { muted: on(Flag::Muted), louder: on(Flag::Louder), loudest: on(Flag::Loudest) }
    }

    /// Pictures on top of each other and how much of each is seen.
    fn layers(self) -> [(&'static str, f32); 4] {
        let Self { muted, louder, loudest } = self;
        let heard = leaving(muted);
        [
            (glyph::VOLUME[0], heard * leaving(louder)),
            (glyph::VOLUME[1], heard * coming(louder) * leaving(loudest)),
            (glyph::VOLUME[2], heard * coming(loudest)),
            (glyph::MUTED, coming(muted)),
        ]
    }
}

fn volume(p: &mut Page, s: &State, y: f32) {
    let r = Rect::new(PAD, y, INNER, SLIDER);
    if s.sound.volume.is_none() {
        p.c.fill(r, SLIDER / 2.0, off(p.t));
        p.c.text(p.lang.no_output, SMALL, WIDTH / 2.0, y + SLIDER / 2.0, Align::Center, p.t.muted);
        return;
    }
    let icon = Icon::Layers(Speaker::new(s.on).layers());
    p.slider(
        r,
        Slide {
            icon,
            name: "",
            level: s.level,
            muted: s.on(Flag::Muted),
            accent: s.on(Flag::Accent),
            held: s.held,
            fine: s.settings.fine,
            action: Action::Level,
            mute: Action::Mute,
        },
    );
}

fn microphone(p: &mut Page, s: &State, y: f32) {
    let muted = s.on(Flag::Button(Kind::Microphone));
    p.slider(
        Rect::new(PAD, y, INNER, SLIDER),
        Slide {
            icon: Icon::Layers([
                (glyph::MICROPHONE, leaving(muted)),
                (glyph::MICROPHONE_OFF, coming(muted)),
                ("", 0.0),
                ("", 0.0),
            ]),
            name: "",
            level: s.microphone,
            muted,
            accent: s.on(Flag::Accent),
            held: s.held,
            fine: s.settings.fine,
            action: Action::MicrophoneLevel,
            mute: Action::MuteMicrophone,
        },
    );
}

/// The charge beside the settings. Gives back where it begins.
fn battery_link(p: &mut Page, battery: Battery, y: f32) -> f32 {
    let text = p.lang.percentage(battery.percent as f32);
    let wide = icons::BATTERY.0 + 6.0 + p.c.measure(&text, SMALL).ceil();
    let left = p.c.snap(RIGHT - 32.0 - wide);
    p.button(Rect::new(left - 8.0, y - 16.0, wide + 16.0, 32.0), 16.0, Action::PowerSettings);
    // The digits stand a little under the middle of the line, and the battery stands beside them.
    icons::battery(p.c, (left, y + 0.5), battery, p.t.text);
    p.c.text(&text, SMALL, left + icons::BATTERY.0 + 6.0, y, Align::Left, p.t.text);
    left - 8.0
}

/// Where the sound goes. It opens the page with the devices and the programs.
fn device_link(p: &mut Page, s: &State, y: f32, end: f32) {
    let t = p.t;
    let device = s.sound.device();
    let name = device.map_or(p.lang.sound, |d| &d.name);
    let room = (end - (MARGIN - 10.0) - 68.0).min(210.0);
    let name = shortened(p.c.gfx(), name, SMALL, room).into_owned();
    let wide = p.c.measure(&name, SMALL).ceil();
    p.button(Rect::new(MARGIN - 10.0, y - 16.0, wide + 68.0, 32.0), 16.0, Action::OpenSound);
    let (icon, look) = device.map_or((Form::default().icon(), None), |d| (d.form.icon(), d.look));
    p.device(icon, look, (MARGIN + 7.0, y), t.text);
    p.c.text(&name, SMALL, MARGIN + 24.0, y, Align::Left, t.text);
    p.c.text(glyph::NEXT, Font::icon(10.0), MARGIN + 24.0 + wide + 13.0, y, Align::Center, t.muted);
}

// The player.

/// How much larger than the line with the position the area for clicks is.
const AROUND: f32 = 4.0;

fn player_height(track: &Track) -> f32 {
    SONG_TOP + if track.length.is_some() { TIMELINE } else { 0.0 } + CONTROLS
}

/// How tall the card is while one track gives its place to another. The window is still `spare` away from its new
/// height, and the card takes that: so nothing under it moves.
fn on_the_way(change: Option<Change>, to: f32, spare: f32, size: impl Fn(&Track) -> f32) -> f32 {
    let from = change.and_then(|c| c.before).map_or(to, size);
    (to + spare).clamp(from.min(to), from.max(to))
}

/// Where the names of a track end, if they are changing in a window of this height. Above that line the card melts
/// by itself, see `stage`, below it the window has to do it.
pub fn names_end(s: &State, height: f32, main: bool) -> Option<f32> {
    s.change.and_then(|c| c.before)?;
    let track = s.track?;
    if main {
        return s.settings.player.then_some(PAD + SONG_TOP);
    }
    let time = if track.length.is_some() { TIMELINE - 2.0 } else { 0.0 };
    Some(HEADER + stage_on_page(s, track, height) - 4.0 - CONTROLS - time)
}

/// The colors on a cover: white on its dark shade, whatever the theme is. Without a cover it is a card like others.
fn tones(t: &Theme, track: &Track) -> Theme {
    match &track.cover {
        Some(cover) if !contrast(t) => {
            let dark = Theme::new(true, None);
            Theme { accent: dark.text, on_accent: cover.shade, sheet: cover.shade, ..dark }
        }
        _ => *t,
    }
}

/// Somewhere between the colors of two tracks.
fn between(a: &Theme, b: &Theme, done: f32) -> Theme {
    let m = |f: fn(&Theme) -> Color| f(a).mix(f(b), done);
    Theme {
        text: m(|t| t.text),
        muted: m(|t| t.muted),
        faint: m(|t| t.faint),
        hover: m(|t| t.hover),
        pressed: m(|t| t.pressed),
        accent: m(|t| t.accent),
        on_accent: m(|t| t.on_accent),
        sheet: m(|t| t.solid().sheet),
        ..*b
    }
}

/// A card with the blurred cover, and on it what `song` draws for a track and what `rest` draws once. When the track
/// changes, the old one leaves to the left and the new one comes from the right.
fn stage(p: &mut Page, s: &State, r: Rect, song: impl Fn(&mut Page, &Track), rest: impl FnOnce(&mut Page, &Track)) {
    let Some(track) = s.track else { return };
    let whole = p.c.opacity;
    let Change { before, done, same } = s.change.unwrap_or(Change { before: None, done: 1.0, same: true });
    if before.is_none() {
        // Nothing was here, so all of it comes at once.
        p.c.opacity *= done;
    }
    let seen = p.c.opacity;
    let t = *p.t;
    p.card(r);
    let mut back = |cover: Option<&Arc<Cover>>, share: f32| {
        if let Some(cover) = cover.filter(|_| !contrast(&t)) {
            p.c.opacity = seen * share;
            p.c.image(&cover.back, r, RADIUS);
            p.c.opacity = seen;
        }
    };
    let new = track.cover.as_ref();
    if let Some(before) = before {
        // Under a new cover the old one stays whole, or the card would shine through both.
        back(before.cover.as_ref(), if new.is_some() { 1.0 } else { 1.0 - done });
        back(new, done);
    } else {
        back(new, 1.0);
    }
    let after = tones(&t, track);
    let shift = p.c.shift;
    let part = |p: &mut Page, track: &Track, tones: &Theme, share: f32, by: f32| {
        (p.c.opacity, p.c.shift) = (seen * share, shift + by);
        p.toned(tones, |p| song(p, track));
        (p.c.opacity, p.c.shift) = (seen, shift);
    };
    match before {
        Some(before) => {
            let way = if same { 0.0 } else { SONG };
            // Two names over each other can't be read, so the new one waits until the old one has gone.
            let (old, new) =
                if same { (1.0 - done, done) } else { ((1.0 - 2.0 * done).max(0.0), (2.0 * done - 1.0).max(0.0)) };
            part(p, before, &tones(&t, before), old, -way * done);
            part(p, track, &after, new, way * (1.0 - done));
        }
        None => part(p, track, &after, 1.0, 0.0),
    }
    let now = before.map_or(after, |b| between(&tones(&t, b), &after, done));
    p.toned(&now, |p| rest(p, track));
    p.c.opacity = whole;
}

fn player(p: &mut Page, s: &State, y: f32, height: f32) {
    let r = Rect::new(PAD, y, INNER, height);
    let Some(track) = s.track else { return };
    // The others stand in the corner, the rest of them are on the page.
    let corner = track.others.len().min(3) as f32 * 30.0;
    let corner_at = |i: usize| (r.x + r.w - 26.0 - 30.0 * i as f32, r.y + 25.0);
    p.hits.push(Hit { rect: Rect { h: SONG_TOP - 4.0, ..r }, action: Action::OpenPlayer });
    let song = |p: &mut Page, track: &Track| {
        let place = Rect::new(p.c.snap(r.x + 14.0), p.c.snap(r.y + 14.0), COVER, COVER);
        art(p, track.cover.as_ref().map(|c| &c.small), place, 12.0);
        let x = place.x + COVER + 14.0;
        let room = r.x + r.w - 14.0 - x;
        let (artist, album) = (!track.artist.is_empty(), !track.album.is_empty());
        let top = r.y + 14.0;
        mark(p, &track.program, s, (x + MARK / 2.0, top + 11.0));
        let wide = p.line(&track.program.name, CAPTION, (x + 25.0, top + 11.0), room - 41.0 - corner, p.t.muted);
        p.c.text(glyph::NEXT, Font::icon(9.0), x + 25.0 + wide + 10.0, top + 11.5, Align::Center, p.t.muted);
        // Fewer lines stand a bit apart from each other.
        let lines = match (artist, album) {
            (true, true) => [37.0, 57.0, 75.0],
            (true, false) => [44.0, 66.0, 0.0],
            (false, true) => [44.0, 0.0, 66.0],
            _ => [52.0, 0.0, 0.0],
        };
        p.line(&track.title, HEADLINE, (x, top + lines[0]), room, p.t.text);
        if artist {
            p.line(&track.artist, SMALL, (x, top + lines[1]), room, p.t.muted.mix(p.t.text, 0.5));
        }
        if album {
            p.line(&track.album, CAPTION, (x, top + lines[2]), room, p.t.muted);
        }
        for (i, other) in track.others.iter().take(3).enumerate() {
            mark(p, &other.program, s, corner_at(i));
        }
    };
    stage(p, s, r, song, |p, track| {
        let (hover, press) = p.lit(Action::OpenPlayer);
        if hover > 0.0 {
            let place = Rect::new(r.x + 6.0, r.y + 6.0, r.w - 12.0, COVER + 16.0).inflate(-GIVE * press);
            p.c.fill(place, 16.0, p.t.hover.mix(p.t.pressed, press).fade(hover * 0.7));
        }
        p.focus(Rect::new(r.x + 8.0, r.y + 8.0, r.w - 16.0, COVER + 12.0), 14.0, Action::OpenPlayer);
        for i in 0..track.others.len().min(3) {
            let at = corner_at(i);
            p.button(Rect::new(at.0 - 14.0, at.1 - 14.0, 28.0, 28.0), 14.0, Action::Choose(i));
        }
        // From the bottom up, there it stands still while the card grows.
        let y = r.y + r.h - CONTROLS;
        if let Some(length) = track.length {
            timeline(p, s, track, length, y - TIMELINE + 8.0);
        }
        controls(p, s, track, y + PLAY / 2.0 - 2.0, false);
    });
}

fn art(p: &mut Page, cover: Option<&Image>, place: Rect, radius: f32) {
    match cover {
        Some(cover) => p.c.image(cover, place, radius),
        None => {
            p.c.fill(place, radius, off(p.t));
            let (x, y) = (place.x + place.w / 2.0, place.y + place.h / 2.0);
            p.c.text(glyph::MUSIC, Font::icon(place.h * 0.36), x, y, Align::Center, p.t.muted);
        }
    }
}

/// The program in the mixer of Windows that belongs to a player.
pub fn mixer(sound: &Sound, program: &Program) -> Option<usize> {
    sound.apps.iter().position(|app| program.plays(app))
}

/// A small icon of a program.
fn mark(p: &mut Page, program: &Program, s: &State, (x, y): (f32, f32)) {
    // Those that are not in the Start menu may still have an icon in the mixer.
    let other = || mixer(s.sound, program).and_then(|i| s.sound.apps[i].icon.as_ref());
    match program.icon.as_ref().or_else(other) {
        Some(image) => {
            let size = image.width as f32 / p.c.scale;
            let place = Rect::new(p.c.snap(x - size / 2.0), p.c.snap(y - size / 2.0), size, size);
            p.c.image(image, place, 0.0);
        }
        None => drop(p.c.text(glyph::MUSIC, GLYPH, x, y, Align::Center, p.t.text)),
    }
}

/// The position: how much is over, the line and the whole length.
fn timeline(p: &mut Page, s: &State, track: &Track, length: f64, y: f32) {
    let seen = p.c.opacity;
    if let Some(Change { before: Some(before), done, .. }) = s.change
        && before.length.is_none()
    {
        // The card makes room for the line first.
        p.c.opacity *= (2.0 * done - 1.0).max(0.0);
    }
    let t = p.t;
    let whole = minutes(length);
    // The line must not tremble while the seconds run, so there is always room for the widest digits.
    let digits: String = whole.chars().map(|c| if c.is_ascii_digit() { '0' } else { c }).collect();
    let wide = p.c.measure(&digits, TINY).ceil() + 12.0;
    let (from, to) = (PAD + 16.0, PAD + INNER - 16.0);
    p.c.text(&minutes(s.position), TINY, from, y, Align::Left, t.muted);
    p.c.text(&whole, TINY, to, y, Align::Right, t.muted);
    let (x, w) = (from + wide, to - from - 2.0 * wide);
    let held = if s.held.action == Some(Action::Seek) { s.held.grip } else { 0.0 };
    let near = if track.seekable { p.lit(Action::Seek).0.max(held) } else { 0.0 };
    let thick = 4.0 + 2.0 * near;
    let line = Rect::new(x, y - thick / 2.0, w, thick);
    let part = (s.position / length).clamp(0.0, 1.0) as f32;
    p.c.fill(line, thick / 2.0, t.faint);
    p.c.fill(Rect { w: (w * part).max(thick), ..line }, thick / 2.0, t.text);
    if track.seekable {
        // Something to take hold of.
        let r = 7.0 * near;
        p.c.fill(Rect::new(x + w * part - r, y - r, 2.0 * r, 2.0 * r), r, t.text);
        let rect = Rect::new(x - AROUND, y - 12.0, w + 2.0 * AROUND, 24.0);
        p.hits.push(Hit { rect, action: Action::Seek });
        p.focus(line, thick / 2.0, Action::Seek);
    }
    p.c.opacity = seen;
}

/// What stands at the ends of the row in the window, where there is room only for one button on each side.
fn ends(track: &Track) -> [Option<Action>; 2] {
    let jump = |by| track.moves().then_some(Action::Jump(by));
    // Nobody shuffles films and long recordings, and there is something to look for in them.
    let long = track.video || track.length.is_some_and(|l| l >= 1200.0);
    let pick = |has: bool, action, by| if has && !(long && track.moves()) { Some(action) } else { jump(by) };
    [pick(track.shuffle.is_some(), Action::Shuffle, -10), pick(track.repeat.is_some(), Action::Repeat, 30)]
}

/// The buttons. A `wide` row has room for all of them.
fn controls(p: &mut Page, s: &State, track: &Track, y: f32, wide: bool) {
    let t = *p.t;
    let middle = WIDTH / 2.0;
    let place = Rect::new(middle - PLAY / 2.0, y - PLAY / 2.0, PLAY, PLAY);
    let (hover, press) = p.lit(Action::PlayPause);
    let (color, on_color) = ink(&t, 0.0);
    p.c.fill(place.inflate(hover - (GIVE + 1.0) * press), PLAY / 2.0, color);
    p.hits.push(Hit { rect: place, action: Action::PlayPause });
    p.focus(place, PLAY / 2.0, Action::PlayPause);
    let icons = [glyph::PLAY, glyph::PAUSE];
    switch(p.c, icons, s.on(Flag::Playing), Font::icon(18.0), (middle, y), on_color);

    let step = if wide { [50.0, 94.0, 136.0] } else { [56.0, 0.0, 128.0] };
    for (icon, side, action, can) in
        [(glyph::PREVIOUS, -1.0, Action::Previous, track.previous), (glyph::SKIP, 1.0, Action::Next, track.next)]
    {
        let at = (middle + side * step[0], y);
        if can {
            p.icon_button(icon, at, action, t.text);
        } else {
            p.c.text(icon, GLYPH, at.0, at.1, Align::Center, t.faint);
        }
    }
    let mut extra = |action: Option<Action>, at: f32| match action {
        Some(Action::Shuffle) => {
            mode(p, [glyph::SHUFFLE; 2], (s.on(Flag::Shuffle), 0.0), (middle + at, y), Action::Shuffle);
        }
        Some(Action::Repeat) => {
            let on = (s.on(Flag::Repeat), s.on(Flag::RepeatOne));
            mode(p, [glyph::REPEAT, glyph::REPEAT_ONE], on, (middle + at, y), Action::Repeat);
        }
        Some(action @ Action::Jump(by)) => {
            let icon = if by < 0 { glyph::BACK_10 } else { glyph::FORWARD_30 };
            p.icon_button(icon, (middle + at, y), action, t.text);
        }
        _ => {}
    };
    if wide {
        let jump = |by| track.moves().then_some(Action::Jump(by));
        extra(track.shuffle.map(|_| Action::Shuffle), -step[2]);
        extra(jump(-10), -step[1]);
        extra(jump(30), step[1]);
        extra(track.repeat.map(|_| Action::Repeat), step[2]);
    } else {
        let [left, right] = ends(track);
        extra(left, -step[2]);
        extra(right, step[2]);
    }
}

/// A button that stays on: brighter and with a dot under it. `on` and `turned` from 0 to 1.
fn mode(p: &mut Page, icons: [&str; 2], (on, turned): (f32, f32), at: (f32, f32), action: Action) {
    let t = p.t;
    p.icon_switch(icons, turned, at, action, t.muted.mix(t.text, on));
    let r = 2.0 * on;
    p.c.fill(Rect::new(at.0 - r, at.1 + 13.0 - r, 2.0 * r, 2.0 * r), r, t.text);
}

// ---------------------------------------------------------------- the page of the player

/// The album, the place on it and the genre, in one line.
fn details(track: &Track) -> String {
    let number = track.number.map(|(number, count)| format!("{number}/{count}"));
    let all = [Some(track.album.clone()), number, Some(track.genre.clone())];
    all.into_iter().flatten().filter(|part| !part.is_empty()).collect::<Vec<_>>().join(" · ")
}

fn stage_height(track: &Track) -> f32 {
    let details = if details(track).is_empty() { 0.0 } else { DETAILS };
    let artist = if track.artist.is_empty() { 0.0 } else { DETAILS };
    let time = if track.length.is_some() { TIMELINE } else { 0.0 };
    16.0 + LARGE_COVER + 48.0 + artist + details + time + CONTROLS + 4.0
}

/// The tallest the card with the cover may be.
const TALLEST_STAGE: f32 = 16.0 + LARGE_COVER + 48.0 + 2.0 * DETAILS + TIMELINE + CONTROLS + 4.0;

fn player_content(s: &State) -> f32 {
    let Some(track) = s.track else { return 0.0 };
    let volume = if mixer(s.sound, &track.program).is_some() { GAP + APP } else { 0.0 };
    let others = if track.others.is_empty() { 0.0 } else { 6.0 + LABEL + track.others.len() as f32 * DEVICE };
    stage_height(track) + volume + others + PAD
}

fn stage_on_page(s: &State, track: &Track, height: f32) -> f32 {
    on_the_way(s.change, stage_height(track), height - player_page_height(s).min(TALLEST).min(s.room), stage_height)
}

pub fn player_page_height(s: &State) -> f32 {
    HEADER + player_content(s) + FOOTER
}

pub fn player_page(c: &mut Canvas, sheet: Sheet, s: &State) -> Vec<Hit> {
    let lang = sheet.lang;
    let mut p = Page::new(c, sheet);
    p.header(lang.player);
    let Some(track) = s.track else {
        p.footer();
        return p.hits;
    };
    let app = mixer(s.sound, &track.program);
    let stage = stage_on_page(s, track, p.height);
    // No bar beside a page that has room and only waits for the window to grow.
    let whole = if player_page_height(s) <= TALLEST.min(s.room) { 0.0 } else { player_content(s) };
    p.scrolled(p.height - FOOTER, whole, |p, top| {
        let mut y = top + stage;
        large(p, s, Rect::new(PAD, top, INNER, y - top));
        if let Some(i) = app {
            program(p, s, i, &s.sound.apps[i], y + GAP);
            y += GAP + APP;
        }
        if track.others.is_empty() {
            return;
        }
        y += 6.0;
        p.c.text(lang.other_players, CAPTION, MARGIN, y + LABEL / 2.0 - 2.0, Align::Left, p.t.muted);
        y += LABEL;
        p.card(Rect::new(PAD, y, INNER, track.others.len() as f32 * DEVICE));
        for (i, other) in track.others.iter().enumerate() {
            let r = Rect::new(PAD, y + i as f32 * DEVICE, INNER, DEVICE);
            let middle = r.y + DEVICE / 2.0;
            p.button(r, RADIUS, Action::Choose(i));
            p.c.fill(Rect::new(r.x + 11.0, middle - 18.0, 36.0, 36.0), 18.0, off(p.t));
            mark(p, &other.program, s, (r.x + 29.0, middle));
            let room = r.w - 58.0 - 52.0;
            p.line(&other.title, BODY, (r.x + 58.0, middle - 9.0), room, p.t.text);
            let who = [&other.program.name, &other.artist];
            let who: Vec<_> = who.into_iter().filter(|w| !w.is_empty()).map(String::as_str).collect();
            p.line(&who.join(" · "), CAPTION, (r.x + 58.0, middle + 10.0), room, p.t.muted);
            let icon = if other.playing { glyph::PAUSE } else { glyph::PLAY };
            p.icon_button(icon, (r.x + r.w - 27.0, middle), Action::Toggle(i), p.t.text);
        }
    });
    if track.program.listed || app.is_some() {
        let name = fill(lang.open_program, [("app", &track.program.name)]);
        let name = shortened(p.c.gfx(), &name, SMALL, RIGHT - MARGIN).into_owned();
        p.footer_link(&name, Action::ShowPlayer);
    } else {
        p.footer();
    }
    p.hits
}

/// The card with everything about the track.
fn large(p: &mut Page, s: &State, r: Rect) {
    let middle = r.x + r.w / 2.0;
    let song = |p: &mut Page, track: &Track| {
        let image = track.cover.as_ref().map(|c| &c.large);
        let wide = image.map_or(LARGE_COVER, |i| i.width as f32 / p.c.scale);
        let place = Rect::new(p.c.snap(middle - wide / 2.0), p.c.snap(r.y + 16.0), wide, LARGE_COVER);
        art(p, image, place, 14.0);
        let mut y = place.y + LARGE_COVER + 25.0;
        let details = details(track);
        let lines = [
            (&track.title, HEADLINE, p.t.text, 22.0),
            (&track.artist, BODY, p.t.muted.mix(p.t.text, 0.5), DETAILS),
            (&details, CAPTION, p.t.muted, DETAILS),
        ];
        for (text, font, color, step) in lines.into_iter().filter(|line| !line.0.is_empty()) {
            let text = shortened(p.c.gfx(), text, font, r.w - 32.0).into_owned();
            p.c.text(&text, font, middle, y, Align::Center, color);
            y += step;
        }
    };
    stage(p, s, r, song, |p, track| {
        if let Some(speed) = track.speed.filter(|_| track.paced) {
            let text = format!("{}×", (speed * 100.0).round() / 100.0);
            let place = Rect::new(r.x + r.w - 58.0, r.y + 12.0, 46.0, 26.0);
            p.c.fill(place, 13.0, off(p.t));
            p.button(place, 13.0, Action::Speed);
            p.c.text(&text, CAPTION, place.x + place.w / 2.0, place.y + 13.0, Align::Center, p.t.text);
        }
        let y = r.y + r.h - CONTROLS - 4.0;
        if let Some(length) = track.length {
            timeline(p, s, track, length, y - TIMELINE + 8.0);
        }
        controls(p, s, track, y + PLAY / 2.0 - 2.0, true);
    });
}

pub fn minutes(seconds: f64) -> String {
    let all = seconds.max(0.0) as u64;
    match all / 3600 {
        0 => format!("{}:{:02}", all / 60, all % 60),
        hours => format!("{hours}:{:02}:{:02}", all / 60 % 60, all % 60),
    }
}

// The network and Bluetooth.

fn tiles(p: &mut Page, s: &State, y: f32) {
    let lang = p.lang;
    let net = s.network;
    let icon = match (net.bars, net.reach) {
        (Some(bars), _) => glyph::WIFI[(bars.saturating_sub(2) as usize).min(3)],
        (None, Reach::None) => glyph::GLOBE,
        (None, _) => glyph::ETHERNET,
    };
    let state = match net.reach {
        Reach::Internet => net.name.as_str(),
        Reach::Local => lang.no_internet,
        Reach::None if net.wifi == Some(false) => lang.wifi_off,
        Reach::None => lang.not_connected,
    };
    tile(p, (PAD, y), icon, s.on(Flag::Network), (lang.internet, state), (Action::Network, Action::Networks));
    if net.bars.is_some() {
        // A weak signal has only the inner arcs, and alone they look like a small icon that has slipped down.
        let color = p.t.text.mix(p.t.on_accent, s.on(Flag::Network)).fade(0.35);
        p.c.text(glyph::WIFI[3], LARGE, PAD + 30.0, y + TILE / 2.0, Align::Center, color);
    }

    let blue = s.bluetooth;
    let device = blue.connected();
    let known = match (blue.on, device) {
        (None, _) => lang.no_adapter,
        (Some(false), _) => lang.off,
        (_, Some(d)) => d.name.as_str(),
        _ if blue.devices.iter().any(|d| d.link == Link::Busy) => lang.connecting,
        _ => lang.on,
    };
    let at = (PAD + (INNER + GAP) / 2.0, y);
    let names = (lang.bluetooth, known);
    tile(p, at, glyph::BLUETOOTH, s.on(Flag::Bluetooth), names, (Action::Bluetooth, Action::OpenDevices));
    if let Some(battery) = device.and_then(|d| d.battery).filter(|_| blue.on == Some(true)) {
        let end = at.0 + (INNER - GAP) / 2.0 - 12.0;
        p.c.text(&lang.percentage(battery as f32), TINY, end, y + TILE / 2.0 - 8.0, Align::Right, p.t.muted);
    }
}

/// The circle switches, the rest opens a list. That is how it works in One UI.
fn tile(p: &mut Page, (x, y): (f32, f32), icon: &str, on: f32, (name, state): (&str, &str), actions: (Action, Action)) {
    let t = p.t;
    let r = Rect::new(x, y, (INNER - GAP) / 2.0, TILE);
    p.card(r);
    p.button(r, RADIUS, actions.1);
    let text = x + 58.0;
    let room = r.x + r.w - text - 10.0;
    p.line(name, BODY.bold(), (text, y + TILE / 2.0 - 9.0), room, t.text);
    p.line(state, CAPTION, (text, y + TILE / 2.0 + 10.0), room, t.muted);
    p.round([icon; 2], (x + 30.0, y + TILE / 2.0), 40.0, on, actions.0);
}

// The round buttons.

fn face(kind: Kind, lang: Lang, on: bool) -> (&'static str, &'static str) {
    match kind {
        Kind::Quiet => (glyph::QUIET, lang.quiet),
        Kind::Night => (glyph::NIGHT, lang.night),
        Kind::Microphone => (if on { glyph::MICROPHONE_OFF } else { glyph::MICROPHONE }, lang.microphone),
        Kind::Capture => (glyph::CAPTURE, lang.capture),
        Kind::Dark => (glyph::DARK, lang.dark),
        Kind::Awake => (glyph::AWAKE, lang.awake),
        Kind::Project => (glyph::PROJECT, lang.project),
        Kind::Screen => (glyph::MONITOR, lang.screen),
        Kind::Schedule => (glyph::CLOCK, lang.schedule),
        Kind::Saver => (glyph::SAVER, lang.saver),
        Kind::Airplane => (glyph::AIRPLANE, lang.airplane),
        Kind::Hotspot => (glyph::HOTSPOT, lang.hotspot),
    }
}

/// The middle of a round button on a card that begins at `top`.
fn cell(i: usize, count: usize, top: f32, name: f32) -> (f32, f32) {
    // Fewer than a row: they share the whole width.
    let columns = count.clamp(1, COLUMNS);
    let wide = COLUMNS as f32 * CELL / columns as f32;
    let (column, row) = ((i % COLUMNS) as f32, (i / COLUMNS) as f32);
    (PAD + 8.0 + wide * (column + 0.5), top + 12.0 + ROUND / 2.0 + row * (ROUND + name + 10.0))
}

fn buttons(p: &mut Page, s: &State, y: f32, height: f32) {
    p.card(Rect::new(PAD, y, INNER, height));
    let name = if s.settings.captions { NAME } else { 0.0 };
    let count = s.settings.buttons.len();
    for (i, kind) in s.settings.buttons.iter().enumerate() {
        let at = cell(i, count, y, name);
        let on = s.on(Flag::Button(*kind));
        let ((off, caption), (on_icon, _)) = (face(*kind, p.lang, false), face(*kind, p.lang, true));
        p.round([off, on_icon], at, ROUND, on, Action::Button(*kind));
        if s.settings.captions {
            p.c.text(caption, TINY, at.0, at.1 + ROUND / 2.0 + 12.0, Align::Center, p.t.muted);
        }
    }
}

// ---------------------------------------------------------------- sound

/// How much of a list is seen. Without a chosen device there is nothing to close it to.
fn unfolded(sound: &Sound, side: Side, picker: Picker) -> f32 {
    if side.list(sound).1.is_none() { 1.0 } else { picker.seen }
}

fn list_height(sound: &Sound, side: Side, picker: Picker) -> f32 {
    match side.list(sound).0.len() {
        0 => 0.0,
        count => ROW + (count - 1) as f32 * ROW * unfolded(sound, side, picker),
    }
}

/// The outputs, the programs and the inputs. What is empty has no height.
fn sound_parts(sound: &Sound, pickers: [Picker; 2]) -> [f32; 3] {
    let list = |side: Side| list_height(sound, side, pickers[side as usize]);
    [list(Side::Output), sound.apps.len() as f32 * (APP + 6.0), list(Side::Input)]
}

/// Some of the parts with their names.
fn stacked(parts: &[f32]) -> f32 {
    parts.iter().filter(|h| **h > 0.0).map(|h| LABEL + h + 8.0).sum()
}

fn sound_content(parts: [f32; 3]) -> f32 {
    stacked(&parts) + 4.0
}

pub fn sound_height(s: &State) -> f32 {
    HEADER + sound_content(sound_parts(s.sound, s.pickers)) + FOOTER
}

/// Where the page has to be scrolled to show a list. `height` is the one of the window.
fn scroll_to(parts: [f32; 3], side: Side, scroll: f32, height: f32) -> f32 {
    let place = if side == Side::Output { 0 } else { 2 };
    let (top, end) = (stacked(&parts[..place]), stacked(&parts[..=place]) + 4.0);
    scroll.max(end - (height - HEADER - FOOTER)).min(top)
}

pub fn scroll_to_list(s: &State, side: Side, scroll: f32, height: f32) -> f32 {
    scroll_to(sound_parts(s.sound, s.pickers), side, scroll, height)
}

pub fn sound_page(c: &mut Canvas, sheet: Sheet, s: &State) -> Vec<Hit> {
    let (t, lang) = (sheet.theme, sheet.lang);
    let mut p = Page::new(c, sheet);
    p.header(lang.sound);
    let parts = sound_parts(s.sound, s.pickers);
    p.scrolled(p.height - FOOTER, sound_content(parts), |p, top| {
        let mut y = top;
        for (part, name) in [lang.output, lang.programs, lang.input].into_iter().enumerate() {
            let tall = parts[part];
            if tall == 0.0 {
                continue;
            }
            p.c.text(name, CAPTION, MARGIN, y + LABEL / 2.0 - 2.0, Align::Left, t.muted);
            y += LABEL;
            match part {
                0 => picker(p, s, Side::Output, Rect::new(PAD, y, INNER, tall)),
                1 => {
                    for (i, app) in s.sound.apps.iter().enumerate() {
                        program(p, s, i, app, y + i as f32 * (APP + 6.0));
                    }
                }
                _ => picker(p, s, Side::Input, Rect::new(PAD, y, INNER, tall)),
            }
            y += tall + 8.0;
        }
    });
    p.footer_link(lang.sound_settings, Action::SoundSettings);
    p.hits
}

/// The card is a hole over the list: closed, it shows the chosen device, and it opens in both directions from there.
/// Nothing in the list moves against the rest, so the eye doesn't lose the row.
fn picker(p: &mut Page, s: &State, side: Side, card: Rect) {
    let (list, chosen) = side.list(s.sound);
    let picker = s.pickers[side as usize];
    let (seen, open) = (unfolded(s.sound, side, picker), picker.open || chosen.is_none());
    let top = card.y - chosen.unwrap_or(0) as f32 * ROW * (1.0 - seen);
    p.card(card);
    if seen > 0.0 && seen < 1.0 {
        p.clipped(card, |p| rows(p, s, side, top));
    } else if seen == 1.0 {
        rows(p, s, side, top);
    } else if let Some(i) = chosen {
        row(p, s, side, i, card);
    }
    // There is something to choose from. While the list moves, the second click of a double one must not hit a device.
    if list.len() > 1 && chosen.is_some() && !(open && seen == 1.0) {
        p.hits.push(Hit { rect: card, action: Action::Unfold(side) });
        p.focus(card, RADIUS, Action::Unfold(side));
    }
}

fn rows(p: &mut Page, s: &State, side: Side, top: f32) {
    for i in 0..side.list(s.sound).0.len() {
        row(p, s, side, i, Rect::new(PAD, top + i as f32 * ROW, INNER, ROW));
    }
}

fn row(p: &mut Page, s: &State, side: Side, i: usize, r: Rect) {
    let t = p.t;
    let ((list, chosen), picker) = (side.list(s.sound), s.pickers[side as usize]);
    let (device, action, seen) = (&list[i], side.device(i), unfolded(s.sound, side, picker));
    let on = match i {
        _ if chosen == Some(i) => picker.mark,
        _ if picker.before == Some(i) => 1.0 - picker.mark,
        _ => 0.0,
    };
    if list.len() > 1 {
        p.shine(r, RADIUS, action, seen);
        if picker.open || chosen.is_none() {
            p.hits.push(Hit { rect: r, action });
            p.focus(r, RADIUS, action);
        }
        if chosen == Some(i) {
            p.shine(r, RADIUS, Action::Unfold(side), 1.0 - seen);
        }
    }
    let (middle, end) = (r.y + ROW / 2.0, r.x + r.w - 24.0);
    // A closed list has nothing to tell the chosen device from.
    let color = t.text.mix(t.accent, on * seen);
    p.device(device.form.icon(), device.look, (r.x + 24.0, middle), color);
    p.line(&device.name, SMALL, (r.x + 46.0, middle), r.w - 46.0 - 44.0, t.text);
    if list.len() > 1 {
        p.c.text(glyph::CHECK, GLYPH, end, middle, Align::Center, t.accent.fade(on * seen));
        p.c.text(glyph::UNFOLD, Font::icon(10.0), end, middle, Align::Center, t.muted.fade(on * (1.0 - seen)));
    }
}

fn program(p: &mut Page, s: &State, i: usize, app: &audio::App, y: f32) {
    let icon = match &app.icon {
        _ if app.volume.silent() => Icon::Glyph(glyph::MUTED),
        Some(image) => Icon::Image(image),
        None if app.path.is_empty() => Icon::Glyph(glyph::SYSTEM),
        None => Icon::Glyph(glyph::MUSIC),
    };
    p.slider(
        Rect::new(PAD, y, INNER, APP),
        Slide {
            icon,
            name: if app.path.is_empty() { p.lang.system_sounds } else { &app.name },
            level: s.apps.get(i).copied().unwrap_or(app.volume.level),
            muted: app.volume.silent() as u8 as f32,
            accent: s.on(Flag::Accent),
            held: s.held,
            fine: s.settings.fine,
            action: Action::App(i),
            mute: Action::MuteApp(i),
        },
    );
}

/// The size of an icon of a program in pixels.
pub fn icon_pixels(scale: f32) -> i32 {
    (APP_ICON * scale).round() as i32
}

/// The sizes of the covers in pixels.
pub fn cover_pixels(scale: f32) -> Sizes {
    let size = |v: f32| (v * scale).round() as u32;
    // The edges of a card may fall between pixels, so the picture under it is a bit larger.
    let back = (size(INNER) + 2, size(TALLEST_STAGE) + 2);
    Sizes { small: size(COVER), large: size(LARGE_COVER), back, icon: size(MARK) as i32 }
}

// ---------------------------------------------------------------- Bluetooth

fn devices_content(b: &Bluetooth) -> f32 {
    b.devices.len().max(1) as f32 * DEVICE + 12.0
}

pub fn devices_height(s: &State) -> f32 {
    HEADER + devices_content(s.bluetooth) + FOOTER
}

pub fn devices_page(c: &mut Canvas, sheet: Sheet, s: &State) -> Vec<Hit> {
    let (t, lang) = (sheet.theme, sheet.lang);
    let mut p = Page::new(c, sheet);
    p.header(lang.bluetooth);
    if s.bluetooth.on.is_some() {
        let r = Rect::new(RIGHT - 50.0, 10.0, 58.0, 32.0);
        p.toggle(r, HEADER / 2.0, s.on(Flag::Bluetooth), Action::Bluetooth);
    }
    let devices = &s.bluetooth.devices;
    p.scrolled(p.height - FOOTER, devices_content(s.bluetooth), |p, y| {
        p.card(Rect::new(PAD, y, INNER, devices.len().max(1) as f32 * DEVICE));
        if devices.is_empty() {
            let text = if s.bluetooth.on.is_some() { lang.no_devices } else { lang.no_adapter };
            p.c.text(text, SMALL, WIDTH / 2.0, y + DEVICE / 2.0, Align::Center, t.muted);
        }
        for (i, device) in devices.iter().enumerate() {
            let r = Rect::new(PAD, y + i as f32 * DEVICE, INNER, DEVICE);
            let middle = r.y + DEVICE / 2.0;
            // The rest connect by themselves when they are turned on.
            if device.obeys() && s.bluetooth.on == Some(true) {
                p.button(r, RADIUS, Action::Device(i));
            }
            let on = device.link == Link::On;
            let circle = Rect::new(r.x + 11.0, middle - 18.0, 36.0, 36.0);
            p.c.fill(circle, 18.0, if on { t.accent } else { off(t) });
            let icon = match device.kind {
                // Everything that plays, and headphones have a picture of their own.
                DeviceKind::Headphones => Form::Speakers.icon(),
                DeviceKind::Computer => glyph::COMPUTER,
                DeviceKind::Phone => glyph::PHONE,
                DeviceKind::Keyboard => glyph::KEYBOARD,
                DeviceKind::Mouse => glyph::MOUSE,
                DeviceKind::Gamepad => glyph::GAMEPAD,
                DeviceKind::Other => glyph::BLUETOOTH,
            };
            p.device(icon, device.look, (r.x + 29.0, middle), if on { t.on_accent } else { t.text });
            p.line(&device.name, BODY, (r.x + 58.0, middle - 9.0), r.w - 72.0, t.text);
            let state = match (device.link, device.battery) {
                (Link::Busy, _) => lang.connecting.to_owned(),
                (Link::Off, _) => lang.not_connected.to_owned(),
                (Link::On, None) => lang.connected.to_owned(),
                (Link::On, Some(n)) => fill(lang.connected_battery, [("percent", &lang.percentage(n as f32))]),
            };
            p.line(&state, CAPTION, (r.x + 58.0, middle + 10.0), r.w - 72.0, t.muted);
        }
    });
    p.footer_link(lang.add_device, Action::AddDevice);
    p.hits
}

// ---------------------------------------------------------------- settings

const SECTION: f32 = 54.0;
/// Where the names of the sections begin, after the icons.
const SECTION_TEXT: f32 = MARGIN + 34.0;
/// The sections and the air under them.
const SECTIONS: f32 = 5.0 * SECTION + 8.0;
pub const SETTINGS_HEIGHT: f32 = HEADER + SECTIONS + FOOTER;

/// The version of the program and a mark that tells what is known about a new one.
fn version(news: Option<&News>) -> (String, Option<&'static str>) {
    let now = PROGRAM.version;
    let mark = match news {
        None => None,
        Some(News::Available(newer)) => return (format!("{now} → {newer}"), None),
        Some(News::Looking) => Some(glyph::LOOKING),
        Some(News::Latest) => Some(glyph::LATEST),
        Some(News::Failed) => Some(glyph::NO_ANSWER),
        Some(News::Installed) => Some(glyph::RESTART),
    };
    (now.into(), mark)
}

/// There is a new version, and a click does something about it.
fn fresh(news: Option<&News>) -> bool {
    matches!(news, Some(News::Available(_) | News::Installed))
}

pub fn settings_page(c: &mut Canvas, sheet: Sheet, s: &State) -> Vec<Hit> {
    let (t, lang) = (sheet.theme, sheet.lang);
    let mut p = Page::new(c, sheet);
    let title = p.header(lang.settings);
    let ((version, mark), ink) = (version(s.news), if fresh(s.news) { t.accent } else { t.muted });
    let (x, y) = (title + 10.0, HEADER / 2.0 + 1.0);
    let width = p.c.measure(&version, CAPTION).ceil();
    let whole = width + if mark.is_some() { SIGN } else { 0.0 };
    p.button(Rect::new(x - 6.0, y - 12.0, whole + 12.0, 24.0), 6.0, Action::Version);
    p.c.text(&version, CAPTION, x, y, Align::Left, ink);
    if let Some(mark) = mark {
        p.c.text(mark, Font::icon(12.0), x + whole, y, Align::Right, ink);
    }
    p.icon_button(glyph::LANGUAGE, (RIGHT - 7.0, HEADER / 2.0), Action::OpenLanguages, t.text);
    p.scrolled(p.height - FOOTER, SECTIONS, section_rows);
    p.footer_link(lang.quit, Action::Quit);
    p.hits
}

/// The parts of the settings: each opens a page of its own.
fn sections(lang: Lang) -> [(&'static str, &'static str, &'static str, Action); 5] {
    [
        (glyph::WINDOW, lang.window, lang.window_about, Action::OpenWindow),
        (glyph::SLIDERS, lang.sliders, lang.sliders_about, Action::OpenSliders),
        (glyph::SUN, lang.brightness, lang.brightness_about, Action::OpenLight),
        (glyph::KEYBOARD, lang.typing, lang.typing_about, Action::OpenTyping),
        (glyph::SYSTEM, lang.system, lang.system_about, Action::OpenSystem),
    ]
}

fn section_rows(p: &mut Page, top: f32) {
    let t = p.t;
    for (i, (icon, name, about, action)) in sections(p.lang).into_iter().enumerate() {
        let r = Rect::new(PAD, top + i as f32 * SECTION, INNER, SECTION);
        let middle = r.y + SECTION / 2.0;
        p.button(r, 12.0, action);
        p.c.text(icon, LARGE, MARGIN + 9.0, middle, Align::Center, t.text);
        p.c.text(name, BODY, SECTION_TEXT, middle - 9.0, Align::Left, t.text);
        p.c.text(about, CAPTION, SECTION_TEXT, middle + 10.0, Align::Left, t.muted);
        p.c.text(glyph::NEXT, Font::icon(12.0), RIGHT - 6.0, middle, Align::Center, t.muted);
    }
}

fn rows_height(count: usize) -> f32 {
    HEADER + count as f32 * STEP + PAD
}

/// The middle of a row on a page with nothing but rows, and the whole of it.
fn row_at(i: usize) -> (f32, Rect) {
    let top = HEADER + i as f32 * STEP;
    (top + STEP / 2.0, Rect::new(PAD, top, INNER, STEP))
}

fn toggles(p: &mut Page, s: &State, first: usize, rows: &[(&str, Flag, Action)]) {
    for (i, (text, flag, action)) in rows.iter().enumerate() {
        let (y, whole) = row_at(first + i);
        p.c.text(text, BODY, MARGIN, y, Align::Left, p.t.text);
        p.toggle(whole, y, s.on(*flag), *action);
    }
}

pub fn window_height() -> f32 {
    rows_height(4)
}

/// What the window has.
pub fn window_page(c: &mut Canvas, sheet: Sheet, s: &State) -> Vec<Hit> {
    let (t, lang) = (sheet.theme, sheet.lang);
    let mut p = Page::new(c, sheet);
    p.header(lang.window);
    let (y, whole) = row_at(0);
    p.button(whole, 12.0, Action::OpenButtons);
    p.c.text(lang.buttons, BODY, MARGIN, y, Align::Left, t.text);
    p.c.text(glyph::NEXT, Font::icon(12.0), RIGHT - 6.0, y, Align::Center, t.muted);
    let rows = [
        (lang.captions, Flag::Captions, Action::Captions),
        (lang.player, Flag::Player, Action::Player),
        (lang.microphone_slider, Flag::Microphone, Action::Microphone),
    ];
    toggles(&mut p, s, 1, &rows);
    p.hits
}

pub fn sliders_height() -> f32 {
    rows_height(3)
}

/// How all sliders look and move.
pub fn sliders_page(c: &mut Canvas, sheet: Sheet, s: &State) -> Vec<Hit> {
    let (t, lang) = (sheet.theme, sheet.lang);
    let mut p = Page::new(c, sheet);
    p.header(lang.sliders);
    let y = row_at(0).0;
    p.c.text(lang.slider_color, BODY, MARGIN, y, Align::Left, t.text);
    let colors = [(lang.neutral, Action::Accent(false)), (lang.accent, Action::Accent(true))];
    p.segments(y, colors, s.on(Flag::Accent));
    toggles(&mut p, s, 1, &[(lang.fine, Flag::Fine, Action::Fine)]);
    let y = row_at(2).0;
    p.c.text(lang.wheel_step, BODY, MARGIN, y, Align::Left, t.text);
    let step = s.settings.step;
    let dim = |more: bool| if more { t.text } else { t.faint };
    p.icon_button(glyph::MINUS, (RIGHT - 82.0, y), Action::SmallerStep, dim(step > STEPS[0]));
    p.c.text(&lang.percentage(step as f32), SMALL, RIGHT - 45.0, y, Align::Center, t.text);
    p.icon_button(glyph::PLUS, (RIGHT - 8.0, y), Action::LargerStep, dim(step < STEPS[STEPS.len() - 1]));
    p.hits
}

/// `updates` is whether this exe can update itself.
pub fn system_height(updates: bool) -> f32 {
    rows_height(3 + updates as usize)
}

/// What opens the window, and how the program starts and updates.
pub fn system_page(c: &mut Canvas, sheet: Sheet, s: &State) -> Vec<Hit> {
    let lang = sheet.lang;
    let mut p = Page::new(c, sheet);
    p.header(lang.system);
    let rows = [
        (lang.keys, Flag::Keys, Action::Keys),
        (lang.tray, Flag::Tray, Action::Tray),
        (lang.autostart, Flag::Autostart, Action::Autostart),
        (lang.auto_update, Flag::Update, Action::AutoUpdate),
    ];
    toggles(&mut p, s, 0, &rows[..3 + s.updates as usize]);
    p.hits
}

// The page where the round buttons are chosen.

const HINT: f32 = 30.0;

/// The buttons that are not in the window.
fn spare(s: &Settings) -> Vec<Kind> {
    Kind::ALL.into_iter().filter(|k| !s.buttons.contains(k)).collect()
}

pub fn buttons_page_height(s: &Settings) -> f32 {
    let part = |count: usize| if count > 0 { HINT + buttons_height(count, true) } else { 0.0 };
    HEADER + part(s.buttons.len()) + part(Kind::ALL.len() - s.buttons.len()) + PAD
}

/// Where everything stands on that page.
#[derive(Clone, Debug, PartialEq)]
pub struct Desk {
    /// The middle of every button and how much of it is seen: those that are not in the window are pale.
    pub places: Vec<(Kind, (f32, f32), f32)>,
    /// How tall the card with the chosen ones is.
    card: f32,
}

impl Desk {
    pub fn new(s: &Settings) -> Self {
        let count = s.buttons.len();
        let card = if count > 0 { buttons_height(count, true) } else { 0.0 };
        let below = HEADER + if count > 0 { HINT + card } else { 0.0 } + HINT;
        let chosen = s.buttons.iter().enumerate().map(|(i, kind)| (*kind, place_of(i), 1.0));
        let rest = spare(s).into_iter().enumerate().map(|(i, kind)| (kind, cell(i, COLUMNS, below, NAME), 0.6));
        Self { places: chosen.chain(rest).collect(), card }
    }

    /// Somewhere on the way to another one.
    pub fn mix(&self, to: &Self, done: f32) -> Self {
        let m = |a: f32, b: f32| a + (b - a) * done;
        let place = |&(kind, at, seen): &(Kind, (f32, f32), f32)| {
            let (_, from, was) = *self.places.iter().find(|p| p.0 == kind).unwrap_or(&(kind, at, seen));
            (kind, (m(from.0, at.0), m(from.1, at.1)), m(was, seen))
        };
        Self { places: to.places.iter().map(place).collect(), card: m(self.card, to.card) }
    }
}

/// The middle of the place on that page.
pub fn place_of(i: usize) -> (f32, f32) {
    cell(i, COLUMNS, HEADER + HINT, NAME)
}

/// Which place on that page the mouse is over.
pub fn place_at(s: &Settings, (x, y): (f32, f32)) -> Option<usize> {
    let count = s.buttons.len();
    let near = |i: &usize| {
        let (cx, cy) = place_of(*i);
        (x - cx).abs() < CELL / 2.0 && (y - cy - NAME / 2.0).abs() < (ROUND + NAME + 10.0) / 2.0
    };
    (0..count).find(near)
}

pub fn buttons_page(c: &mut Canvas, sheet: Sheet, s: &State) -> Vec<Hit> {
    let (t, lang) = (sheet.theme, sheet.lang);
    let mut p = Page::new(c, sheet);
    p.header(lang.buttons);
    let to = Desk::new(s.settings);
    let desk = s.desk.map_or_else(|| to.clone(), |(from, done)| from.mix(&to, done));
    let hint = |p: &mut Page, text: &str, y: f32| {
        p.c.text(text, CAPTION, MARGIN, y + HINT / 2.0 - 2.0, Align::Left, t.muted);
    };
    let mut y = HEADER;
    if !s.settings.buttons.is_empty() {
        hint(&mut p, lang.buttons_hint, y);
        p.card(Rect::new(PAD, y + HINT, INNER, desk.card));
        y += HINT + desk.card;
    }
    if s.settings.buttons.len() < Kind::ALL.len() {
        hint(&mut p, lang.buttons_more, y);
    }
    for (kind, at, seen) in desk.places {
        if s.carried.is_none_or(|(carried, _)| carried != kind) {
            edited(&mut p, kind, at, seen);
        } else {
            // The place it will take.
            p.c.stroke(Rect::new(at.0 - 22.0, at.1 - 22.0, ROUND, ROUND), ROUND / 2.0, 1.0, t.faint);
        }
    }
    if let Some((kind, at)) = s.carried {
        // Whatever it flies over must not shine through.
        let sheet = t.solid().sheet;
        p.c.fill(Rect::new(at.0 - 24.0, at.1 - 24.0, ROUND + 4.0, ROUND + 4.0), ROUND / 2.0 + 2.0, sheet);
        p.round([face(kind, lang, false).0; 2], at, ROUND, 0.0, Action::Edit(kind));
    }
    p.hits
}

fn edited(p: &mut Page, kind: Kind, at: (f32, f32), seen: f32) {
    let (icon, caption) = face(kind, p.lang, false);
    let opacity = p.c.opacity;
    p.c.opacity *= seen;
    p.round([icon; 2], at, ROUND, 0.0, Action::Edit(kind));
    p.c.text(caption, TINY, at.0, at.1 + ROUND / 2.0 + 12.0, Align::Center, p.t.muted);
    p.c.opacity = opacity;
}

const LANGUAGE: f32 = 36.0;

pub fn languages_height() -> f32 {
    HEADER + (Lang::all().count() + 1) as f32 * LANGUAGE + PAD
}

pub fn languages_page(c: &mut Canvas, sheet: Sheet, s: &State) -> Vec<Hit> {
    let (t, lang) = (sheet.theme, sheet.lang);
    let mut p = Page::new(c, sheet);
    p.header(lang.language);
    let options = [None].into_iter().chain(Lang::all().map(Some));
    p.card(Rect::new(PAD, HEADER, INNER, (Lang::all().count() + 1) as f32 * LANGUAGE));
    for (i, option) in options.enumerate() {
        let r = Rect::new(PAD, HEADER + i as f32 * LANGUAGE, INNER, LANGUAGE);
        p.button(r, RADIUS, Action::Language(option));
        let (middle, on) = (r.y + LANGUAGE / 2.0, s.settings.language == option);
        let name = option.map_or(lang.same_as_windows, |l| l.name);
        p.c.text(name, if on { BODY.bold() } else { BODY }, MARGIN + 6.0, middle, Align::Left, t.text);
        if on {
            p.c.text(glyph::CHECK, GLYPH, r.x + r.w - 24.0, middle, Align::Center, t.accent);
        }
    }
    p.hits
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::media::Repeat;

    #[test]
    fn a_card_grows_with_the_window() {
        let short = Track { artist: "Artist".into(), length: Some(9.0), ..Track::default() };
        let tall = Track { album: "Album".into(), ..short.clone() };
        let (from, to) = (stage_height(&short), stage_height(&tall));
        assert_eq!(to - from, DETAILS);
        let at = |before, spare| {
            let change = Some(Change { before, done: 0.5, same: false });
            on_the_way(change, to, spare, stage_height)
        };
        // The window has just begun, is halfway and has come.
        assert_eq!([-DETAILS, -8.0, 0.0].map(|spare| at(Some(&short), spare)), [from, to - 8.0, to]);
        // Another row in the list below is not the business of the card.
        assert_eq!(at(Some(&short), -DEVICE - DETAILS), from);
        assert_eq!(at(None, -DETAILS), to);
    }

    #[test]
    fn slider_ends_are_ends() {
        assert_eq!(level_at(Action::Level, PAD + SLIDER / 2.0, false), (0.0, 0.0));
        assert_eq!(level_at(Action::Level, WIDTH - PAD - SLIDER / 2.0, false), (100.0, 0.0));
        assert_eq!(level_at(Action::Level, WIDTH / 2.0, false).0, 50.0);
        assert_eq!(level_at(Action::Level, PAD - 5.0, false), (0.0, -5.0));
        assert!(pull(1000.0) <= 1.0 && pull(-1000.0) >= -1.0 && pull(0.0) == 0.0);
    }

    #[test]
    fn flags_have_places_of_their_own() {
        let mut seen: Vec<_> = Kind::ALL.map(|k| Flag::Button(k).index()).to_vec();
        seen.extend([Flag::Bluetooth, Flag::Network, Flag::Muted, Flag::Playing, Flag::Player].map(Flag::index));
        seen.extend([Flag::Light, Flag::Together, Flag::Sun, Flag::Louder, Flag::Loudest].map(Flag::index));
        seen.extend([Flag::Accent, Flag::Shuffle, Flag::Repeat, Flag::RepeatOne, Flag::Fine].map(Flag::index));
        seen.extend(
            [Flag::Microphone, Flag::Captions, Flag::Keys, Flag::Tray, Flag::Autostart, Flag::Update].map(Flag::index),
        );
        seen.extend([Flag::Space, Flag::Pair, Flag::Caps, Flag::Badge].map(Flag::index));
        seen.sort();
        assert_eq!(seen, (0..Flag::COUNT).collect::<Vec<_>>());
    }

    #[test]
    fn buttons_go_from_place_to_place() {
        let mut s = Settings { buttons: vec![Kind::Dark, Kind::Night], ..Settings::default() };
        let before = Desk::new(&s);
        assert_eq!(before.places.len(), Kind::ALL.len());
        s.buttons.swap(0, 1);
        let after = Desk::new(&s);
        assert_eq!(before.mix(&after, 1.0), after);
        let half = before.mix(&after, 0.5);
        let middle = (place_of(0).0 + place_of(1).0) / 2.0;
        assert!(half.places[..2].iter().all(|p| (p.1.0 - middle).abs() < 0.01 && p.2 == 1.0));
    }

    #[test]
    fn time_reads_like_time() {
        assert_eq!([0.0, 65.9, 3600.0, 3725.0].map(minutes), ["0:00", "1:05", "1:00:00", "1:02:05"]);
    }

    #[test]
    fn buttons_are_found_where_they_are_drawn() {
        let s = Settings { buttons: Kind::ALL.to_vec(), ..Settings::default() };
        for i in 0..Kind::ALL.len() {
            assert_eq!(place_at(&s, place_of(i)), Some(i));
        }
        assert_eq!(place_at(&s, (5.0, 5.0)), None);
    }

    #[test]
    fn the_player_has_only_buttons_that_work() {
        let track = Track { length: Some(200.0), seekable: true, ..Track::default() };
        assert_eq!(ends(&track), [Some(Action::Jump(-10)), Some(Action::Jump(30))]);
        assert_eq!(ends(&Track { length: None, ..track.clone() }), [None, None]);
        let music = Track { shuffle: Some(false), repeat: Some(Repeat::Off), ..track };
        assert_eq!(ends(&music), [Some(Action::Shuffle), Some(Action::Repeat)]);
        assert_eq!(ends(&Track { video: true, ..music }), [Some(Action::Jump(-10)), Some(Action::Jump(30))]);
        let line = Rect::new(100.0 - AROUND, 0.0, 100.0 + 2.0 * AROUND, 24.0);
        assert_eq!([90.0, 100.0, 150.0, 250.0].map(|x| seek_at(line, x)), [0.0, 0.0, 0.5, 1.0]);
    }

    #[test]
    fn a_list_shows_itself_where_it_is_scrolled_to() {
        let device = || audio::Device { id: String::new(), name: String::new(), form: Form::Speakers, look: None };
        let sound = |outputs, inputs| Sound {
            outputs: (0..outputs).map(|_| device()).collect(),
            inputs: (0..inputs).map(|_| device()).collect(),
            output: Some(0),
            input: Some(0),
            ..Sound::default()
        };
        let (closed, open) = (Picker::CLOSED, Picker::OPEN);
        let many = sound(12, 12);
        let both = |s: &Sound, pickers: [Picker; 2]| {
            let tall = Side::ALL.map(|side| list_height(s, side, pickers[side as usize]));
            (tall[0], tall[1])
        };
        assert_eq!(both(&many, [closed, open]), (ROW, 12.0 * ROW));
        assert_eq!(both(&sound(1, 0), [open, open]), (ROW, 0.0));
        // Nothing to close the list to.
        assert_eq!(both(&Sound { output: None, ..many.clone() }, [closed, closed]).0, 12.0 * ROW);
        // A device that has gone away is not chosen any more.
        assert_eq!(Side::Output.list(&Sound { output: Some(20), ..many.clone() }).1, None);

        let height = 400.0;
        let room = height - HEADER - FOOTER;
        let parts = sound_parts(&many, [closed, open]);
        let to = scroll_to(parts, Side::Input, 0.0, height);
        // Taller than the window: from its name on.
        assert_eq!(to, LABEL + ROW + 8.0);
        let parts = sound_parts(&sound(12, 5), [closed, open]);
        let to = scroll_to(parts, Side::Input, 0.0, height);
        assert_eq!(to, (sound_content(parts) - room).max(0.0));
        assert_eq!(scroll_to(parts, Side::Output, 30.0, height), 0.0);
    }

    #[test]
    fn details_have_no_gaps() {
        let track = Track { album: "Album".into(), number: Some((3, 12)), ..Track::default() };
        assert_eq!(details(&track), "Album · 3/12");
        assert_eq!(details(&Track { genre: "Rock".into(), ..Track::default() }), "Rock");
        assert_eq!(details(&Track::default()), "");
    }

    #[test]
    fn long_names_are_cut() {
        let gfx = Gfx::new("en").unwrap();
        assert_eq!(shortened(&gfx, "Short", BODY, 200.0), "Short");
        let cut = shortened(&gfx, "A very long name of a track that nobody has room for", BODY, 120.0);
        assert!(cut.ends_with('…') && cut.len() > 10 && gfx.width(&cut, BODY) <= 120.0, "{cut}");
        assert_eq!(shortened(&gfx, "Музыка", BODY, 1.0), "…");
    }

    #[test]
    fn every_language_fits() {
        let gfx = Gfx::new("en").unwrap();
        // Without the Windows 11 fonts the widths mean nothing: a test server runs Windows Server.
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
            Kind::ALL.iter().for_each(|k| check(face(*k, lang, false).1, TINY, CELL));
            let tile = (INNER - GAP) / 2.0 - 68.0;
            check(lang.internet, BODY.bold(), tile);
            [lang.not_connected, lang.no_internet, lang.wifi_off, lang.on, lang.off, lang.no_adapter, lang.connecting]
                .iter()
                .for_each(|text| check(text, CAPTION, tile));
            [lang.buttons_hint, lang.buttons_more].iter().for_each(|text| check(text, CAPTION, whole));
            [lang.sound_settings, lang.add_device, lang.quit].iter().for_each(|text| check(text, SMALL, whole));
            let toggles = [lang.captions, lang.player, lang.microphone_slider, lang.fine];
            let start = [lang.keys, lang.tray, lang.autostart, lang.auto_update];
            toggles.iter().chain(&start).for_each(|text| check(text, BODY, whole - 52.0));
            check(lang.wheel_step, BODY, whole - 108.0);
            let colors = segment(&gfx, lang.neutral) + segment(&gfx, lang.accent);
            check(lang.slider_color, BODY, whole - colors - 14.0);
            for (_, name, about, _) in sections(lang) {
                check(name, TITLE, 200.0);
                check(name, BODY, RIGHT - 18.0 - SECTION_TEXT);
                check(about, CAPTION, RIGHT - 18.0 - SECTION_TEXT);
            }
            [lang.settings, lang.schedule, lang.buttons].iter().for_each(|text| check(text, TITLE, 200.0));
            let header = RIGHT - 28.0 - (MARGIN + 44.0) - gfx.width(lang.settings, TITLE);
            // A newer version takes more room than any mark.
            let longest = version(Some(&News::Available("10.10.10".into()))).0;
            check(&longest, CAPTION, header);
            check(lang.no_devices, SMALL, INNER - 24.0);
            check(lang.other_players, CAPTION, whole);
            check(&fill(lang.open_program, [("app", "Media Player")]), SMALL, whole);
        }
        assert!(wide.is_empty(), "{wide:#?}");
    }
}
