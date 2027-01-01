//! Windows and the main loop. The thread sleeps in `GetMessage` while nothing happens;
//! frames are drawn only when something has changed or an animation is running.

mod badge;
mod cover;
mod fade;
mod light;
mod strip;
mod wipe;

use crate::PROGRAM;
use crate::audio::{self, Audio, Sound, stepped};
use crate::battery::{self, Battery};
use crate::bluetooth::{self, Bluetooth, Link, Radios};
use crate::exe;
use crate::hand::{Hand, Place};
use crate::keys::{self, Keys, Press};
use crate::media::{self, Media, Repeat, Track};
use crate::network::{self, Network, Networks};
use crate::settings::{Kind, Settings, Store};
use crate::switches::{self, States, Switches};
use crate::tray::Tray;
use crate::ui::{self, Action, Flag, Held, Hit, Picker, Pointer, Side};
use badge::Badge;
use barkit::anim::{self, Tween};
use barkit::gfx::{Canvas, Gfx};
use barkit::radio::{RadioWatch, radio_event};
use barkit::shell::{self, Edge, Taskbar};
use barkit::startup::Startup;
use barkit::theme::Theme;
use barkit::turn::{self, Turn, Way};
use barkit::update::{Fetch, News, Updater};
use cover::Cover;
use fade::Fade;
use light::Lights;
use std::cell::RefCell;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};
use strip::Strip;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Controls::{MARGINS, WM_MOUSELEAVE};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result, w};
use wipe::Wipe;

pub const HUB_CLASS: PCWSTR = w!("QuickBar.Hub");
const FLYOUT_CLASS: PCWSTR = w!("QuickBar.Flyout");
/// A second launch of the program asks the first one to show its window.
pub const WM_OPEN: u32 = WM_APP + 1;
/// Win+A and the keys for the languages, see `Press`.
const WM_KEYS: u32 = WM_APP + 2;
/// One of the threads has an answer.
const WM_NEWS: u32 = WM_APP + 3;
/// The clock area has moved.
const WM_LAYOUT: u32 = WM_APP + 4;
/// Another window came to the front.
const WM_FRONT: u32 = WM_APP + 5;

const STARTUP: Startup = Startup(w!("QuickBar"));

const TIMER_PEEK: usize = 1;
const TIMER_AROUND: usize = 2;
const TIMER_SECOND: usize = 3;
const TIMER_SCHEDULE: usize = 4;
const TIMER_LOOK: usize = 6;
const TIMER_LOUPE: usize = 7;
const TIMER_REPEAT: usize = 8;
const TIMER_UPDATE: usize = 9;
const TIMER_STRIP: usize = 10;

/// The mouse has to stand still this long for the loupe.
const LOUPE_MS: u32 = 350;
/// A new version waits this long after the window has closed, and looks this often whether a game is over.
const UPDATE_MS: u32 = 15_000;
/// A held button repeats after the first time and then this often.
const HOLD_MS: u32 = 400;
const REPEAT_MS: u32 = 60;

/// How long the slider stays after the last turn of the wheel.
const PEEK_STAYS: Duration = Duration::from_millis(1_200);
/// Meanwhile it looks this often whether the mouse has gone away: then nobody needs it any more.
const PEEK_LOOKS_MS: u32 = 200;
/// The mouse is still near the slider and the icons.
const NEAR: f32 = 32.0;
/// The icons at the clock appear with an animation, measure them once it is over.
const AROUND_MS: u32 = 400;

const OPEN_MS: f32 = 220.0;
const CLOSE_MS: f32 = 140.0;
const PAGE_MS: f32 = 220.0;
const HOVER_MS: f32 = 120.0;
const TOGGLE_MS: f32 = 160.0;
const PRESS_MS: f32 = 140.0;
const WHEEL_MS: f32 = 140.0;
const RELEASE_MS: f32 = 320.0;
const SCROLL_MS: f32 = 140.0;
/// The light goes out slower than it comes.
const LEAVE_MS: f32 = 220.0;
const SONG_MS: f32 = 320.0;
const FADE_MS: f32 = 180.0;
/// How far one notch of the wheel moves a page.
const SCROLL: f32 = 72.0;
const MARGIN: f32 = 12.0;
/// A button starts to move only after this much, a click is never perfectly still.
const SLACK: f32 = 5.0;

/// The taskbar the window hides behind.
static BAR: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    /// Only the volume.
    Peek,
    /// Only the brightness.
    Glow,
    Main,
    Player,
    Sound,
    Devices,
    Settings,
    /// The parts of the settings.
    Window,
    Sliders,
    System,
    Buttons,
    Languages,
    Light,
    Schedule,
    /// The languages of the keyboard.
    Typing,
}

impl Page {
    /// Only a slider that goes away by itself.
    fn slim(self) -> bool {
        matches!(self, Self::Peek | Self::Glow)
    }

    /// The button that opened this one.
    fn opener(self) -> Action {
        match self {
            Self::Player => Action::OpenPlayer,
            Self::Sound => Action::OpenSound,
            Self::Devices => Action::OpenDevices,
            Self::Window => Action::OpenWindow,
            Self::Sliders => Action::OpenSliders,
            Self::System => Action::OpenSystem,
            Self::Buttons => Action::OpenButtons,
            Self::Languages => Action::OpenLanguages,
            Self::Light => Action::OpenLight,
            Self::Schedule => Action::OpenSchedule,
            Self::Typing => Action::OpenTyping,
            _ => Action::OpenSettings,
        }
    }

    /// A strip at the bottom.
    fn footer(self) -> bool {
        matches!(self, Self::Main | Self::Player | Self::Sound | Self::Devices | Self::Settings | Self::Typing)
    }

    /// Deeper pages come from the right.
    fn depth(self) -> u8 {
        match self {
            Self::Peek | Self::Glow | Self::Main => 0,
            Self::Player | Self::Sound | Self::Devices | Self::Settings => 1,
            Self::Window | Self::Sliders | Self::System | Self::Languages | Self::Light | Self::Typing => 2,
            Self::Buttons | Self::Schedule => 3,
        }
    }
}

/// A round button in the hand, on the page where they are chosen.
#[derive(Clone, Copy)]
struct Carried {
    kind: Kind,
    /// Where the mouse went down, and where it is now.
    from: (f32, f32),
    at: (f32, f32),
    moving: bool,
}

/// A list of devices on the page with the sound.
#[derive(Clone, Copy)]
struct Fold {
    seen: Tween,
    /// The device that was chosen before.
    before: Option<usize>,
    mark: Tween,
}

impl Fold {
    fn closed() -> Self {
        Self { seen: Tween::at(0.0), before: None, mark: Tween::at(1.0) }
    }

    fn open(&self) -> bool {
        self.seen.target() > 0.5
    }

    fn picker(&self) -> Picker {
        // Sums of floats may stop a hair before the end.
        let seen = if self.seen.running() { self.seen.value() } else { self.seen.target() };
        Picker { seen, open: self.open(), before: self.before, mark: self.mark.value() }
    }
}

/// Those who know. Each of them is a thread that sleeps.
struct Sources {
    audio: Audio,
    radios: Radios,
    media: Media,
    networks: Networks,
    switches: Switches,
}

struct App {
    gfx: Gfx,
    theme: Theme,
    hub: HWND,
    taskbar_created: u32,

    store: Store,
    from: Sources,
    lights: Lights,
    sound: Sound,
    track: Option<Track>,
    /// The one that is leaving, and whether only its cover is.
    song: (Option<Track>, bool, Tween),
    network: Network,
    bluetooth: Bluetooth,
    battery: Option<Battery>,
    /// Windows saves energy, it tells that by itself.
    saver: bool,
    states: States,
    awake: bool,
    autostart: bool,
    /// None if this exe is not the one to update itself.
    updater: Option<Updater>,
    news: Option<News>,
    /// The new version is in place and starts after this one.
    restart: bool,

    keys: Option<Keys>,
    tray: Tray,
    cover: Option<Cover>,
    badge: Option<Badge>,
    strip: Strip,
    /// The taskbar is on the move.
    settling: bool,
    radio_watch: Option<RadioWatch>,
    /// The rest of a notch: touchpads send the wheel in small pieces.
    notches: i32,

    flyout: HWND,
    /// A layer with the picture, there is one while the window is open. The compositor gets what is drawn in the
    /// window itself one frame later than its new size, and a growing window would show an empty edge. The layer
    /// is always as tall as the tallest page, and the window only uncovers it.
    layer: Option<HWND>,
    /// Windows can blur what is behind the window.
    backdrop: bool,
    canvas: Option<Canvas>,
    home: Option<Taskbar>,
    open: Tween,
    page: Page,
    /// The page that is leaving during the `turn`.
    before: Page,
    turn: Option<Turn>,
    /// The page is drawn as tall as it is going to be: while the window still grows to it, nothing on it moves.
    settled: bool,
    /// The page of the brightness opens from two others, this is the one to go back to.
    light_from: Page,
    /// The window grows and shrinks together with the pages.
    height: Tween,
    /// The size it has on the screen now.
    size: (i32, i32),
    scroll: Tween,
    flags: [Tween; Flag::COUNT],
    level: Tween,
    microphone: Tween,
    /// The levels of the programs.
    apps: Vec<Tween>,
    /// In the order of `Side::ALL`.
    folds: [Fold; 2],
    /// The slider that is held or was held the last.
    held: Option<Action>,
    grip: Tween,
    pull: Tween,
    hand: Option<Hand>,
    loupe: Tween,
    /// The level under the loupe: there a part of a percent is seen.
    exact: Tween,
    /// When the scale went on the last time.
    scrolled: Option<Instant>,
    window: (f32, f32),
    /// The button for one percent has worked already while it was held.
    repeated: bool,
    /// Where the track goes once it is let go, in seconds.
    seeking: Option<f64>,
    /// Where the mouse went down.
    pulled_from: Option<(f32, f32)>,
    carried: Option<Carried>,
    /// Where the round buttons were before they were moved.
    desk: Option<(ui::Desk, Tween)>,
    /// What the last frame told in words and pictures, see `told`.
    told: Option<u64>,
    fade: Option<Fade>,
    /// When the slider goes away by itself.
    peek_until: Instant,
    /// What to open when the window has gone, so that it is not in the way.
    then: Option<HSTRING>,
    /// What moved in the last frame.
    moving: Moving,
    /// The window has to be drawn again.
    stale: bool,
    pointer: Pointer,
    /// What the mouse is on and what it has just left: hover and press.
    glow: Vec<(Action, Tween, Tween)>,
    captured: Option<Action>,
    hits: Vec<Hit>,
}

