//! Interface texts, one file per language.
//!
//! To add a language, copy `en.rs`, translate it and list the module in `ALL` below. The compiler will not let
//! you miss a line, and `cargo test` checks the placeholders and that every text fits.

mod en;
mod ru;
mod uk;

pub use barkit::lang::fill;
use std::ops::Deref;

/// Order of the list in the settings: English first, then by native name.
static ALL: [&Text; 3] = [&en::TEXT, &ru::TEXT, &uk::TEXT];

/// One of the languages in `ALL`. Derefs to its texts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Lang(usize);

impl Lang {
    pub const ENGLISH: Self = Self(0);

    pub fn all() -> impl Iterator<Item = Self> {
        (0..ALL.len()).map(Self)
    }

    /// Finds a language by its tag: `ru` and `ru-UA` are both Russian.
    pub fn find(tag: &str) -> Option<Self> {
        barkit::lang::find(&ALL.map(|text| text.tag), tag).map(Self)
    }

    /// The first language from the Windows list that the program speaks.
    pub fn system() -> Self {
        barkit::lang::preferred(&ALL.map(|text| text.tag)).map_or(Self::ENGLISH, Self)
    }
}

impl Deref for Lang {
    type Target = Text;

    fn deref(&self) -> &Text {
        ALL[self.0]
    }
}

type Line = &'static str;

macro_rules! texts {
    ($($(#[$doc:meta])* $field:ident,)*) => {
        pub struct Text {
            /// BCP 47 tag.
            pub tag: Line,
            /// The language in its own words.
            pub name: Line,
            $($(#[$doc])* pub $field: Line,)*
        }

        #[cfg(test)]
        impl Text {
            fn lines(&self) -> Vec<(&'static str, Line)> {
                vec![$((stringify!($field), self.$field),)*]
            }
        }
    };
}

texts! {
    /// {n} is a number from 0 to 100.
    percent,
    /// What a screen reader calls the window and the area on the taskbar.
    title,
    internet,
    not_connected,
    /// Connected to a network without the internet.
    no_internet,
    wifi_off,
    bluetooth,
    /// Bluetooth is on and nothing is connected.
    on,
    off,
    no_adapter,
    connected,
    /// {percent} is the charge.
    connected_battery,
    /// Also while disconnecting.
    connecting,
    no_devices,
    add_device,
    /// The names under the round buttons, they have to be short.
    quiet,
    night,
    microphone,
    /// Selects a part of the screen.
    capture,
    dark,
    /// The computer does not go to sleep.
    awake,
    project,
    /// Turns the monitors off.
    screen,
    /// Windows saves energy.
    saver,
    airplane,
    hotspot,
    sound,
    output,
    input,
    programs,
    system_sounds,
    no_output,
    /// Opens the settings of Windows.
    sound_settings,
    brightness,
    /// The name of the screen of a laptop.
    built_in,
    /// Instead of the level: the monitor doesn't answer to DDC/CI.
    silent,
    no_monitors,
    /// Also the name of a round button.
    schedule,
    /// Beside the word "Schedule".
    schedule_on,
    schedule_off,
    /// On the slider while the schedule is in charge.
    by_schedule,
    /// Somebody has moved the slider: {time} is when the schedule takes over again.
    by_hand_until,
    /// How to edit the chart.
    chart_hint,
    /// A point of the chart: {time} and {percent}.
    chart_point,
    light_slider,
    /// One slider moves all monitors.
    together,
    /// The brightness stands on the taskbar in place of an icon of Windows.
    sun,
    settings,
    /// The sections of the settings. Under each name stands what is inside, `_about`.
    window,
    window_about,
    sliders,
    sliders_about,
    brightness_about,
    typing_about,
    system,
    system_about,
    buttons,
    buttons_hint,
    buttons_more,
    captions,
    /// Also the title of its page.
    player,
    /// {app} is the program that plays.
    open_program,
    /// Other programs that have something to play.
    other_players,
    microphone_slider,
    slider_color,
    neutral,
    accent,
    fine,
    wheel_step,
    keys,
    tray,
    /// The languages of the keyboard, not the one of the program.
    typing,
    /// What a short press of the keys does, and what to do for the other languages.
    typing_press,
    typing_hold,
    win_space,
    /// Caps Lock itself works with Shift then.
    caps_hint,
    /// The three letters of the language on the taskbar.
    badge,
    /// Opens the settings of Windows.
    windows_languages,
    autostart,
    auto_update,
    language,
    same_as_windows,
    quit,
    needs_windows_11,
    /// {windows} is the version that is installed.
    needs_windows_11_text,
    failed,
    failed_text,
}

impl Text {
    pub fn percentage(&self, level: f32) -> String {
        fill(self.percent, [("n", &format!("{}", level.round() as u32))])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_has_the_same_places() {
        let places = |text: &str| {
            let mut found: Vec<String> =
                text.split('{').skip(1).map(|part| part.split('}').next().unwrap().to_owned()).collect();
            found.sort();
            found
        };
        for lang in Lang::all() {
            for ((field, english), (_, text)) in Lang::ENGLISH.lines().into_iter().zip(lang.lines()) {
                assert_eq!(places(english), places(text), "{}: {field}", lang.tag);
                assert!(!text.is_empty() && text.trim() == text, "{}: {field}", lang.tag);
            }
        }
    }

    #[test]
    fn finds_by_tag() {
        assert_eq!(Lang::find("uk-UA").unwrap().tag, "uk");
        assert_eq!(Lang::find("system"), None);
        assert_eq!(fill("{a} and {b}", [("a", "1"), ("b", "2")]), "1 and 2");
    }
}
