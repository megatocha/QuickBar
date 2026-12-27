//! Settings, in `%APPDATA%\QuickBar\QuickBar.ini`.

use crate::lang::Lang;
use std::fmt::Write;
use std::path::{Path, PathBuf};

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
}

impl Kind {
    pub const ALL: [Self; 8] = [
        Self::Quiet,
        Self::Night,
        Self::Microphone,
        Self::Capture,
        Self::Dark,
        Self::Awake,
        Self::Project,
        Self::Screen,
    ];
    const KEYS: [&str; 8] = ["quiet", "night", "microphone", "capture", "dark", "awake", "project", "screen"];

    fn find(key: &str) -> Option<Self> {
        Self::KEYS.iter().position(|k| *k == key).map(|i| Self::ALL[i])
    }
}

/// How much one notch of the wheel changes the volume.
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
    /// What opens the window.
    pub keys: bool,
    pub tray: bool,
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
            keys: true,
            tray: true,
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

    fn serialize(&self) -> String {
        let mut out = String::from("[settings]\n");
        let mut line = |key: &str, value: &str| writeln!(out, "{key}={value}").unwrap();
        let yes = |on: bool| if on { "yes" } else { "no" };
        let buttons: Vec<_> = self.buttons.iter().map(|k| Kind::KEYS[*k as usize]).collect();
        line("language", self.language.map_or("system", |l| l.tag));
        line("buttons", &buttons.join(","));
        line("captions", yes(self.captions));
        line("player", yes(self.player));
        line("microphone", yes(self.microphone));
        line("accent", yes(self.accent));
        line("step", &self.step.to_string());
        line("win_a", yes(self.keys));
        line("tray", yes(self.tray));
        out
    }

    fn parse(text: &str) -> Self {
        let mut s = Self::default();
        for (key, value) in text.lines().filter_map(|line| line.trim().split_once('=')) {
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
                "win_a" => s.keys = yes(s.keys),
                "tray" => s.tray = yes(s.tray),
                _ => {}
            }
        }
        s
    }
}

pub struct Store {
    pub settings: Settings,
    path: PathBuf,
}

impl Store {
    pub fn open() -> Self {
        let home = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_default();
        Self::at(home.join("QuickBar").join("QuickBar.ini"))
    }

    pub fn at(path: PathBuf) -> Self {
        Self { settings: Settings::parse(&std::fs::read_to_string(&path).unwrap_or_default()), path }
    }

    /// Through a file next to it: a power cut in the middle leaves the old one whole.
    pub fn save(&self) -> bool {
        let new = self.path.with_extension("new");
        let folder = self.path.parent().unwrap_or(Path::new("."));
        std::fs::create_dir_all(folder).is_ok()
            && std::fs::write(&new, self.settings.serialize()).is_ok()
            && std::fs::rename(&new, &self.path).is_ok()
    }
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
            keys: false,
            tray: false,
        };
        assert!(store.save());
        let again = Store::at(path.clone());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
        assert_eq!(again.settings, store.settings);
    }

    #[test]
    fn garbage_falls_back_to_defaults() {
        let s = Settings::parse("junk\n[settings]\nstep=7\nplayer=?\nlanguage=xx\nbuttons=night,?,night\n");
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
