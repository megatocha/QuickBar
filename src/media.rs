//! What plays now, whoever plays it: Windows knows it from the players themselves. A thread of its own.

use barkit::gfx::{Color, Image};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Instant, SystemTime, UNIX_EPOCH};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::GlobalSystemMediaTransportControlsSession as Session;
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionManager as Manager;
use windows::Media::Control::GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status;
use windows::Storage::Streams::{DataReader, IRandomAccessStreamReference};
use windows::Win32::Graphics::Imaging::*;
use windows::Win32::System::Com::*;
use windows::core::{HSTRING, Result};

/// Windows counts time in pieces of 100 nanoseconds.
const TICKS: f64 = 10_000_000.0;
/// From 1601, where Windows starts to count, to 1970.
const EPOCH: f64 = 11_644_473_600.0;
/// Nobody makes a cover this large, and garbage must not take all the memory.
const LARGEST: u64 = 20 * 1024 * 1024;

/// The cover, ready to be drawn, and its color.
#[derive(Debug, PartialEq)]
pub struct Cover {
    pub image: Image,
    pub tint: Color,
}

#[derive(Clone, Debug, Default)]
pub struct Track {
    /// The program that plays.
    pub app: String,
    pub title: String,
    pub artist: String,
    pub cover: Option<Arc<Cover>>,
    pub playing: bool,
    pub previous: bool,
    pub next: bool,
    /// Seconds. No length: a stream, or the player doesn't tell.
    pub length: Option<f64>,
    pub seekable: bool,
    /// Where it was and when that was.
    pub position: f64,
    pub at: Option<Instant>,
    /// How many programs have something to play.
    pub players: usize,
}

impl Track {
    pub fn position(&self) -> f64 {
        let gone = self.at.filter(|_| self.playing).map_or(0.0, |at| at.elapsed().as_secs_f64());
        (self.position + gone).clamp(0.0, self.length.unwrap_or(f64::MAX))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    Watch(bool),
    /// How many pixels the cover takes.
    Cover(u32),
    PlayPause,
    Previous,
    Next,
    /// Seconds from the beginning.
    Seek(f64),
    /// To the next program that plays.
    Turn,
    /// Something has changed: the programs, the track or only the position.
    Players,
    Track,
    Progress,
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

/// The program we listen to, until it is dropped.
struct Player {
    session: Session,
    id: String,
    tokens: [i64; 3],
}

impl Player {
    fn new(session: Session, own: &Sender<Command>, open: &Arc<AtomicBool>) -> Result<Self> {
        let id = session.SourceAppUserModelId()?.to_string_lossy();
        let (track, playback, progress) = (own.clone(), own.clone(), own.clone());
        // Some players tell about every second that has passed, and a closed window doesn't care.
        let open = open.clone();
        let tokens = [
            session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
                let _ = track.send(Command::Track);
                Ok(())
            }))?,
            session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
                let _ = playback.send(Command::Progress);
                Ok(())
            }))?,
            session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
                if open.load(Ordering::Relaxed) {
                    let _ = progress.send(Command::Progress);
                }
                Ok(())
            }))?,
        ];
        Ok(Self { session, id, tokens })
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.tokens[0]);
        let _ = self.session.RemovePlaybackInfoChanged(self.tokens[1]);
        let _ = self.session.RemoveTimelinePropertiesChanged(self.tokens[2]);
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
    // The one that was chosen by hand stays until it closes.
    let mut chosen: Option<String> = None;
    let mut track: Option<Track> = None;
    let mut size = 0;
    let _ = own.send(Command::Players);
    while let Ok(first) = commands.recv() {
        let mut all = vec![first];
        all.extend(commands.try_iter());
        let has = |all: &[Command], what: Command| all.contains(&what);
        let mut whole = has(&all, Command::Players) || has(&all, Command::Track);
        for command in &all {
            match command {
                Command::Watch(on) => open.store(*on, Ordering::Relaxed),
                Command::Cover(pixels) => whole |= std::mem::replace(&mut size, *pixels) != *pixels,
                Command::Turn => {
                    chosen = after(&manager, player.as_ref().map(|p| p.id.as_str()));
                    whole = true;
                }
                command => {
                    if let Some(player) = &player {
                        let _ = control(&player.session, *command);
                    }
                }
            }
        }
        if has(&all, Command::Players) || has(&all, Command::Turn) || player.is_none() {
            let session = pick(&manager, &mut chosen);
            let id = |s: &Session| s.SourceAppUserModelId().map(|id| id.to_string_lossy()).unwrap_or_default();
            if session.as_ref().map(id) != player.as_ref().map(|p| p.id.clone()) {
                player = session.and_then(|s| Player::new(s, &own, &open).ok());
                (track, whole) = (None, true);
            }
        }
        let now = player.as_ref().and_then(|p| read(p, track.as_ref(), whole, size).ok());
        track = now.map(|t| Track { players: manager.GetSessions().and_then(|s| s.Size()).unwrap_or(1) as usize, ..t });
        // A player that has nothing to say is the same as none.
        if !tell(track.clone().filter(|t| !t.title.is_empty())) {
            break;
        }
    }
    Ok(())
}

