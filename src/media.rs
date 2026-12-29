//! What plays now, whoever plays it: Windows knows it from the players themselves. A thread of its own.

use crate::audio::{self, file_name};
use barkit::gfx::{Color, Image};
use std::collections::BTreeMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::GlobalSystemMediaTransportControlsSession as Session;
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status;
use windows::Media::{MediaPlaybackAutoRepeatMode as RepeatMode, MediaPlaybackType};
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::core::Result;

/// Windows counts time in pieces of 100 nanoseconds.
const TICKS: f64 = 10_000_000.0;
/// From 1601, where Windows starts to count, to 1970.
const EPOCH: f64 = 11_644_473_600.0;
/// Nobody makes a cover this large, and garbage must not take all the memory.
const LARGEST: u64 = 20 * 1024 * 1024;
/// The widest cover, the one of a video.
const WIDEST: f32 = 16.0 / 9.0;
/// The speeds a button goes through.
const SPEEDS: [f64; 6] = [0.75, 1.0, 1.25, 1.5, 1.75, 2.0];

/// How many pixels everything takes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sizes {
    /// The side of the cover in the window and the height of the one on the page of the player.
    pub small: u32,
    pub large: u32,
    /// The width and the height of the blurred one.
    pub back: (u32, u32),
    /// An icon of a program.
    pub icon: i32,
}

/// The cover, ready to be drawn.
#[derive(Debug, PartialEq)]
pub struct Cover {
    pub small: Image,
    /// It may be wider than a square.
    pub large: Image,
    /// Blurred and dark enough for white letters.
    pub back: Image,
    /// Its color, even darker.
    pub shade: Color,
}

impl Cover {
    pub fn new(small: Image, large: Image, back: (u32, u32)) -> Self {
        let back = blurred(&small, back);
        let sum = small.pixels.iter().fold([0.0f32; 3], |sum, p| std::array::from_fn(|i| sum[i] + p[i] as f32));
        let [b, g, r] = sum.map(|v| v / 255.0 / small.pixels.len().max(1) as f32);
        let [r, g, b] = dimmed([r, g, b]).map(|v| v * 0.5);
        Self { small, large, back, shade: Color(r, g, b, 1.0) }
    }
}

/// A program that has something to play.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Program {
    /// What Windows calls it: an identifier of an app or the name of an exe.
    pub id: String,
    pub name: String,
    pub icon: Option<Image>,
    /// It is in the Start menu, and can be opened from there.
    pub listed: bool,
}

impl Program {
    /// Whether this program is the one that makes the sound. The players and the mixer of Windows call the same
    /// program by different names.
    pub fn plays(&self, app: &audio::App) -> bool {
        if app.path.is_empty() || self.id.is_empty() {
            return false;
        }
        let id = self.id.to_lowercase();
        let exe = file_name(&app.path).to_lowercase();
        let family = id.split('!').next().unwrap_or_default();
        // Web apps are called "Chrome._crx_" and so on.
        let first = id.split('.').next().unwrap_or_default();
        family_of(&app.path).is_some_and(|f| f == family) || first == exe || self.name == app.name
    }
}