/// Which animations are running.
#[derive(Clone, Copy, Default, PartialEq)]
struct Moving {
    window: bool,
    page: bool,
    cover: bool,
}

/// Why the program ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Exit {
    Quit,
    Restart,
}

/// Without `updates` the program never looks for a new version.
pub fn run(store: Store, updates: Option<Fetch>) -> Result<Exit> {
    let restart;
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let cursor = LoadCursorW(None, IDC_ARROW)?;
        for (name, proc) in [
            (HUB_CLASS, hub_proc as unsafe extern "system" fn(_, _, _, _) -> _),
            (FLYOUT_CLASS, flyout_proc),
            (strip::STRIP_CLASS, strip::strip_proc),
        ] {
            RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(proc),
                hInstance: instance,
                hCursor: cursor,
                lpszClassName: name,
                ..Default::default()
            });
        }
        cover::register(instance, cursor);
        wipe::register(instance);
        badge::register(instance, cursor);
        let window = |extended, class, style| {
            let (name, instance) = (w!("QuickBar"), Some(instance));
            CreateWindowExW(extended, class, name, style, 0, 0, 0, 0, None, None, instance, None)
        };
        // A normal but invisible window: a message-only one gets neither TaskbarCreated nor theme changes.
        let hub = window(WS_EX_TOOLWINDOW, HUB_CLASS, WS_POPUP)?;
        // Without a frame Windows paints dull gray instead of blurring. WM_NCCALCSIZE removes the frame itself.
        let flyout = window(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, FLYOUT_CLASS, WS_POPUP | WS_THICKFRAME)?;

        let silent = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED;
        let strip = window(silent, strip::STRIP_CLASS, WS_POPUP)?;

        let target = hub.0 as isize;
        let news = move || {
            let _ = PostMessageW(Some(HWND(target as _)), WM_NEWS, WPARAM(0), LPARAM(0));
        };
        anim::ENABLED.store(shell::animations_enabled(), Ordering::Relaxed);
        STARTUP.repair();

        let auto = store.settings.update;
        let updater = updates.and_then(|fetch| Updater::start(PROGRAM, fetch, auto, news));
        let still = Tween::at(0.0);
        let strip = Strip::new(strip, news);
        let mut app = App {
            gfx: Gfx::new(store.settings.lang().tag)?,
            theme: Theme::current(),
            hub,
            taskbar_created: RegisterWindowMessageW(w!("TaskbarCreated")),
            store,
            from: Sources {
                audio: Audio::new(news),
                radios: Radios::new(news),
                media: Media::new(news),
                networks: Networks::new(news),
                switches: Switches::new(news),
            },
            lights: Lights::new(hub, news),
            sound: Sound::default(),
            track: None,
            song: (None, true, Tween::at(1.0)),
            network: Network::default(),
            bluetooth: Bluetooth::default(),
            battery: None,
            saver: false,
            states: States::default(),
            awake: false,
            autostart: STARTUP.enabled(),
            updater,
            news: None,
            restart: false,
            keys: None,
            tray: Tray::new(news),
            cover: None,
            badge: None,
            strip,
            settling: false,
            radio_watch: None,
            notches: 0,
            flyout,
            layer: None,
            backdrop: false,
            canvas: None,
            home: None,
            open: still,
            page: Page::Main,
            before: Page::Main,
            turn: None,
            settled: false,
            light_from: Page::Main,
            height: still,
            size: (0, 0),
            scroll: still,
            flags: [still; Flag::COUNT],
            level: still,
            microphone: still,
            apps: Vec::new(),
            folds: [Fold::closed(); 2],
            held: None,
            grip: still,
            pull: still,
            hand: None,
            loupe: still,
            exact: still,
            scrolled: None,
            window: (0.0, 100.0),
            repeated: false,
            seeking: None,
            pulled_from: None,
            carried: None,
            desk: None,
            told: None,
            fade: None,
            peek_until: Instant::now(),
            then: None,
            moving: Moving::default(),
            stale: false,
            pointer: Pointer::default(),
            glow: Vec::new(),
            captured: None,
            hits: Vec::new(),
        };
        app.style_flyout();
        app.take_over();
        // The first window has to know everything as well.
        let scale = Taskbar::find().map_or(1.0, |b| b.scale);
        app.from.audio.send(audio::Command::Icons(ui::icon_pixels(scale)));
        app.from.audio.send(audio::Command::Watch(false));
        app.from.audio.send(audio::Command::Devices);
        app.from.media.send(media::Command::Sizes(ui::cover_pixels(scale)));
        app.look();
        APP.set(Some(app));
        pump();
        with(App::remember);
        restart = with(|app| app.restart) == Some(true);
        APP.set(None);
    }
    Ok(if restart { Exit::Restart } else { Exit::Quit })
}