fn pick(manager: &Manager, chosen: &mut Option<String>) -> Option<Session> {
    if let Some(id) = chosen {
        let mut all = manager.GetSessions().ok()?.into_iter();
        if let Some(session) = all.find(|s| s.SourceAppUserModelId().is_ok_and(|s| s.to_string_lossy() == *id)) {
            return Some(session);
        }
        *chosen = None;
    }
    manager.GetCurrentSession().ok()
}

/// The next one in the list of programs, in a circle.
fn after(manager: &Manager, id: Option<&str>) -> Option<String> {
    let all: Vec<_> = manager.GetSessions().ok()?.into_iter().collect();
    let ids: Vec<_> = all.iter().filter_map(|s| Some(s.SourceAppUserModelId().ok()?.to_string_lossy())).collect();
    let at = ids.iter().position(|i| Some(i.as_str()) == id).map_or(0, |i| i + 1);
    ids.get(at % ids.len().max(1)).cloned()
}

fn control(session: &Session, command: Command) -> Result<()> {
    match command {
        Command::PlayPause => drop(session.TryTogglePlayPauseAsync()?.join()),
        Command::Previous => drop(session.TrySkipPreviousAsync()?.join()),
        Command::Next => drop(session.TrySkipNextAsync()?.join()),
        Command::Seek(to) => drop(session.TryChangePlaybackPositionAsync((to * TICKS) as i64)?.join()),
        _ => {}
    }
    Ok(())
}

/// `whole` reads everything, otherwise the texts and the cover are taken from the `last` answer.
fn read(player: &Player, last: Option<&Track>, whole: bool, size: u32) -> Result<Track> {
    let session = &player.session;
    let mut track = last.cloned().unwrap_or_default();
    if whole {
        let texts = session.TryGetMediaPropertiesAsync()?.join()?;
        track.app = player.id.clone();
        track.title = texts.Title()?.to_string_lossy().trim().to_owned();
        track.artist = texts.Artist()?.to_string_lossy().trim().to_owned();
        track.cover = texts.Thumbnail().ok().filter(|_| size > 0).and_then(|t| cover(&t, size).ok()).map(Arc::new);
    }
    let playback = session.GetPlaybackInfo()?;
    track.playing = playback.PlaybackStatus()? == Status::Playing;
    let controls = playback.Controls()?;
    (track.previous, track.next) = (controls.IsPreviousEnabled()?, controls.IsNextEnabled()?);
    track.seekable = controls.IsPlaybackPositionEnabled().unwrap_or(false);
    let time = session.GetTimelineProperties()?;
    let length = (time.EndTime()?.duration - time.StartTime()?.duration) as f64 / TICKS;
    track.length = (length > 1.0).then_some(length);
    // The position is as old as the last message of the player.
    let told = time.LastUpdatedTime()?.universal_time as f64 / TICKS - EPOCH;
    let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let rate = playback.PlaybackRate().and_then(|r| r.Value()).unwrap_or(1.0);
    let gone = if track.playing && told > 0.0 { (now - told).max(0.0) * rate } else { 0.0 };
    track.position = time.Position()?.duration as f64 / TICKS + gone;
    track.at = Some(Instant::now());
    Ok(track)
}

