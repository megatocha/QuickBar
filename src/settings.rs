//! Settings and the last brightness of every monitor, in `%APPDATA%\QuickBar\QuickBar.ini`.

use crate::lang::Lang;
use crate::schedule::Curve;
use barkit::files;
use std::fmt::Write;
use std::path::PathBuf;

/// The round buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Quiet,
    Night,
    Microphone,
    Capture,
    Dark,
    Awake,
    Project,
    Screen,
    /// The schedule of the brightness.
    Schedule,
}

impl Kind {
    pub const ALL: [Self; 9] = [
        Self::Quiet,
        Self::Night,
        Self::Microphone,
        Self::Capture,
        Self::Dark,
        Self::Awake,
        Self::Project,
        Self::Screen,
        Self::Schedule,
    ];
    const KEYS: [&str; 9] =
        ["quiet", "night", "microphone", "capture", "dark", "awake", "project", "screen", "schedule"];

    fn find(key: &str) -> Option<Self> {
        Self::KEYS.iter().position(|k| *k == key).map(|i| Self::ALL[i])
    }
}

/// How much one notch of the wheel changes.
pub const STEPS: [u32; 4] = [1, 2, 5, 10];

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// None follows Windows.
    pub language: Option<Lang>,
    /// The chosen round buttons, in the order they stand.
    pub buttons: Vec<Kind>,
    /// Names under the round buttons.
    pub captions: bool,
    pub player: bool,
    /// The slider of the microphone.
    pub microphone: bool,
    /// Sliders in the accent color of Windows and not in the color of the text.
    pub accent: bool,
    pub step: u32,
    /// Buttons for one percent beside every slider.
    pub fine: bool,
    /// What opens the window.
    pub keys: bool,
    pub tray: bool,
    /// What changes the language of the keyboard: Win+Space, the other keys of Windows for it and Caps Lock.
    pub space: bool,
    pub pair: bool,
    pub caps: bool,
    /// The letters of the language at the clock open our list.
    pub badge: bool,
    /// Newer versions install themselves.
    pub update: bool,
    /// Sliders of the brightness in the window.
    pub light: bool,
    /// The brightness in place of the network icon.
    pub sun: bool,
    /// One slider moves all monitors.
    pub together: bool,
    pub scheduled: bool,
    pub curve: Curve,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: None,
            buttons: Kind::ALL[..4].to_vec(),
            captions: true,
            player: true,
            microphone: false,
            accent: false,
            step: 5,
            fine: false,
            keys: true,
            tray: true,
            space: true,
            pair: true,
            caps: false,
            badge: true,
            update: true,
            light: true,
            sun: true,
            together: false,
            scheduled: false,
            curve: Curve::default(),
        }
    }
}

impl Settings {
    pub fn lang(&self) -> Lang {
        self.language.unwrap_or_else(Lang::system)
    }

    /// The next larger or smaller step of the wheel.
    pub fn change_step(&mut self, larger: bool) {
        let at = STEPS.iter().position(|s| *s >= self.step).unwrap_or(STEPS.len() - 1);
        self.step = STEPS[if larger { (at + 1).min(STEPS.len() - 1) } else { at.saturating_sub(1) }];
    }

    /// Puts a button into the window or takes it out.
    pub fn switch(&mut self, kind: Kind) {
        match self.buttons.iter().position(|k| *k == kind) {
            Some(i) => drop(self.buttons.remove(i)),
            None => self.buttons.push(kind),
        }
    }

    /// Moves a button to another place. The rest make room for it.
    pub fn carry(&mut self, kind: Kind, to: usize) {
        if let Some(from) = self.buttons.iter().position(|k| *k == kind) {
            self.buttons.remove(from);
            self.buttons.insert(to.min(self.buttons.len()), kind);
        }
    }
}

/// A monitor that has been connected at least once.
#[derive(Clone, Debug, PartialEq)]
struct Memory {
    id: String,
    /// Only for those who open the file.
    name: String,
    level: u32,
}