fn pump() {
    let mut msg = MSG::default();
    unsafe {
        loop {
            if with(|app| app.animating()).unwrap_or(false) {
                while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    if msg.message == WM_QUIT {
                        return;
                    }
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                with(App::frame);
                // Wait for the next frame of the compositor, so animations run at the refresh rate of the monitor.
                let _ = DwmFlush();
            } else {
                if GetMessageW(&mut msg, None, 0, 0).0 <= 0 {
                    return;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }
}

/// While the program moves its own windows, Windows calls the window procedure from inside that call.
/// Such nested messages go to the default handler.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|cell| cell.try_borrow_mut().ok()?.as_mut().map(f))
}

impl App {
    /// The new version is on the disk, all it needs is a moment when nobody needs the program.
    fn restart_soon(&self) {
        if self.news == Some(News::Installed) {
            self.set_timer(TIMER_UPDATE, UPDATE_MS);
        }
    }

    /// A click on the version. Where the program can't replace itself, the page with the releases has to do.
    fn ask_for_update(&mut self) {
        match (&self.updater, &self.news) {
            (None, _) | (_, Some(News::Available(_))) => self.leave(PROGRAM.releases()),
            (_, Some(News::Looking)) => {}
            (_, Some(News::Installed)) => self.restart_now(),
            (Some(updater), _) => self.news = Some(updater.look()),
        }
    }

    fn restart_now(&mut self) {
        self.restart = true;
        unsafe { PostQuitMessage(0) };
    }

    fn try_restart(&mut self) {
        // Only this program keeps the computer awake, and only it knows about the brightness set by hand. When
        // any of it ends, `restart_soon` is called again.
        if self.canvas.is_some() || self.strip.shown() || self.awake || self.by_hand() {
            return self.stop_timer(TIMER_UPDATE);
        }
        // Nobody tells when a game is over, so the timer goes on.
        if !shell::fullscreen_app() {
            self.restart_now();
        }
    }

    fn set_timer(&self, timer: usize, ms: u32) {
        unsafe { SetTimer(Some(self.hub), timer, ms, None) };
    }

    fn stop_timer(&self, timer: usize) {
        let _ = unsafe { KillTimer(Some(self.hub), timer) };
    }

    // ------------------------------------------------------------ what is known

    /// Asks everybody who doesn't tell by themselves.
    fn look(&self) {
        self.from.radios.send(bluetooth::Command::Look);
        self.from.networks.send(network::Command::Look);
        self.from.switches.send(switches::Command::Look);
    }

    fn receive(&mut self) {
        if let Some(news) = self.updater.as_ref().and_then(Updater::news) {
            let asked = self.news.replace(news) == Some(News::Looking);
            self.stale = true;
            // Whoever has asked waits for it. But what would be lost goes only after another click.
            if asked && self.news == Some(News::Installed) && self.whole() && !self.awake && !self.by_hand() {
                self.restart_now();
            }
            self.restart_soon();
        }
        if let Some(sound) = self.from.audio.news() {
            // The hand knows better: the answers are always a little behind it.
            let same = sound.apps.iter().map(|a| &a.path).eq(self.sound.apps.iter().map(|a| &a.path));
            let held = self.captured;
            if matches!(held, Some(Action::App(_))) && !same {
                self.captured = None;
            }
            let old = std::mem::replace(&mut self.sound, sound);
            match held {
                Some(Action::Level) => self.sound.volume = old.volume,
                Some(Action::MicrophoneLevel) => self.sound.microphone = old.microphone,
                Some(Action::App(_)) if same => self.sound.apps = old.apps,
                _ => {}
            }
            let level = |v: Option<audio::Volume>| v.map_or(0.0, |v| v.level);
            for (tween, to) in
                [(&mut self.level, level(self.sound.volume)), (&mut self.microphone, level(self.sound.microphone))]
            {
                if (tween.target() - to).abs() > 0.01 {
                    tween.go(to, WHEEL_MS);
                }
            }
            let levels = self.sound.apps.iter().map(|a| a.volume.level);
            if same && self.apps.len() == self.sound.apps.len() {
                for (tween, to) in self.apps.iter_mut().zip(levels) {
                    if (tween.target() - to).abs() > 0.01 {
                        tween.go(to, WHEEL_MS);
                    }
                }
            } else {
                self.apps = levels.map(Tween::at).collect();
            }
        }
        if let Some(track) = self.from.media.news() {
            self.change_track(track);
            if self.track.is_none() && matches!(self.captured, Some(Action::Seek)) {
                (self.captured, self.seeking) = (None, None);
            }
            if self.track.is_none() && self.page == Page::Player {
                // The program was closed, there is nothing to show here any more.
                self.turn_page(Page::Main);
            }
            self.count_seconds();
        }
        if let Some(network) = self.from.networks.news() {
            self.network = network;
        }
        if let Some(bluetooth) = self.from.radios.news() {
            self.bluetooth = bluetooth;
        }
        if let Some(states) = self.from.switches.news() {
            self.states = states;
            // The radios have gone off or come back, and not all of them tell.
            if states.flown {
                self.from.radios.send(bluetooth::Command::Look);
                self.from.networks.send(network::Command::Look);
            }
        }
        if let Some(icons) = self.tray.news() {
            self.found(icons);
        }
        self.receive_lights();
        self.receive_layouts();
        self.sync_flags(TOGGLE_MS);
        self.stale = true;
    }

    /// One track slides out, the next one in. A cover comes later than the names, and only it fades then.
    fn change_track(&mut self, track: Option<Track>) {
        let names = |t: &Option<Track>| t.as_ref().map(|t| (t.title.clone(), t.artist.clone()));
        let cover = |t: &Option<Track>| t.as_ref().and_then(|t| t.cover.as_ref().map(Arc::as_ptr));
        let same = names(&self.track) == names(&track);
        let news = !same || cover(&self.track) != cover(&track);
        let before = std::mem::replace(&mut self.track, track);
        // While the names slide, a new cover simply joins them.
        if news && self.canvas.is_some() && !(same && self.song.2.running()) {
            let mut done = Tween::at(0.0);
            done.go(1.0, SONG_MS);
            self.song = (before, same, done);
        }
    }

    /// Whether a thing is on.
    fn on(&self, flag: Flag) -> bool {
        let s = &self.store.settings;
        match flag {
            Flag::Button(Kind::Quiet) => self.states.quiet,
            Flag::Button(Kind::Night) => self.states.night,
            Flag::Button(Kind::Dark) => self.states.dark,
            Flag::Button(Kind::Awake) => self.awake,
            Flag::Button(Kind::Microphone) => self.sound.microphone.is_some_and(|v| v.muted),
            Flag::Button(Kind::Capture | Kind::Project | Kind::Screen) => false,
            Flag::Button(Kind::Schedule) => s.scheduled,
            Flag::Button(Kind::Saver) => self.saver,
            Flag::Button(Kind::Airplane) => self.states.airplane,
            Flag::Button(Kind::Hotspot) => self.network.hotspot == Some(true),
            Flag::Light => s.light,
            Flag::Together => s.together,
            Flag::Sun => s.sun,
            Flag::Bluetooth => self.bluetooth.on == Some(true),
            Flag::Network => self.network.reach != network::Reach::None,
            Flag::Muted => self.sound.volume.is_some_and(|v| v.silent()),
            Flag::Louder => self.sound.volume.is_some_and(|v| v.level >= 34.0),
            Flag::Loudest => self.sound.volume.is_some_and(|v| v.level >= 67.0),
            Flag::Playing => self.track.as_ref().is_some_and(|t| t.playing),
            Flag::Player => s.player,
            Flag::Microphone => s.microphone,
            Flag::Captions => s.captions,
            Flag::Keys => s.keys,
            Flag::Tray => s.tray,
            Flag::Autostart => self.autostart,
            Flag::Update => s.update,
            Flag::Accent => s.accent,
            Flag::Fine => s.fine,
            Flag::Space => s.space,
            Flag::Pair => s.pair,
            Flag::Caps => s.caps,
            Flag::Badge => s.badge,
            Flag::Shuffle => self.track.as_ref().is_some_and(|t| t.shuffle == Some(true)),
            Flag::Repeat => self.repeat() != Repeat::Off,
            Flag::RepeatOne => self.repeat() == Repeat::One,
        }
    }

    fn repeat(&self) -> Repeat {
        self.track.as_ref().and_then(|t| t.repeat).unwrap_or(Repeat::Off)
    }

    fn sync_flags(&mut self, ms: f32) {
        let rest = [Flag::Bluetooth, Flag::Network, Flag::Muted, Flag::Playing, Flag::Player];
        let more = [Flag::Microphone, Flag::Captions, Flag::Keys, Flag::Tray, Flag::Autostart, Flag::Update];
        let lights = [Flag::Light, Flag::Together, Flag::Sun, Flag::Louder, Flag::Loudest, Flag::Accent, Flag::Fine];
        let modes = [Flag::Shuffle, Flag::Repeat, Flag::RepeatOne];
        let typing = [Flag::Space, Flag::Pair, Flag::Caps, Flag::Badge];
        let all = Kind::ALL.map(Flag::Button).into_iter().chain(rest).chain(more).chain(lights).chain(modes);
        for flag in all.chain(typing) {
            let to = self.on(flag) as u8 as f32;
            let tween = &mut self.flags[flag.index()];
            if ms == 0.0 {
                *tween = Tween::at(to);
            } else if tween.target() != to {
                // The mark has a longer way than a knob.
                tween.go(to, if flag == Flag::Accent { PAGE_MS } else { ms });
            }
        }
    }

    /// The position of the track moves only while somebody sees it.
    fn count_seconds(&self) {
        let page = self.page == Page::Player || self.page == Page::Main && self.store.settings.player;
        let seen = self.canvas.is_some() && page;
        if seen && self.track.as_ref().is_some_and(|t| t.playing && t.length.is_some()) {
            self.set_timer(TIMER_SECOND, 1_000);
        } else {
            self.stop_timer(TIMER_SECOND);
        }
    }

    // ------------------------------------------------------------ in the place of the window of Windows

    /// Takes the keys and the icons, or gives them back, as the settings say.
    fn take_over(&mut self) {
        self.catch_keys();
        if self.over_icons() {
            self.look_around();
        } else {
            (self.cover, self.badge) = (None, None);
        }
    }

    /// Something of ours lies on the taskbar.
    fn over_icons(&self) -> bool {
        self.store.settings.tray || self.store.settings.badge
    }

    /// Finds the taskbar and asks where the icons are. Also called after explorer restarts.
    fn look_around(&mut self) {
        self.stop_timer(TIMER_AROUND);
        if !self.over_icons() {
            return;
        }
        let bar = Taskbar::find();
        let alive = |c: &Cover| unsafe { IsWindow(Some(c.window)) }.as_bool();
        if self.cover.as_ref().is_some_and(|c| !alive(c) || bar.is_none_or(|b| b.window != c.bar.window)) {
            self.cover = None;
        }
        let Some(bar) = bar else { return };
        match &mut self.cover {
            Some(cover) => cover.bar = bar,
            None => self.cover = cover::attach(bar),
        }
        self.tray.ask(&bar);
    }

    /// The clock area has moved, and the icons move with it: they are looked for at once and again when all is quiet.
    fn layout_changed(&mut self) {
        if !std::mem::replace(&mut self.settling, true) {
            self.look_around();
        }
        self.recall_place();
        self.look_around_soon();
    }

    fn look_around_soon(&self) {
        self.set_timer(TIMER_AROUND, AROUND_MS);
    }

    // ------------------------------------------------------------ flyout

    fn style_flyout(&mut self) {
        let set = |attribute, value: i32| unsafe {
            DwmSetWindowAttribute(self.flyout, attribute, &raw const value as _, 4).is_ok()
        };
        set(DWMWA_USE_IMMERSIVE_DARK_MODE, self.theme.dark as i32);
        set(DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND.0);
        // The first version of Windows 11 (21H2) doesn't know this attribute.
        self.backdrop = set(DWMWA_SYSTEMBACKDROP_TYPE, DWMSBT_TRANSIENTWINDOW.0) && Theme::transparency();
        let all = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
        let _ = unsafe { DwmExtendFrameIntoClientArea(self.flyout, &all) };
    }

    /// The whole window is open and stays.
    fn whole(&self) -> bool {
        self.canvas.is_some() && self.open.target() > 0.5 && !self.page.slim()
    }

    fn show(&mut self, page: Page) {
        let Some(bar) = Taskbar::find() else { return };
        if page == Page::Typing {
            self.catch_keys();
        }
        self.home = Some(bar);
        self.light_from = Page::Main;
        // The answer of the last time says nothing about now.
        self.news.take_if(|news| matches!(news, News::Latest | News::Failed));
        (self.page, self.turn, self.settled, self.scroll) = (page, None, false, Tween::at(0.0));
        (self.pointer, self.captured, self.carried) = (Pointer::default(), None, None);
        (self.grip, self.pull, self.held, self.seeking) = (Tween::at(0.0), Tween::at(0.0), None, None);
        (self.level, self.microphone) = (Tween::at(self.level.target()), Tween::at(self.microphone.target()));
        (self.song, self.then) = ((None, true, Tween::at(1.0)), None);
        self.glow.clear();
        self.apps.iter_mut().for_each(|t| *t = Tween::at(t.target()));
        (self.desk, self.told, self.fade) = (None, None, None);
        self.folds = [Fold::closed(); 2];
        self.autostart = STARTUP.enabled();
        self.battery = battery::now(self.saver);
        self.sync_flags(0.0);
        self.make_canvas();
        self.height = Tween::at(self.page_height());
        self.open.go(1.0, OPEN_MS);
        self.paint_flyout();
        self.place_flyout();
        self.stop_timer(TIMER_PEEK);
        // It is on the screen with what was known before, and the news come in a moment.
        self.from.audio.send(audio::Command::Watch(true));
        self.from.audio.send(audio::Command::Icons(ui::icon_pixels(bar.scale)));
        if !page.slim() {
            keys::come_forward(self.flyout);
            self.opened();
        }
        self.stale = true;
    }

    /// The whole window is on the screen now, and it has to tell the truth.
    fn opened(&mut self) {
        let scale = self.home.map_or(1.0, |b| b.scale);
        self.from.media.send(media::Command::Watch(true));
        self.from.media.send(media::Command::Sizes(ui::cover_pixels(scale)));
        self.from.media.send(media::Command::Progress);
        self.look();
        self.check_monitors();
        if self.radio_watch.is_none() {
            self.radio_watch = RadioWatch::new(self.hub);
        }
        self.count_seconds();
        self.paint_cover();
    }

    /// Opens the window, turns it to the page or closes it.
    fn toggle(&mut self, page: Page) {
        if self.canvas.is_none() || self.open.target() < 0.5 {
            self.show(page);
        } else if self.page.slim() {
            self.unfold(page);
        } else if self.page == Page::Main && page != Page::Main {
            self.turn_page(page);
        } else {
            self.close();
        }
    }

    /// The slider turns into the whole window.
    fn unfold(&mut self, page: Page) {
        self.stop_timer(TIMER_PEEK);
        self.turn_page(page);
        keys::come_forward(self.flyout);
        self.opened();
    }

    /// Shows a slider for a moment, if the whole window is not open.
    fn peek(&mut self, slider: Page) {
        if self.canvas.is_none() || self.open.target() == 0.0 {
            self.show(slider);
        } else if self.page.slim() && self.page != slider {
            self.turn_page(slider);
        }
        self.keep_peek();
    }

    /// It has room for any page, so nothing is allocated while the window grows.
    fn make_canvas(&mut self) {
        let Some(bar) = self.home else { return };
        let size = |v: f32| (v * bar.scale).round() as i32;
        let (w, h) = (size(ui::WIDTH), size(self.room()));
        if self.canvas.as_ref().is_some_and(|c| (c.width, c.height, c.scale) == (w, h, bar.scale)) {
            return;
        }
        self.canvas = Canvas::new(&self.gfx, w, h, bar.scale).ok();
        self.drop_layer();
        self.layer = layer(self.flyout, (w, h));
    }

    fn drop_layer(&mut self) {
        if let Some(layer) = self.layer.take() {
            let _ = unsafe { DestroyWindow(layer) };
        }
    }

    fn close(&mut self) {
        if self.canvas.is_some() {
            self.open.go(0.0, CLOSE_MS);
        }
        self.stop_timer(TIMER_PEEK);
        self.paint_cover();
    }

    /// The window is not on the screen any more.
    fn closed(&mut self) {
        let _ = unsafe { ShowWindow(self.flyout, SW_HIDE) };
        self.canvas = None;
        self.fade = None;
        self.home = None;
        self.lights.monitors.settle();
        self.remember();
        self.radio_watch = None;
        self.drop_layer();
        self.gfx.forget();
        self.from.audio.send(audio::Command::Watch(false));
        self.from.media.send(media::Command::Watch(false));
        self.stop_timer(TIMER_SECOND);
        self.paint_cover();
        if let Some(target) = self.then.take() {
            // Programs may take their time to start, and the window has to answer meanwhile.
            std::thread::spawn(move || shell::open(PCWSTR(target.as_ptr())));
        }
        shell::give_memory_back();
        self.restart_soon();
    }

    /// Closes the window and opens something of Windows.
    fn leave(&mut self, target: impl Into<HSTRING>) {
        self.then = Some(target.into());
        self.close();
    }

    /// The tallest the window may be.
    fn room(&self) -> f32 {
        let room = self.home.map_or(ui::MOST, |b| {
            let screen = b.monitor.bottom - b.monitor.top;
            (screen - b.thickness()) as f32 / b.scale - 2.0 * MARGIN
        });
        ui::MOST.min(room)
    }

    fn state(&self) -> ui::State<'_> {
        // The array lives in the caller, see `paint_flyout`: here only what does not depend on animations counts.
        ui::State {
            settings: &self.store.settings,
            sound: &self.sound,
            track: self.track.as_ref(),
            change: self.song.2.running().then(|| ui::Change {
                before: self.song.0.as_ref(),
                done: self.song.2.value(),
                same: self.song.1,
            }),
            position: self.seeking.unwrap_or_else(|| self.track.as_ref().map_or(0.0, Track::position)),
            updates: self.updater.is_some(),
            news: self.news.as_ref(),
            network: &self.network,
            bluetooth: &self.bluetooth,
            battery: self.battery,
            level: self.level.value(),
            microphone: self.microphone.value(),
            apps: &[],
            // The height of the window has its own way to where the lists will end up.
            pickers: self.folds.map(|f| Picker { seen: f.seen.target(), ..f.picker() }),
            monitors: self.lights.monitors.list(),
            own: self.own(),
            charge: self.charge(),
            clock: shell::clock(),
            tell: shell::time_of_day,
            pair: self.strip.pair,
            room: self.room(),
            on: &[0.0; Flag::COUNT],
            held: Held {
                action: self.held,
                grip: self.grip.value(),
                pull: self.pull.value(),
                loupe: self.loupe.value(),
                exact: self.exact.value(),
                window: self.window,
            },
            carried: self.carried.filter(|c| c.moving).map(|c| (c.kind, c.at)),
            desk: self.desk.as_ref().map(|(from, done)| (from, done.value())),
        }
    }

    /// How tall the page would like to be.
    fn whole_height(&self, page: Page) -> f32 {
        let s = self.state();
        match page {
            Page::Peek | Page::Glow => ui::PEEK,
            Page::Main => ui::main_height(&s),
            Page::Player => ui::player_page_height(&s),
            Page::Sound => ui::sound_height(&s),
            Page::Devices => ui::devices_height(&s),
            Page::Settings => ui::SETTINGS_HEIGHT,
            Page::Window => ui::window_height(),
            Page::Sliders => ui::sliders_height(),
            Page::System => ui::system_height(self.updater.is_some()),
            Page::Buttons => ui::buttons_page_height(s.settings),
            Page::Languages => ui::languages_height(),
            Page::Light => ui::light_height(&s),
            Page::Schedule => ui::SCHEDULE_HEIGHT,
            Page::Typing => ui::typing_height(&s),
        }
    }

    fn page_height(&self) -> f32 {
        self.height_of(self.page)
    }

    fn height_of(&self, page: Page) -> f32 {
        // The main page leaves out what has no room, the rest scroll.
        let most = if page == Page::Main { ui::MOST } else { ui::TALLEST };
        self.whole_height(page).min(most).min(self.room())
    }

    fn farthest(&self) -> f32 {
        self.whole_height(self.page) - self.page_height()
    }

    /// The window slides out from behind the taskbar: in the z-order it stands right below it.
    fn place_flyout(&mut self) {
        let Some(bar) = self.home else { return };
        let (w, h) = self.flyout_size(bar.scale);
        self.size = (w, h);
        let margin = (MARGIN * bar.scale) as i32;
        // At the end of the taskbar, where the window of Windows opens too.
        let end = if bar.vertical() { bar.rect.bottom - bar.rect.top } else { bar.rect.right - bar.rect.left };
        let (x, y) = bar.place((w, h), end, margin, 1.0 - self.open.value());
        BAR.store(bar.window.0 as isize, Ordering::Relaxed);
        // ShowWindow would raise the window to the very top, and this way it never covers a game.
        let flags = SWP_NOACTIVATE | SWP_SHOWWINDOW;
        let _ = unsafe { SetWindowPos(self.flyout, Some(bar.window), x, y, w, h, flags) };
        // The picture comes to the screen a frame later than the window moves. So the layer holds on to the edge that
        // stays in place: otherwise everything on it jumps while the window grows.
        if let (Some(layer), Some(canvas)) = (self.layer, &self.canvas) {
            let top = if self.hangs() { 0 } else { h - canvas.height };
            let flags = SWP_NOACTIVATE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOREDRAW | SWP_NOCOPYBITS;
            let _ = unsafe { SetWindowPos(layer, None, 0, top, 0, 0, flags) };
        }
    }

    /// The window hangs from a taskbar at the top, everywhere else it stands on its bottom edge.
    fn hangs(&self) -> bool {
        self.home.is_some_and(|b| b.edge == Edge::Top)
    }

    fn turning(&self) -> bool {
        self.turn.as_ref().is_some_and(Turn::running)
    }

    fn flyout_size(&self, scale: f32) -> (i32, i32) {
        ((ui::WIDTH * scale).round() as i32, (self.height.value() * scale).round() as i32)
    }

    fn paint_flyout(&mut self) {
        self.compare();
        let height = self.page_height();
        match &self.turn {
            Some(turn) if turn.running() => self.height.glide(height, turn.ms()),
            _ => self.height.go(height, PAGE_MS),
        }
        self.settled = self.turning() || self.settled && self.height.running();
        let farthest = self.farthest();
        if self.scroll.target() > farthest {
            self.scroll = Tween::at(farthest);
        }
        let Some(mut canvas) = self.canvas.take() else { return };
        // Whole pixels, the same as the window gets.
        let scale = canvas.scale;
        let whole = |v: f32| (v * scale).round() / scale;
        let shown = whole(self.height.value());
        let height = if self.settled { whole(height) } else { shown };
        let mut hits = self.paint_page(&mut canvas, self.page, height);
        if let Some(turn) = self.turn.as_ref().filter(|t| t.running()) {
            let place = turn::Place {
                ground: self.sheet_theme().sheet,
                height: if self.hangs() { canvas.height as f32 / canvas.scale } else { shown },
                footer: if self.before.footer() && self.page.footer() && !self.hangs() { ui::FOOTER } else { 0.0 },
            };
            turn.over(&mut canvas, &place);
        }
        if self.settled && !self.hangs() {
            hits.iter_mut().for_each(|h| h.rect.y += shown - height);
        }
        self.hits = hits;
        if let Some(fade) = &self.fade {
            // The main page stands on the bottom edge of the window, the rest hang from the top one.
            let grown = height - fade.height;
            let main = self.page == Page::Main;
            let names =
                if main || self.page == Page::Player { ui::names_end(&self.state(), height, main) } else { None };
            // While a track changes, everything under its names stands on the bottom edge too.
            let down = match (self.hangs(), main || names.is_some()) {
                (true, true) => grown,
                (false, false) => -grown,
                _ => 0.0,
            };
            let top = if self.hangs() { 0.0 } else { canvas.height as f32 / canvas.scale - height };
            let top = if main { top } else { top - self.scroll.value() };
            fade.over(&mut canvas, down, names.map(|y| y + top));
        }
        if let Some(layer) = self.layer {
            let _ = canvas.present_layered(layer);
        }
        self.canvas = Some(canvas);
        if self.size != self.flyout_size(self.home.map_or(1.0, |b| b.scale)) {
            self.place_flyout();
        }
    }

    fn sheet_theme(&self) -> Theme {
        if self.backdrop { self.theme } else { self.theme.solid() }
    }

    /// Draws one page and tells where its buttons are.
    fn paint_page(&self, canvas: &mut Canvas, page: Page, height: f32) -> Vec<Hit> {
        let on = self.flags.map(|t| t.value());
        let apps: Vec<_> = self.apps.iter().map(Tween::value).collect();
        let pickers = self.folds.map(|f| f.picker());
        let state = ui::State { on: &on, apps: &apps, pickers, ..self.state() };
        let theme = self.sheet_theme();
        let lang = self.store.settings.lang();
        let glow = lights(&self.glow);
        let sheet =
            ui::Sheet { theme: &theme, lang, pointer: self.pointer, glow: &glow, height, scroll: self.scroll.value() };
        let mut hits = Vec::new();
        canvas.drop = if self.hangs() { 0.0 } else { canvas.height as f32 / canvas.scale - height };
        canvas.paint(theme.sheet, |c| {
            hits = match page {
                Page::Peek => ui::peek_page(c, sheet, &state),
                Page::Glow => ui::glow_page(c, sheet, &state),
                Page::Main => ui::main_page(c, sheet, &state),
                Page::Player => ui::player_page(c, sheet, &state),
                Page::Sound => ui::sound_page(c, sheet, &state),
                Page::Devices => ui::devices_page(c, sheet, &state),
                Page::Settings => ui::settings_page(c, sheet, &state),
                Page::Window => ui::window_page(c, sheet, &state),
                Page::Sliders => ui::sliders_page(c, sheet, &state),
                Page::System => ui::system_page(c, sheet, &state),
                Page::Buttons => ui::buttons_page(c, sheet, &state),
                Page::Languages => ui::languages_page(c, sheet, &state),
                Page::Light => ui::light_page(c, sheet, &state),
                Page::Schedule => ui::schedule_page(c, sheet, &state),
                Page::Typing => ui::typing_page(c, sheet, &state),
            };
        });
        hits
    }

    // ------------------------------------------------------------ animation

    fn animating(&self) -> bool {
        self.stale
            || self.moving != Moving::default()
            || self.moving() != Moving::default()
            || (self.open.target() == 0.0 && self.canvas.is_some())
            || self.strip.animating()
            || self.badge.as_ref().is_some_and(Badge::moving)
    }

    fn moving(&self) -> Moving {
        let page =
            [self.loupe, self.height, self.grip, self.pull, self.scroll, self.level, self.microphone, self.song.2];
        let glow = self.glow.iter().any(|(_, hover, press)| hover.running() || press.running());
        Moving {
            window: self.open.running(),
            page: self.canvas.is_some()
                && (glow
                    || self.turning()
                    || self.apps.iter().any(Tween::running)
                    || self.exact.running()
                    || self.folds.iter().any(|f| f.seen.running() || f.mark.running())
                    || self.hand.is_some_and(|h| h.at_edge())
                    || self.desk.iter().any(|d| d.1.running())
                    || self.fade.iter().any(|f| f.done.running())
                    || page.iter().chain(&self.flags).any(Tween::running)
                    || self.lights.monitors.moving()),
            cover: self.cover.as_ref().is_some_and(Cover::moving),
        }
    }

    /// Touches only what moves. What has just stopped gets one more frame, to end up exactly in its place.
    fn frame(&mut self) {
        self.strip_frame();
        self.paint_badge();
        self.scroll_loupe();
        let now = self.moving();
        let before = std::mem::replace(&mut self.moving, now);
        let stale = std::mem::take(&mut self.stale);
        if self.open.target() == 0.0 && !now.window && self.canvas.is_some() {
            self.closed();
        }
        if self.canvas.is_some() {
            if now.window || before.window {
                self.place_flyout();
            }
            if now.page || before.page || stale {
                self.paint_flyout();
            }
        }
        if before.page && !now.page && self.page == Page::Sound {
            self.look_under_mouse();
        }
        if !now.page {
            (self.song.0, self.desk, self.fade, self.turn) = (None, None, None, None);
            self.glow.retain(|(_, hover, _)| hover.target() > 0.0);
        }
        if now.cover || before.cover || now.page || stale {
            self.paint_cover();
        }
    }

    // ------------------------------------------------------------ actions

    fn act(&mut self, action: Action) {
        use audio::Command as Sounds;
        use media::Command as Plays;
        let from = &self.from;
        // Everything shows its new state at once and corrects itself when the answer comes.
        match action {
            // These work while they are held.
            Action::Chart => return,
            _ if action.slides() => return,
            Action::Mute => {
                from.audio.send(Sounds::ToggleMute);
                self.sound.volume.iter_mut().for_each(|v| v.muted = !v.muted);
            }
            Action::MuteMicrophone => {
                from.audio.send(Sounds::ToggleMicrophone);
                self.sound.microphone.iter_mut().for_each(|v| v.muted = !v.muted);
            }
            Action::MuteApp(i) => {
                if let Some(app) = self.sound.apps.get_mut(i) {
                    from.audio.send(Sounds::ToggleApp(app.path.clone()));
                    app.volume.muted = !app.volume.muted;
                }
            }
            Action::Output(i) => {
                if let Some(device) = self.sound.outputs.get(i) {
                    from.audio.send(Sounds::Output(device.id.clone()));
                    let before = self.sound.output.replace(i);
                    self.choose(Side::Output, before, i);
                }
            }
            Action::Input(i) => {
                if let Some(device) = self.sound.inputs.get(i) {
                    from.audio.send(Sounds::Input(device.id.clone()));
                    let before = self.sound.input.replace(i);
                    self.choose(Side::Input, before, i);
                }
            }
            Action::Unfold(side) => self.fold(side, !self.folds[side as usize].open()),
            Action::PlayPause => {
                from.media.send(Plays::PlayPause);
                if let Some(track) = &mut self.track {
                    (track.position, track.at) = (track.position(), Some(Instant::now()));
                    track.playing = !track.playing;
                }
            }
            Action::Previous => from.media.send(Plays::Previous),
            Action::Next => from.media.send(Plays::Next),
            Action::Shuffle => {
                if let Some(on) = self.track.as_mut().and_then(|t| t.shuffle.as_mut()) {
                    *on = !*on;
                    from.media.send(Plays::Shuffle(*on));
                }
            }
            Action::Repeat => {
                if let Some(repeat) = self.track.as_mut().and_then(|t| t.repeat.as_mut()) {
                    *repeat = repeat.next();
                    from.media.send(Plays::Repeat(*repeat));
                }
            }
            Action::Speed => {
                if let Some(track) = &mut self.track {
                    (track.position, track.at) = (track.position(), Some(Instant::now()));
                    let speed = media::faster(track.speed.unwrap_or(1.0));
                    track.speed = Some(speed);
                    from.media.send(Plays::Speed(speed));
                }
            }
            Action::Jump(by) => {
                if let Some(track) = &self.track {
                    self.seek(track.position() + by as f64);
                }
            }
            Action::Choose(i) => {
                if let Some(other) = self.track.as_ref().and_then(|t| t.others.get(i)) {
                    from.media.send(Plays::Choose(other.program.id.clone()));
                }
            }
            Action::Toggle(i) => {
                if let Some(other) = self.track.as_mut().and_then(|t| t.others.get_mut(i)) {
                    from.media.send(Plays::Toggle(other.program.id.clone()));
                    other.playing = !other.playing;
                }
            }
            Action::ShowPlayer => self.show_player(),
            Action::Network => match self.network.wifi {
                Some(on) => {
                    from.networks.send(network::Command::Wifi(!on));
                    self.network.wifi = Some(!on);
                }
                None => self.leave("ms-settings:network"),
            },
            Action::Networks => match self.network.wifi {
                Some(_) => self.leave("ms-availablenetworks:"),
                None => self.leave("ms-settings:network"),
            },
            Action::Bluetooth => {
                if let Some(on) = &mut self.bluetooth.on {
                    *on = !*on;
                    from.radios.send(bluetooth::Command::Power(*on));
                }
            }
            Action::Device(i) => {
                if let Some(device) = self.bluetooth.devices.get_mut(i).filter(|d| d.link != Link::Busy) {
                    from.radios.send(bluetooth::Command::Connect(device.address, device.link == Link::Off));
                    device.link = Link::Busy;
                }
            }
            Action::AddDevice => self.leave("ms-settings:bluetooth"),
            Action::SoundSettings => self.leave("ms-settings:sound"),
            Action::PowerSettings => self.leave("ms-settings:powersleep"),
            Action::Button(kind) => self.press_button(kind),
            Action::OpenPlayer => self.turn_page(Page::Player),
            Action::OpenSound => self.turn_page(Page::Sound),
            Action::OpenDevices => self.turn_page(Page::Devices),
            Action::OpenSettings => self.turn_page(Page::Settings),
            Action::OpenWindow => self.turn_page(Page::Window),
            Action::OpenSliders => self.turn_page(Page::Sliders),
            Action::OpenSystem => self.turn_page(Page::System),
            Action::OpenButtons => self.turn_page(Page::Buttons),
            Action::OpenLanguages => self.turn_page(Page::Languages),
            Action::OpenLight => self.turn_page(Page::Light),
            Action::OpenSchedule => self.turn_page(Page::Schedule),
            Action::OpenTyping => self.turn_page(Page::Typing),
            Action::WindowsLanguages => self.leave("ms-settings:regionlanguage"),
            Action::Sun(_) if self.page.slim() => self.unfold(Page::Light),
            Action::Sun(_) => self.turn_page(Page::Light),
            Action::Back => self.turn_page(self.parent()),
            Action::Resume => self.resume(),
            Action::Version => self.ask_for_update(),
            Action::Quit => return unsafe { PostQuitMessage(0) },
            Action::Finer(knob, more) => {
                if !std::mem::take(&mut self.repeated) {
                    self.step_fine(knob.slider(), if more { 1 } else { -1 });
                }
            }
            _ => self.change(action),
        }
        self.sync_flags(TOGGLE_MS);
        self.count_seconds();
        self.stale = true;
    }

    /// Opens a list of devices or closes it. Only one of them is open.
    fn fold(&mut self, side: Side, open: bool) {
        for other in Side::ALL {
            self.folds[other as usize].seen.go((open && other == side) as u8 as f32, PAGE_MS);
        }
        // The frame that melts would stay behind the list.
        self.fade = None;
        // They start together with the list, and so the edge of the window doesn't run away from it.
        let height = self.page_height();
        self.height.go(height, PAGE_MS);
        let mut scroll = self.scroll.target();
        if open {
            scroll = ui::scroll_to_list(&self.state(), side, scroll, height);
        }
        self.scroll.go(scroll.clamp(0.0, self.farthest().max(0.0)), PAGE_MS);
        // With the keyboard the focus goes into the list and back.
        if self.pointer.focus.is_some() {
            let chosen = side.list(&self.sound).1.unwrap_or(0);
            self.pointer.focus = Some(if open { side.device(chosen) } else { Action::Unfold(side) });
        }
        self.stale = true;
    }

    /// Another device is chosen: the mark goes over to it, and the list closes.
    fn choose(&mut self, side: Side, before: Option<usize>, now: usize) {
        if before != Some(now) {
            let fold = &mut self.folds[side as usize];
            (fold.before, fold.mark) = (before, Tween::at(0.0));
            fold.mark.go(1.0, TOGGLE_MS);
        }
        self.fold(side, false);
    }

    /// Brings the window of the program that plays to the front, or opens the program if it has none.
    fn show_player(&mut self) {
        let Some(track) = &self.track else { return };
        let path = ui::mixer(&self.sound, &track.program).map(|i| self.sound.apps[i].path.clone());
        if let Some(window) = path.as_ref().and_then(|path| exe::window(path, &track.title)) {
            if unsafe { IsIconic(window) }.as_bool() {
                let _ = unsafe { ShowWindowAsync(window, SW_RESTORE) };
            }
            keys::come_forward(window);
            self.close();
        } else if track.program.listed {
            self.leave(exe::link(&track.program.id));
        } else if let Some(path) = path {
            self.leave(path);
        }
    }

    /// Where the round buttons are drawn now, maybe on their way.
    fn desk_now(&self) -> ui::Desk {
        let to = ui::Desk::new(&self.store.settings);
        self.desk.as_ref().map_or_else(|| to.clone(), |(from, done)| from.mix(&to, done.value()))
    }

    fn leave_desk(&mut self, from: ui::Desk) {
        let mut done = Tween::at(0.0);
        done.go(1.0, PAGE_MS);
        self.desk = Some((from, done));
    }

    /// Moves the round buttons on their page.
    fn arrange(&mut self, change: impl FnOnce(&mut Settings)) {
        let from = self.desk_now();
        let before = self.store.settings.buttons.clone();
        change(&mut self.store.settings);
        if before != self.store.settings.buttons {
            self.leave_desk(from);
        }
        self.stale = true;
    }

    fn rearrange(&mut self, change: impl FnOnce(&mut Settings)) {
        self.arrange(change);
        self.store.save();
    }

    fn press_button(&mut self, kind: Kind) {
        let switches = &self.from.switches;
        match kind {
            Kind::Quiet => {
                self.states.quiet = !self.states.quiet;
                switches.send(switches::Command::Quiet(self.states.quiet));
            }
            Kind::Night => {
                self.states.night = !self.states.night;
                switches.send(switches::Command::Night(self.states.night));
            }
            Kind::Dark => {
                self.states.dark = !self.states.dark;
                switches.send(switches::Command::Dark(self.states.dark));
            }
            Kind::Awake => {
                self.awake = !self.awake;
                switches::set_awake(self.awake);
            }
            Kind::Saver => {
                self.saver = !self.saver;
                switches.send(switches::Command::Saver(self.saver));
                self.battery = battery::now(self.saver);
            }
            Kind::Airplane => {
                self.states.airplane = !self.states.airplane;
                switches.send(switches::Command::Airplane(self.states.airplane));
            }
            Kind::Hotspot => {
                let on = self.network.hotspot != Some(true);
                self.from.networks.send(network::Command::Hotspot(on));
                self.network.hotspot = self.network.hotspot.map(|_| on);
            }
            Kind::Microphone => self.act(Action::MuteMicrophone),
            Kind::Schedule => {
                self.store.settings.scheduled = !self.store.settings.scheduled;
                self.store.save();
                self.resume();
            }
            Kind::Capture => self.leave("ms-screenclip:"),
            Kind::Project => self.leave("DisplaySwitch.exe"),
            Kind::Screen => {
                self.close();
                switches::screen_off(self.hub);
            }
        }
    }

    /// The settings.
    fn change(&mut self, action: Action) {
        let s = &mut self.store.settings;
        match action {
            Action::Edit(kind) => return self.rearrange(|s| s.switch(kind)),
            Action::Player => s.player = !s.player,
            Action::Microphone => s.microphone = !s.microphone,
            Action::Captions => s.captions = !s.captions,
            Action::Accent(accent) => s.accent = accent,
            Action::Fine => s.fine = !s.fine,
            Action::LightSlider => s.light = !s.light,
            Action::Together => s.together = !s.together,
            Action::SunIcon => s.sun = !s.sun,
            // It has been moved or removed already.
            Action::Point(_) => self.tick(),
            Action::SmallerStep => s.change_step(false),
            Action::LargerStep => s.change_step(true),
            Action::Keys | Action::Tray | Action::SpaceKeys | Action::PairKeys | Action::CapsKey | Action::Badge => {
                let on = match action {
                    Action::Keys => &mut s.keys,
                    Action::Tray => &mut s.tray,
                    Action::SpaceKeys => &mut s.space,
                    Action::PairKeys => &mut s.pair,
                    Action::CapsKey => &mut s.caps,
                    _ => &mut s.badge,
                };
                *on = !*on;
                self.take_over();
            }
            Action::Autostart => {
                STARTUP.set(!self.autostart);
                self.autostart = STARTUP.enabled();
            }
            Action::AutoUpdate => {
                s.update = !s.update;
                if let Some(updater) = &self.updater {
                    updater.turn(s.update);
                }
            }
            Action::Language(language) => {
                s.language = language;
                self.speak();
            }
            _ => return,
        }
        self.store.save();
    }

    /// Where the back button leads.
    fn parent(&self) -> Page {
        match self.page {
            Page::Window | Page::Sliders | Page::System | Page::Languages | Page::Typing => Page::Settings,
            Page::Buttons => Page::Window,
            Page::Schedule => Page::Light,
            Page::Light => self.light_from,
            _ => Page::Main,
        }
    }

    fn turn_page(&mut self, page: Page) {
        if page == Page::Typing {
            self.catch_keys();
        }
        if page == Page::Light && self.page != Page::Schedule {
            self.light_from = if self.page == Page::Settings { Page::Settings } else { Page::Main };
        }
        let back = page.depth() < self.page.depth();
        // With the keyboard the focus goes to the first button of a new page, and on the way back to where it came from.
        let focus = if back { self.page.opener() } else { Action::Back };
        // Turning around halfway keeps the lists as they were.
        if page == Page::Sound && !(page == self.before && self.turning()) {
            self.folds = [Fold::closed(); 2];
        }
        self.start_turn(page);
        (self.before, self.page) = (self.page, page);
        self.pointer.focus = self.pointer.focus.map(|_| focus);
        self.pointer.hover = None;
        self.light_up();
        self.scroll = Tween::at(0.0);
        self.count_seconds();
        self.stale = true;
    }

    fn start_turn(&mut self, page: Page) {
        let Some(mut canvas) = self.canvas.take() else { return };
        // The last frame has everything that was melting or changing on it.
        self.fade = None;
        if page == self.before && self.turning() {
            let height = (self.height_of(self.page) * canvas.scale).round() / canvas.scale;
            self.paint_page(&mut canvas, self.page, height);
            if let Some(turn) = &mut self.turn {
                turn.reverse(&canvas);
            }
        } else {
            let way = if page.slim() || self.page.slim() { Way::Melt } else { Way::Slide };
            self.turn = Some(Turn::new(way, page.depth() > self.page.depth(), &canvas));
        }
        self.canvas = Some(canvas);
    }

    /// Whole notches of the wheel.
    fn turned(&mut self, delta: i32) -> i32 {
        if self.notches.signum() * delta.signum() < 0 {
            self.notches = 0;
        }
        self.notches += delta;
        let notches = self.notches / WHEEL_DELTA as i32;
        self.notches %= WHEEL_DELTA as i32;
        notches
    }

    /// The volume moves from where it really is, so the thread with the sound counts.
    fn nudge(&mut self, notches: i32) {
        if notches != 0 {
            self.from.audio.send(audio::Command::Nudge((notches * self.store.settings.step as i32) as f32));
        }
    }

    fn wheel_on_flyout(&mut self, point: (f32, f32), delta: i32) {
        if self.page != Page::Main && !self.page.slim() && self.farthest() > 0.0 {
            let to = self.scroll.target() - delta as f32 / WHEEL_DELTA as f32 * SCROLL;
            self.scroll.go(to.clamp(0.0, self.farthest()), SCROLL_MS);
            self.stale = true;
            return;
        }
        let notches = self.turned(delta);
        let over = match self.hit(point) {
            Some(Action::Mute) => Some(Action::Level),
            Some(Action::MuteMicrophone) => Some(Action::MicrophoneLevel),
            Some(Action::MuteApp(i)) => Some(Action::App(i)),
            Some(Action::Sun(i)) => Some(Action::Light(i)),
            Some(Action::Finer(knob, _)) => Some(knob.slider()),
            other => other.filter(|a| a.slides() && *a != Action::Seek),
        };
        if let Some(slider) = over {
            self.step_fine(slider, notches);
            return self.keep_peek();
        }
        match self.hit(point) {
            Some(Action::Seek) => self.step(Action::Seek, notches),
            _ if self.page == Page::Glow => self.step_light(self.own(), notches, false),
            _ if matches!(self.page, Page::Main | Page::Player | Page::Peek) => self.nudge(notches),
            _ => {}
        }
        self.keep_peek();
    }

    /// Moves a slider by some notches.
    fn step(&mut self, slider: Action, notches: i32) {
        let by = (notches * self.store.settings.step as i32) as f32;
        let now = match slider {
            _ if notches == 0 => return,
            Action::Level => return self.nudge(notches),
            Action::Light(i) => return self.step_light(i, notches, false),
            Action::MicrophoneLevel => self.sound.microphone.map(|v| v.level),
            Action::App(i) => self.sound.apps.get(i).map(|a| a.volume.level),
            Action::Seek => {
                if let Some(track) = &self.track {
                    self.seek(track.position() + 5.0 * notches as f64);
                }
                return;
            }
            _ => None,
        };
        if let Some(now) = now {
            self.set_level(slider, stepped(now, by), WHEEL_MS);
        }
    }

    fn level_of(&self, slider: Action) -> Option<f32> {
        match slider {
            Action::Level => self.sound.volume.map(|v| v.level),
            Action::MicrophoneLevel => self.sound.microphone.map(|v| v.level),
            Action::App(i) => self.sound.apps.get(i).map(|a| a.volume.level),
            Action::Light(i) => self.lights.monitors.list().get(i).map(|m| m.level),
            _ => None,
        }
    }

    /// By whole percent.
    fn step_fine(&mut self, slider: Action, by: i32) {
        if let Some(level) = self.level_of(slider).filter(|_| by != 0) {
            self.set_level(slider, (level.round() + by as f32).clamp(0.0, 100.0), WHEEL_MS);
        }
    }

    /// The mouse holds a slider that can show a piece of itself larger.
    fn guide(&mut self, slider: Action, x: f32, first: bool) {
        let fine = self.store.settings.fine;
        let ((at, over), span) = (ui::level_at(slider, x, fine), ui::span(slider, fine));
        let across = ui::across(slider, x, fine);
        let (place, level) = (Place { x, at, over, across }, self.level_of(slider));
        let hand = match &mut self.hand {
            Some(hand) if !first => {
                hand.moved(place, span);
                hand
            }
            hand => hand.insert(Hand::new(level.unwrap_or(at), place, span)),
        };
        let (exact, closer) = (hand.level, hand.window.is_some());
        if !closer && (first || (hand.still - x).abs() > 3.0) {
            hand.still = x;
            self.set_timer(TIMER_LOUPE, LOUPE_MS);
        }
        self.exact = Tween::at(if closer { exact } else { exact.round() });
        self.pull = Tween::at(if closer { 0.0 } else { ui::pull(over) });
        self.set_level(slider, exact.round(), if first { WHEEL_MS } else { 0.0 });
    }

    /// The mouse stands still on a slider.
    fn look_closer(&mut self) {
        self.stop_timer(TIMER_LOUPE);
        let (Some(hand), true) = (&mut self.hand, self.captured.is_some_and(Action::slides)) else { return };
        hand.look_closer();
        self.exact = Tween::at(hand.level);
        self.window = hand.window.unwrap_or(self.window);
        self.loupe = Tween::at(0.0);
        self.loupe.go(1.0, PAGE_MS);
        self.stale = true;
    }

    /// The mouse waits at the end of what the loupe shows, and the scale goes on under it.
    fn scroll_loupe(&mut self) {
        let last = self.scrolled.take();
        let (Some(slider), Some(hand)) = (self.captured, &mut self.hand) else { return };
        if !hand.at_edge() {
            return;
        }
        let now = Instant::now();
        // After a pause it goes on from where it was.
        let ms = last.map_or(0.0, |last| (now - last).as_secs_f32() * 1000.0).min(50.0);
        self.scrolled = Some(now);
        hand.scroll(ms);
        let (exact, window) = (hand.level, hand.window);
        self.window = window.unwrap_or(self.window);
        self.exact = Tween::at(exact);
        if self.level_of(slider) != Some(exact.round()) {
            self.set_level(slider, exact.round(), 0.0);
        }
    }

    fn press_again(&mut self) {
        match self.captured {
            Some(Action::Finer(knob, more)) => {
                self.repeated = true;
                self.step_fine(knob.slider(), if more { 1 } else { -1 });
                self.set_timer(TIMER_REPEAT, REPEAT_MS);
            }
            _ => self.stop_timer(TIMER_REPEAT),
        }
    }

    fn set_level(&mut self, slider: Action, level: f32, ms: f32) {
        if let Action::Light(i) = slider {
            return self.turn_light(i, level, ms, false);
        }
        let audio = &self.from.audio;
        let apply = |volume: &mut Option<audio::Volume>, tween: &mut Tween| {
            if let Some(volume) = volume {
                (volume.level, volume.muted) = (level, volume.muted && level == 0.0);
            }
            if ms > 0.0 { tween.go(level, ms) } else { *tween = Tween::at(level) }
        };
        match slider {
            Action::Level => {
                apply(&mut self.sound.volume, &mut self.level);
                audio.send(audio::Command::Level(level));
            }
            Action::MicrophoneLevel => {
                apply(&mut self.sound.microphone, &mut self.microphone);
                audio.send(audio::Command::MicrophoneLevel(level));
            }
            Action::App(i) => {
                if let Some(app) = self.sound.apps.get_mut(i) {
                    app.volume = audio::Volume { level, muted: false };
                    if let Some(tween) = self.apps.get_mut(i) {
                        if ms > 0.0 { tween.go(level, ms) } else { *tween = Tween::at(level) }
                    }
                    audio.send(audio::Command::App(app.path.clone(), level));
                }
            }
            _ => {}
        }
        self.sync_flags(TOGGLE_MS);
        self.stale = true;
    }

    fn seek(&mut self, to: f64) {
        if let Some(track) = &mut self.track {
            let to = to.clamp(0.0, track.length.unwrap_or(0.0));
            (track.position, track.at) = (to, Some(Instant::now()));
            self.from.media.send(media::Command::Seek(to));
            self.stale = true;
        }
    }

    // ------------------------------------------------------------ the mouse and the keyboard

    /// Where the mouse is in the window, in units that don't depend on the scale.
    fn point(&self, lparam: LPARAM) -> (f32, f32) {
        let scale = self.home.map_or(1.0, |b| b.scale);
        (lparam.0 as i16 as f32 / scale, (lparam.0 >> 16) as i16 as f32 / scale)
    }

    fn hit(&self, (x, y): (f32, f32)) -> Option<Action> {
        // A button inside a row wins over the row, and it is added later.
        self.hits.iter().rev().find(|h| h.rect.contains(x, y)).map(|h| h.action)
    }

    fn hover(&mut self, hover: Option<Action>, pressed: bool) {
        if (self.pointer.hover, self.pointer.pressed) != (hover, pressed) {
            (self.pointer.hover, self.pointer.pressed) = (hover, pressed);
            self.stale = true;
        }
        self.light_up();
    }

    /// The page has moved under a mouse that stands still.
    fn look_under_mouse(&mut self) {
        let mut mouse = POINT::default();
        if self.captured.is_some() || self.pointer.hover.is_none() || unsafe { GetCursorPos(&mut mouse) }.is_err() {
            return;
        }
        let _ = unsafe { ScreenToClient(self.flyout, &mut mouse) };
        let scale = self.home.map_or(1.0, |b| b.scale);
        self.hover(self.hit((mouse.x as f32 / scale, mouse.y as f32 / scale)), false);
    }

    fn light_up(&mut self) {
        light_up(&mut self.glow, self.pointer.hover, self.pointer.pressed);
    }

    /// Moves what is held with the mouse.
    fn drag(&mut self, point: (f32, f32), first: bool) {
        match self.captured {
            Some(slider) if slider.slides() && slider != Action::Seek => {
                self.guide(slider, point.0, first);
            }
            Some(Action::Seek) => {
                let Some(line) = self.hits.iter().find(|h| h.action == Action::Seek).map(|h| h.rect) else { return };
                let part = ui::seek_at(line, point.0);
                self.seeking = self.track.as_ref().and_then(|t| t.length).map(|length| length * part as f64);
                self.stale = true;
            }
            Some(Action::Edit(kind)) => {
                let Some(carried) = &mut self.carried else { return };
                let (dx, dy) = (point.0 - carried.from.0, point.1 - carried.from.1);
                carried.moving |= dx.abs().max(dy.abs()) > SLACK;
                carried.at = point;
                if carried.moving {
                    if let Some(to) = ui::place_at(&self.store.settings, point) {
                        self.arrange(|s| s.carry(kind, to));
                    }
                    self.stale = true;
                }
            }
            Some(Action::Point(i)) if !first => {
                self.store.settings.curve.shift(i, ui::chart_at(point));
                self.stale = true;
            }
            // The icon mutes, but pulled it is a slider like the rest of it.
            Some(action @ (Action::Mute | Action::MuteMicrophone | Action::MuteApp(_) | Action::Sun(_))) if !first => {
                let from = self.pulled_from.unwrap_or(point);
                if (point.0 - from.0).abs() > SLACK {
                    self.hold(match action {
                        Action::Mute => Action::Level,
                        Action::MuteMicrophone => Action::MicrophoneLevel,
                        Action::MuteApp(i) => Action::App(i),
                        Action::Sun(i) => Action::Light(i),
                        other => other,
                    });
                    self.drag(point, false);
                }
            }
            _ => {}
        }
    }

    fn hold(&mut self, slider: Action) {
        (self.captured, self.held, self.hand) = (Some(slider), Some(slider), None);
        self.loupe = Tween::at(0.0);
        self.grip.go(1.0, PRESS_MS);
    }

    fn press(&mut self, point: (f32, f32)) {
        self.pointer.focus = None;
        self.captured = self.hit(point);
        self.pulled_from = Some(point);
        match self.captured {
            Some(slider) if slider.slides() => self.hold(slider),
            Some(Action::Finer(..)) => {
                self.repeated = false;
                self.set_timer(TIMER_REPEAT, HOLD_MS);
            }
            // The new point is in the hand already.
            Some(Action::Chart) => {
                self.captured = self.store.settings.curve.add(ui::chart_at(point)).map(Action::Point);
            }
            Some(Action::Edit(kind)) if self.store.settings.buttons.contains(&kind) => {
                self.carried = Some(Carried { kind, from: point, at: point, moving: false });
            }
            _ => {}
        }
        self.hover(self.captured, true);
        self.drag(point, true);
    }

    /// Lets go of everything without doing it.
    fn forget(&mut self) -> Option<Action> {
        self.grip.go(0.0, RELEASE_MS);
        self.pull.go(0.0, RELEASE_MS);
        self.loupe.go(0.0, PAGE_MS);
        self.exact.go(self.exact.target().round(), PAGE_MS);
        self.hand = None;
        self.stop_timer(TIMER_LOUPE);
        self.stop_timer(TIMER_REPEAT);
        self.stale = true;
        self.captured.take()
    }

    fn release(&mut self, point: (f32, f32)) {
        let target = self.forget();
        let carried = self.carried.take().filter(|c| c.moving);
        if let Some(to) = self.seeking.take() {
            self.seek(to);
        }
        if let Some(carried) = carried {
            // It flies to its place from the hand.
            let mut from = self.desk_now();
            from.places.iter_mut().filter(|p| p.0 == carried.kind).for_each(|p| p.1 = carried.at);
            self.leave_desk(from);
            self.store.save();
        // A point may be let go anywhere.
        } else if let Some(action) = target.filter(|a| matches!(a, Action::Point(_)) || self.hit(point) == Some(*a)) {
            self.act(action);
        }
        self.hover(self.hit(point), false);
        self.keep_peek();
    }

    /// The slider doesn't go away from under the mouse.
    fn keep_peek(&mut self) {
        if self.page.slim() {
            self.peek_until = Instant::now() + PEEK_STAYS;
            self.set_timer(TIMER_PEEK, PEEK_LOOKS_MS);
        }
    }

    fn peek_over(&mut self) {
        self.stop_timer(TIMER_PEEK);
        if !self.page.slim() {
            return;
        }
        let (mut mouse, mut window) = (POINT::default(), RECT::default());
        let known = unsafe { GetCursorPos(&mut mouse).is_ok() && GetWindowRect(self.flyout, &mut window).is_ok() };
        // Windows will tell when it leaves.
        if self.captured.is_some() || known && around(window, mouse, 0) {
            return;
        }
        let margin = (NEAR * self.home.map_or(1.0, |b| b.scale)) as i32;
        let mut icons = RECT::default();
        if let Some(cover) = &self.cover {
            let _ = unsafe { GetWindowRect(cover.window, &mut icons) };
        }
        let near = known && (around(window, mouse, margin) || around(icons, mouse, margin));
        let left = self.peek_until.saturating_duration_since(Instant::now()).as_millis() as u32;
        if near && left > 0 {
            self.set_timer(TIMER_PEEK, left.min(PEEK_LOOKS_MS));
        } else {
            self.close();
        }
    }

    fn key(&mut self, key: VIRTUAL_KEY) {
        let side = match key {
            VK_LEFT => -1,
            VK_RIGHT => 1,
            _ => 0,
        };
        let open = Side::ALL.into_iter().find(|side| self.folds[*side as usize].open());
        match (key, self.pointer.focus) {
            (VK_ESCAPE, _) if self.page == Page::Sound && open.is_some() => {
                open.into_iter().for_each(|side| self.fold(side, false));
            }
            (VK_ESCAPE | VK_BACK, _) if self.page.depth() > 0 => self.turn_page(self.parent()),
            (VK_ESCAPE, _) => self.close(),
            (VK_LEFT | VK_RIGHT, Some(focus)) if focus.slides() => self.step(focus, side),
            (VK_LEFT | VK_RIGHT, Some(Action::Edit(kind))) if self.store.settings.buttons.contains(&kind) => {
                self.rearrange(|s| {
                    let at = s.buttons.iter().position(|k| *k == kind).unwrap_or(0);
                    s.carry(kind, at.saturating_add_signed(side as isize));
                });
            }
            (VK_DELETE, Some(Action::Point(i))) => self.remove_point(i),
            (VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN, Some(Action::Point(i))) => {
                self.shift_point(i, (side, (key == VK_UP) as i32 - (key == VK_DOWN) as i32));
            }
            (VK_TAB | VK_DOWN | VK_UP | VK_RIGHT | VK_LEFT, focus) if !self.hits.is_empty() => {
                let shift = unsafe { GetKeyState(VK_SHIFT.0 as i32) } < 0;
                let back = matches!(key, VK_UP | VK_LEFT) || key == VK_TAB && shift;
                self.pointer.focus = self.next_focus(focus, back);
                self.stale = true;
            }
            (VK_RETURN | VK_SPACE, Some(action)) => self.act(action),
            // Like in any player.
            (VK_SPACE, None) if matches!(self.page, Page::Main | Page::Player) => self.act(Action::PlayPause),
            _ => {}
        }
    }

    /// The buttons one after another, from the top down.
    fn next_focus(&self, focus: Option<Action>, back: bool) -> Option<Action> {
        // A point can be added only with the mouse.
        let hits = self.hits.iter().filter(|h| h.action != Action::Chart);
        let mut places: Vec<_> = hits.map(|h| (h.rect.y as i32, h.rect.x as i32, h.action)).collect();
        places.sort_by_key(|p| (p.0, p.1));
        let count = places.len();
        let current = places.iter().position(|p| Some(p.2) == focus);
        let next = match current {
            None => 0,
            Some(i) if back => (i + count - 1) % count,
            Some(i) => (i + 1) % count,
        };
        places.get(next).map(|p| p.2)
    }

    /// The text of another language may need another font.
    fn speak(&mut self) {
        let tag = self.store.settings.lang().tag;
        if self.gfx.tag != tag {
            // The frame in the old language is about to go away.
            self.compare();
            self.gfx.tag = tag;
            self.gfx.forget();
            if self.canvas.take().is_some() {
                self.make_canvas();
            }
        }
    }

    fn theme_changed(&mut self) {
        anim::ENABLED.store(shell::animations_enabled(), Ordering::Relaxed);
        self.theme = Theme::current();
        self.style_flyout();
        self.speak();
        self.redraw_cover();
        self.redraw_badge();
        self.redraw_strip();
        self.catch_keys();
        self.stale = true;
        self.look_around_soon();
    }
}

/// What the mouse is on lights up, and what it has left goes out.
fn light_up(glow: &mut Vec<(Action, Tween, Tween)>, hover: Option<Action>, pressed: bool) {
    if let Some(action) = hover.filter(|a| glow.iter().all(|g| g.0 != *a)) {
        glow.push((action, Tween::at(0.0), Tween::at(0.0)));
    }
    for (action, light, press) in glow {
        let here = hover == Some(*action);
        light.go(here as u8 as f32, if here { HOVER_MS } else { LEAVE_MS });
        press.go((here && pressed) as u8 as f32, if pressed { HOVER_MS } else { LEAVE_MS });
    }
}

fn lights(glow: &[(Action, Tween, Tween)]) -> Vec<ui::Glow> {
    let now = |(action, hover, press): &(Action, Tween, Tween)| ui::Glow {
        action: *action,
        hover: hover.value(),
        press: press.value(),
    };
    glow.iter().map(now).collect()
}

/// The window with the picture. The mouse goes through it, to the window under it.
fn layer(parent: HWND, (w, h): (i32, i32)) -> Option<HWND> {
    let (class, style, through) = (w!("STATIC"), WS_CHILD | WS_VISIBLE, WS_EX_LAYERED | WS_EX_TRANSPARENT);
    unsafe { CreateWindowExW(through, class, None, style, 0, 0, w, h, Some(parent), None, None, None) }.ok()
}

unsafe extern "system" fn hub_proc(window: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    with(|app| match msg {
        WM_NEWS => app.receive(),
        WM_KEYS => {
            if let Some(press) = Press::unpack(wparam.0) {
                app.pressed(press, VIRTUAL_KEY(lparam.0 as u16));
            }
        }
        WM_OPEN => app.show(Page::Main),
        WM_LAYOUT => app.layout_changed(),
        WM_FRONT => {
            if app.strip.loose() {
                app.close_strip();
            }
        }
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            app.close();
            app.close_strip();
            app.look_around_soon();
            app.screens_changed();
        }
        WM_TIMER => match wparam.0 {
            TIMER_PEEK => app.peek_over(),
            TIMER_AROUND => {
                app.settling = false;
                app.look_around();
            }
            TIMER_SECOND => app.stale = true,
            TIMER_SCHEDULE => app.tick(),
            TIMER_LOOK => app.look_for_screens(),
            TIMER_LOUPE => app.look_closer(),
            TIMER_REPEAT => app.press_again(),
            TIMER_UPDATE => app.try_restart(),
            TIMER_STRIP => app.strip_timer(),
            _ => {}
        },
        WM_DEVICECHANGE => {
            if radio_event(wparam, lparam).is_some() {
                app.from.radios.send(bluetooth::Command::Look);
            }
        }
        WM_ENDSESSION if wparam.0 != 0 => app.remember(),
        WM_TIMECHANGE => app.tick(),
        WM_POWERBROADCAST => app.power(wparam.0 as u32, lparam),
        WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => app.theme_changed(),
        _ if msg == app.taskbar_created => app.look_around(),
        _ => {}
    });
    unsafe { DefWindowProcW(window, msg, wparam, lparam) }
}