fn cover(from: &IRandomAccessStreamReference, size: u32) -> Result<Cover> {
    let stream = from.OpenReadAsync()?.join()?;
    let length = stream.Size()?.min(LARGEST) as u32;
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    let loaded = reader.LoadAsync(length)?.join()?;
    let mut data = vec![0u8; loaded as usize];
    reader.ReadBytes(&mut data)?;
    let image = decode(&data, size)?;
    let tint = tint(&image);
    Ok(Cover { image, tint })
}

/// A square from the middle of the picture, `size` pixels wide.
pub fn decode(data: &[u8], size: u32) -> Result<Image> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromMemory(data)?;
        let decoder = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        let side = w.min(h);
        let square = wic.CreateBitmapClipper()?;
        let (x, y, side) = ((w - side) as i32 / 2, (h - side) as i32 / 2, side as i32);
        square.Initialize(&frame, &WICRect { X: x, Y: y, Width: side, Height: side })?;
        let scaled = wic.CreateBitmapScaler()?;
        scaled.Initialize(&square, size, size, WICBitmapInterpolationModeFant)?;
        let plain = wic.CreateFormatConverter()?;
        let format = &GUID_WICPixelFormat32bppPBGRA;
        plain.Initialize(&scaled, format, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let mut pixels = vec![[0u8; 4]; (size * size) as usize];
        plain.CopyPixels(std::ptr::null(), size * 4, pixels.as_flattened_mut())?;
        Ok(Image { width: size as usize, height: size as usize, pixels })
    }
}

/// The color of a cover: bright colors count more than gray ones, otherwise everything comes out brown.
fn tint(image: &Image) -> Color {
    let mut sum = [0.0f32; 4];
    for [b, g, r, _] in &image.pixels {
        let [r, g, b] = [*r, *g, *b].map(|v| v as f32 / 255.0);
        let weight = 0.02 + r.max(g).max(b) - r.min(g).min(b);
        for (sum, v) in sum.iter_mut().zip([r, g, b, 1.0]) {
            *sum += v * weight;
        }
    }
    let all = sum[3].max(f32::EPSILON);
    Color(sum[0] / all, sum[1] / all, sum[2] / all, 1.0)
}

/// What opens the program that plays, the way the Start menu does it.
pub fn link(app: &str) -> Option<HSTRING> {
    // A name that is not an identifier of an app is the name of an exe, and it can't be found that way.
    let exe = app.is_empty() || app.to_lowercase().ends_with(".exe");
    (!exe).then(|| HSTRING::from(format!(r"shell:AppsFolder\{app}")))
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
    fn bright_colors_win() {
        let image = Image { width: 2, height: 2, pixels: vec![[90; 4], [90; 4], [90; 4], [20, 40, 230, 255]] };
        let Color(r, g, b, _) = tint(&image);
        assert!(r > 0.8 && g < 0.25 && b < 0.2, "{r} {g} {b}");
    }

    /// Reads what plays now, touches nothing.
    #[test]
    #[ignore = "asks the real players"]
    fn live() {
        let (tell, told) = channel();
        let media = Media::new(move || {
            let _ = tell.send(());
        });
        media.send(Command::Cover(56));
        let time = Instant::now();
        while time.elapsed().as_secs() < 3 {
            if told.recv_timeout(std::time::Duration::from_millis(500)).is_ok() {
                match media.news() {
                    Some(Some(t)) => println!(
                        "{:?}: {} / {} by {}, {:.0} of {:?}, playing {}, seek {}, cover {:?}, players {}",
                        time.elapsed(),
                        t.title,
                        t.artist,
                        t.app,
                        t.position(),
                        t.length,
                        t.playing,
                        t.seekable,
                        t.cover.map(|c| c.tint),
                        t.players
                    ),
                    other => println!("{:?}: nothing {}", time.elapsed(), other.is_some()),
                }
            }
        }
    }
}