/// The folder of an app from the store is called name_version_processor__publisher, and its family name_publisher.
fn family_of(path: &str) -> Option<String> {
    let path = path.to_lowercase();
    let folder = path.split_once(r"\windowsapps\")?.1.split('\\').next()?;
    let (name, publisher) = (folder.split('_').next()?, folder.rsplit('_').next()?);
    Some(format!("{name}_{publisher}"))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Repeat {
    Off,
    All,
    One,
}

impl Repeat {
    pub fn next(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Track {
    pub program: Arc<Program>,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Which one it is on the album, and how many there are.
    pub number: Option<(u32, u32)>,
    pub genre: String,
    pub video: bool,
    pub cover: Option<Arc<Cover>>,
    pub playing: bool,
    pub previous: bool,
    pub next: bool,
    /// Nothing when the player can't do it or doesn't tell whether it is on.
    pub shuffle: Option<bool>,
    pub repeat: Option<Repeat>,
    pub speed: Option<f64>,
    /// The speed can be changed.
    pub paced: bool,
    /// Seconds. No length: a stream, or the player doesn't tell.
    pub length: Option<f64>,
    pub seekable: bool,
    /// Where it was and when that was.
    pub position: f64,
    pub at: Option<Instant>,
    /// What the other programs have to play.
    pub others: Vec<Other>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Other {
    pub program: Arc<Program>,
    pub title: String,
    pub artist: String,
    pub playing: bool,
}

impl Track {
    pub fn position(&self) -> f64 {
        let gone = self.at.filter(|_| self.playing).map_or(0.0, |at| at.elapsed().as_secs_f64());
        (self.position + gone * self.speed.unwrap_or(1.0)).clamp(0.0, self.length.unwrap_or(f64::MAX))
    }

    /// The position can be changed: without a length nobody knows where to.
    pub fn moves(&self) -> bool {
        self.seekable && self.length.is_some()
    }
}

/// The next speed, after the last one comes the first.
pub fn faster(speed: f64) -> f64 {
    SPEEDS.into_iter().find(|s| *s > speed + 0.01).unwrap_or(SPEEDS[0])
}

#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    Watch(bool),
    Sizes(Sizes),
    PlayPause,
    Previous,
    Next,
    /// Seconds from the beginning.
    Seek(f64),
    Shuffle(bool),
    Repeat(Repeat),
    Speed(f64),
    /// Shows another program, by its identifier.
    Choose(String),
    /// Plays or pauses another program, the window stays with this one.
    Toggle(String),
    /// Something has changed: the programs, the track, only the position, or another program.
    Players,
    Track,
    Progress,
    Others,
}

pub struct Media {
    commands: Sender<Command>,
    tracks: Receiver<Option<Track>>,
}

impl Media {
    pub fn new(notify: impl Fn() + Send + 'static) -> Self {
        let (commands, asked) = channel();
        let (answer, tracks) = channel();
        let own = commands.clone();
        let thread = std::thread::Builder::new().name("media".into()).stack_size(512 * 1024);
        let _ = thread.spawn(move || {
            let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            let _ = serve(own, &asked, |track| {
                let sent = answer.send(track).is_ok();
                notify();
                sent
            });
        });
        Self { commands, tracks }
    }

    pub fn send(&self, command: Command) {
        let _ = self.commands.send(command);
    }

    /// The newest answer, if there is one. Inside is nothing when nothing plays.
    pub fn news(&self) -> Option<Option<Track>> {
        self.tracks.try_iter().last()
    }
}

/// A program we listen to, until it is dropped.
struct Player {
    session: Session,
    id: String,
    tokens: [i64; 2],
    progress: Option<i64>,
}

impl Player {
    /// Only the `main` one is in the window, the rest are a list on the page of the player.
    fn new(session: Session, own: &Sender<Command>, open: &Arc<AtomicBool>, main: bool) -> Result<Self> {
        let id = id_of(&session);
        // A closed window doesn't care about the others. Some players also tell about every second that has passed.
        let tell = |command: Command, always: bool| {
            let (own, open) = (own.clone(), open.clone());
            move || {
                if always || open.load(Ordering::Relaxed) {
                    let _ = own.send(command.clone());
                }
            }
        };
        let of = |command| if main { command } else { Command::Others };
        let (track, playback) = (tell(of(Command::Track), main), tell(of(Command::Progress), main));
        let tokens = [
            session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                track();
                Ok(())
            }))?,
            session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                playback();
                Ok(())
            }))?,
        ];
        let progress = tell(Command::Progress, false);
        let progress = main.then(|| {
            session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                progress();
                Ok(())
            }))
        });
        Ok(Self { session, id, tokens, progress: progress.transpose()? })
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.tokens[0]);
        let _ = self.session.RemovePlaybackInfoChanged(self.tokens[1]);
        if let Some(token) = self.progress {
            let _ = self.session.RemoveTimelinePropertiesChanged(token);
        }
    }
}