pub struct Store {
    pub settings: Settings,
    /// The languages of the keyboard that were used the last, so that a restart is not noticed.
    pub layouts: Vec<isize>,
    monitors: Vec<Memory>,
    path: PathBuf,
}

impl Store {
    pub fn open() -> Self {
        Self::at(files::home("QuickBar").join("QuickBar.ini"))
    }

    pub fn at(path: PathBuf) -> Self {
        let (settings, layouts, monitors) = parse(&std::fs::read_to_string(&path).unwrap_or_default());
        Self { settings, layouts, monitors, path }
    }

    pub fn level(&self, id: &str) -> Option<u32> {
        self.monitors.iter().find(|m| m.id == id).map(|m| m.level)
    }

    /// Remembers the brightness of a monitor.
    pub fn remember(&mut self, id: &str, name: &str, level: u32) {
        let new = Memory { id: id.into(), name: name.into(), level };
        match self.monitors.iter_mut().find(|m| m.id == id) {
            Some(memory) => *memory = new,
            None => self.monitors.push(new),
        }
    }

    pub fn save(&self) -> bool {
        files::write(&self.path, &self.serialize())
    }

    fn serialize(&self) -> String {
        let s = &self.settings;
        let mut out = String::from("[settings]\n");
        let mut line = |key: &str, value: &str| writeln!(out, "{key}={value}").unwrap();
        let yes = |on: bool| if on { "yes" } else { "no" };
        let buttons: Vec<_> = s.buttons.iter().map(|k| Kind::KEYS[*k as usize]).collect();
        line("language", s.language.map_or("system", |l| l.tag));
        line("buttons", &buttons.join(","));
        line("captions", yes(s.captions));
        line("player", yes(s.player));
        line("microphone", yes(s.microphone));
        line("accent", yes(s.accent));
        line("step", &s.step.to_string());
        line("fine", yes(s.fine));
        line("win_a", yes(s.keys));
        line("tray", yes(s.tray));
        line("win_space", yes(s.space));
        line("alt_shift", yes(s.pair));
        line("caps_lock", yes(s.caps));
        line("language_icon", yes(s.badge));
        line("update", yes(s.update));
        line("brightness", yes(s.light));
        line("sun", yes(s.sun));
        line("together", yes(s.together));
        line("scheduled", yes(s.scheduled));
        line("curve", &s.curve.to_string());
        let layouts: Vec<_> = self.layouts.iter().map(|handle| format!("{:08x}", *handle as u32)).collect();
        line("last_layouts", &layouts.join(","));
        for m in &self.monitors {
            write!(out, "\n[{}]\nname={}\nlevel={}\n", m.id, m.name, m.level).unwrap();
        }
        out
    }
}