fn track_leave(window: HWND) {
    let mut track = TRACKMOUSEEVENT {
        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
        dwFlags: TME_LEAVE,
        hwndTrack: window,
        dwHoverTime: 0,
    };
    let _ = unsafe { TrackMouseEvent(&mut track) };
}

/// Whether a point is inside or not farther than `margin` from it.
fn around(r: RECT, at: POINT, margin: i32) -> bool {
    let empty = r.left >= r.right || r.top >= r.bottom;
    let within = |from: i32, to: i32, v: i32| (from - margin..to + margin).contains(&v);
    !empty && within(r.left, r.right, at.x) && within(r.top, r.bottom, at.y)
}

/// How far the wheel has turned.
fn wheel_delta(wparam: WPARAM) -> i32 {
    (wparam.0 >> 16) as i16 as i32
}

unsafe extern "system" fn flyout_proc(window: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match msg {
        WM_ERASEBKGND => return LRESULT(1),
        // Only the compositor needs the frame: it takes no space and can't be dragged.
        WM_NCCALCSIZE => return LRESULT(0),
        WM_NCHITTEST => return LRESULT(HTCLIENT as isize),
        // The old frame would be drawn into the window and shine through: a stripe for every step it grows.
        WM_NCPAINT => return LRESULT(0),
        // A click raises the window over the taskbar, and its shadow falls on the icons there.
        WM_WINDOWPOSCHANGING => {
            if let Some(pos) = unsafe { (lparam.0 as *mut WINDOWPOS).as_mut() } {
                pos.hwndInsertAfter = HWND(BAR.load(Ordering::Relaxed) as _);
            }
        }
        // Windows turns the blur off for inactive windows, and the wheel opens this one without focus.
        // -1 is there for the same frame.
        WM_NCACTIVATE => return unsafe { DefWindowProcW(window, msg, WPARAM(1), LPARAM(-1)) },
        WM_ACTIVATE if wparam.0 as u32 & 0xFFFF == WA_INACTIVE => {
            with(App::close);
        }
        WM_MOUSEMOVE => {
            with(|app| {
                track_leave(window);
                let point = app.point(lparam);
                app.drag(point, false);
                let hover = app.hit(point).filter(|h| app.captured.is_none_or(|c| c == *h));
                // What is held stays under the mouse, wherever it goes.
                let slides = |a: &Action| a.slides() || matches!(a, Action::Edit(_) | Action::Point(_));
                app.hover(app.captured.filter(slides).or(hover), app.captured.is_some());
            });
        }
        WM_MOUSELEAVE => {
            with(|app| {
                app.hover(None, false);
                app.keep_peek();
            });
        }
        WM_LBUTTONDOWN => {
            with(|app| {
                unsafe { SetCapture(window) };
                app.press(app.point(lparam));
            });
        }
        WM_LBUTTONUP => {
            with(|app| app.release(app.point(lparam)));
            // Only now: it sends WM_CAPTURECHANGED, and that one forgets what was held.
            let _ = unsafe { ReleaseCapture() };
        }
        // Another window has taken the mouse away, and the button will go up there.
        WM_CAPTURECHANGED => {
            with(|app| {
                if app.forget().is_some() {
                    (app.carried, app.seeking) = (None, None);
                    app.keep_peek();
                }
            });
        }
        WM_RBUTTONUP => {
            with(|app| {
                if let Some(Action::Point(i)) = app.hit(app.point(lparam)).filter(|_| app.captured.is_none()) {
                    app.remove_point(i);
                }
            });
        }
        WM_MOUSEWHEEL => {
            // These coordinates are of the screen.
            let mut point = POINT { x: lparam.0 as i16 as i32, y: (lparam.0 >> 16) as i16 as i32 };
            let _ = unsafe { ScreenToClient(window, &mut point) };
            with(|app| {
                let scale = app.home.map_or(1.0, |b| b.scale);
                app.wheel_on_flyout((point.x as f32 / scale, point.y as f32 / scale), wheel_delta(wparam));
            });
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            with(|app| app.key(VIRTUAL_KEY(wparam.0 as u16)));
        }
        _ => {}
    }
    unsafe { DefWindowProcW(window, msg, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_is_near() {
        let r = RECT { left: 100, top: 100, right: 200, bottom: 150 };
        let at = |x, y, margin| around(r, POINT { x, y }, margin);
        assert!(at(100, 100, 0) && at(80, 160, 32));
        assert!(!at(200, 100, 0) && !at(60, 120, 32) && !at(150, 200, 32));
        assert!(!around(RECT::default(), POINT::default(), 32));
    }
}