fn id_of(session: &Session) -> String {
    session.SourceAppUserModelId().map(|id| id.to_string_lossy()).unwrap_or_default()
}

/// Names and icons of the programs: Windows takes its time to find them.
#[derive(Default)]
struct Programs {
    known: BTreeMap<String, Arc<Program>>,
    icon: i32,
}

impl Programs {
    fn find(&mut self, id: &str) -> Arc<Program> {
        let size = self.icon;
        let look = || {
            let (name, icon, listed) = match crate::exe::listed(id, size) {
                Some((name, icon)) => (name, icon, true),
                // A program without an identifier is known by its exe, which the Start menu cannot open.
                None => match crate::exe::running(id) {
                    Some(path) => {
                        let (name, icon) = crate::exe::look(&path, size);
                        (name, icon, false)
                    }
                    None => (file_name(id), None, false),
                },
            };
            Arc::new(Program { id: id.to_owned(), name, icon, listed })
        };
        self.known.entry(id.to_owned()).or_insert_with(look).clone()
    }
}

fn serve(own: Sender<Command>, commands: &Receiver<Command>, tell: impl Fn(Option<Track>) -> bool) -> Result<()> {
    let manager = Manager::RequestAsync()?.join()?;
    let open = Arc::new(AtomicBool::new(false));
    let (sessions, current) = (own.clone(), own.clone());
    manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        let _ = sessions.send(Command::Players);
        Ok(())
    }))?;
    manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        let _ = current.send(Command::Players);
        Ok(())
    }))?;

    let mut player: Option<Player> = None;
    let mut rest: Vec<Player> = Vec::new();
    // The one that was chosen by hand stays until it closes.
    let mut chosen: Option<String> = None;
    let mut track: Option<Track> = None;
    let mut others: Vec<Other> = Vec::new();
    let mut programs = Programs::default();
    let mut sizes = Sizes::default();
    let _ = own.send(Command::Players);
    while let Ok(first) = commands.recv() {
        let mut all = vec![first];
        all.extend(commands.try_iter());
        let has = |what: &Command| all.contains(what);
        let mut pick_again = has(&Command::Players) || player.is_none();
        let mut whole = pick_again || has(&Command::Track);
        let mut list = pick_again || has(&Command::Others) || has(&Command::Watch(true));
        for command in &all {
            match command {
                Command::Watch(on) => open.store(*on, Ordering::Relaxed),
                Command::Sizes(new) => {
                    if std::mem::replace(&mut sizes, *new) != *new {
                        programs = Programs { icon: new.icon, ..Programs::default() };
                        (whole, list) = (true, true);
                    }
                }
                Command::Choose(id) => {
                    chosen = Some(id.clone());
                    (pick_again, whole, list) = (true, true, true);
                }
                Command::Toggle(id) => {
                    if let Some(other) = rest.iter().find(|p| p.id == *id) {
                        let _ = control(&other.session, &Command::PlayPause);
                    }
                }
                command => {
                    if let Some(player) = &player {
                        let _ = control(&player.session, command);
                    }
                }
            }
        }
        if pick_again {
            let session = pick(&manager, &mut chosen);
            if session.as_ref().map(id_of) != player.as_ref().map(|p| p.id.clone()) {
                player = session.and_then(|s| Player::new(s, &own, &open, true).ok());
                (track, whole) = (None, true);
            }
            rest = remaining(&manager, player.as_ref())
                .into_iter()
                .filter_map(|s| Player::new(s, &own, &open, false).ok())
                .collect();
        }
        if list {
            others = rest.iter().filter_map(|p| other(p, &mut programs).ok()).collect();
            // A player that has nothing to say is the same as none.
            others.retain(|o| !o.title.is_empty());
        }
        let now = player.as_ref().and_then(|p| read(p, track.as_ref(), whole, sizes, &mut programs).ok());
        track = now.map(|t| Track { others: others.clone(), ..t });
        if !tell(track.clone().filter(|t| !t.title.is_empty())) {
            break;
        }
    }
    Ok(())
}

fn sessions(manager: &Manager) -> Vec<Session> {
    manager.GetSessions().map(|all| all.into_iter().collect()).unwrap_or_default()
}