fn parse(text: &str) -> (Settings, Vec<isize>, Vec<Memory>) {
    let mut s = Settings::default();
    let mut layouts = Vec::new();
    let mut monitors: Vec<Memory> = Vec::new();
    let mut section = "";
    for line in text.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = name;
            if section != "settings" {
                monitors.push(Memory { id: name.into(), name: String::new(), level: 0 });
            }
            continue;
        }
        let Some((key, value)) = line.split_once('=') else { continue };
        if section != "settings" {
            let Some(monitor) = monitors.last_mut() else { continue };
            match key {
                "name" => monitor.name = value.into(),
                "level" => monitor.level = value.parse().unwrap_or(0).min(100),
                _ => {}
            }
            continue;
        }
        let yes = |now: bool| match value {
            "yes" => true,
            "no" => false,
            _ => now,
        };
        match key {
            "language" => s.language = Lang::find(value),
            "buttons" => {
                s.buttons.clear();
                for kind in value.split(',').filter_map(Kind::find) {
                    if !s.buttons.contains(&kind) {
                        s.buttons.push(kind);
                    }
                }
            }
            "captions" => s.captions = yes(s.captions),
            "player" => s.player = yes(s.player),
            "microphone" => s.microphone = yes(s.microphone),
            "accent" => s.accent = yes(s.accent),
            "step" => s.step = value.parse().ok().filter(|v| STEPS.contains(v)).unwrap_or(s.step),
            "fine" => s.fine = yes(s.fine),
            "win_a" => s.keys = yes(s.keys),
            "tray" => s.tray = yes(s.tray),
            "win_space" => s.space = yes(s.space),
            "alt_shift" => s.pair = yes(s.pair),
            "caps_lock" => s.caps = yes(s.caps),
            "language_icon" => s.badge = yes(s.badge),
            // Windows keeps only 32 bits of such a handle, with the sign.
            "last_layouts" => {
                let handle = |part| u32::from_str_radix(part, 16).ok().map(|n| n as i32 as isize);
                layouts = value.split(',').filter_map(handle).collect();
            }
            "update" => s.update = yes(s.update),
            "brightness" => s.light = yes(s.light),
            "sun" => s.sun = yes(s.sun),
            "together" => s.together = yes(s.together),
            "scheduled" => s.scheduled = yes(s.scheduled),
            "curve" => s.curve = Curve::parse(value).unwrap_or(s.curve),
            _ => {}
        }
    }
    // A monitor without its level tells nothing.
    monitors.retain(|m| !m.id.is_empty() && (m.level > 0 || !m.name.is_empty()));
    (s, layouts, monitors)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_round_trip() {
        let path = std::env::temp_dir().join(format!("quickbar-{}", std::process::id())).join("test.ini");
        let mut store = Store::at(path.clone());
        assert_eq!(store.settings, Settings::default());
        store.settings = Settings {
            language: Lang::find("uk"),
            buttons: vec![Kind::Screen, Kind::Quiet],
            captions: false,
            player: false,
            microphone: true,
            accent: true,
            step: 2,
            fine: true,
            keys: false,
            tray: false,
            space: false,
            pair: false,
            caps: true,
            badge: false,
            update: false,
            light: false,
            sun: false,
            together: true,
            scheduled: true,
            curve: Curve::parse("60:10,600:90").unwrap(),
        };
        store.remember("ABC1234#5&1&0&UID1", "Монитор = 1", 40);
        store.remember("ABC1234#5&1&0&UID1", "Монитор = 1", 0);
        store.layouts = vec![0x0419_0419, 0xF0A8_0422_u32 as i32 as isize];
        assert!(store.save());
        let again = Store::at(path.clone());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
        assert_eq!(again.settings, store.settings);
        assert_eq!(again.monitors, store.monitors);
        assert_eq!(again.layouts, store.layouts);
        assert_eq!(again.level("ABC1234#5&1&0&UID1"), Some(0));
    }

    #[test]
    fn garbage_falls_back_to_defaults() {
        let text = "junk\n[settings]\nstep=7\nplayer=?\nlanguage=xx\nbuttons=night,?,night\nsun=?\ncurve=,,\nlast_layouts=?,4090409\n";
        let (s, layouts, monitors) = parse(&format!("{text}[]\n[A]\nlevel=900\n"));
        assert_eq!(layouts, [0x0409_0409]);
        assert_eq!(monitors, [Memory { id: "A".into(), name: "".into(), level: 100 }]);
        assert_eq!(s, Settings { buttons: vec![Kind::Night], ..Settings::default() });
    }

    #[test]
    fn buttons_change_places() {
        let mut s = Settings::default();
        s.carry(Kind::Quiet, 2);
        assert_eq!(s.buttons, [Kind::Night, Kind::Microphone, Kind::Quiet, Kind::Capture]);
        s.carry(Kind::Capture, 9);
        s.switch(Kind::Night);
        s.switch(Kind::Dark);
        assert_eq!(s.buttons, [Kind::Microphone, Kind::Quiet, Kind::Capture, Kind::Dark]);
        // It is not in the window, so there is nothing to move.
        s.carry(Kind::Screen, 0);
        assert_eq!(s.buttons.len(), 4);
    }
}