fn pick(manager: &Manager, chosen: &mut Option<String>) -> Option<Session> {
    if let Some(id) = chosen {
        if let Some(session) = sessions(manager).into_iter().find(|s| id_of(s) == *id) {
            return Some(session);
        }
        *chosen = None;
    }
    manager.GetCurrentSession().ok()
}

/// All but the chosen one, every program once.
fn remaining(manager: &Manager, player: Option<&Player>) -> Vec<Session> {
    let mut seen: Vec<String> = player.iter().map(|p| p.id.clone()).collect();
    let mut all = sessions(manager);
    all.retain(|s| {
        let id = id_of(s);
        let new = !seen.contains(&id);
        seen.push(id);
        new
    });
    all
}

fn control(session: &Session, command: &Command) -> Result<()> {
    match command {
        Command::PlayPause => drop(session.TryTogglePlayPauseAsync()?.join()),
        Command::Previous => drop(session.TrySkipPreviousAsync()?.join()),
        Command::Next => drop(session.TrySkipNextAsync()?.join()),
        Command::Seek(to) => drop(session.TryChangePlaybackPositionAsync((to * TICKS) as i64)?.join()),
        Command::Shuffle(on) => drop(session.TryChangeShuffleActiveAsync(*on)?.join()),
        Command::Repeat(repeat) => {
            let mode = match repeat {
                Repeat::Off => RepeatMode::None,
                Repeat::All => RepeatMode::List,
                Repeat::One => RepeatMode::Track,
            };
            drop(session.TryChangeAutoRepeatModeAsync(mode)?.join());
        }
        Command::Speed(speed) => drop(session.TryChangePlaybackRateAsync(*speed)?.join()),
        _ => {}
    }
    Ok(())
}

fn other(player: &Player, programs: &mut Programs) -> Result<Other> {
    let texts = player.session.TryGetMediaPropertiesAsync()?.join()?;
    Ok(Other {
        program: programs.find(&player.id),
        title: texts.Title()?.to_string_lossy().trim().to_owned(),
        artist: texts.Artist()?.to_string_lossy().trim().to_owned(),
        playing: player.session.GetPlaybackInfo()?.PlaybackStatus()? == Status::Playing,
    })
}

/// `whole` reads everything, otherwise the texts and the cover are taken from the `last` answer.
fn read(player: &Player, last: Option<&Track>, whole: bool, sizes: Sizes, programs: &mut Programs) -> Result<Track> {
    let session = &player.session;
    let mut track = last.cloned().unwrap_or_default();
    if whole {
        let texts = session.TryGetMediaPropertiesAsync()?.join()?;
        let line = |text: Result<windows::core::HSTRING>| -> String {
            text.map(|t| t.to_string_lossy().trim().to_owned()).unwrap_or_default()
        };
        track.program = programs.find(&player.id);
        track.title = line(texts.Title());
        // Some fill in only one of these.
        let artists = [texts.Artist(), texts.AlbumArtist(), texts.Subtitle()].map(line);
        track.artist = artists.into_iter().find(|a| !a.is_empty()).unwrap_or_default();
        track.album = line(texts.AlbumTitle());
        let (number, count) = (texts.TrackNumber().unwrap_or(0), texts.AlbumTrackCount().unwrap_or(0));
        track.number = (0 < number && number <= count).then_some((number as u32, count as u32));
        track.genre = line(texts.Genres().and_then(|all| all.GetAt(0)));
        track.cover =
            texts.Thumbnail().ok().filter(|_| sizes.small > 0).and_then(|t| cover(&t, sizes).ok()).map(Arc::new);
    }
    let playback = session.GetPlaybackInfo()?;
    track.playing = playback.PlaybackStatus()? == Status::Playing;
    track.video = playback.PlaybackType().and_then(|t| t.Value()).is_ok_and(|t| t == MediaPlaybackType::Video);
    let controls = playback.Controls()?;
    (track.previous, track.next) = (controls.IsPreviousEnabled()?, controls.IsNextEnabled()?);
    track.seekable = controls.IsPlaybackPositionEnabled().unwrap_or(false);
    // Many players say that they can and then do nothing. Those that really can also tell what is on now.
    let shuffle = playback.IsShuffleActive().and_then(|on| on.Value()).ok();
    track.shuffle = shuffle.filter(|_| controls.IsShuffleEnabled().unwrap_or(false));
    let repeat = playback.AutoRepeatMode().and_then(|mode| mode.Value()).ok();
    track.repeat = repeat.filter(|_| controls.IsRepeatEnabled().unwrap_or(false)).map(|mode| match mode {
        RepeatMode::List => Repeat::All,
        RepeatMode::Track => Repeat::One,
        _ => Repeat::Off,
    });
    // A paused one may tell zero.
    track.speed = playback.PlaybackRate().and_then(|r| r.Value()).ok().filter(|speed| *speed > 0.0);
    track.paced = controls.IsPlaybackRateEnabled().unwrap_or(false);
    let time = session.GetTimelineProperties()?;
    let length = (time.EndTime()?.duration - time.StartTime()?.duration) as f64 / TICKS;
    track.length = (length > 1.0).then_some(length);
    // The position is as old as the last message of the player.
    let told = time.LastUpdatedTime()?.universal_time as f64 / TICKS - EPOCH;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let gone = if track.playing && told > 0.0 { (now - told).max(0.0) * track.speed.unwrap_or(1.0) } else { 0.0 };
    track.position = time.Position()?.duration as f64 / TICKS + gone;
    track.at = Some(Instant::now());
    Ok(track)
}

fn cover(from: &IRandomAccessStreamReference, sizes: Sizes) -> Result<Cover> {
    let stream = from.OpenReadAsync()?.join()?;
    let length = stream.Size()?.min(LARGEST) as u32;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    let loaded = reader.LoadAsync(length)?.join()?;
    let mut data = vec![0u8; loaded as usize];
    reader.ReadBytes(&mut data)?;
    let [small, large] = decode(&data, sizes)?;
    Ok(Cover::new(small, large, sizes.back))
}

/// The cover in two sizes: a square from the middle, and the whole picture if it is not too wide or too tall.
fn decode(data: &[u8], sizes: Sizes) -> Result<[Image; 2]> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromMemory(data)?;
        let decoder = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let cut = |aspect: f32, height: u32| -> Result<Image> {
            let (wide, tall) = part((w, h), aspect);
            let piece = wic.CreateBitmapClipper()?;
            let (x, y) = ((w - wide) as i32 / 2, (h - tall) as i32 / 2);
            piece.Initialize(&frame, &WICRect { X: x, Y: y, Width: wide as i32, Height: tall as i32 })?;
            let width = (height as f32 * aspect).round() as u32;
            let scaled = wic.CreateBitmapScaler()?;
            scaled.Initialize(&piece, width, height, WICBitmapInterpolationModeHighQualityCubic)?;
            let plain = wic.CreateFormatConverter()?;
            let format = &GUID_WICPixelFormat32bppPBGRA;
            plain.Initialize(&scaled, format, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
            let mut pixels = vec![[0u8; 4]; (width * height) as usize];
            plain.CopyPixels(std::ptr::null(), width * 4, pixels.as_flattened_mut())?;
            Ok(Image { width: width as usize, height: height as usize, pixels })
        };
        let aspect = (w as f32 / h.max(1) as f32).clamp(1.0, WIDEST);
        Ok([cut(1.0, sizes.small)?, cut(aspect, sizes.large)?])
    }
}

/// The largest piece of a picture with these proportions.
fn part((w, h): (u32, u32), aspect: f32) -> (u32, u32) {
    let wide = ((h as f32 * aspect).round() as u32).clamp(1, w.max(1));
    let tall = ((w as f32 / aspect).round() as u32).clamp(1, h.max(1));
    (wide, tall)
}

/// How bright the blurred cover may be: on this white letters are read well, and gray ones too.
const BRIGHTEST: f32 = 0.36;

fn luma([r, g, b]: [f32; 3]) -> f32 {
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// A color for the background: a bit richer and never bright.
fn dimmed(color: [f32; 3]) -> [f32; 3] {
    let gray = luma(color);
    let rich = color.map(|v| (gray + (v - gray) * 1.2).clamp(0.0, 1.0));
    let light = luma(rich);
    let by = BRIGHTEST * (1.0 - (-light / BRIGHTEST).exp()) / light.max(0.001);
    rich.map(|v| v * by)
}

/// Blurs so much that only large spots are left. That is the same as to shrink a picture to a few pixels and
/// to stretch it smoothly, only many times cheaper.
fn blurred(image: &Image, (w, h): (u32, u32)) -> Image {
    const GRID: usize = 6;
    let (w, h) = (w as usize, h as usize);
    let mut spots = [[[0.0f32; 3]; GRID]; GRID];
    for (y, row) in spots.iter_mut().enumerate() {
        for (x, spot) in row.iter_mut().enumerate() {
            let range = |i: usize, all: usize| i * all / GRID..(i + 1) * all / GRID;
            let mut count = 0.0f32;
            for line in range(y, image.height) {
                for [b, g, r, _] in &image.pixels[line * image.width..][range(x, image.width)] {
                    for (sum, v) in spot.iter_mut().zip([*r, *g, *b]) {
                        *sum += v as f32 / 255.0;
                    }
                    count += 1.0;
                }
            }
            *spot = spot.map(|v| v / count.max(1.0));
        }
    }
    // Yellow turns into a dirty green in the dark, so every spot takes a half of the common color.
    let all = spots.as_flattened();
    let common: [f32; 3] = std::array::from_fn(|i| all.iter().map(|spot| spot[i]).sum::<f32>() / all.len() as f32);
    for spot in spots.as_flattened_mut() {
        *spot = dimmed(std::array::from_fn(|i| (spot[i] + common[i]) / 2.0));
    }
    // Which spots a pixel takes and how much of each: a cubic spline has no corners.
    let shares = |at: usize, all: usize| -> [(usize, f32); 4] {
        let place = (at as f32 + 0.5) / all as f32 * GRID as f32 - 0.5;
        let t = place - place.floor();
        let part = [(1.0 - t).powi(3), 3.0 * t.powi(3) - 6.0 * t * t + 4.0, 0.0, t.powi(3)];
        let part = [part[0], part[1], 6.0 - part[0] - part[1] - part[3], part[3]];
        std::array::from_fn(|i| {
            let spot = (place.floor() as isize + i as isize - 1).clamp(0, GRID as isize - 1);
            (spot as usize, part[i] / 6.0)
        })
    };
    let add = |all: [(usize, f32); 4], spot: &dyn Fn(usize) -> [f32; 3]| {
        all.into_iter().fold([0.0f32; 3], |sum, (i, share)| {
            let color = spot(i);
            std::array::from_fn(|c| sum[c] + color[c] * share)
        })
    };
    let across: Vec<_> = (0..w).map(|x| shares(x, w)).collect();
    let mut pixels = Vec::with_capacity(w * h);
    for y in 0..h {
        let down = shares(y, h);
        let line: [[f32; 3]; GRID] = std::array::from_fn(|x| add(down, &|y| spots[y][x]));
        for (x, all) in across.iter().enumerate() {
            let [r, g, b] = add(*all, &|x| line[x]);
            // Without a little noise a slow change of color turns into stripes.
            let noise = (52.982_918 * (0.067_110_56 * x as f32 + 0.005_837_15 * y as f32).fract()).fract();
            let byte = |v: f32| (v * 255.0 + noise) as u8;
            pixels.push([byte(b), byte(g), byte(r), 255]);
        }
    }
    Image { width: w, height: h, pixels }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn position_runs_only_while_it_plays() {
        let at = Instant::now().checked_sub(std::time::Duration::from_secs(5));
        let track = Track { position: 10.0, at, length: Some(12.0), playing: true, ..Default::default() };
        assert_eq!(track.position(), 12.0);
        assert!((Track { length: None, ..track.clone() }.position() - 15.0).abs() < 0.5);
        assert_eq!(Track { playing: false, ..track }.position(), 10.0);
    }

    #[test]
    fn position_runs_as_fast_as_it_plays() {
        let at = Instant::now().checked_sub(std::time::Duration::from_secs(4));
        let track = Track { at, playing: true, speed: Some(2.0), ..Default::default() };
        assert!((track.position() - 8.0).abs() < 0.5);
        assert_eq!([1.0, 1.1, 2.0].map(faster), [1.25, 1.25, 0.75]);
    }

    #[test]
    fn white_letters_are_read_on_any_cover() {
        let light = |v: u8| ((v as f32 / 255.0 + 0.055) / 1.055).powf(2.4);
        for color in [[255; 4], [128, 128, 128, 255], [0, 255, 255, 255], [60, 240, 90, 255], [255, 80, 20, 255]] {
            let image = Image { width: 12, height: 12, pixels: vec![color; 144] };
            let back = blurred(&image, (30, 20));
            assert_eq!((back.width, back.height, back.pixels.len()), (30, 20, 600));
            for [b, g, r, _] in back.pixels {
                let contrast = 1.05 / (luma([r, g, b].map(light)) + 0.05);
                assert!(contrast > 5.5, "{contrast} on {color:?}");
            }
        }
    }

    #[test]
    fn covers_are_cut_from_the_middle() {
        assert_eq!(part((300, 300), 1.0), (300, 300));
        assert_eq!(part((1280, 720), 1.0), (720, 720));
        assert_eq!(part((1280, 720), WIDEST), (1280, 720));
        assert_eq!(part((300, 600), 1.0), (300, 300));
    }

    #[test]
    fn a_player_is_found_in_the_mixer() {
        let plays = |id: &str, name: &str, path: &str, called: &str| {
            let app = audio::App { path: path.into(), name: called.into(), ..Default::default() };
            Program { id: id.into(), name: name.into(), ..Default::default() }.plays(&app)
        };
        let store = r"C:\Program Files\WindowsApps\Music_2.9.0.0_x64__abc123\bin\Player.exe";
        assert!(plays("Music_abc123!Music", "Music", store, "Something"));
        assert!(plays("Spotify.exe", "Spotify", r"C:\x\Spotify.exe", "Spotify Music"));
        assert!(plays("Chrome", "Google Chrome", r"C:\x\chrome.exe", "Chrome"));
        assert!(plays("Chrome._crx_abc", "YouTube Music", r"C:\x\chrome.exe", "Chrome"));
        assert!(plays("308046B0AF4A39CB", "Firefox", r"C:\x\firefox.exe", "Firefox"));
        assert!(!plays("MSEdge", "Microsoft Edge", r"C:\x\chrome.exe", "Google Chrome"));
        assert!(!plays("Chrome", "Google Chrome", "", ""));
    }

    /// Reads what plays now, touches nothing.
    #[test]
    #[ignore = "asks the real players"]
    fn live() {
        let (tell, told) = channel();
        let media = Media::new(move || {
            let _ = tell.send(());
        });
        media.send(Command::Watch(true));
        media.send(Command::Sizes(Sizes { small: 84, large: 160, back: (336, 340), icon: 18 }));
        let time = Instant::now();
        while time.elapsed().as_secs() < 3 {
            if told.recv_timeout(std::time::Duration::from_millis(500)).is_ok() {
                match media.news() {
                    Some(Some(mut t)) => {
                        let cover = t.cover.take().map(|c| (c.large.width, c.large.height, c.shade));
                        let program = std::mem::take(&mut t.program);
                        let others: Vec<_> = t.others.drain(..).map(|o| (o.program.name.clone(), o.title)).collect();
                        println!("{:?}: {} listed {}", time.elapsed(), program.name, program.listed);
                        println!("icon {}, cover {cover:?}, others {others:?}", program.icon.is_some());
                        println!("{t:?}");
                    }
                    other => println!("{:?}: nothing {}", time.elapsed(), other.is_some()),
                }
            }
        }
    }
}
