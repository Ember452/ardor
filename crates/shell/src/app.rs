//! The program: one thread that waits, hears what happened, changes the state and repaints
//! what the change touched. Between events it sleeps.
use crate::ask::Audience;
use crate::guard;
use crate::icons::FACE;
use crate::jobs::{self, Link, Loader, Msg};
use crate::overlay::{floats, in_the_middle, Overlay, Panel, Scene, Shown, Side, Slot};
use crate::state::*;
use crate::sticky::Desk;
use crate::surface::{Place, Poke, LEAP};
use crate::ui::g;
use crate::update::Answer;
use crate::views::{self, bar, topic};
use crate::win::{self, Call, Ev};
use ardor_compose::{Bitmap, Gfx};
use ardor_core::agents::{Agent, Maker, Phase};
use ardor_core::blink::{Blinks, Flashes, REST};
use ardor_core::color::Color;
use ardor_core::config::{
    Agents, AppsAs, AppsOn, Backing, Config, Corner, DiskShows, Edge, Glass, GpuShows, Hide, Island, MotionSpeed, MotionStyle, OpenOnScreen, PillWidth, Scrolling, Showing, Shows, StartButton, Symbol,
    TellOn, Theme, Tile,
};
use ardor_core::edit::TextBox;
use ardor_core::i18n::{comma, pair, tr};
use ardor_core::jumps::{has_recent, Group};
use ardor_core::lyrics::{self, Song};
use ardor_core::release::{Memory, News, Version};
use ardor_core::route;
use ardor_core::stash::StashKind;
use ardor_core::store::{self, KeptTimer};
use ardor_core::tray_menu::{self, Foreground, MenuFocus};
use ardor_core::usage::{self, Turn};
use ardor_core::{rect, Rect};
use ardor_motion::{Motion, Speed, Style};
use ardor_platform as os;
use ardor_platform::{audio, badges, keyboard, keys, media, net, notify, power, stats, taskbar, tray, util, vault, wins};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::mpsc::{Receiver, Sender};
use std::time::{Duration, Instant, SystemTime};
use windows::core::Result;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_LBUTTON, VK_MBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::*;

/// Milliseconds until the computer is measured again; `None` when nobody would see it. `looks`: how often it was since somebody could see it.
fn measure_every(on_bar: bool, opened: bool, game: bool, looks: u32) -> Option<u64> {
    match () {
        _ if !on_bar && !opened => None,
        // What is there may be old. The processor's load needs two looks.
        _ if looks == 0 => Some(0),
        _ if looks == 1 => Some(250),
        _ if opened => Some(1000),
        // A game needs the computer more than the bar does.
        _ if game => Some(5000),
        _ => Some(2000),
    }
}

/// A game in exclusive full screen minimizes itself when a panel takes its keyboard, and Windows then hands that to the next
/// window. Nobody chose that window, so the panel may have the keyboard back. `opened`: how long ago the panel took it.
fn lost_to_nobody(opened: Option<Duration>, game_minimized: bool, clicked: bool) -> bool {
    opened.is_some_and(|t| t < Duration::from_millis(1500)) && game_minimized && !clicked
}

/// Whether a mouse button was pressed since this was last asked.
fn clicked() -> bool {
    // All of them are asked, so that none is remembered for the next time.
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].map(util::pressed).contains(&true)
}

/// Things that happen at a time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    Minute,
    Second,
    /// The next second on the clock of the bar.
    Clock,
    Stats,
    /// Something the pill shows has run out.
    Pill,
    /// The pause was more than the gap between two songs.
    Song,
    Windows,
    /// Is anything covering a screen?
    Look,
    /// Waiting for the pointer to dwell at the edge of a non-game full-screen window.
    FullEdge,
    Cover,
    GuardTimeout,
    /// The room for windows has changed.
    Rooms,
    /// The pointer has rested on the preview of a window.
    Peek,
    /// Whether a panel got the keyboard back from the window after a game.
    Regain,
    Tip,
    /// The pointer has rested on the music in the pill.
    Keys,
    /// The next line of the song.
    Line,
    /// Ask for the words of what has been playing for a moment.
    Lyrics,
    /// A shortcut has rested over another shortcut.
    StartGroup,
    /// The pointer left a preview.
    Unhover,
    /// The pill is on its way to another width.
    Grow,
    /// Nothing has come of what was started.
    Passing,
    /// Put what was chosen where the user was writing.
    Paste,
    /// The picture of a screenshot reaches the pill.
    Land,
    /// Does a banner that was put away have to come back?
    Banner,
    /// What is being dragged hangs straight again.
    Level,
    /// A list has stopped, so readers of the screen can be told where everything is now.
    Rested,
    /// Icons that blinked may have stopped.
    Blinks,
    /// What was plugged in has had time to get its letter.
    Drives,
    Reveal,
    /// A finger has rested long enough to mean the right button.
    Hold,
    /// Icons of apps that did not come may be there now.
    Icons,
    /// Is the window on the pointer still wanted there?
    Haul,
    /// Icons of what is being started hop again.
    Hop,
    Switcher,
    Apps,
    Files,
    Towns,
    Rescan,
    /// Switch night light, once the clicks have stopped.
    Night,
    /// Read the batteries of the devices with a ring.
    Devices,
    Receivers,
    Weather,
    Calendars,
    Github,
    Limits,
    Agents,
    /// Has somebody else changed the settings file?
    Reread,
    /// Is there a new version?
    Update,
    /// What an update has left behind can go.
    Clean,
    Save,
    Restyle,
    /// The sliders for the place and the size of the bar are at rest.
    Settled,
    Display,
    Trim,
    /// The second click of a double click on a tray icon did not come.
    TrayClick,
    /// Give a tray app time to take focus or finish exiting.
    TrayMenu,
    /// The hidden-tray arc fades in or out.
    TrayArc,
    /// The Start menu of Windows is there although the key is ours.
    Start,
    /// Has a program done something about the click on its message?
    Answer,
}

struct TrayMenu {
    window: isize,
    pid: u32,
    input: isize,
    focus: MenuFocus,
}

/// How often painting is tried again after it failed, with twice the time in between each time: a minute in all. After
/// that it waits for something that has everything painted.
const PAINT_AGAIN: u32 = 8;
/// After this many failures the taskbar comes back while we keep trying.
const GIVE_BACK: u32 = 3;
/// How long a login code is offered.
const CODE: Duration = Duration::from_secs(45);
/// How long the pill of an upright bar lies there for what has just begun.
const TOLD: Duration = Duration::from_millis(3500);
/// How long a launched app has to open its window before its target screen expires.
const PENDING_OPEN_TTL: Duration = Duration::from_secs(12);
/// How often to look for a new version, in milliseconds.
const LOOK: u64 = 6 * 60 * 60_000;

const CONFIG: &str = "config.toml";
const TODOS: &str = "todos.json";
const OWN: &str = "events.json";
const STASH: &str = "stash.json";
const SCREEN: &str = "screen.json";
const HABITS: &str = "habits.json";

/// Where the agents of a program come from.
#[derive(Default)]
struct AgentsOf {
    /// When these were last written.
    at: Vec<Option<(u64, SystemTime)>>,
    /// The files that tell about the sessions of GitHub Copilot.
    files: Vec<PathBuf>,
    looked: Option<Instant>,
    /// They could be read before, so what is different is news.
    known: bool,
}

/// What must be written to disk.
#[derive(Default)]
pub struct Unsaved {
    pub config: bool,
    pub todos: bool,
    pub own: bool,
    pub stash: bool,
    pub screen: bool,
    pub habits: bool,
}

/// Something is being started. Until its window comes, the keyboard stays where it was, and that may be
/// with us. Windows lets the new window have it only sometimes: not after the next key, and that is
/// already the release of Enter; and not if a program hands the work to a copy that is running, as browsers do.
struct Passing {
    /// Who had the keyboard at the start, and who gets it back if nothing comes.
    holder: isize,
    before: isize,
    /// The windows that were open then.
    known: Vec<isize>,
}

/// An app launched from a specific screen whose new window should land on that screen.
struct PendingOpen {
    app_id: String,
    exe_hint: String,
    monitor: isize,
    known: HashSet<isize>,
    expires_at: Instant,
}

fn exe_hint_name(path: &str) -> String {
    let name = path.trim().trim_matches('"').rsplit(['\\', '/']).next().unwrap_or("");
    let low = name.to_ascii_lowercase();
    // Self-updating launchers such as Discord/Slack use Update.exe; their windows match by app id.
    if low.ends_with(".exe") && low != "update.exe" {
        low
    } else {
        String::new()
    }
}

/// Find and consume the oldest pending launch matching a newly appeared window.
fn take_pending(pending: &mut Vec<PendingOpen>, now: Instant, hwnd: isize, owner: &str, aumid: &str, exe: &str) -> Option<isize> {
    pending.retain(|p| p.expires_at > now);
    let win_exe = exe_hint_name(exe);
    let matches = |p: &PendingOpen| {
        if p.known.contains(&hwnd) {
            return false;
        }
        (!owner.is_empty() && owner.eq_ignore_ascii_case(&p.app_id))
            || (!aumid.is_empty() && aumid.eq_ignore_ascii_case(&p.app_id))
            || (!owner.is_empty() && (ardor_core::tasks::is_profile(owner, &p.app_id) || ardor_core::tasks::is_profile(&p.app_id, owner)))
            || (!p.exe_hint.is_empty() && !win_exe.is_empty() && win_exe.eq_ignore_ascii_case(&p.exe_hint))
    };
    let i = pending.iter().position(matches)?;
    Some(pending.remove(i).monitor)
}

/// Replace the pictures of the screens. Returns whether any of them changed.
fn replace_pictures(have: &mut HashMap<isize, Rc<Bitmap>>, new: Vec<(isize, os::image::Pixels)>) -> bool {
    let same = new.len() == have.len() && new.iter().all(|(id, p)| have.get(id).is_some_and(|b| (b.w, b.h) == (p.w, p.h) && b.bgra == p.bgra));
    if !same {
        *have = new.into_iter().map(|(id, p)| (id, Bitmap::new(p.w, p.h, p.bgra))).collect();
    }
    !same
}

/// About the batteries of wireless devices.
struct Devices {
    /// Whether Windows tells about those that come and go.
    watched: bool,
    /// One has come since they were read.
    fresh: bool,
    /// When to read them again.
    next: Instant,
    /// Those whose low battery has been named already, so that they are told about once.
    told: HashSet<String>,
}

pub struct Services {
    pub audio: Sender<audio::Cmd>,
    pub route: Sender<route::Ask>,
    pub media: Sender<media::Cmd>,
    pub net: Sender<net::Cmd>,
    /// While something needs them.
    pub notes: Option<Sender<notify::Cmd>>,
    /// The same for the numbers on the icons.
    pub badges: Option<Sender<notify::Cmd>>,
    pub keyboard: Option<Sender<keyboard::Ask>>,
    pub desks: Option<os::desks::Watch>,
    pub edge_wheel: Option<os::wheel::Watch>,
    pub light: Sender<power::Cmd>,
    pub power: Sender<power::Pick>,
    pub stats: Sender<Option<stats::Ask>>,
    pub clips: Sender<()>,
    pub loader: Loader,
}
impl Services {
    pub fn notes(&self, c: notify::Cmd) {
        if let Some(to) = &self.notes {
            let _ = to.send(c);
        }
    }
}

/// How it was started.
#[derive(Clone, Copy, Default)]
pub struct Run {
    pub crashes: u32,
    /// Beside the Windows taskbar: no keys taken, nothing hidden.
    pub trial: bool,
    /// Never take the keyboard; for automatic checks.
    pub hands_off: bool,
    /// Only on these screens: the first is bit 0. None of them means whatever the settings say.
    pub screens: u32,
}

pub struct App {
    pub gfx: Rc<Gfx>,
    pub st: State,
    pub motion: Motion,
    pub run: Run,
    pub link: Link,
    rx: Receiver<Msg>,
    host: isize,
    pub to: Services,
    pub stickies: Desk,
    pub screens: Vec<Overlay>,
    pub shown: Shown,
    pub dirty: u32,
    /// How many times something of the network was switched on or off.
    pub switched: u32,
    /// Whether the audio thread keeps an eye on the microphones.
    microphones: bool,
    /// What the network thread keeps an eye on.
    watched: net::Watch,
    timers: Vec<(Tick, Instant)>,
    /// The screen on whose pill the pointer is, if that makes the pill wider.
    pointed: Option<isize>,
    /// Since when the pill has been on its way to another width, and how far it had grown then.
    grow: Option<(Instant, f32)>,
    missing: crate::icons::Missing,
    /// What to show if no other song follows.
    next_track: Option<media::Track>,
    pub unsaved: Unsaved,
    writer: store::Writer,
    lister: wins::Lister,
    walls: HashMap<isize, Rc<Bitmap>>,
    /// How full each limit was at the last look: account, limit, length.
    used_up: HashMap<(String, String, i64), f32>,
    /// The files with limits of one's own.
    sources: Vec<(String, Option<os::files::Watch>)>,
    agents: [AgentsOf; Maker::ALL.len()],
    /// The app whose message was clicked, and the window that was in front then.
    pub unanswered: Option<(String, isize)>,
    blinks: Blinks<(isize, u32)>,
    flashing: Flashes<isize>,
    // The pointer and the keyboard.
    pub hover: Option<(isize, Slot, Option<Place>)>,
    /// Another program's file or text hangs on it, over our windows.
    pub dropping: bool,
    /// The list whose edge it is at.
    pub edge: Option<(isize, Slot)>,
    /// The window that is shown whole while pointing at its preview, or 0 for the desktop.
    pub peeked: Option<isize>,
    /// Where it is, on which input window.
    pub pointer: Option<(isize, f32, f32)>,
    /// Where the last event had it, on the desktop.
    pub last: (i32, i32),
    /// Cursor position when the switcher opened; hover selection waits until it moves.
    pub switch_cursor: Option<(i32, i32)>,
    /// Where and when a click opened the panel.
    pub opened: Option<((i32, i32), Instant)>,
    /// The screen the windows to choose from were gathered for.
    pub switch_on: isize,
    /// The finger on a touch screen.
    pub finger: Option<crate::input::Touching>,
    /// Where it was last, and when. The pointer stays behind while a finger is used.
    pub touched: Option<((i32, i32), Instant)>,
    /// The window for which the keyboard on the screen was called.
    pub keyboard: Option<isize>,
    /// Parts of a wheel step not used yet.
    pub turned: i32,
    /// The wheel where a whole swipe is one step.
    pub steps: ardor_core::wheel::Steps,
    /// The window the wheel went to last, and when.
    pub flipped: Option<(isize, Instant)>,
    pub grab: crate::input::Grab,
    pub focus_tray: bool,
    pub focus: Option<(isize, Slot, Place)>,
    /// What the place with the focus is called.
    pub focus_name: String,
    /// The last key pressed what has the focus, so the letter it makes is not for the field.
    pub key_used: bool,
    /// The panel was opened by pointing, so it leaves with the pointer and never takes the keyboard.
    pub soft: bool,
    /// The bar has the keyboard because the pointer rests on Start: the window that had it, and the button's place.
    pub start_hover: Option<(isize, isize, Rect)>,
    /// Whose keyboard it was before a panel took it.
    pub before: isize,
    /// The window whose corners were rounded with the DWM preference, so that it can be put back.
    rounded: Option<isize>,
    /// Counts disk space scans, so that a late answer to an older one is ignored.
    pub space_token: u64,
    /// When a panel took the keyboard from a game, until it is lost again.
    took_from_game: Option<Instant>,
    active: bool,
    tray_menu: Option<TrayMenu>,
    passing: Option<Passing>,
    pending_opens: Vec<PendingOpen>,
    // The world outside.
    /// Screens covered by something that is full screen, and those where a window reaches the bar.
    pub covered: Vec<isize>,
    reached: Vec<isize>,
    /// The screen where the pointer called the bar back.
    pub revealed: Option<isize>,
    pub hide_idle: ardor_core::autohide::Idle,
    pub game: bool,
    /// Windows is in Xbox mode, which has no place for a taskbar.
    xbox: bool,
    /// The taskbar of Explorer that knows of us.
    explorer: isize,
    rooms: taskbar::Rooms,
    visible: bool,
    /// Whether a screen is built in, whose brightness Windows changes.
    built_in: bool,
    /// How often the computer was measured since the numbers came into view.
    looks: u32,
    /// The player whose sound moves the bars.
    listening: Option<(String, bool)>,
    /// Whether the volume of single programs can be seen.
    mixing: bool,
    /// Songs whose words were asked for, `None` until there is an answer.
    songs: HashMap<String, Option<Vec<Song>>>,
    /// The song to ask for next.
    wish: String,
    /// Whether somebody can see the words.
    sings: bool,
    used: (String, i64),
    /// The last notification shown, and when.
    said: (String, Instant),
    /// How many times in a row the screens could not be set up.
    failed: u32,
    /// How often in a row not everything could be painted.
    unpainted: u32,
    /// What the pill of an upright bar has said last, see `State::pill_news`.
    told: Option<String>,
    pub tray_click: Option<(usize, Instant)>,
    pub tray_hover: tray::Hover,
    /// When the tray arc animation last advanced.
    tray_arc_at: Option<Instant>,
    /// Apps being started, how many windows each had before, and how many hops are left.
    starting: Vec<(String, usize, u32)>,
    pub switch_all: Vec<isize>,
    /// The windows by when they were used, the last one first. Also those that are in no list right now, because they
    /// are on another virtual desktop.
    pub recent: Vec<isize>,
    /// The windows "Show desktop" put away itself, front to back.
    pub away: Vec<isize>,
    // What was copied; see `clips`.
    pub pasting: Option<crate::clips::Pasting>,
    pub flight: Option<crate::clips::Flight>,
    pub shots: ardor_core::stash::ShotOffers,
    /// The Start menu of Windows; see `start`.
    pub theirs: crate::start::Theirs,
    /// What Windows shows the volume in, and whether the pill does it instead.
    bubble: (isize, ardor_core::bubble::Bubble),
    /// Where the sound went when it was last heard of.
    output: String,
    banner: ardor_core::banner::Banner,
    pending_notes: ardor_core::banner::Pending,
    /// The last version of a screenshot that is being drawn on.
    pub sketch: Option<u64>,
    /// What is being dragged into another program.
    pub taking: Option<crate::clips::Taking>,
    /// Bring what is selected into view after the next painting.
    pub reveal: bool,
    /// One of our own events that was just written down, to scroll to.
    pub written: Option<usize>,
    apps_at: Option<Instant>,
    /// How long to wait before each further look at them, the next one last.
    apps_again: Vec<u64>,
    /// When the settings file was written that we know.
    config_at: Option<SystemTime>,
    devices: Devices,
    /// About updates, from one run to the next.
    memory: Memory,
    /// The pins the order of the apps was made for.
    pins_were: Vec<String>,
    quit: bool,
    guard: guard::State,
    retried: bool,
    pending_guard: bool,
    /// Monitor and start instant while the pointer dwells at the edge of a non-game full-screen app.
    full_edge: Option<(isize, Instant)>,
}

pub fn file(name: &str) -> PathBuf {
    util::data_dir().join(name)
}

fn written(path: &Path) -> Option<SystemTime> {
    path.metadata().ok()?.modified().ok()
}

/// The battery, with the energy saver as Windows last told us (`State::saver`). Newer versions of Windows can have it on
/// while the flag that comes with the battery says it is off.
fn with_saver(b: Option<power::Battery>, told: u8) -> Option<power::Battery> {
    b.map(|b| power::Battery { saver: b.saver || told != 0, ..b })
}
fn power_source_changed(before: Option<power::Battery>, after: Option<power::Battery>) -> bool {
    before.map(|b| (b.plugged, b.saver)) != after.map(|b| (b.plugged, b.saver))
}
/// Both the pill and the player omit the progress line when the length is unknown.
fn progress_moves(playing: bool, position: f64, duration: f64) -> bool {
    playing && duration > 0.0 && position < duration
}
/// What a song is remembered by. Some players tell its length only later, and then it is another question.
/// Chinese lyrics depend on the script of the interface, so that is part of it too.
fn song_key(t: &media::Track) -> String {
    let language = ardor_core::i18n::language_code();
    let script = if matches!(language, "zh-cn" | "zh-tw") { language } else { "" };
    format!("{script}\n{}\n{}\n{}", t.title, lyrics::lookup_artist(&t.app, &t.artist), t.duration > 0.0)
}

/// The names of the apps that share a program with others, for `tasks::match_window`.
fn due_reminders(st: &State, last: i64, now_utc: i64) -> Vec<(notify::Note, Option<String>)> {
    let before = st.cfg.home.remind_minutes * 60;
    if before == 0 {
        return vec![];
    }
    let events = st.events.iter().filter(|e| !e.all_day).map(|e| (e.start, e.title.as_str(), e.place.as_str(), e.link.as_deref()));
    // Without a time they are kept at midnight.
    let own = st.own.iter().filter(|e| ardor_core::date::minutes(e.start) != 0).map(|e| (e.start, e.title.as_str(), "", None));
    let mut due: Vec<_> = events.chain(own).filter(|e| ardor_core::date::soon(e.0, before, last, st.now)).collect();
    due.sort_by_key(|e| e.0);
    due.into_iter()
        .map(|(start, title, place, link)| {
            let link = link.map(str::to_owned);
            let body = [&st.clock(ardor_core::date::minutes(start)), place].join("  ").trim_end().to_owned();
            let note = notify::Note {
                id: 0,
                app: ardor_core::APP.into(),
                aumid: String::new(),
                title: title.into(),
                body,
                at: now_utc,
                face: None,
                click: link.clone().map(ardor_core::toast::Click::Open),
                source: None,
                tray: None,
                asks: false,
            };
            (note, link)
        })
        .collect()
}

fn shared(apps: &[os::apps::App]) -> Vec<&str> {
    apps.iter().map(|a| if a.shared { a.name.as_str() } else { "" }).collect()
}

impl App {
    pub fn new(run: Run) -> Result<App> {
        let _ = std::fs::create_dir_all(util::data_dir());
        let config_at = written(&file(CONFIG));
        let cfg = Config::load(&file(CONFIG));
        let look = util::system_look();
        win::register()?;
        let host = win::host()?;
        let (link, rx) = Link::new(host);
        let gfx = Gfx::new()?;
        gfx.shared.set_family(&cfg.look.font);
        let mut st = State::new(cfg, look);
        st.user = util::user_name();
        st.todos = store::load(&file(TODOS));
        st.own = store::load(&file(OWN));
        st.stash = store::load_with(&file(STASH), vault::unseal);
        st.stash.most = Some(st.cfg.feeds.remember);
        st.screen = store::load(&file(SCREEN));
        st.habits = store::load(&file(HABITS));
        st.contrast = util::contrast();
        st.cleartype = util::cleartype();
        st.battery = power::battery();
        st.claude_ready = crate::install::claude_ready();
        st.autostart = crate::install::autostart();
        st.installed = crate::install::installed();
        media::quiet(&st.cfg.pill.quiet);
        media::prefer(&st.cfg.home.preferred_player);
        let stickies = Desk::start(st.stickies.clone(), file("stickies.json"), run.hands_off);
        let to = Services {
            audio: audio::start(link.post(Msg::Sound)),
            route: ardor_platform::route::start(link.post(Msg::Route)),
            media: media::start(link.post(Msg::Track), link.post(Msg::Players), link.post(Msg::Playlist)),
            net: net::start(link.post(Msg::Net), link.post(|()| Msg::Device)),
            notes: st.cfg.reads_notifications().then(|| notify::start(link.post(Msg::Notes))),
            badges: st.cfg.bar.badges.then(|| badges::start(link.post(Msg::Numbers))),
            keyboard: None,
            desks: None,
            edge_wheel: None,
            light: power::brightness(link.post(Msg::Screens)),
            power: power::schemes(link.post(Msg::Schemes)),
            stats: jobs::stats(&link),
            clips: jobs::clips(&link),
            loader: Loader::new(&link),
        };
        let writer = {
            let link = link.clone();
            store::Writer::new(move |p| link.send(Msg::NotSaved(p.to_path_buf())))
        };
        let mut a = App {
            gfx,
            st,
            motion: Motion::default(),
            run,
            link,
            rx,
            host,
            to,
            stickies,
            screens: vec![],
            shown: Shown::default(),
            dirty: topic::ALL,
            switched: 0,
            microphones: false,
            watched: Default::default(),
            timers: vec![],
            pointed: None,
            grow: None,
            missing: Default::default(),
            next_track: None,
            unsaved: Unsaved::default(),
            writer,
            lister: wins::Lister::default(),
            walls: HashMap::new(),
            used_up: HashMap::new(),
            sources: vec![],
            agents: Default::default(),
            unanswered: None,
            blinks: Default::default(),
            flashing: Default::default(),
            hover: None,
            edge: None,
            dropping: false,
            peeked: None,
            pointer: None,
            last: (0, 0),
            switch_cursor: None,
            opened: None,
            switch_on: 0,
            finger: None,
            touched: None,
            keyboard: None,
            key_used: false,
            turned: 0,
            steps: Default::default(),
            flipped: None,
            grab: crate::input::Grab::None,
            focus_tray: false,
            focus: None,
            focus_name: String::new(),
            soft: false,
            start_hover: None,
            before: 0,
            rounded: None,
            space_token: 0,
            took_from_game: None,
            passing: None,
            pending_opens: vec![],
            active: false,
            tray_menu: None,
            covered: vec![],
            reached: vec![],
            revealed: None,
            hide_idle: ardor_core::autohide::Idle::default(),
            game: false,
            xbox: false,
            explorer: taskbar::main_bar(),
            rooms: taskbar::Rooms::now(),
            visible: true,
            built_in: power::has_panel(),
            looks: 0,
            listening: None,
            mixing: false,
            songs: HashMap::new(),
            wish: String::new(),
            sings: false,
            used: (String::new(), util::now()),
            said: (String::new(), Instant::now()),
            failed: 0,
            unpainted: 0,
            told: None,
            tray_click: None,
            tray_hover: Default::default(),
            tray_arc_at: None,
            starting: vec![],
            switch_all: vec![],
            recent: vec![],
            away: vec![],
            pasting: None,
            flight: None,
            shots: Default::default(),
            theirs: Default::default(),
            bubble: Default::default(),
            output: String::new(),
            banner: Default::default(),
            pending_notes: Default::default(),
            sketch: None,
            taking: None,
            reveal: false,
            written: None,
            apps_at: None,
            apps_again: vec![],
            config_at,
            devices: Devices { watched: false, fresh: false, next: Instant::now(), told: HashSet::new() },
            memory: store::load(&crate::update::memory_file()),
            pins_were: vec![],
            quit: false,
            guard: guard::State::Off,
            retried: false,
            pending_guard: false,
            full_edge: None,
        };
        a.run.trial = true;
        a.tidy();
        if a.st.stash.forget_codes() {
            a.unsaved.stash = true;
            a.after(Tick::Save, 1000);
        }
        crate::clips::sweep(&a.st.stash);
        a.look();
        a.windows();
        // Not fatal: at boot the graphics may not be ready yet, and a bar that fails to build
        // once must not be gone until the next logon. The display tick builds it again, and
        // start_over takes over once it stands.
        if a.build().is_ok() {
            if !run.trial {
                a.start_guard();
            }
            // take_over reserves space after asking Explorer to hide its bar. Reserving it
            // in build would queue a strip helper per screen ahead of that request.
            a.take_over();
        } else {
            if !run.trial {
                a.pending_guard = true;
            }
            a.failed = 1;
            a.after(Tick::Display, 2000);
        }
        // Everything else arrives while the bar is already there.
        a.banners();
        wins::watch(a.link.post(Msg::Windows));
        wins::watch_xbox(a.link.post(Msg::Xbox));
        os::privacy::watch(a.link.post(Msg::InUse));
        if a.st.cfg.alerts.downloads {
            os::downloads::watch(a.link.post(Msg::Downloaded));
        }
        os::apps::watch(a.link.post(|()| Msg::AppsChanged));
        let link = a.link.clone();
        // To the very end.
        std::mem::forget(os::files::watch(&util::data_dir(), move || link.send(Msg::DataChanged)));
        a.watch_sources();
        a.refresh_apps();
        os::wallpaper::watch(a.link.post(|()| Msg::DesktopChanged));
        a.wallpaper();
        a.power();
        let now = Instant::now();
        for t in [Tick::Minute, Tick::Weather, Tick::Calendars, Tick::Github, Tick::Limits, Tick::Agents, Tick::Look] {
            a.at(t, now);
        }
        a.look_at_keyboard();
        a.look_for_drives();
        a.arrived();
        if !a.st.cfg.general.welcomed && !run.hands_off {
            a.open(What::Welcome(0), None, None);
        }
        Ok(a)
    }

    // Time.

    /// Do this at `when`; an earlier appointment is kept.
    pub fn at(&mut self, t: Tick, when: Instant) {
        match self.timers.iter_mut().find(|x| x.0 == t) {
            Some(x) => x.1 = x.1.min(when),
            None => self.timers.push((t, when)),
        }
    }
    pub fn after(&mut self, t: Tick, ms: u64) {
        self.at(t, Instant::now() + Duration::from_millis(ms));
    }
    /// Do this `ms` from now, however often it was asked for before.
    pub fn later(&mut self, t: Tick, ms: u64) {
        self.cancel(t);
        self.after(t, ms);
    }
    pub fn cancel(&mut self, t: Tick) {
        self.timers.retain(|x| x.0 != t);
    }
    pub fn waiting(&self, t: Tick) -> bool {
        self.timers.iter().any(|x| x.0 == t)
    }

    pub fn main_loop(&mut self) {
        while !self.quit {
            let next = self.settle();
            let was_focus = self.st.focus_active();
            // The compositor sends what was changed from inside `GetMessageW`. Waiting in any
            // other way, however similar, leaves its changes lying around until something else happens.
            unsafe {
                let mut m = MSG::default();
                let due = next.is_some_and(|t| t <= Instant::now());
                if !due {
                    let ms = next.map_or(60_000, |t| t.saturating_duration_since(Instant::now()).as_millis().min(60_000) as u32 + 1);
                    SetTimer(Some(util::hwnd(self.host)), 1, ms, None);
                    if !GetMessageW(&mut m, None, 0, 0).as_bool() {
                        self.quit = true;
                    }
                    // Without this the key that wakes us up types nothing.
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    if m.message == WM_QUIT {
                        self.quit = true;
                    }
                    let _ = TranslateMessage(&m);
                    DispatchMessageW(&m);
                }
            }
            while let Some(e) = win::next() {
                self.event(e);
            }
            self.link.awake();
            while let Ok(m) = self.rx.try_recv() {
                self.message(m);
            }
            let now = Instant::now();
            while let Some(i) = self.timers.iter().position(|t| t.1 <= now) {
                let t = self.timers.swap_remove(i).0;
                self.tick(t);
            }
            self.sync_focus(was_focus);
        }
        self.leave();
        ardor_compose::let_go();
    }

    /// Repaint what changed and find out when something happens next.
    fn settle(&mut self) -> Option<Instant> {
        if self.dirty != 0 {
            if self.dirty & topic::TRAY != 0 {
                self.check_tray();
            }
            if let Some(n) = self.st.waiting_note(Instant::now()) {
                if !self.quiet() {
                    self.tell_note(n);
                }
            }
            self.tell();
            self.aside();
            let dirty = std::mem::take(&mut self.dirty);
            self.refresh(dirty);
            if self.renew_tip() {
                self.refresh(topic::VIEW);
            }
        }
        if self.peeked.is_some_and(|h| !self.looks_at(h)) {
            self.end_peek();
        }
        let now = Instant::now();
        let mut next = None::<Instant>;
        for s in &mut self.screens {
            if let Some(t) = s.tick(now) {
                next = Some(next.map_or(t, |n| n.min(t)));
            }
        }
        self.round_maximised();
        // Scrolling paints on its own, without a refresh.
        self.fetch();
        self.timers.iter().map(|t| t.1).chain(next).chain(ardor_compose::rest(now)).min()
    }

    /// The pill of an upright bar says in full what has just begun, before it goes on in short.
    fn tell(&mut self) {
        let news = self.screens.iter().any(|s| s.has_bar && s.edge.upright()).then(|| self.st.pill_news()).flatten();
        if news != self.told {
            self.st.told_until = news.is_some().then(|| Instant::now() + TOLD);
            self.told = news;
        }
    }

    fn refresh(&mut self, dirty: u32) {
        let mut failed = false;
        let mut whole = dirty == topic::ALL;
        for s in &mut self.screens {
            failed |= s.refresh(&self.st, self.motion, &self.shown, dirty).is_err();
            if let Some(view) = self.st.app_views.get_mut(&s.m.id) {
                if let Some(bar) = s.surface(Slot::Bar(Island::Apps)).filter(|b| b.what == What::Island(Island::Apps)) {
                    view.resize(bar.page.out.app_strip.map_or(s.ctx.apps, |(_, count)| count), s.ctx.apps);
                }
            }
        }
        // The graphics device can be taken away at any time: a driver update, a crash, sleep.
        if failed && self.gfx.recover() {
            for s in &mut self.screens {
                s.recover_thumbs();
            }
            self.restyle();
            (failed, whole) = (false, true);
            for s in &mut self.screens {
                failed |= s.refresh(&self.st, self.motion, &self.shown, topic::ALL).is_err();
            }
        }
        if !failed {
            // Others may have been painted while the one that failed was not asked.
            if whole {
                self.unpainted = 0;
            }
        } else if self.unpainted < PAINT_AGAIN {
            // What has changed is forgotten by now, and a page may be half done, so everything starts over.
            self.after(Tick::Restyle, 250 << self.unpainted);
            self.unpainted += 1;
        }
        self.take_off();
        if std::mem::take(&mut self.reveal) {
            if let Some((n, slot)) = self.front() {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
                    let what = s.what.clone();
                    s.page.reveal(cx, &what)
                });
            }
        }
        if let Some(i) = self.written.take().and_then(|k| self.st.agenda(self.st.day).iter().position(|e| e.4 == Some(k))) {
            if let Some((n, slot)) = self.front() {
                let _ = self.screens[n].with(&self.st, self.motion, slot, |cx, s| {
                    let what = s.what.clone();
                    s.page.reveal_event(cx, &what, i)
                });
            }
        }
        self.check_focus();
        self.demand();
        self.aim();
        crate::uia::publish(self);
    }

    /// Load the pictures that were missing while painting.
    fn fetch(&mut self) {
        let wanted: Vec<String> = self.st.wanted.borrow_mut().drain().collect();
        if !wanted.is_empty() {
            self.thin_out();
        }
        for k in wanted {
            // Remember that it is on its way, or it would be asked for with every repaint. A picture that is already
            // there stays: some keys are asked for ahead of time, and one of them may have come in meanwhile.
            let ask = {
                let mut icons = self.st.icons.borrow_mut();
                match icons.get(&k) {
                    Some(Some(_)) => false,
                    Some(None) => true,
                    None => {
                        icons.insert(k.clone(), None);
                        true
                    }
                }
            };
            if ask {
                let window = self.st.tasks.iter().find(|t| t.id == k).and_then(|t| t.windows.first().copied());
                self.to.loader.load(k, window);
            }
        }
    }

    /// Can one of these islands be seen on some screen? One that found no room there cannot. Next to a game it can, on
    /// another screen.
    pub(crate) fn shows(&self, which: impl Fn(Island) -> bool) -> bool {
        self.visible && self.screens.iter().any(|s| s.side == Side::Here && s.bar.iter().any(|b| which(b.0)))
    }
    /// Start and stop whatever costs something, depending on what is on show.
    fn demand(&mut self) {
        self.media_keys();
        let widget = match self.shown.panel.as_ref().map(|p| &p.what) {
            Some(What::Widget(i)) => Some(*i),
            _ => None,
        };
        // Nobody reads a panel while the screen is off, though it may still be open.
        if let Some(ms) = measure_every(self.shows(|i| i.meter() && self.st.shows_island(i)), self.visible && widget.is_some_and(Island::meter), self.game, self.looks) {
            if !self.waiting(Tick::Stats) {
                self.after(Tick::Stats, ms);
            }
        } else {
            self.cancel(Tick::Stats);
            if std::mem::take(&mut self.looks) > 0 {
                let _ = self.to.stats.send(None);
            }
        }
        if !(self.st.cfg.status.seconds && self.st.cfg.status.shows(Symbol::Clock) && self.shows(|i| i == Island::Status)) {
            self.cancel(Tick::Clock);
        } else if !self.waiting(Tick::Clock) {
            self.after(Tick::Clock, 0);
        }
        self.look_at_devices();
        let mixing = match self.panel() {
            Some(What::Quick(Quick::Sound)) => true,
            Some(What::Quick(Quick::Main)) => self.st.mixer,
            Some(What::Home) => self.st.cfg.home.media && self.st.track.is_some(),
            Some(What::Player) => true,
            _ => false,
        };
        if mixing != std::mem::replace(&mut self.mixing, mixing) {
            let _ = self.to.audio.send(audio::Cmd::Watch(mixing));
        }
        let sings = self.sings();
        if sings && !self.sings {
            self.later(Tick::Line, 0);
        } else if let Some(ms) = self.next_line().filter(|_| sings) {
            self.later(Tick::Line, ms);
        } else {
            self.cancel(Tick::Line);
        }
        self.sings = sings;
        if self.st.cfg.bar.zone(Island::Desktops).is_none() && self.st.cfg.bar.scrolling != Scrolling::Desktops {
            self.to.desks = None;
        } else if self.to.desks.is_none() {
            self.to.desks = os::desks::watch(self.link.post(Msg::Desks));
        }
        let whole_edge = !self.run.hands_off && self.st.cfg.bar.scrolling == Scrolling::Volume && self.st.cfg.bar.volume_wheel == ardor_core::config::VolumeWheel::WholeEdge;
        if !whole_edge {
            self.to.edge_wheel = None;
        } else {
            if self.to.edge_wheel.is_none() {
                self.to.edge_wheel = os::wheel::watch(self.link.post(Msg::EdgeWheel));
            }
            let zones = if self.shown.menu.is_some() || self.shown.panel.is_some() { Vec::new() } else { self.screens.iter().filter_map(|s| s.edge_band_px(&self.st)).collect() };
            os::wheel::set_zones(zones);
        }
        // The second hand: a running timer, or a song that is being looked at.
        let card = self.music_card();
        let playing = self.st.track.as_ref().is_some_and(|t| t.playing);
        let running = self.st.timers.next();
        if let Some(ms) = running {
            self.after(Tick::Second, ms);
        } else if (card || self.progress()) && self.st.track.as_ref().is_some_and(|t| progress_moves(t.playing, t.now(), t.duration)) {
            self.after(Tick::Second, 1000);
        }
        let light = self.tells_brightness();
        let loud = keys::VOLUME.load(Relaxed) && self.visible && !self.game && !self.screens.is_empty();
        ardor_platform::indicator::replace(light, loud, || self.link.post(Msg::Brightness));
        // When does what the pill or the bubble of an app shows run out?
        let now = Instant::now();
        let st = &self.st;
        let ends = [
            st.volume_until,
            st.louder.as_ref().map(|l| l.until),
            st.keyboard_until,
            st.song_until,
            st.told_until,
            st.light.map(|l| l.until),
            st.hint.as_ref().map(|h| h.until),
            st.toast.as_ref().map(|t| t.until),
            st.code.as_ref().map(|c| c.until),
            st.shot.map(|s| s.until),
            st.gives_way(),
        ];
        if let Some(t) = ends.into_iter().flatten().filter(|t| *t > now).min() {
            self.cancel(Tick::Pill);
            self.at(Tick::Pill, t);
        }
        // Also during a game: a screen that it covers shows no wave, and the others are still looked at. While the keys of
        // the music are there, the wave is only away for a moment.
        let wave = self.st.keys.is_some() || self.screens.iter().any(|s| s.has_wave());
        let dance = self.visible && playing && !self.motion.reduced && !self.st.saving() && wave;
        // Which program it is can only be told once the apps are known.
        let player = self.st.track.as_ref().filter(|_| dance).map(|t| (t.app.clone(), self.st.apps.is_empty()));
        if player != self.listening {
            self.listening = player.clone();
            if let Some((app, _)) = player {
                let which = self.st.which_plays(&app);
                audio::listen(app, which, self.link.post(Msg::Levels));
            } else {
                audio::stop_listening();
                self.st.levels = [0.0; os::audio::BANDS];
                let time = if self.motion.reduced { Duration::from_millis(1) } else { Duration::from_millis(250) };
                for s in &self.screens {
                    s.levels(&[0.0; 5], time);
                }
            }
        }
    }

    fn tick(&mut self, t: Tick) {
        match t {
            Tick::StartGroup => self.arm_start_group(),
            Tick::Minute => {
                let was = std::mem::replace(&mut self.st.now, util::local_now());
                let was_day = was.div_euclid(86_400);
                self.remind(was);
                self.look_elsewhere();
                self.dirty |= topic::CLOCK | topic::AGENDA;
                if self.st.now.div_euclid(86_400) != was_day {
                    self.dirty |= topic::GITHUB;
                    if !self.st.cfg.feeds.github.is_empty() {
                        self.later(Tick::Github, 0);
                    }
                }
                self.power();
                self.look_at_keyboard();
                self.screen_time();
                self.expire_clips();
                self.after(Tick::Minute, (60 - self.st.now.rem_euclid(60)) as u64 * 1000 + 20);
            }
            Tick::Clock => {
                self.st.now = util::local_now();
                self.dirty |= topic::SECOND;
                // Right when the second changes, or the clock would now and then skip one.
                let into = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.subsec_millis());
                self.after(Tick::Clock, 1005 - into as u64);
            }
            Tick::Second => {
                if self.st.timers.iter().any(|t| t.over()) {
                    self.timer_done();
                }
                // Include the final tick that draws the completed line, even when no further tick is due.
                let song = self.st.track.as_ref().is_some_and(|t| t.playing && t.duration > 0.0) && (self.progress() || self.music_card());
                self.dirty |= topic::TIMER | if song { topic::MEDIA } else { 0 };
            }
            Tick::Stats => {
                self.looks = self.looks.saturating_add(1);
                let widget = match self.shown.panel.as_ref().map(|p| &p.what) {
                    Some(What::Widget(i)) => Some(*i),
                    _ => None,
                };
                let (disk, gpu) = (self.shows(|i| matches!(i, Island::Disk | Island::System) && self.st.shows_island(i)), self.shows(|i| i == Island::Gpu && self.st.shows_island(i)));
                let (disks, card) = (matches!(widget, Some(Island::Disk | Island::System)), widget == Some(Island::Gpu));
                let ask = stats::Ask {
                    disks: disks || disk,
                    disk_activity: disks || disk && self.st.cfg.bar.disk == DiskShows::Activity,
                    disk_speed: disks || disk && self.st.cfg.bar.disk == DiskShows::Speed,
                    adapter: self.st.cfg.bar.adapter.clone(),
                    gpu: card || gpu,
                    card: self.st.cfg.bar.card.clone(),
                    screen: self.shown.panel.as_ref().filter(|_| card).map_or(0, |p| p.monitor),
                    celsius: card || gpu && self.st.cfg.bar.gpu == GpuShows::Temperature,
                    top: match widget {
                        Some(Island::Memory) => Some(stats::By::Memory),
                        Some(Island::Cpu) => Some(stats::By::Cpu),
                        Some(Island::Gpu) => Some(stats::By::Gpu),
                        Some(Island::System) => match self.st.system_tab {
                            1 => Some(stats::By::Memory),
                            2 => None,
                            _ => Some(stats::By::Cpu),
                        },
                        _ => None,
                    }
                    .map(|by| (by, self.st.wins.iter().map(|w| w.pid).collect())),
                };
                let _ = self.to.stats.send(Some(ask));
            }
            Tick::Song => {
                let t = self.next_track.take();
                self.track(t);
            }
            Tick::Pill => {
                let now = Instant::now();
                let hovered = self.hover.and_then(|(w, slot, _)| {
                    let s = self.screens.iter().find(|s| s.input == w)?;
                    s.surface(slot).is_some_and(|f| matches!(f.what, What::Island(Island::Pill) | What::Note)).then_some((s.m.id, slot))
                });
                expire_toast(&mut self.st, hovered, now);
                if self.st.code.as_ref().is_some_and(|c| c.until <= now) {
                    self.st.code = None;
                    if self.soft && self.panel() == Some(&What::Code) {
                        self.close(false);
                    }
                }
                let pill_held = matches!(self.hover, Some((_, Slot::Bar(Island::Pill), _))) || matches!(&self.grab, crate::input::Grab::Slide(Slide::Volume | Slide::Light | Slide::App(_), ..));
                if pill_held {
                    if let Some(t) = &mut self.st.volume_until {
                        *t = (*t).max(now + crate::input::LEVEL);
                    }
                    if let Some(l) = &mut self.st.light {
                        l.until = l.until.max(now + crate::input::LEVEL);
                    }
                } else {
                    if self.st.volume_until.is_some_and(|t| t <= now) {
                        self.st.volume_until = None;
                        self.st.louder = None;
                    }
                    if self.st.light.is_some_and(|l| l.until <= now) {
                        self.st.light = None;
                    }
                    if self.st.louder.as_ref().is_some_and(|l| l.until <= now) {
                        self.st.louder = None;
                    }
                }
                self.shot_expires();
                self.dirty |= topic::PILL | topic::NOTES;
            }
            Tick::Paste => self.go_on_pasting(),
            Tick::Land => self.land(),
            Tick::Banner => {
                if !self.pending_notes.locked() && self.banner.missed() {
                    wins::let_banner();
                }
            }
            Tick::Level => self.level(),
            Tick::Rested => crate::uia::publish(self),
            Tick::Windows => {
                self.windows();
                self.look_around();
            }
            Tick::Regain => {
                // It did not come back, so the panel would stay open without it.
                let front = wins::foreground();
                if self.shown.panel.is_some() && !self.soft && !self.panel().is_some_and(stays_in_the_middle) && !self.screens.iter().any(|s| s.input == front) {
                    self.close(false);
                }
            }
            Tick::Passing => {
                if let Some(p) = self.passing.take() {
                    let ours = self.screens.iter().any(|s| s.input == p.holder);
                    if ours && wins::foreground() == p.holder && self.shown.panel.is_none() && wins::exists(p.before) {
                        wins::activate(p.before);
                    }
                }
            }
            Tick::Haul => self.haul(),
            Tick::Look => {
                // Win+Shift+Arrow moves a window to another screen without a word.
                let own = self.screens.len() > 1 && self.st.cfg.bar.apps_on != AppsOn::Everywhere;
                if own && self.st.wins.iter().any(|w| wins::monitor_of(w.hwnd) != w.monitor) {
                    self.windows();
                }
                self.look_around();
                // Explorer does not always say so when a strip is gone.
                for s in &mut self.screens {
                    s.check_strip(&self.st);
                }
                if self.to.keyboard.is_some() {
                    // Over a program that runs as administrator no keys are heard.
                    self.look_at_keyboard();
                }
                self.after(Tick::Look, self.pause());
            }
            Tick::Cover => {
                if !self.run.trial {
                    taskbar::cover_again()
                }
            }
            Tick::GuardTimeout => {
                if matches!(self.guard, guard::State::Waiting(_)) {
                    self.guard_lost()
                }
            }
            Tick::Tip => self.show_tip(),
            Tick::Peek => self.peek_now(),
            Tick::Line => self.dirty |= topic::MEDIA,
            Tick::Lyrics => self.ask_lyrics(),
            // Nothing may change between press and release.
            Tick::Keys if !matches!(self.grab, crate::input::Grab::None) => self.after(Tick::Keys, 140),
            // They are laid out for the width the pill has, so it has to be there first.
            Tick::Keys if self.grow.is_some() => self.after(Tick::Keys, 60),
            Tick::Grow => self.grow_pill(),
            Tick::Keys => {
                // While several things play, each has its own in the panel that opens below.
                if let Some((monitor, width)) = self.over_music().filter(|_| !self.st.stacked()) {
                    self.st.keys = Some(Keys { monitor, width, hold: false });
                    self.dirty |= topic::PILL;
                }
            }
            Tick::Unhover => {
                if self.soft && self.shown.menu.is_none() && matches!(self.grab, crate::input::Grab::None) {
                    self.close(false);
                }
                self.close_hover_preview();
            }
            Tick::Reveal => {
                // A window may have come into the corner by now.
                self.look_around();
                if let Some(s) = self.screens.iter().find(|s| s.has_bar && s.side != Side::Here && !self.covered.contains(&s.m.id) && self.at_edge(s)) {
                    self.revealed = Some(s.m.id);
                    self.hide_idle.reset();
                    self.look_around();
                }
            }
            Tick::FullEdge => self.check_full_edge(),
            Tick::Hold => self.finger_held(),
            Tick::Icons => {
                for k in self.missing.due(Instant::now()) {
                    let window = self.st.tasks.iter().find(|t| t.id == k).and_then(|t| t.windows.first().copied());
                    self.to.loader.load(k, window);
                }
                if let Some(t) = self.missing.next() {
                    self.at(Tick::Icons, t);
                }
            }
            Tick::Hop => self.hop(),
            Tick::Switcher => self.open_switcher(),
            Tick::Apps => {
                self.apps_at = None;
                self.refresh_apps();
                self.renew_icons();
                if let Some(ms) = self.apps_again.pop() {
                    self.after(Tick::Apps, ms);
                }
            }
            Tick::Files => {
                let q = self.st.query(Field::Search).trim().to_string();
                if ardor_platform::files::path_query(&q).is_some() || self.st.cfg.search.files && q.chars().count() >= 2 {
                    jobs::files(&self.link, q, self.st.cfg.search.everything);
                }
            }
            Tick::Towns => {
                let q = self.st.draft(Field::Town).trim().to_string();
                if q.chars().count() >= 2 {
                    jobs::towns(&self.link, &q);
                } else if !self.st.towns.is_empty() {
                    self.st.towns.clear();
                    // The settings page, where the town is chosen, listens to these.
                    self.dirty |= topic::VIEW;
                }
            }
            Tick::Rescan => {
                let cmd = match self.panel() {
                    Some(What::Quick(Quick::Wifi)) => net::Cmd::Scan,
                    Some(What::Quick(Quick::Bluetooth)) => net::Cmd::Devices,
                    _ => return,
                };
                let _ = self.to.net.send(cmd);
                self.after(Tick::Rescan, 10_000);
            }
            Tick::Night => {
                if let Some(on) = self.st.night {
                    os::night::switch(on);
                }
                self.st.night = os::night::get();
                self.dirty |= topic::POWER;
            }
            Tick::Devices => {
                let _ = self.to.net.send(net::Cmd::Devices);
                self.cancel(Tick::Receivers);
                // A headset only tells its battery some time after it has connected.
                let secs = if std::mem::take(&mut self.devices.fresh) { 15 } else { 600 };
                self.devices.next = Instant::now() + Duration::from_secs(secs);
                self.look_at_devices();
            }
            Tick::Receivers => {
                let _ = self.to.net.send(net::Cmd::Receivers);
                self.look_at_devices();
            }
            Tick::Weather => {
                if let Some(t) = &self.st.cfg.weather.town {
                    jobs::weather(&self.link, t, self.st.cfg.weather.air);
                    self.after(Tick::Weather, 30 * 60_000);
                }
            }
            Tick::Calendars => {
                let urls = self.st.cfg.feeds.calendars.clone();
                if !urls.is_empty() {
                    jobs::calendars(&self.link, urls);
                    self.after(Tick::Calendars, 30 * 60_000);
                }
            }
            Tick::Github => {
                if !self.st.cfg.feeds.github.is_empty() {
                    jobs::github(&self.link, &self.st.cfg.feeds.github);
                    // On the bar it is looked at all the time.
                    let minutes = if self.st.cfg.bar.zone(Island::Github).is_some() { 15 } else { 60 };
                    self.after(Tick::Github, minutes * 60_000);
                }
            }
            Tick::Limits => {
                let by = match self.panel() {
                    Some(What::Widget(Island::Ai) | What::Settings(Page::Ai)) => Audience::Panel,
                    _ if self.shows(|i| i == Island::Ai) => Audience::Bar,
                    _ => Audience::Nobody,
                };
                jobs::limits(&self.link, &self.st.cfg.ai, by, false);
                self.after(Tick::Limits, if self.st.cfg.bar.zone(Island::Ai).is_some() { 60_000 } else { 600_000 });
            }
            Tick::Agents => {
                Maker::ALL.into_iter().for_each(|by| self.look_at_agents(by));
                if self.st.cfg.alerts.any_agents() {
                    self.after(Tick::Agents, self.pause());
                }
            }
            Tick::Update => {
                if self.st.cfg.general.updates {
                    if !self.st.update.busy() {
                        crate::update::look(&self.link);
                    }
                    self.after(Tick::Update, LOOK);
                }
            }
            Tick::Clean if self.st.update.busy() => {}
            Tick::Clean => crate::update::clean(),
            Tick::Save => self.save(),
            Tick::Reread => self.reread(),
            Tick::Restyle => self.restyle(),
            // Everything is built anew for another size, which would pull a slider from under the pointer.
            Tick::Settled if matches!(self.grab, crate::input::Grab::Slide(..)) => self.after(Tick::Settled, 300),
            Tick::Settled => {
                if let Some(size) = self.st.size.take() {
                    self.set(|c| c.general.size = size);
                }
                self.reserve();
                self.look_around();
            }
            Tick::Display => {
                self.built_in = power::has_panel();
                self.rebuild();
            }
            // Not while Explorer still has a screen to go.
            Tick::Rooms if !taskbar::calm(Duration::from_millis(100)) => self.after(Tick::Rooms, 100),
            Tick::Rooms => self.rooms.follow(),
            Tick::Drives => self.look_for_drives(),
            Tick::Trim => {
                if self.shown.panel.is_none() {
                    self.thin_out();
                    self.gfx.trim();
                    util::give_back();
                }
            }
            Tick::TrayClick => {
                self.tray_click = None;
                let front = wins::foreground();
                let ours = self.screens.iter().any(|s| s.input == front);
                let keeps = self.tray_menu.as_ref().is_some_and(|m| self.keeps_tray_menu(m.pid, front));
                if tray_click_closes(ours, self.soft, keeps) && self.panel().is_some_and(|p| matches!(p, What::Quick(_) | What::Widget(Island::Tray))) {
                    self.close(false);
                }
            }
            Tick::TrayMenu => self.tray_foreground(true),
            Tick::TrayArc => self.tray_arc_tick(),
            Tick::Start => self.replace_start(),
            Tick::Answer => {
                if let Some((id, _)) = self.unanswered.take().filter(|u| u.1 == wins::foreground()) {
                    self.bring_any(&id);
                }
            }
            Tick::Blinks => {
                if self.blinks.rest(Instant::now()) {
                    self.after(Tick::Blinks, REST.as_millis() as u64);
                }
                let blinks = &self.blinks;
                self.st.blinking.retain(|_, i| blinks.on(&(i.hwnd, i.uid)));
                self.dirty |= topic::APPS;
            }
        }
    }

    // What the system says.

    fn event(&mut self, e: Ev) {
        match e {
            Ev::Active(h, on) => {
                if !self.screens.iter().any(|s| s.input == h) {
                    return;
                }
                self.active = on;
                if !on && self.start_hover.is_some_and(|(input, _, _)| input == h && wins::foreground() != h) {
                    self.start_hover = None;
                }
                if self.tray_menu.is_some() {
                    self.tray_foreground(false);
                    return;
                }
                // The first click on an icon may bring its program forward; the second one still needs the icon.
                if !on && self.tray_click.is_some() {
                    return;
                }
                // Clicking anywhere else closes what is open. If it is on another screen, the keyboard has only gone there.
                let here = |p: &Option<Panel>| p.as_ref().is_some_and(|p| self.screen(p.monitor).is_none_or(|s| s.input == h));
                // The first steps and the switcher are in the middle of the screen and stay next to the others. Settings
                // gives way as a window that is minimised does, and is back at its page when it is opened again.
                if !on && !self.soft && here(&self.shown.panel) && !self.panel().is_some_and(stays_in_the_middle) {
                    // Only once: a game that wants the keyboard back must get it.
                    let opened = self.took_from_game.take().map(|t| t.elapsed());
                    if lost_to_nobody(opened, wins::minimized(self.before), clicked()) {
                        win::focus(h);
                        self.after(Tick::Regain, 500);
                        return;
                    }
                    self.close(false);
                } else if !on {
                    if here(&self.shown.menu) {
                        self.close_menu();
                    }
                    if matches!(self.panel(), Some(What::Settings(_) | What::Welcome(_))) {
                        // What is typed now goes elsewhere.
                        self.set_field(None);
                    }
                }
            }
            Ev::Shell(code, h) => self.shell(code, h),
            Ev::Clipboard => {
                if self.st.cfg.feeds.clipboard {
                    let _ = self.to.clips.send(());
                }
            }
            Ev::Settings(what) => {
                // SPI_SETDESKWALLPAPER
                if what == 0x14 {
                    self.wallpaper();
                }
                // SPI_SETWORKAREA
                if what == 0x2F && !self.run.trial {
                    self.later(Tick::Rooms, 200);
                }
                let dark = util::all_dark();
                if std::mem::replace(&mut self.st.all_dark, dark) != dark {
                    self.dirty |= topic::POWER;
                }
                let (look, contrast, cleartype) = (util::system_look(), util::contrast(), util::cleartype());
                if (look, contrast, cleartype) != (self.st.look, self.st.contrast, self.st.cleartype) {
                    (self.st.look, self.st.contrast, self.st.cleartype) = (look, contrast, cleartype);
                    self.look();
                    self.restyle();
                    self.wallpaper();
                }
                self.region();
                self.look_at_keyboard();
                self.after(Tick::Display, 400);
            }
            Ev::Display => self.after(Tick::Display, 400),
            Ev::Plugged => self.after(Tick::Drives, 500),
            Ev::Resumed => {
                self.after(Tick::Display, 800);
                self.after(Tick::Minute, 0);
                for t in [Tick::Weather, Tick::Calendars, Tick::Github] {
                    self.later(t, 8000);
                }
                let _ = self.to.net.send(net::Cmd::Refresh);
                self.device_came(3000);
                self.power();
                self.refresh_power();
            }
            Ev::Visible(on) => self.visibility(on && !self.pending_notes.locked()),
            Ev::Locked(locked) => {
                if locked {
                    self.pending_notes.lock();
                    self.banner.cancel_replay();
                } else if let Some(round) = self.pending_notes.unlock() {
                    if self.to.notes.is_some() && !self.st.notes_denied {
                        self.to.notes(notify::Cmd::Check(round));
                    } else {
                        self.pending_notes.clear();
                    }
                    // A banner may have arrived while the lock screen was still up.
                    if wins::NO_BANNERS.load(Relaxed) {
                        wins::check_banner();
                        self.later(Tick::Banner, 2500);
                    }
                }
                self.visibility(!locked);
            }
            Ev::Power => {
                if self.power() {
                    self.refresh_power();
                }
            }
            Ev::Saver(bit, on) => {
                let was = self.st.saving();
                self.st.saver = self.st.saver & !bit | if on { bit } else { 0 };
                if self.st.saving() != was {
                    self.look();
                    self.restyle();
                    self.wallpaper();
                }
                if self.power() {
                    self.refresh_power();
                }
            }
            Ev::Plan => {
                let _ = self.to.power.send(power::Pick::Refresh);
            }
            Ev::Brightness(v) => {
                let was = self.st.bright.replace(v);
                ardor_platform::indicator::told(v, was.is_some_and(|b| b != v));
                // The slider in the panel follows.
                if matches!(self.panel(), Some(What::Quick(_))) && !matches!(&self.grab, crate::input::Grab::Slide(Slide::Brightness(_) | Slide::Light, ..)) {
                    let _ = self.to.light.send(power::Cmd::Refresh);
                }
                if was.is_none() {
                    self.dirty |= topic::VIEW;
                }
            }
            Ev::Explorer => {
                // Each of our windows hears this, and also when the tray asks programs for their icons. Every strip that is
                // given back and asked for again moves maximised windows and the icons of the desktop.
                let now = taskbar::main_bar();
                if now != 0 && std::mem::replace(&mut self.explorer, now) != now {
                    ardor_platform::indicator::wake();
                    // A new taskbar knows nothing about the old one, nor about our strips.
                    if !self.run.trial {
                        taskbar::cover_again();
                    }
                    for s in &mut self.screens {
                        s.forget_strip();
                    }
                    self.reserve();
                }
                self.after(Tick::Cover, 1500);
            }
            Ev::Strip => {
                for s in &mut self.screens {
                    s.check_strip(&self.st);
                }
            }
            Ev::Ending => {
                // Windows may end the session before the next tick or the end of the loop.
                self.commit_field();
                if let Some(size) = self.st.size.take() {
                    self.set(|c| c.general.size = size);
                }
                self.screen_time();
                self.save_now();
            }
            Ev::Call(Call::Quit) => self.quit(),
            Ev::Call(Call::Show) => {
                self.st.settings_anchor = None;
                self.open(What::Settings(self.st.settings_page), None, None)
            }
            Ev::Drop(h, load, at, files, pictures, text) => self.dropped(h, load, at, files, pictures, text),
            Ev::Drag(h, load, at) => self.dragged(h, load, at),
            Ev::Ask(h, n, a) => self.asked(h, n, a),
            e => self.input(e),
        }
    }

    fn shell(&mut self, code: u32, h: isize) {
        const ACTIVATED: [u32; 2] = [4, 0x8004];
        /// The title or the icon of a window is another one.
        const REDRAW: u32 = 6;
        const FLASH: u32 = 0x8006;
        const LANGUAGE: u32 = 8;
        if code == LANGUAGE {
            return self.look_at_keyboard();
        }
        if code == FLASH && self.pass_to(h) {
            return;
        }
        if code == FLASH {
            let root = wins::root_owner(h);
            let front = wins::foreground();
            let front_root = if front != 0 { wins::root_owner(front) } else { 0 };
            let front_is_ours = self.screens.iter().any(|s| s.input == front || s.input == front_root);
            let flashing_app = self.st.owner.get(&h).cloned();
            let front_pid = if front != 0 && !front_is_ours && !self.st.owner.contains_key(&front_root) && !self.st.owner.contains_key(&front) { wins::app_pid(front) } else { 0 };
            let active_app = active_app_id(&self.st, front, front_root, front_is_ours, front_pid);
            match flash_action(h, root, self.st.active, front, front_root, flashing_app.as_deref(), active_app.as_deref()) {
                FlashAction::Ignore => {}
                action => {
                    // It may still be amber from the message before.
                    let anew = self.flashing.lit(h, Instant::now());
                    if self.st.attention.insert(h) || anew {
                        // Only a window on the bar has an icon to mark. Others may flash all day, as a hidden one of WSL does every second.
                        if let Some(id) = flashing_app {
                            self.dirty |= topic::APPS;
                            if action == FlashAction::Notify {
                                self.poke(&self.st.icon_of(&id, h), Poke::Hop(LEAP));
                                self.flashes(&id);
                            }
                        }
                        self.glow_edge(Some(wins::monitor_of(h)));
                    }
                }
            }
            return;
        }
        if ACTIVATED.contains(&code) {
            self.activated();
            // Nothing of ours goes above what has just taken the whole screen: a game may lose it again over that. Nor above the
            // picture a screenshot tool has put there, or what is open would be seen twice.
            let full = wins::fullscreen(wins::foreground());
            for s in self.screens.iter().filter(|s| full != Some(s.m.id) && !wins::hidden(s.input, s.m.id)) {
                // A tray app's own popup must be free to appear over Quick settings.
                if self.tray_menu.as_ref().is_none_or(|menu| menu.input != s.input) {
                    s.raise();
                }
            }
        }
        // Some programs count in their title, many times a second. A window that is not known yet cannot wait: it may have
        // had no title until now.
        let only_words = code == REDRAW && self.st.owner.contains_key(&h);
        self.after(Tick::Windows, if only_words { 500 } else { 40 });
    }
    fn visibility(&mut self, on: bool) {
        self.screen_time();
        self.visible = on;
        self.look_at_keyboard();
        self.dirty |= topic::CLOCK;
        if on {
            self.after(Tick::Display, 1500);
            // One more look, once Windows has settled what a locked session left behind.
            self.after(Tick::Display, 5000);
            self.after(Tick::Look, 0);
            if self.st.cfg.alerts.any_agents() {
                self.after(Tick::Agents, 0);
            }
        }
    }
    /// How long until the next look at something that does not say when it changes. While nobody can see the screen that
    /// is seldom, but not never.
    fn pause(&self) -> u64 {
        if self.visible {
            2000
        } else {
            30_000
        }
    }
    /// One has connected or left, or may have. See to it after `ms`.
    fn device_came(&mut self, ms: u64) {
        (self.devices.next, self.devices.fresh) = (Instant::now() + Duration::from_millis(ms), true);
        self.cancel(Tick::Devices);
        self.look_at_devices();
    }
    /// The rings for batteries hear at once who comes and goes. What is left in them is read now and then, while they are seen.
    fn look_at_devices(&mut self) {
        let on = self.st.cfg.status.devices && self.visible;
        if on != self.devices.watched {
            (self.devices.watched, self.devices.next) = (on, Instant::now());
            let _ = self.to.net.send(net::Cmd::WatchDevices(on));
        }
        let shown = on && self.shows(|i| i == Island::Status) && !self.game;
        if shown {
            self.at(Tick::Devices, self.devices.next);
        } else {
            self.cancel(Tick::Devices);
        }
        // A USB receiver stays present when its mouse goes to sleep and wakes up.
        if shown && !self.st.net.receivers.is_empty() {
            self.after(Tick::Receivers, if self.st.net.receivers.iter().any(|d| !d.connected) { 15_000 } else { 60_000 });
        } else {
            self.cancel(Tick::Receivers);
        }
    }
    /// See what is plugged in, if anybody wants to know.
    fn look_for_drives(&self) {
        if self.st.cfg.quick.drives {
            jobs::drives(&self.link);
        }
    }
    /// See what the window in front is typed into with, if anybody can see the answer.
    pub fn look_at_keyboard(&mut self) {
        let on = self.st.cfg.status.keyboard != Shows::Never && self.st.cfg.status.names_keyboard(&keyboard::ids());
        let seen = on && self.visible && !self.game;
        let two_ways = self.st.keyboard.layouts.iter().any(|l| ardor_core::keyboard::writes_two_ways(l.id));
        keys::LANGUAGE.store(seen as u8 + (seen && two_ways) as u8, Relaxed);
        if !on {
            if self.to.keyboard.take().is_some() {
                self.st.keyboard = Default::default();
                self.dirty |= topic::KEYBOARD;
            }
            return;
        }
        if seen {
            // Our menu has the keyboard only for a moment, and is about the window behind it.
            let window = if self.shown.menu.is_some() && self.before != 0 { self.before } else { wins::foreground() };
            self.ask_keyboard(keyboard::Ask::Look(window));
        }
    }
    fn ask_keyboard(&mut self, a: keyboard::Ask) {
        let to = self.to.keyboard.get_or_insert_with(|| keyboard::start(self.link.post(Msg::Keyboard)));
        let _ = to.send(a);
    }
    /// Let a window type with another layout.
    pub fn type_with(&mut self, window: isize, id: isize) {
        self.ask_keyboard(keyboard::Ask::Choose(window, id));
    }
    /// Toggle native / Latin input mode (e.g. 中/英) for a window's IME.
    pub fn toggle_keyboard_mode(&mut self, window: isize) {
        self.ask_keyboard(keyboard::Ask::ToggleMode(window));
    }
    /// The next one for the window in front, or the one before.
    pub fn next_layout(&mut self, by: i32) {
        self.ask_keyboard(keyboard::Ask::Next(wins::foreground(), by));
    }
    fn typed_with(&mut self, now: keyboard::Now) {
        let was = std::mem::replace(&mut self.st.keyboard, now);
        let now = &self.st.keyboard;
        // Another window may well have another language. That is no news, only a change is.
        if self.st.cfg.status.keyboard_pill && was.id != 0 && was.id != now.id && was.window == now.window {
            let name = now.layout().map_or(String::new(), |l| l.name.clone());
            self.st.hush();
            self.st.keyboard_until = Some(Instant::now() + Duration::from_millis(1500));
            crate::uia::announce(self, &name);
        }
        if self.st.keyboard.refused {
            self.say(tr("Keyboard language"), tr("That did not work"));
        }
        self.dirty |= topic::KEYBOARD;
    }
    /// Something is about to be started: its window is to have the keyboard.
    pub fn expect(&mut self) {
        let known = self.st.wins.iter().filter(|w| !w.minimized).map(|w| w.hwnd).collect();
        let holder = wins::foreground();
        self.passing = Some(Passing { holder, before: self.before, known });
        // Started from the bar, the keyboard is with another program, where somebody may go on typing.
        let ours = self.screens.iter().any(|s| s.input == holder);
        self.later(Tick::Passing, if ours { 15_000 } else { 5000 });
        wins::let_forward();
    }
    /// This is the window that was started, or one that wants to come forward and may not.
    fn pass_to(&mut self, h: isize) -> bool {
        let Some(p) = self.passing.take() else { return false };
        self.cancel(Tick::Passing);
        // Somebody else has the keyboard by now, most likely the right one.
        let front = wins::foreground();
        let still = front == p.holder && h != p.holder;
        // One that came by itself can still be covered.
        if still || front == h {
            wins::activate(h);
        }
        still
    }
    /// Tell Windows where the icons of the windows are, so that they go there when they are minimised.
    fn aim(&self) {
        let ours = self.st.cfg.general.replace_taskbar && !self.run.trial && self.visible && !self.game;
        let at = |w: &wins::Win| {
            let monitor = if self.st.cfg.bar.all_screens { w.monitor } else { self.st.main };
            let icon = self.screens.iter().find(|s| s.m.id == monitor)?.icon(&self.st.stands_in(self.st.owner.get(&w.hwnd)?))?;
            Some((w.hwnd, icon))
        };
        win::aim(self.st.wins.iter().filter(|_| ours).filter_map(at).collect());
    }
    /// Let the icon of an app feel something, wherever it can be seen.
    pub fn poke(&mut self, id: &str, p: Poke) {
        // It was pressed, so at least it has to come back.
        let p = if self.st.cfg.bar.hop { p } else { Poke::Up };
        let id = self.st.stands_in(id);
        for s in self.screens.iter_mut().filter(|s| s.side == Side::Here) {
            let _ = s.with(&self.st, self.motion, Slot::Bar(Island::Apps), |cx, s| s.page.poke(cx, &id, p));
        }
    }
    /// The icon hops until the app has a new window, or it takes too long.
    pub fn starts(&mut self, id: &str) {
        let had = self.open_windows(id);
        self.starting.retain(|s| s.0 != id);
        // An app that is open already may only come to the front.
        self.starting.push((id.into(), had, if had > 0 { 2 } else { 8 }));
        self.later(Tick::Hop, 0);
    }
    fn open_windows(&self, id: &str) -> usize {
        self.st.tasks.iter().find(|t| t.id == id).map_or(0, |t| t.windows.len())
    }
    fn hop(&mut self) {
        let mut list = std::mem::take(&mut self.starting);
        list.retain_mut(|(id, had, left)| {
            let on = *left > 0 && self.open_windows(id) <= *had;
            if on {
                *left -= 1;
                self.poke(id, Poke::Hop(LEAP));
            }
            on
        });
        self.starting = list;
        let time = self.motion.hop();
        if !self.starting.is_empty() && !time.is_zero() {
            self.after(Tick::Hop, time.as_millis() as u64 + 40);
        }
    }
    /// Another window came to the front.
    fn activated(&mut self) {
        let front = wins::foreground();
        let h = wins::root_owner(front);
        if self.screens.iter().any(|s| s.input == h) || h == 0 {
            return;
        }
        // A window can belong to another one and still have a place of its own in the list.
        let own = self.st.wins.iter().any(|w| w.hwnd == front);
        ardor_core::tasks::used(&mut self.recent, if own { front } else { h });
        let mut cleared = self.st.attention.remove(&h);
        if front != h {
            cleared |= self.st.attention.remove(&front);
        }
        if self.st.active != h {
            self.screen_time();
            self.st.active = h;
            if let Some(id) = self.st.owner.get(&h) {
                self.st.blinking.remove(id);
            }
            self.dirty |= topic::APPS;
        } else if cleared {
            self.dirty |= topic::APPS;
        }
        // The time goes to the browser, not to a profile that may be gone tomorrow.
        self.used.0 = self.st.owner.get(&h).map(|id| self.st.profile(id).map_or(id, |p| &p.app).clone()).unwrap_or_default();
        if (self.st.cfg.search.recent_first && self.st.cfg.search.apps_as == AppsAs::Grid || self.st.cfg.search.recent_apps)
            && self.st.app(&self.used.0).is_some()
            && self.st.screen.remember(&self.used.0)
        {
            self.unsaved.screen = true;
            self.after(Tick::Save, 60_000);
        }
    }

    fn track(&mut self, t: Option<media::Track>) {
        let st = &mut self.st;
        match t.as_ref().and_then(|t| t.cover.as_ref()) {
            Some(p) if st.cover.as_ref().is_some_and(|c| std::sync::Arc::ptr_eq(&c.0, p)) => {}
            Some(p) => {
                let tint = ardor_core::color::accent(&p.rgba());
                st.cover = Some((p.clone(), Bitmap::new(p.w, p.h, p.bgra.clone()), tint));
            }
            None => st.cover = None,
        }
        // Whoever points at the pill sees the song, and it is not to jump under the pointer.
        if let Some(d) = st.song_news(t.as_ref()).filter(|_| st.keys.is_none()) {
            st.song_until = Some(Instant::now() + d);
            for s in &self.screens {
                s.land(Island::Pill, self.motion);
            }
        }
        st.silent = t.as_ref().filter(|t| !t.playing).map(|_| st.silent.unwrap_or_else(Instant::now));
        st.track = t;
        self.dirty |= topic::MEDIA;
        self.lyrics();
        if self.st.track.is_none() && self.panel() == Some(&What::Player) {
            self.close(false);
        }
    }

    pub fn message(&mut self, m: Msg) {
        let st = &mut self.st;
        match m {
            Msg::GuardReady(reply) => {
                if !self.quit && self.guard.accept(reply, Instant::now()) {
                    self.cancel(Tick::GuardTimeout);
                    self.run.trial = false;
                    self.take_over();
                    self.banners();
                }
            }
            Msg::GuardLost => self.guard_lost(),
            // Ignore events queued by hooks that were stopped on losing the watcher.
            Msg::Key(_) | Msg::Tray(_) if self.run.trial => {}
            Msg::Key(k) => self.key(k),
            Msg::EdgeWheel(delta) => self.edge_wheel(delta),
            Msg::Players(players) => {
                st.players = players;
                self.dirty |= topic::PLAYERS;
            }
            Msg::Playlist(songs) => {
                let mut old = std::mem::take(&mut st.songs);
                st.songs = songs
                    .into_iter()
                    .map(|song| {
                        let cover = song.cover.clone().map(|p| {
                            let had = old.iter().position(|o| o.cover.as_ref().is_some_and(|c| std::sync::Arc::ptr_eq(&c.0, &p)));
                            had.and_then(|i| old.swap_remove(i).cover).unwrap_or_else(|| {
                                let tint = ardor_core::color::accent(&p.rgba());
                                (p.clone(), Bitmap::new(p.w, p.h, p.bgra.clone()), tint)
                            })
                        });
                        Playing { song, cover }
                    })
                    .collect();
                self.dirty |= topic::MEDIA;
                if self.st.songs.is_empty() && self.panel() == Some(&What::Players) {
                    self.close(false);
                }
            }
            Msg::Track(t) => {
                if st.between_songs(t.as_ref(), self.shown.panel.is_some() || st.keys.is_some()) {
                    self.next_track = t;
                    self.after(Tick::Song, 350);
                } else {
                    self.cancel(Tick::Song);
                    self.track(t);
                }
            }
            Msg::Songs(key, found) => {
                if found.is_some() {
                    self.songs.insert(key, found);
                } else {
                    self.songs.remove(&key);
                    if self.st.music().is_some_and(|t| song_key(t) == key) {
                        // Not at once, or a server in trouble would hear from us all the time.
                        self.wish = key;
                        self.later(Tick::Lyrics, 60_000);
                    }
                }
                self.lyrics();
            }
            Msg::Levels(v) => {
                let playing = st.track.as_ref().is_some_and(|t| t.playing);
                let Some(v) = active_levels(self.listening.is_some(), playing, v) else { return };
                st.levels = v;
                let flat = v == [0.0; os::audio::BANDS];
                for s in self.screens.iter().filter(|s| flat || s.has_wave()) {
                    s.levels(&v, Duration::from_millis(60));
                }
            }
            Msg::Route((exe, answer)) => {
                // Not if the list was closed in the meantime, or is that of another program.
                if st.outputs.as_ref().is_some_and(|o| o.0 == exe) {
                    let failed = answer.is_none();
                    st.outputs = match answer {
                        Some(route::Answer::Output(id)) => Some((exe, Some(id))),
                        Some(route::Answer::Gone) | None => None,
                    };
                    self.dirty |= topic::SOUND;
                    if failed {
                        // Windows still can, on a page of its own.
                        self.expect();
                        self.close(false);
                        util::thread("open", || {
                            util::open("ms-settings:apps-volume");
                        });
                    }
                }
            }
            Msg::Sound(mut s) => {
                let stepped = s.stepped.take();
                // While a slider is being dragged it knows better.
                let mine = matches!(&self.grab, crate::input::Grab::Slide(Slide::Volume | Slide::App(_), ..));
                if !mine && st.sound != s {
                    let turned = st.sound.device == s.device && (st.sound.volume, st.sound.muted) != (s.volume, s.muted);
                    ardor_platform::indicator::volume_ends(s.volume <= 0.0 || s.volume >= 1.0);
                    st.sound = s;
                    self.dirty |= topic::SOUND;
                    // The first news only says how things are.
                    let there = std::mem::replace(&mut self.output, self.st.sound.device.clone());
                    if let Some(d) = self.st.sound.devices.iter().find(|d| !there.is_empty() && d.id != there && d.id == self.st.sound.device) {
                        let (glyph, name) = (if d.headphones { g::HEADPHONES } else { g::SPEAKER }, d.name.clone());
                        self.hint(glyph, &name, "");
                    }
                    if turned && self.bubble.1.volume(Instant::now()) {
                        self.instead_of_bubble();
                    }
                }
                if let Some((exe, v)) = stepped {
                    self.app_volume_shown(&exe, v);
                }
            }
            // One connection is reported many times.
            Msg::Device => self.device_came(1500),
            Msg::Brightness(v) => {
                if self.tells_brightness() {
                    self.brightness_shown(v);
                }
            }
            Msg::Net(mut n) => {
                if n.switched != self.switched {
                    n.keep_switches(&st.net);
                }
                if st.net != n {
                    // A battery that has just run low is named once, until it has been charged again.
                    let low = if st.cfg.status.devices { ardor_core::bluetooth::low(&n.devices, &mut self.devices.told) } else { vec![] };
                    st.net = n;
                    self.dirty |= topic::NET;
                    for (name, percent) in low {
                        self.say(tr("Battery"), &format!("{name} · {}", ardor_core::i18n::percent(percent)));
                    }
                }
            }
            Msg::Screens(v) => {
                if !matches!(&self.grab, crate::input::Grab::Slide(Slide::Brightness(_) | Slide::Light, ..)) {
                    st.screens = v;
                    self.dirty |= topic::SOUND;
                }
            }
            Msg::Schemes((mode, plans)) => {
                if (st.mode, &st.plans) != (mode, &plans) {
                    (st.mode, st.plans) = (mode, plans);
                    self.dirty |= topic::POWER;
                }
            }
            Msg::InUse(v) => {
                st.in_use = v;
                self.dirty |= topic::PRIVACY;
            }
            Msg::Xbox(on) => {
                if self.xbox != on {
                    self.xbox = on;
                    self.reserve();
                    self.look_around();
                }
            }
            // It may still be on its way when nobody wants to know any more.
            Msg::Keyboard(now) if self.to.keyboard.is_some() => self.typed_with(now),
            Msg::Keyboard(_) => {}
            Msg::Desks(d) => {
                self.st.desks = d;
                self.dirty |= topic::APPS;
            }
            Msg::Aids(v) => {
                st.aids.found(v);
                self.dirty |= topic::POWER;
            }
            Msg::Aid(aid, on) => {
                st.aids.answered(aid, on);
                self.dirty |= topic::POWER;
            }
            Msg::Notes(e) => self.notes(e),
            Msg::Tray(e) => self.tray(e),
            Msg::Numbers(n) => {
                st.numbers = n;
                self.dirty |= topic::APPS;
            }
            Msg::NotSaved(p) => self.not_saved(&p),
            Msg::Windows(wins::Change::List) => self.after(Tick::Windows, 40),
            Msg::Windows(wins::Change::Foreground) => {
                self.tray_foreground(false);
                self.replace_start();
                self.look_at_keyboard();
                if self.game {
                    self.after(Tick::Windows, 40);
                }
            }
            Msg::Windows(wins::Change::Moved) => self.after(Tick::Look, 60),
            Msg::Windows(wins::Change::Banner) => {
                self.to.notes(notify::Cmd::Look);
                if self.banner.shown(Instant::now()) {
                    wins::let_banner();
                }
                self.later(Tick::Banner, 2500);
            }
            Msg::Windows(wins::Change::Bubble(h)) => {
                self.bubble.0 = h;
                if self.bubble.1.window(Instant::now()) || ardor_platform::indicator::volume_end(h) {
                    self.instead_of_bubble();
                }
            }
            Msg::Windows(wins::Change::Capture(h)) => {
                for s in &mut self.screens {
                    s.go_below(h);
                }
            }
            Msg::Windows(wins::Change::Taskbar) => {
                if !self.run.trial {
                    taskbar::cover();
                    self.after(Tick::Cover, 300);
                }
            }
            Msg::Stats(s, top) => {
                let was = views::bar::meters(st);
                st.cpu.push_back(s.cpu);
                st.traffic.push_back((s.down as f32, s.up as f32));
                // A hidden graphics island asks nobody: the empty answer must not wipe the curve or the last readings.
                let asking_gpu = matches!(self.shown.panel.as_ref().map(|p| &p.what), Some(What::Widget(Island::Gpu)))
                    || (self.visible && st.shows_island(Island::Gpu) && self.screens.iter().any(|s| s.side == Side::Here && s.bar.iter().any(|b| b.0 == Island::Gpu)));
                let keep_gpu = keep_gpu(asking_gpu, s.gpus.len());
                if keep_gpu {
                    st.gpu.next(s.gpus.iter().map(|g| (g.id, g.load)), 60);
                }
                while st.cpu.len() > 60 {
                    st.cpu.pop_front();
                }
                while st.traffic.len() > 60 {
                    st.traffic.pop_front();
                }
                let old_gpus = if asking_gpu { vec![] } else { std::mem::take(&mut st.stats.gpus) };
                st.stats = s;
                if !old_gpus.is_empty() && st.stats.gpus.is_empty() {
                    st.stats.gpus = old_gpus;
                }
                if let Some(t) = top {
                    st.top = t;
                }
                let was_mem = st.memory_alert.visible();
                if st.cfg.bar.memory_alert {
                    let sample = (st.stats.mem_total > 0).then(|| views::bar::part(st.stats.mem_used, st.stats.mem_total));
                    let hold = matches!(self.hover, Some((_, Slot::Bar(Island::Memory), _))) || matches!(self.shown.panel.as_ref().map(|p| &p.what), Some(What::Widget(Island::Memory)));
                    st.memory_alert.update(st.started.elapsed().as_millis() as u64, sample, hold, ardor_core::alert::Rule::MEMORY);
                } else {
                    st.memory_alert.reset();
                }
                let alert_changed = st.memory_alert.visible() != was_mem;
                // A curve always moves on, and a panel shows more than the bar.
                self.dirty |= if matches!(self.shown.panel.as_ref().map(|p| &p.what), Some(What::Widget(_))) {
                    topic::STATS
                } else {
                    views::bar::meters(st).iter().zip(&was).filter(|(now, was)| now != was).fold(views::bar::curves(st), |all, (m, _)| all | m.0)
                };
                if alert_changed {
                    self.dirty |= topic::VIEW | topic::MEMORY;
                }
                // The next look is planned when something is painted, and numbers that say the same as before are not.
                if self.dirty == 0 {
                    self.demand();
                }
            }
            Msg::Copied(c) => self.copied(c),
            Msg::Brought(all, text) => self.brought(all, text),
            Msg::Downloaded(d) => self.downloaded(d),
            Msg::Dragged => self.drag_on(),
            Msg::Taken(yes) => self.taken(yes),
            Msg::Unheard(id) => {
                self.unanswered = None;
                self.show(&id);
            }
            Msg::NotOpened(name) => self.say(tr("That did not work"), &name),
            Msg::Dropped(all, after, monitor) => self.pin_dropped(&all, after.as_deref(), monitor),
            Msg::Icon(k, p) => {
                let have = st.icons.borrow().get(&k).is_some_and(Option::is_some);
                if p.is_none() && have {
                    // A later answer of an older try: what is there is better.
                    self.missing.found(&k);
                } else {
                    // Whatever is still in use will be asked for again.
                    if st.icons.borrow().len() > 500 {
                        st.icons.borrow_mut().retain(|k, _| k.starts_with("tray:"));
                    }
                    if p.is_some() {
                        self.missing.found(&k);
                    } else if st.tasks.iter().any(|t| t.id == k) || st.apps.iter().any(|a| a.id == k) || st.start_pins().contains(&k) {
                        // Icons of apps may not be had right after the start; those of Start matter before one opens it.
                        self.missing.failed(&k, Instant::now());
                    }
                    st.icons.borrow_mut().insert(k, p.map(|p| Bitmap::new(p.w, p.h, p.bgra)));
                    self.dirty |= topic::ICONS;
                    if let Some(t) = self.missing.next() {
                        self.at(Tick::Icons, t);
                    }
                }
            }
            Msg::StartPins(v) => {
                let v = v.unwrap_or_default();
                if v.is_empty() {
                    return self.say(tr("That did not work"), tr("Windows does not tell what is pinned there"));
                }
                let apps: Vec<(&str, &str)> = st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
                let shared = shared(&st.apps);
                let ids: Vec<String> = v.iter().map(|p| ardor_core::tasks::mend_pin(&p.id, &v, &apps, &shared)).collect();
                // The pins of the bar, which Start shows until it has its own, are on the bar anyway.
                self.set(|c| {
                    let pins = c.bar.start_pins.get_or_insert_default();
                    ids.iter().for_each(|id| pins.set_pin(id, true));
                });
                self.say(tr("The pins are in Start now"), "");
            }
            Msg::Apps(v) => {
                if st.apps == v {
                    return;
                }
                let gone = st.apps.iter().filter(|a| !v.iter().any(|b| b.id == a.id));
                // Before Windows knew a new app there was at best the icon of its window to be had. The first list
                // is no news, though: only what could not be found comes again.
                let first = st.apps.is_empty();
                let new = v.iter().filter(|a| !st.apps.iter().any(|b| b.id == a.id));
                let new = new.filter(|a| !first || matches!(st.icons.borrow().get(&a.id), Some(None)));
                let other: Vec<String> = gone.chain(new).map(|a| a.id.clone()).collect();
                if !other.is_empty() {
                    st.icons.borrow_mut().retain(|k, _| !other.contains(k));
                    self.dirty |= topic::ICONS;
                }
                st.apps = v;
                if first {
                    // Have the pictures Start is going to show ready before it opens.
                    st.wanted.borrow_mut().extend(crate::icons::warm(st));
                }
                self.mend_pins();
                self.windows();
                self.refresh_search();
                self.dirty |= topic::APPS | topic::SEARCH;
            }
            // Whoever writes may not be done yet.
            Msg::DataChanged => self.after(Tick::Reread, 300),
            Msg::AppsChanged => {
                self.apps_changed(1200);
            }
            Msg::Uninstalled(_, name, Err(e)) => self.say(&pair(tr("That did not work"), name), &e),
            Msg::Uninstalled(id, name, Ok(())) => {
                st.apps.retain(|a| a.id != id);
                st.icons.borrow_mut().remove(&id);
                let taskbar = st.taskbar_pins.clone();
                self.set(|c| {
                    ardor_core::removal::uninstalled(&mut c.bar, &taskbar, &id);
                    c.bar.screen_pins.values_mut().for_each(|v| v.retain(|p| *p != id));
                });
                self.windows();
                self.refresh_search();
                self.dirty |= topic::APPS | topic::SEARCH | topic::ICONS;
                // Its shortcut may go a moment later, so rescan once it has settled.
                self.apps_changed(2000);
                self.say(&tr("{} is uninstalled").replace("{}", &name), "");
            }
            Msg::Pins(v) => {
                st.taskbar_pins = v.iter().map(|p| p.id.clone()).collect();
                st.shortcuts = v;
                self.mend_pins();
                self.windows();
            }
            Msg::Name(exe, name) => {
                st.names.insert(exe, name);
                self.dirty |= topic::APPS | topic::STATS;
            }
            Msg::Recent(v) => {
                st.recent = v;
                self.dirty |= topic::SEARCH;
            }
            Msg::Documents(turn, pinned, mut files) => {
                files.retain(|f| pinned.iter().all(|p| p.args != *f));
                if jobs::DOCUMENTS.counts(turn) && self.shown.menu.is_some() && !(pinned.is_empty() && files.is_empty()) {
                    let recent = Group { title: tr("Recent").into(), jumps: ardor_core::jumps::documents(files) };
                    st.jumps.splice(..0, [Group { title: tr("Pinned").into(), jumps: pinned }, recent]);
                    self.dirty |= topic::VIEW;
                }
            }
            Msg::Files(q, v) => {
                if st.query(Field::Search).trim() == q {
                    st.results.retain(|h| !matches!(h.icon, IconRef::File(_)));
                    st.results.extend(v.iter().map(crate::search::file_hit));
                    crate::search::sort(&mut st.results);
                    self.dirty |= topic::SEARCH;
                }
            }
            Msg::Reads(yes) => {
                st.reads = Some(yes);
                self.dirty |= topic::LISTS;
            }
            Msg::Words(found) => self.words(found),
            Msg::CodeRead(found) => self.code_read(found),
            Msg::Weather(turn, _) if !jobs::WEATHER.counts(turn) => {}
            Msg::Towns(turn, _) | Msg::Here(turn, _) if !jobs::TOWNS.counts(turn) => {}
            Msg::Events(turn, _) if !jobs::CALENDARS.counts(turn) => {}
            Msg::Github(turn, _) if !jobs::GITHUB.counts(turn) => {}
            Msg::Weather(_, w) => match w {
                Some(w) => {
                    st.weather = Some(w);
                    self.dirty |= topic::WEATHER;
                }
                // Perhaps there is no network yet.
                None => self.later(Tick::Weather, 60_000),
            },
            Msg::Here(_, Some((lat, lon))) => {
                let town = ardor_core::feeds::Town { name: tr("Where I am").into(), region: String::new(), lat, lon };
                self.set(|c| c.weather.town = Some(town));
            }
            Msg::Here(..) => self.say(tr("Windows does not tell where you are"), tr("Allow location access for desktop apps")),
            Msg::Towns(_, v) => {
                // A short or emptied field has no results, even when an answer arrives late.
                if st.draft(Field::Town).trim().chars().count() >= 2 {
                    st.towns = v;
                } else {
                    st.towns.clear();
                }
                self.dirty |= topic::VIEW;
            }
            Msg::Events(_, v) => {
                st.events = v;
                self.dirty |= topic::AGENDA;
            }
            Msg::Github(_, v) => {
                if st.github != v {
                    st.github = v;
                    self.dirty |= topic::GITHUB;
                }
            }
            Msg::Limits(accounts, found) => {
                if st.found.codex_since != found.codex_since {
                    // A new account's lower usage is not a reset of the previous plan.
                    self.used_up.retain(|(id, _, _), _| id != "codex");
                }
                if st.accounts != accounts || st.found != found || st.limits_busy {
                    (st.accounts, st.found) = (accounts, found);
                    st.limits_busy = false;
                    self.dirty |= topic::LIMITS;
                }
                self.limits();
            }
            Msg::LimitsFailed => {
                if st.limits_busy {
                    st.limits_busy = false;
                    self.dirty |= topic::LIMITS;
                }
            }
            // Not at once, as many write in pieces.
            Msg::MoreLimits => self.after(Tick::Limits, 1000),
            Msg::Release(a) => self.newest(a),
            Msg::Fetched(v) => {
                if st.update.busy() {
                    st.update.stage = Stage::Fetching(v);
                    self.dirty |= topic::UPDATE;
                }
            }
            Msg::Updated(Ok(())) => {
                st.update.stage = Stage::Ready;
                self.dirty |= topic::UPDATE;
                self.quit();
            }
            Msg::Updated(Err(e)) => {
                if self.panel() != Some(&What::Update) {
                    self.say(tr("That did not work"), &e);
                }
                self.st.update.stage = Stage::Failed(e);
                self.dirty |= topic::UPDATE;
            }
            Msg::Agents(by, now, files) => {
                if st.cfg.alerts.of(by) != Agents::Off {
                    self.agents[by as usize].files = files;
                    self.agents(by, now);
                }
            }
            Msg::Wallpaper(small, accent, blurred) => {
                let other = replace_pictures(&mut st.desktops, small);
                let glass = replace_pictures(&mut self.walls, blurred);
                let accent = accent.unwrap_or(ardor_core::color::rgb(0x7aa2f7));
                if accent != st.accent || glass {
                    st.accent = accent;
                    self.look();
                    self.restyle();
                }
                if other {
                    self.dirty |= topic::WALL;
                }
            }
            Msg::DesktopChanged => self.wallpaper(),
            Msg::Wallpapers(v) => {
                st.wallpapers = v;
                self.dirty |= topic::WALL;
            }
            Msg::ChosenIcon(id, path) => self.set(move |c| {
                c.bar.icons.insert(id.clone(), path.clone());
                if id == crate::views::bar::START {
                    c.bar.start_button = StartButton::Picture;
                }
            }),
            Msg::ChosenTool(t, path) => self.set(move |c| *c.tools.slot(t) = path.clone()),
            Msg::Kept(Ok(())) => self.say(tr("The settings are saved"), ""),
            Msg::Kept(Err(e)) => self.say(tr("That did not work"), &e),
            Msg::Loaded(None) => self.say(tr("That did not work"), tr("This file does not hold settings of Ardor")),
            Msg::Loaded(Some(new)) => {
                // Keep the settings as they were before, in case a wrong file was chosen.
                let _ = self.st.cfg.save(&util::data_dir().join("settings-before-load.toml"));
                // Which programs start is not for a file to say that may come from somebody else.
                self.set(|c| {
                    let general = ardor_core::config::General { welcomed: c.general.welcomed, ..new.general.clone() };
                    *c = Config { general, tools: std::mem::take(&mut c.tools), ..*new };
                });
                self.say(tr("The settings are loaded"), "");
            }
            Msg::Picked(p) => self.picked(p),
            Msg::Drives(d) => {
                if self.st.drives != d {
                    self.st.drives = d;
                    self.dirty |= topic::POWER;
                }
            }
            Msg::Ejected(d, done) => {
                self.st.ejecting.retain(|n| *n != d.number);
                self.dirty |= topic::POWER;
                if done {
                    self.st.drives.retain(|x| x.number != d.number);
                    self.say(tr("Safe to remove"), &d.name());
                } else {
                    self.say(tr("Could not be ejected"), &tr("Something on {} may still be open").replace("{}", &d.name()));
                }
                self.after(Tick::Drives, 500);
            }
            Msg::Recycled(what) => self.say(tr("Moved to the Recycle Bin"), &what),
            Msg::Speed(stage, progress) => {
                if let Some(run) = &mut self.st.speed_run {
                    (run.stage, run.progress) = (stage, progress.clamp(0.0, 1.0));
                    self.dirty |= topic::TRAFFIC;
                }
            }
            Msg::SpaceProgress(token, bytes) => {
                if let Some(s) = self.st.space.as_mut().filter(|s| s.token == token) {
                    s.scanned = bytes;
                    self.dirty |= topic::DISKS;
                }
            }
            Msg::Space(token, summary) => {
                if let Some(s) = self.st.space.as_mut().filter(|s| s.token == token) {
                    s.scanning = false;
                    match summary {
                        Some(summary) => {
                            s.summary = Some(summary);
                            s.error = None;
                        }
                        None => {
                            s.summary = None;
                            s.error = Some(tr("Cancelled").to_string());
                        }
                    }
                    self.dirty |= topic::DISKS;
                }
            }
            Msg::BatteryInfo(info) => {
                self.st.battery_info_loading = false;
                self.st.battery_info = info;
                self.st.battery_info_at = Some(Instant::now());
                self.dirty |= topic::POWER;
            }
            Msg::Site(key, site) => {
                if self.st.site_key.as_deref() == Some(key.as_str()) {
                    self.st.site_now = site;
                    self.dirty |= topic::SCREEN;
                }
            }
            Msg::SpeedDone(result) => {
                self.st.speed_run = None;
                self.st.speed_done = Some(Instant::now());
                match result {
                    Ok(r) => {
                        self.st.speed = Some(r);
                        self.st.speed_error = None;
                    }
                    Err(e) => {
                        self.st.speed_error = Some(if e == "cancelled" { tr("Cancelled").to_string() } else { tr("Speed test failed").to_string() });
                    }
                }
                self.dirty |= topic::TRAFFIC;
            }
        }
    }

    // The desktop around.

    /// What goes by the region of Windows: the digits that belong to the language there, and the day a week begins with.
    fn region(&mut self) {
        let zero = util::zero_digit(ardor_core::i18n::language_code()).unwrap_or(ardor_core::i18n::zero());
        let week = std::mem::replace(&mut self.st.week, util::first_day());
        if self.gfx.shared.set_locale(ardor_core::i18n::tag(), zero) || week != self.st.week {
            if let Some(to) = &self.to.keyboard {
                let _ = to.send(keyboard::Ask::Look(wins::foreground()));
            }
            self.dirty |= topic::ALL;
        }
    }
    /// Everything about how it looks: language, colours, motion.
    pub fn look(&mut self) {
        let sys = self.st.look;
        let language = ardor_core::i18n::resolve(&self.st.cfg.general.language, sys.language);
        if language != ardor_core::i18n::language_code() {
            ardor_core::i18n::set_language(language);
            self.lyrics();
        }
        ardor_core::i18n::set_typed(&util::typed_languages());
        self.region();
        self.st.rtl = ardor_core::i18n::rtl();
        let cfg = &self.st.cfg;
        let dark = match cfg.look.theme {
            Theme::Dark => true,
            Theme::Light => false,
            Theme::Auto => sys.dark,
        };
        let accent = match cfg.look.accent.as_str() {
            "" => cfg.look.preset.scheme().default_accent(dark),
            "windows" => sys.accent.map(|c| ardor_core::color::readable(ardor_core::color::rgb(c))),
            // The file can say any colour, also one that would be lost on dark glass.
            c => Color::parse(c).map(|c| if dark { ardor_core::color::readable(c) } else { c }),
        };
        let accent = accent.unwrap_or(self.st.accent);
        self.motion = Motion {
            style: if cfg.look.style == MotionStyle::Calm || self.st.saving() { Style::Calm } else { Style::Springy },
            speed: match cfg.look.speed {
                MotionSpeed::Relaxed => Speed::Relaxed,
                MotionSpeed::Normal => Speed::Normal,
                MotionSpeed::Snappy => Speed::Snappy,
            },
            reduced: !self.st.moves() || self.st.focus_active() && cfg.focus.reduced_motion,
        };
        let round = cfg.bar.round_icons;
        self.st.colour(dark, accent);
        let dark = self.st.pal.dark;
        if (crate::icons::LIGHT.swap(!dark, Relaxed) == dark) | (crate::icons::ROUND.swap(round, Relaxed) != round) {
            self.st.icons.borrow_mut().retain(|k, _| k.starts_with("tray:"));
        }
        self.tray_pictures();
    }
    fn wallpaper_glass(&self) -> bool {
        let live = matches!(self.st.cfg.look.glass, Glass::Live | Glass::Frosted | Glass::Liquid);
        self.st.cfg.look.glass == Glass::Wallpaper || (live && (!util::live_glass() || self.st.saving()))
    }
    pub fn restyle(&mut self) {
        let solid = self.st.solid_glass();
        let use_wall = self.wallpaper_glass();
        self.gfx.set_ground(self.st.ground());
        for s in &mut self.screens {
            let wall = self.walls.get(&s.m.id).filter(|_| use_wall);
            let _ = s.restyle(&self.st, self.motion, solid, wall);
        }
        self.dirty = topic::ALL;
    }
    pub fn wallpaper(&self) {
        let glass = self.wallpaper_glass();
        // The accent colour needs the main screen only.
        let n = if glass || self.st.cfg.bar.zone(Island::Wallpaper).is_some() { self.screens.len() } else { 1 };
        let v = self.screens.iter().take(n).map(|s| (s.m.id, s.m.x, s.m.y, s.m.w, s.m.h)).collect();
        jobs::wallpaper(&self.link, v, glass);
    }

    /// The screens that get a bar. Notes on the way which ones there are to choose from.
    /// All screens, paired with whether each gets a bar. Barless screens still keep a hidden host for cursor-anchored popups.
    fn monitors(&mut self) -> Vec<(util::Monitor, bool)> {
        let all = util::monitors();
        let displays = Display::list(&all, &util::monitor_names());
        if self.st.displays != displays {
            self.st.displays = displays;
            self.dirty = topic::ALL;
        }
        let bars = match self.run.screens {
            0 => self.with_bar(&self.st.cfg),
            bits => (0..all.len()).filter(|n| bits >> n & 1 == 1).collect(),
        };
        all.into_iter().enumerate().map(|(n, m)| (m, bars.contains(&n))).collect()
    }
    fn with_bar(&self, c: &Config) -> Vec<usize> {
        c.bar.bars(&self.st.displays.iter().map(|d| d.key.as_str()).collect::<Vec<_>>())
    }
    fn build(&mut self) -> Result<()> {
        self.screens.clear();
        self.st.app_views.clear();
        // A game that changes the resolution brings us here while it has the screen.
        let full = wins::fullscreen(wins::foreground());
        for (m, has_bar) in self.monitors() {
            let game = self.game && taken(full.as_slice(), m.id);
            self.screens.push(Overlay::new(&self.gfx, &self.st, &m, full == Some(m.id), game, has_bar)?);
        }
        for s in &self.screens {
            crate::drop::accept(s.input);
        }
        self.st.bars = self.screens.iter().filter(|s| s.has_bar).map(|s| s.m.id).collect();
        self.st.monitor = self.st.bars.first().copied().unwrap_or_else(|| self.screens.first().map_or(0, |s| s.m.id));
        self.st.main = self.st.monitor;
        // The one that told may be gone.
        self.st.told_on = None;
        let px = if self.screens.iter().any(|s| s.scale > 1.55) { 96 } else { 64 };
        if crate::icons::SIZE.swap(px, Relaxed) != px {
            self.st.icons.borrow_mut().retain(|k, _| k.starts_with("tray:"));
        }
        self.restyle();
        // Both take a while to answer, and the panel that shows them should open complete.
        let _ = self.to.light.send(power::Cmd::Refresh);
        let _ = self.to.power.send(power::Pick::Refresh);
        Ok(())
    }
    /// Screens came, went or changed size.
    fn rebuild(&mut self) {
        let same = {
            let now = self.monitors();
            now.len() == self.screens.len() && now.iter().zip(&self.screens).all(|((a, bar), b)| *a == b.m && *bar == b.has_bar && self.st.edge_on(a.id) == b.edge)
        };
        if same {
            // What is on the screen has to be where we believe it is. A locked session can have Windows
            // move or resize our windows behind our back, and then the bar looks one way and takes its
            // clicks another, until everything is built again from what the screen says now.
            if self.screens.iter().any(|s| s.drifted()) {
                self.start_over();
                // The screens may still be waking up.
                self.after(Tick::Display, 2000);
                return;
            }
            if self.gfx.recover() {
                for s in &mut self.screens {
                    s.recover_thumbs();
                }
                self.restyle();
            } else {
                for s in &mut self.screens {
                    s.check_thumbs();
                }
            }
            for s in &mut self.screens {
                s.check_strip(&self.st);
                s.settle();
            }
            return;
        }
        self.start_over();
        // The screens may still be waking up.
        self.after(Tick::Display, 2000);
    }
    pub fn start_over(&mut self) {
        self.leave_start_hover();
        self.end_peek();
        (self.shown, self.hover, self.edge, self.pointer, self.focus, self.switch_cursor) = (Shown::default(), None, None, None, None, None);
        self.st.keys = None;
        self.st.tray_near = None;
        self.st.tray_arc = 0.0;
        self.grab = crate::input::Grab::None;
        self.st.pin_drag = None;
        self.st.quick_drag = None;
        self.st.apps_folder = None;
        self.st.group_onto = None;
        self.st.start_folder = None;
        self.cancel(Tick::StartGroup);
        self.st.tray_drag = None;
        self.st.app_drag = None;
        self.gfx.recover();
        if self.build().is_ok() {
            // Another screen may have other pins.
            self.windows();
            // Every time: a bar that stands must also be the one in charge, also when it
            // took a few tries to stand at all. take_over reserves space as well.
            if std::mem::take(&mut self.pending_guard) {
                self.start_guard();
            }
            self.take_over();
            self.failed = 0;
        } else {
            self.after(Tick::Display, 2000);
            self.failed += 1;
            if self.failed == GIVE_BACK && !self.run.trial {
                // Nothing to show, so nobody should have to do without the real one.
                keys::stop();
                tray::stop();
                taskbar::give_back(Duration::ZERO);
            }
        }
        self.wallpaper();
        self.look_around();
    }

    /// The words that go with what is playing, as far as they are known. Who skips through a list wants none of them, so
    /// nobody is asked before a song has played for a moment.
    fn lyrics(&mut self) {
        let song = self.st.music().filter(|_| self.st.cfg.pill.lyrics);
        let found = song.and_then(|t| Some((self.songs.get(&song_key(t))?, t.duration)));
        let prefer_latin = lyrics::ui_is_latin(ardor_core::i18n::language_code());
        let lines = found.and_then(|(all, length)| Some(lyrics::pick(all.as_ref()?, length, prefer_latin).map_or_else(|| [].into(), |s| s.lines.clone())));
        let wish = song.filter(|t| found.is_none() && t.playing && !self.run.hands_off).map(song_key).unwrap_or_default();
        if wish != self.wish {
            self.cancel(Tick::Lyrics);
            if !wish.is_empty() {
                self.after(Tick::Lyrics, 1200);
            }
            self.wish = wish;
        }
        if lines != self.st.lyrics {
            self.st.lyrics = lines;
            self.dirty |= topic::MEDIA;
        }
    }
    /// Once for each song, and once for each script of a Chinese interface.
    fn ask_lyrics(&mut self) {
        let key = std::mem::take(&mut self.wish);
        let Some(t) = self.st.music().filter(|t| song_key(t) == key) else { return };
        let artist = lyrics::lookup_artist(&t.app, &t.artist);
        let query = !lyrics::addresses(&t.title, artist, t.duration).is_empty();
        let (title, artist, duration) = (t.title.clone(), artist.to_owned(), t.duration);
        if self.songs.len() > 200 {
            self.songs.clear();
        }
        self.songs.insert(key.clone(), if query { None } else { Some(vec![]) });
        if query {
            jobs::songs(&self.link, key, title, artist, duration);
        }
        self.lyrics();
    }
    /// Whether a panel with the music card is open.
    pub fn music_card(&self) -> bool {
        matches!(self.panel(), Some(What::Home | What::Player))
    }
    fn sings(&self) -> bool {
        let read = self.music_card() && self.st.tab == Tab::Lyrics;
        let shown = self.sees_music(|m| crate::views::singing(&self.st, m));
        (read || shown) && self.st.music().is_some_and(|t| t.playing)
    }
    fn next_line(&self) -> Option<u64> {
        let now = self.st.lyric_time()?;
        let next = self.st.lyrics.as_ref()?.iter().find(|l| l.at > now)?;
        Some(((next.at - now) * 1000.0) as u64 + 5)
    }
    /// Can music be seen in the pill of some screen? Next to a game it can, on another one. `there` says which screens count.
    fn sees_music(&self, there: impl Fn(isize) -> bool) -> bool {
        self.visible && self.screens.iter().any(|s| s.side.shows(Island::Pill) && self.st.pill(s.m.id) == Pill::Media && there(s.m.id))
    }
    /// Whether somebody can see in the pill how far the song is.
    fn progress(&self) -> bool {
        self.st.cfg.pill.progress && self.sees_music(|m| !self.st.only_cover(m))
    }
    /// The screen where the pointer is on music in the pill, and how wide that is. A cover alone becomes wider for the pointer.
    /// On an upright bar the pill has more to say than there is room for, whatever it is.
    fn over_music(&self) -> Option<(isize, f32)> {
        let (win, slot @ Slot::Bar(Island::Pill), _) = self.hover? else { return None };
        let s = self.screens.iter().find(|s| s.input == win)?;
        let f = s.surface(slot).filter(|f| f.what == What::Island(Island::Pill))?;
        let what = self.st.pill(s.m.id);
        if s.edge.upright() {
            return matches!(what, Pill::Media | Pill::Timer | Pill::Next(..) | Pill::Agents).then(|| (s.m.id, bar::pill_width(&self.st, &self.gfx.shared, s.ctx)));
        }
        let wide = bar::pill_target(&self.st, s.ctx).unwrap_or(0.0);
        let (cover, keys) = (self.st.cfg.pill.cover, self.st.cfg.pill.keys);
        (what == Pill::Media && (cover || keys)).then(|| (s.m.id, if cover { bar::pill_width(&self.st, &self.gfx.shared, s.ctx) } else { f.rect.w.max(wide) }))
    }
    /// The screen on whose pill the pointer is, if that makes the pill wider.
    fn over_growing_pill(&self) -> Option<isize> {
        if self.st.cfg.pill.width != PillWidth::Grows {
            return None;
        }
        let (win, Slot::Bar(Island::Pill), _) = self.hover? else { return None };
        self.screens.iter().find(|s| s.input == win && !s.edge.upright()).map(|s| s.m.id)
    }
    /// One step of the pill towards the width it is to have. Its words and pictures are laid out anew for each, or they
    /// would be at their new places before the glass is.
    fn grow_pill(&mut self) {
        let (Some((since, from)), Some((monitor, _))) = (self.grow, self.st.pill_grown) else { return };
        let to = if self.pointed == Some(monitor) { 1.0 } else { 0.0 };
        let time = self.motion.content_in().mul_f32(1.6);
        let t = if time.is_zero() { 1.0 } else { (since.elapsed().as_secs_f32() / time.as_secs_f32()).min(1.0) };
        let how = from + (to - from) * (1.0 - (1.0 - t).powi(3));
        self.st.pill_grown = (t < 1.0 || to > 0.0).then_some((monitor, how));
        self.dirty |= topic::PILL;
        if t < 1.0 {
            self.later(Tick::Grow, 10);
        } else {
            self.grow = None;
        }
    }
    /// Its keys come when the pointer rests there, not when it passes by, and go with it.
    pub fn media_keys(&mut self) {
        // First, so that the keys are laid out for the width the pill is about to have.
        let pointed = self.over_growing_pill();
        if pointed != self.pointed {
            self.pointed = pointed;
            // Another screen's pill starts from the beginning. The same one turns round where it is.
            let how = self.st.pill_grown.filter(|g| pointed.is_none_or(|m| m == g.0)).map_or(0.0, |g| g.1);
            if let Some(monitor) = pointed.or(self.st.pill_grown.map(|g| g.0)) {
                self.st.pill_grown = Some((monitor, how));
                self.grow = Some((Instant::now(), how));
                self.grow_pill();
            }
        }
        match (self.over_music(), self.st.keys) {
            (Some(o), Some(k)) if o.0 == k.monitor => {}
            (None, None) => self.cancel(Tick::Keys),
            (_, Some(_)) => {
                self.st.keys = None;
                self.dirty |= topic::PILL;
            }
            (Some(_), None) if !self.waiting(Tick::Keys) => self.after(Tick::Keys, 140),
            _ => {}
        }
    }
    /// Show for a moment that something small has changed.
    pub fn hint(&mut self, glyph: char, what: &str, how: &'static str) {
        if self.st.cfg.pill.changes {
            self.st.hush();
            self.st.hint = Some(Hint { glyph, what: what.into(), how, until: Instant::now() + Duration::from_millis(1800) });
            self.dirty |= topic::PILL;
        }
    }
    /// Whether the pill shows the brightness, and not Windows. That needs a bar that can be seen: on the lock screen there is none.
    fn tells_brightness(&self) -> bool {
        self.st.cfg.pill.brightness && self.st.bright.is_some() && self.built_in && self.visible && !self.game && !self.run.trial && !self.screens.is_empty()
    }
    /// Something other than the keys has changed the volume, and Windows is about to say so.
    fn instead_of_bubble(&mut self) {
        // Whoever leaves the volume keys to Windows wants its bubble, and in a game nothing of ours is in the way.
        if keys::VOLUME.load(Relaxed) && !self.game {
            wins::hide_bubble(self.bubble.0);
            self.volume_shown();
        }
    }
    fn take_keys(&self) {
        let g = &self.st.cfg.general;
        let on = !self.run.trial && !self.game;
        let win_only = !self.run.trial && self.game && g.win_key;
        keys::WIN_ONLY.store(win_only, Relaxed);
        keys::WIN.store(on && g.win_key, Relaxed);
        keys::FULLSCREEN.store(!self.run.trial && !self.covered.is_empty(), Relaxed);
        keys::THEIR_START.store(self.st.cfg.search.windows_start, Relaxed);
        let alt_tab = !self.run.trial && g.alt_tab;
        keys::ALT_TAB.store(alt_tab, Relaxed);
        keys::SAME_APP.store(alt_tab && self.st.cfg.switcher.same_app, Relaxed);
        keys::VOLUME.store(on && g.media_keys, Relaxed);
        // The list of Windows does the job when ours has nothing to show.
        let clips = g.clips_key && self.st.cfg.feeds.clipboard;
        keys::CLIPS.store(on && clips, Relaxed);
        keys::NUMBERS.store(g.number_keys, Relaxed);
        keys::SEARCH.store(g.search_key, Relaxed);
        keys::NOTES.store(on && self.st.cfg.home.notifications, Relaxed);
        let locks = self.st.cfg.pill.changes;
        keys::LOCKS.store(on && locks, Relaxed);
        // A trial takes no keys, but it listens for those that change the language: Windows does not tell in time.
        let status = &self.st.cfg.status;
        let listens = self.run.trial && !self.run.hands_off && status.keyboard != Shows::Never && status.names_keyboard(&keyboard::ids());
        if win_only || alt_tab || listens || on && (g.win_key || g.media_keys || clips || locks) {
            keys::start(self.link.post(Msg::Key));
            keys::sync_win_hotkeys();
        } else {
            keys::stop();
        }
    }
    /// Stay beside Explorer until the detached watcher has opened this process.
    fn start_guard(&mut self) {
        self.run.trial = true;
        let until = Instant::now() + Duration::from_secs(8);
        self.guard = guard::State::Waiting(until);
        self.at(Tick::GuardTimeout, until);
        guard::start(self.link.clone(), self.run.crashes);
    }
    fn guard_lost(&mut self) {
        let replace = self.guard.can_replace(self.retried, self.quit);
        let active = self.guard.watching();
        if !self.guard.disconnect() {
            return;
        }
        self.cancel(Tick::GuardTimeout);
        if !active {
            return;
        }
        self.run.trial = true;
        self.cancel(Tick::Cover);
        tray::stop();
        self.tray_hover.end();
        self.st.tray.clear();
        self.st.badges.clear();
        self.st.progress.clear();
        self.dirty |= topic::APPS | topic::TRAY;
        self.take_over();
        self.banners();
        taskbar::give_back(Duration::from_millis(300));
        if replace {
            self.retried = true;
            self.start_guard();
        }
    }
    /// Hide the taskbar, take the keys: whatever the settings say.
    pub fn take_over(&mut self) {
        self.take_keys();
        let g = &self.st.cfg.general;
        let on = !self.run.trial;
        if on && g.replace_taskbar {
            taskbar::hide();
            self.after(Tick::Cover, 500);
            // Better before there is a tray host of ours in between, but not at any price.
            taskbar::finish(Duration::from_millis(300));
            tray::start(self.link.post(Msg::Tray));
        } else if on {
            tray::stop();
            self.tray_hover.end();
            taskbar::give_back(Duration::ZERO);
            self.st.tray.clear();
            self.st.badges.clear();
            self.st.progress.clear();
        }
        self.reserve();
    }
    /// Keep maximised windows off the bar, or keep an eye on whether they reach it.
    fn reserve(&mut self) {
        let c = &self.st.cfg;
        // Nothing else tells that a window was maximised by its button. A hidden bar at the top or the right has to know it
        // too, to leave the window in front its buttons.
        let follow = |h: Hide, edge: Edge| h == Hide::Covered || h == Hide::Always && matches!(edge, Edge::Top | Edge::Right);
        wins::FOLLOW.store(c.bar.backing == Backing::Filled || self.screens.iter().any(|s| s.has_bar && follow(self.st.hide_on(s.m.id), s.edge)), Relaxed);
        let on = c.bar.reserve_space && c.general.replace_taskbar && !self.run.trial && !self.xbox;
        for s in &mut self.screens {
            s.reserve(&self.st, on && s.has_bar && self.st.hide_on(s.m.id) == Hide::Never);
        }
    }

    pub fn refresh_apps(&mut self) {
        if self.apps_at.is_none_or(|t| t.elapsed().as_secs() > 600) {
            self.apps_at = Some(Instant::now());
            let search = &self.st.cfg.search;
            jobs::apps(&self.link, search.folders);
        }
    }
    /// Look at the apps again in `ms`, and twice more: Windows takes some seconds to put a new shortcut into its own
    /// list, or to drop one, and does not say when it has.
    fn apps_changed(&mut self, ms: u64) {
        self.apps_at = None;
        self.apps_again = vec![10_000, 4000];
        self.later(Tick::Apps, ms);
    }
    /// Apps may have got other icons. Those on show stay until the new ones are there.
    fn renew_icons(&self) {
        let icons = self.st.icons.borrow();
        for a in self.st.apps.iter().filter(|a| icons.get(&a.id).is_some_and(Option::is_some)) {
            // A program known by its path may have no icon, and then its window has one.
            let task = self.st.tasks.iter().find(|t| t.id == a.id && t.id.contains(":\\"));
            self.to.loader.renew(a.id.clone(), task.and_then(|t| t.windows.first().copied()));
        }
    }
    fn refresh_search(&mut self) {
        if self.panel() != Some(&What::Start) {
            return;
        }
        let q = self.st.query(Field::Search).to_string();
        if q.trim().is_empty() {
            return;
        }
        self.st.results = crate::search::refresh(&self.st, &q, &self.st.results);
        self.st.selected = self.st.selected.min(self.st.results.len().saturating_sub(1));
    }

    /// Exchange pins that cannot be started for the apps they stand for.
    fn mend_pins(&mut self) {
        let st = &mut self.st;
        let apps: Vec<(&str, &str)> = st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        let shared = shared(&st.apps);
        let mend = |v: &[String]| ardor_core::tasks::mend(v, &st.shortcuts, &apps, &shared);
        let bar = st.cfg.bar.pins.as_deref().map(mend);
        let others = st.cfg.bar.screen_pins.iter().map(|(k, v)| (k.clone(), mend(v))).collect();
        // Once the app list is ready, old paths and app ids become the same, so one program does not get in twice.
        let quick_launch = mend(st.cfg.bar.quick_launch.ids()).into();
        let mut start = st.cfg.bar.start_pins.clone();
        let mut folders = st.cfg.bar.folders.clone();
        for a in folders.iter_mut().flat_map(|f| &mut f.apps) {
            *a = ardor_core::tasks::mend_pin(a, &st.shortcuts, &apps, &shared);
        }
        if let Some(pins) = &mut start {
            pins.mend(|id| ardor_core::tasks::mend_pin(id, &st.shortcuts, &apps, &shared));
        }
        st.taskbar_pins = mend(&st.taskbar_pins);
        self.set(|c| (c.bar.pins, c.bar.screen_pins, c.bar.start_pins, c.bar.quick_launch, c.bar.folders) = (bar, others, start, quick_launch, folders));
    }

    /// Pin what was dropped between the apps to that place.
    fn pin_dropped(&mut self, all: &[ardor_core::tasks::Shortcut], after: Option<&str>, monitor: isize) {
        let st = &mut self.st;
        let apps: Vec<(&str, &str)> = st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        let shared = shared(&st.apps);
        let mut ids: Vec<String> = vec![];
        for id in all.iter().map(|s| ardor_core::tasks::stands_for(s, &apps, &shared)) {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        ardor_core::tasks::put(&mut st.order, &ids, after);
        let pins = st.order.iter().filter(|o| ids.contains(o) || st.pins_on(monitor).contains(o)).cloned().collect();
        let on = st.pins_of(monitor).map(str::to_owned);
        self.set(|c| {
            c.bar.set_pins(on.as_deref(), pins);
            c.bar.hidden_apps.retain(|h| !ids.contains(h));
        });
    }

    /// Read the list of windows and match them with apps.
    pub fn windows(&mut self) {
        // Windows on other desktops belong to their app as well, so that search finds them by its name.
        let (on_bar, _) = wins::all_desktops();
        let all = self.lister.list(true);
        // A new title in the window in front is a new website to look up; credit the time until now first.
        if self.st.cfg.feeds.websites {
            let old = self.st.wins.iter().find(|w| w.hwnd == self.st.active).map(|w| w.title.as_str()).unwrap_or("");
            let now = all.iter().find(|(w, _)| w.hwnd == self.st.active).map(|(w, _)| w.title.as_str()).unwrap_or("");
            if old != now {
                self.screen_time();
            }
        }
        let prev_hwnds: HashSet<isize> = if self.pending_opens.is_empty() { HashSet::new() } else { self.st.wins.iter().map(|w| w.hwnd).collect() };
        let st = &mut self.st;
        let apps: Vec<(&str, &str)> = st.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        let shared = shared(&st.apps);
        let (pins, main) = (st.all_pins(), st.pins().to_vec());
        let mut owner = HashMap::new();
        // The profiles without a shortcut on the taskbar, with their browser and its button, and the windows that have one.
        let mut browser: HashMap<String, (String, String)> = HashMap::new();
        let mut shortcut = std::collections::HashSet::new();
        for (w, _) in &all {
            let was = st.owner.get(&w.hwnd).map_or("", |o| o);
            let own = ardor_core::tasks::own_shortcut(&w.aumid, &st.shortcuts, &apps).map(str::to_string);
            if own.is_some() {
                shortcut.insert(w.aumid.as_str());
            }
            // The profiles of a browser stay apart, as soon as they say what they are.
            let mut profile = |app: &str| {
                if ardor_core::tasks::is_profile(&w.aumid, app) && !st.profiles.contains_key(&w.aumid) {
                    st.profiles.extend(wins::profile(w.hwnd, app).map(|p| (w.aumid.clone(), p)));
                }
                st.profiles.contains_key(&w.aumid)
            };
            let id = own.unwrap_or_else(|| {
                let app = match ardor_core::tasks::match_window(&w.aumid, &w.exe, &w.title, was, &apps, &shared) {
                    Some(i) if profile(apps[i].0) => {
                        browser.insert(w.aumid.clone(), (apps[i].0.to_string(), ardor_core::tasks::pinned_as(apps[i].0, &pins, &st.shortcuts).to_string()));
                        &w.aumid
                    }
                    Some(i) => apps[i].0,
                    // A pinned program that is not in the app list goes by its path.
                    None if !w.exe.is_empty() => &w.exe,
                    None => &w.aumid,
                };
                ardor_core::tasks::pinned_as(app, &pins, &st.shortcuts).to_string()
            });
            owner.insert(w.hwnd, id);
        }
        // A page in a window of its own says who it is in the same way.
        browser.retain(|id, _| !st.profiles[id].command.contains("--app"));
        let there: Vec<(&str, &str)> = all.iter().filter(|(_, aside)| aside.is_none()).map(|(w, _)| (w.aumid.as_str(), owner[&w.hwnd].as_str())).collect();
        let alone = |(id, (app, pin)): &(&String, &(String, String))| {
            let one = |w: &str| ardor_core::tasks::is_profile(w, app) && (browser.contains_key(w) || shortcut.contains(w));
            let open = there.iter().filter(|(w, o)| o == pin || one(w)).map(|w| w.0);
            // What was chosen for one of the two buttons needs both.
            let chosen = st.cfg.bar.hidden_apps.iter().any(|h| h == *id || h == pin) || st.cfg.bar.always_show.contains(id);
            !chosen && ardor_core::tasks::only_profile(id, pin, &pins, open)
        };
        let alone: Vec<(String, String)> = browser.iter().filter(alone).map(|(id, (_, pin))| (id.clone(), pin.clone())).collect();
        for o in owner.values_mut() {
            if let Some((_, pin)) = alone.iter().find(|a| a.0 == *o) {
                o.clone_from(pin);
            }
        }
        let left_out = ardor_core::tasks::left_out(all.iter().map(|(w, aside)| (owner[&w.hwnd].as_str(), *aside)));
        for id in owner.values() {
            if id.contains(":\\") && !st.apps.iter().any(|a| a.id == *id) && !st.names.contains_key(id) {
                st.names.insert(id.clone(), util::file_stem(id));
                jobs::describe(&self.link, id.clone());
            }
        }
        let list: Vec<wins::Win> = all
            .into_iter()
            .filter(|(w, aside)| ardor_core::tasks::shown(&owner[&w.hwnd], *aside, &st.cfg.bar.always_show))
            .map(|(mut w, _)| {
                // Match the original title first. Only the UI needs a fallback.
                if w.title.trim().is_empty() {
                    w.title = st.app_name(&owner[&w.hwnd]);
                }
                w
            })
            .collect();
        // From here on the others do not exist.
        owner.retain(|h, _| list.iter().any(|w| w.hwnd == *h));
        st.away = list.iter().map(|w| w.hwnd).filter(|h| !on_bar && wins::elsewhere(*h)).collect();
        // Always-on-top windows that are no tasks are for the switcher, not for a button.
        let pairs: Vec<(isize, String)> = list.iter().filter(|w| !w.topmost && !st.away.contains(&w.hwnd)).map(|w| (w.hwnd, owner[&w.hwnd].clone())).collect();
        if st.cfg.bar.pins.is_none() && self.pins_were != main {
            // The taskbar's pins arrive after the first look at the windows, and again with better ids. An arrangement
            // of one's own is in the settings.
            ardor_core::tasks::pins_first(&mut st.order, &main);
            self.pins_were = main;
        }
        let mut tasks = ardor_core::tasks::arrange(&mut st.order, &pins, &pairs, &st.cfg.bar.hidden_apps);
        if st.cfg.bar.recent > 0 {
            for t in ardor_core::tasks::opened(&tasks, &st.tasks) {
                st.closed.retain(|c| *c != t.id);
                st.closed.insert(0, t.id.clone());
            }
            let known = |id: &&str| st.apps.iter().any(|a| a.id == **id) && !st.cfg.bar.hidden_apps.iter().any(|h| h == *id);
            let lately = st.closed.iter().map(String::as_str).chain(st.screen.lately()).filter(known);
            tasks.extend(ardor_core::tasks::recent(&tasks, lately, st.cfg.bar.recent.into()));
        }
        let opened = !st.tasks.is_empty() && ardor_core::tasks::opened(&st.tasks, &tasks).next().is_some();
        for t in ardor_core::tasks::opened(&st.tasks, &tasks).filter(|t| t.id.contains(":\\") && st.icons.borrow().contains_key(&t.id)) {
            // Its picture was looked for while there was no window to ask.
            self.to.loader.load(t.id.clone(), t.windows.first().copied());
        }
        if tasks != st.tasks || list != st.wins {
            self.dirty |= topic::APPS;
        }
        if left_out != st.left_out {
            // The settings list them.
            st.left_out = left_out;
            self.dirty |= topic::VIEW;
        }
        st.attention.retain(|h| owner.contains_key(h));
        st.opened.retain(|h| owner.contains_key(h));
        // Older windows are at the back.
        let new: Vec<isize> = list.iter().rev().map(|w| w.hwnd).filter(|h| !st.opened.contains(h)).collect();
        st.opened.extend(new);
        (st.wins, st.owner, st.tasks) = (list, owner, tasks);
        // Kept up with every change, so a group is still known once part of it has been minimised.
        st.snaps = wins::snaps(&st.wins, &st.snaps);
        if opened {
            self.glow_edge(None);
        }
        self.recent.retain(|h| wins::exists(*h));
        for h in self.switch_all.clone() {
            if !self.st.wins.iter().any(|w| w.hwnd == h) {
                self.unlist(h);
            }
        }
        self.activated();
        // The last window of the app that is being looked at is gone, so there is nothing to look at.
        if matches!(self.panel(), Some(What::Windows(id)) if !self.st.owner.values().any(|o| o == id)) {
            self.close(!self.soft);
        }
        if matches!(self.panel(), Some(What::BarFolder(id)) if self.st.bar_folder(*id).is_none()) {
            self.close(!self.soft);
        }
        if matches!(self.shown.hover_preview.as_ref().map(|p| &p.what), Some(What::Windows(id)) if !self.st.owner.values().any(|o| o == id)) {
            self.close_hover_preview();
        }
        // Nor is there anything left when all apps have room on the bar again.
        if self.panel() == Some(&What::Widget(Island::Apps)) {
            let sh = &self.gfx.shared;
            if self.screens.iter().any(|s| s.m.id == self.st.monitor && !crate::layout::more_apps(&self.st, sh, s.ctx)) {
                self.close(!self.soft);
            }
        }
        if self.st.cfg.bar.open_on_screen == OpenOnScreen::Off {
            self.pending_opens.clear();
        } else if !self.pending_opens.is_empty() {
            let now = Instant::now();
            let mut moved = false;
            let st = &self.st;
            let info = |w: &wins::Win| (w.hwnd, st.owner.get(&w.hwnd).cloned().unwrap_or_default(), w.aumid.clone(), w.exe.clone());
            let fresh: Vec<_> = st.wins.iter().filter(|w| !prev_hwnds.contains(&w.hwnd) && !wins::is_consent(w.hwnd)).map(info).collect();
            for (hwnd, owner_id, aumid, exe) in fresh {
                if take_pending(&mut self.pending_opens, now, hwnd, &owner_id, &aumid, &exe).is_some_and(|target| wins::move_to_monitor(hwnd, target)) {
                    if !self.run.hands_off {
                        wins::front(hwnd);
                    }
                    moved = true;
                }
            }
            if moved {
                self.after(Tick::Windows, 200);
            }
        }
        if let Some(p) = &self.passing {
            // The question of Windows about an administrator belongs to what was started, and may wait minimized.
            let asks = |w: &&wins::Win| if w.minimized { wins::is_consent(w.hwnd) } else { !p.known.contains(&w.hwnd) };
            let h = self.st.wins.iter().find(asks).map(|w| w.hwnd);
            if let Some(h) = h {
                self.pass_to(h);
            }
        }
        if self.st.cfg.feeds.websites {
            self.site_lookup();
        }
    }

    /// Step aside on screens where something covers everything; respect the Start and switcher preferences in games.
    pub fn look_around(&mut self) {
        let foreground = wins::foreground();
        // Start and the switcher take focus from the game. Keep checking the window it will return to.
        let open = self.panel().is_some() || self.waiting(Tick::Switcher);
        let front = if self.game && open && self.before != 0 && self.screens.iter().any(|s| s.input == foreground) { self.before } else { foreground };
        let mut covered: Vec<isize> = vec![];
        let behind = wins::behind_desktop();
        let scaled = wins::scaled();
        self.reached.clear();
        for s in self.screens.iter().filter(|s| s.has_bar) {
            let reaches = |w: &wins::Win| wins::reaches(w.hwnd, s.m.id, s.area(&self.st));
            if self.st.hide_on(s.m.id) == Hide::Covered && in_sight(&self.st.wins, &behind).any(reaches) {
                self.reached.push(s.m.id);
            }
            // Only treat a screen as covered when the active foreground window itself is full screen there.
            // Checking background `top` windows hid the bar and blocked edge-reveal on the desktop
            // when a fullscreen app was open behind it.
            if self.xbox || scaled.contains(&s.m.id) || Some(front).filter(|h| !behind.contains(h)).is_some_and(|h| wins::fullscreen(h) == Some(s.m.id) && !wins::lies_over(h, s.input)) {
                covered.push(s.m.id);
            }
        }
        for s in &mut self.screens {
            // What is full screen has no bar next to it.
            let filled = self.st.cfg.bar.backing == Backing::Filled && !covered.contains(&s.m.id) && self.st.wins.iter().any(|w| !w.minimized && wins::fills(w.hwnd, s.m.id));
            if std::mem::replace(&mut s.filled, filled) != filled {
                self.dirty |= topic::VIEW;
            }
        }
        let front_is_game = !covered.is_empty() && {
            let exe = self.st.wins.iter().find(|w| w.hwnd == front).map(|w| w.exe.to_lowercase()).unwrap_or_default();
            let known = exe.contains("\\steamapps\\common\\") || self.st.cfg.games.exes.iter().any(|e| exe.ends_with(&e.to_lowercase())) || wins::listed_game(&exe);
            let large = || wins::fullscreen(front).is_some() || scaled.contains(&wins::monitor_of(front));
            self.xbox || known && large() || wins::game_running()
        };
        let front_is_shell_overlay = self.game && !front_is_game && wins::shell_overlay(front);
        let game = step_aside_game(self.st.cfg.games.step_aside, self.game, !covered.is_empty(), front_is_game, front_is_shell_overlay);
        let changed = game != self.game;
        if changed {
            self.game = game;
            if game {
                self.close(false);
                self.take_keys();
            } else {
                self.take_over();
            }
            self.dirty |= topic::CLOCK;
        }
        for s in &mut self.screens {
            let there = matches!(s.edge, Edge::Top | Edge::Right) && self.st.hide_on(s.m.id) != Hide::Never;
            let on = there && self.st.wins.iter().any(|w| !w.minimized && wins::reaches(w.hwnd, s.m.id, s.corner()));
            s.spare(&self.st, on);
        }
        let allow_full_reveal = !self.game && self.st.cfg.bar.fullscreen_reveal;
        if let Some(m) = self.revealed {
            // Shown by the pointer at the edge; hidden again once the pointer is elsewhere.
            let near = (!covered.contains(&m) || allow_full_reveal) && self.screens.iter().any(|s| s.m.id == m && self.near(s));
            let busy = self.shown.panel.is_some() || self.shown.menu.is_some() || !matches!(self.grab, crate::input::Grab::None) || self.in_tray_menu();
            if keep_revealed(near, busy, self.dropping) {
                self.hide_idle.reset();
                self.after(Tick::Look, 400);
            } else if (covered.contains(&m) && !allow_full_reveal) || !self.screens.iter().any(|s| s.m.id == m) || (self.st.hide_on(m) == Hide::Never && !allow_full_reveal) {
                self.revealed = None;
                self.hide_idle.reset();
            } else {
                let delay = Duration::from_secs(self.st.cfg.bar.hide_delay_seconds);
                let now = Instant::now();
                let left = self.hide_idle.remaining(now, delay);
                if left.is_zero() {
                    self.revealed = None;
                    self.hide_idle.reset();
                } else {
                    // Keep the existing pointer check, and wake exactly at the deadline if it comes first.
                    self.at(Tick::Look, now + left.min(Duration::from_millis(400)));
                }
            }
        }
        let moved = std::mem::replace(&mut self.covered, covered) != self.covered;
        if moved {
            keys::FULLSCREEN.store(!self.run.trial && !self.covered.is_empty(), Relaxed);
        }
        if self.game || changed || moved {
            self.leave_to_game();
        }
        // The settings stay open next to other windows, but not on top of a video.
        if self.shown.panel.as_ref().is_some_and(|p| matches!(p.what, What::Settings(_)) && self.covered.contains(&p.monitor) && wins::fullscreen(front) == Some(p.monitor)) {
            self.close(false);
        }
        if self.tray_menu.is_none() {
            let capture = wins::capture_overlay(front);
            for s in &mut self.screens {
                s.make_way(if capture == Some(s.m.id) { front } else { 0 });
            }
        }
        self.aside();
        if !self.covered.is_empty() && !self.game && self.st.cfg.bar.fullscreen_reveal && self.revealed.is_none() {
            if !self.waiting(Tick::FullEdge) {
                self.after(Tick::FullEdge, 60);
            }
        } else {
            self.full_edge = None;
            self.cancel(Tick::FullEdge);
        }
    }
    /// Watch the screen edge during non-game full screen without intercepting clicks there.
    fn check_full_edge(&mut self) {
        if self.covered.is_empty() || self.game || !self.st.cfg.bar.fullscreen_reveal || self.revealed.is_some() {
            self.full_edge = None;
            return;
        }
        let hit = self.screens.iter().find(|s| s.has_bar && s.side != Side::Here && self.covered.contains(&s.m.id) && self.at_edge(s)).map(|s| s.m.id);
        match hit {
            Some(id) => {
                let now = Instant::now();
                let since = match self.full_edge {
                    Some((m, t)) if m == id => t,
                    _ => {
                        self.full_edge = Some((id, now));
                        now
                    }
                };
                let need = Duration::from_millis(self.st.cfg.bar.fullscreen_reveal_ms as u64);
                if now.saturating_duration_since(since) >= need {
                    self.full_edge = None;
                    self.revealed = Some(id);
                    self.hide_idle.reset();
                    self.look_around();
                    return;
                }
            }
            None => self.full_edge = None,
        }
        self.after(Tick::FullEdge, 100);
    }
    /// Glow the hidden edge on one screen (or every screen with a bar), unless covered by fullscreen.
    fn glow_edge(&mut self, only: Option<isize>) {
        if !self.st.cfg.bar.edge_glow_apps {
            return;
        }
        let time = Duration::from_secs(self.st.cfg.bar.edge_glow_seconds.max(1) as u64);
        for s in &mut self.screens {
            let id = s.m.id;
            if only.is_some_and(|m| m != id) || !s.has_bar || s.side == Side::Here || self.covered.contains(&id) {
                continue;
            }
            let at = s.edge.turn((s.ctx.w, s.ctx.h)).0 / 2.0;
            s.touched_for(self.motion, at, time);
        }
    }
    /// Show as much of the bar on each screen as is wanted there.
    pub fn aside(&mut self) {
        for n in 0..self.screens.len() {
            let id = self.screens[n].m.id;
            if !self.screens[n].has_bar {
                let want = if self.shown.panel.as_ref().is_some_and(|p| p.monitor == id) || self.shown.menu.as_ref().is_some_and(|p| p.monitor == id) { Side::Panel } else { Side::Gone };
                self.screens[n].keep_off(&self.st, true);
                if self.screens[n].side != want {
                    self.screens[n].step_aside(&self.st, self.motion, want, None);
                }
                continue;
            }
            let full = if self.game { taken(&self.covered, id) } else { self.covered.contains(&id) };
            let keep_off = full && self.revealed != Some(id);
            if self.screens[n].keep_off(&self.st, keep_off) {
                self.dirty |= topic::CLOCK;
            }
            let s = &self.screens[n];
            let away = full || self.st.hide_on(id) == Hide::Always || self.reached.contains(&id);
            // It does not leave from under the pointer, except for something that is full screen.
            if away && !full && s.side == Side::Here && self.revealed.is_none() && self.near(s) {
                self.revealed = Some(id);
                self.hide_idle.reset();
                self.after(Tick::Look, 400);
            }
            // As the taskbar of Windows does, until somebody has looked.
            let called = away && !full && self.st.cfg.bar.on_alert && self.st.alerts(id) && !self.quiet();
            let s = &self.screens[n];
            let panel = self.shown.panel.as_ref().filter(|p| p.monitor == id).map(|p| in_the_middle(&p.what));
            let cargo = self.shown.cargo.as_ref().is_some_and(|c| s.concerns(c)) || self.taking.as_ref().is_some_and(|t| s.touches(t.size, t.at));
            let menu = self.shown.menu.as_ref().is_some_and(|p| p.monitor == id);
            // A screenshot preview can float above the pill while the other islands stay hidden.
            let shot = panel.is_some() && self.panel() == Some(&What::Shot);
            // Nor does the pill, while it is pointed at.
            let pointed = s.side == Side::Pill && matches!(self.hover, Some((w, Slot::Bar(Island::Pill), _)) if w == s.input);
            let side = Side::of(Scene {
                away,
                revealed: self.revealed == Some(id),
                used: called || panel == Some(false) && !shot || panel.is_none() && menu,
                middle: panel == Some(true) || cargo || s.card(&self.st).is_some() || s.osd(&self.st).is_some() || self.shown.picker.as_ref().is_some_and(|p| p.monitor == id),
                news: pointed || shot || self.news(id, full),
            });
            if s.side != side {
                let from = self.along(&self.screens[n]);
                self.screens[n].step_aside(&self.st, self.motion, side, from);
                self.dirty |= topic::CLOCK;
            }
            if pointed {
                self.after(Tick::Look, 400);
            }
        }
    }
    /// Has the pill something to say that is worth coming out for? Over a video only the volume and the brightness are,
    /// unless notifications are wanted there too.
    fn news(&self, monitor: isize, full: bool) -> bool {
        let (st, now) = (&self.st, Instant::now());
        let secs = Duration::from_secs(st.cfg.alerts.seconds as u64);
        // A code is offered for longer than anyone wants the pill in the way.
        let code = st.code.as_ref().is_some_and(|c| c.until > now && (c.copied || c.until - now + secs > CODE));
        let shot = st.shot.is_some_and(|s| s.until > now) || st.hint.as_ref().is_some_and(|h| h.until > now);
        let song = st.music().is_some() && st.song_until.is_some_and(|t| t > now);
        let typing = st.keyboard_until.is_some_and(|t| t > now);
        let level = !full && [st.volume_until, st.light.map(|l| l.until)].into_iter().flatten().any(|t| t > now);
        let toast = st.cfg.alerts.card == Corner::Off && st.toast.as_ref().is_some_and(|t| t.until > now);
        let told = st.tells(monitor) && (code || toast);
        level || (!full || st.cfg.alerts.over_full) && told || !full && (shot || song || typing)
    }
    /// Where the pointer is on the desktop, or where a finger was a moment ago. Automatic checks only pretend to have one.
    pub fn pointer(&self) -> (i32, i32) {
        match self.touched {
            _ if self.run.hands_off => self.last,
            Some((at, when)) if when.elapsed() < crate::input::RESTS => at,
            _ => util::cursor(),
        }
    }
    /// How far the pointer is from the edge the bar is at, if it is on that screen.
    pub fn depth(&self, s: &Overlay) -> Option<i32> {
        let (x, y) = self.pointer();
        (util::monitor_at(x, y) == s.m.id).then(|| s.off_edge((x, y)))
    }
    /// Where along the bar the pointer is, if it is on that screen.
    fn along(&self, s: &Overlay) -> Option<f32> {
        let (x, y) = self.pointer();
        (util::monitor_at(x, y) == s.m.id).then(|| s.along((x, y)))
    }
    pub fn at_edge(&self, s: &Overlay) -> bool {
        self.depth(s).is_some_and(|d| (d as f32) <= (6.0 * s.scale).max(4.0)) && !s.spares(self.pointer())
    }
    fn near(&self, s: &Overlay) -> bool {
        // The pill of an upright bar can be much deeper than the others.
        let on_it = s.edge.upright() && matches!(self.hover, Some((w, Slot::Bar(_), _)) if w == s.input);
        on_it || self.depth(s).is_some_and(|d| (d as f32) < (self.st.cfg.bar.height + 32.0 + self.st.cfg.bar.distance) * s.scale)
    }

    fn power(&mut self) -> bool {
        let before = self.st.battery;
        let b = with_saver(power::battery(), self.st.saver);
        if b != before {
            self.st.battery = b;
            self.dirty |= topic::POWER;
            if b.is_some_and(|x| power::slow_charge(&x)) && !before.is_some_and(|x| power::slow_charge(&x)) {
                self.say(tr("Slow charger connected"), tr("Charging is slower than usual for this battery"));
            }
        }
        power_source_changed(before, b)
    }
    fn refresh_power(&mut self) {
        let _ = self.to.power.send(power::Pick::Refresh);
        let _ = self.to.light.send(power::Cmd::Refresh);
    }
    /// Stop a disk space scan and drop its result, for when the disks panel closes.
    pub fn end_space(&mut self) {
        if let Some(s) = self.st.space.take() {
            s.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
            self.dirty |= topic::DISKS;
        }
    }
    /// Ask for the battery report when it is missing or old, never more than once at a time and only on a worker.
    fn battery_details(&mut self) {
        if self.st.battery.is_none() || self.st.battery_info_loading {
            return;
        }
        let stale = self.st.battery_info_at.is_none_or(|t| t.elapsed() > Duration::from_secs(600));
        if stale {
            self.st.battery_info_loading = true;
            self.dirty |= topic::POWER;
            jobs::battery_info(&self.link);
        }
    }
    /// How late it is in the other time zones. Summer time begins and ends there on days of their own.
    fn look_elsewhere(&mut self) {
        if self.st.cfg.status.zones.is_empty() {
            self.st.clocks.clear();
            return;
        }
        self.st.clocks = os::zones::clocks(&self.st.cfg.status.zones, util::now());
    }
    /// The browser, title and lookup key of the window in front, when it is one of the browsers whose history is read.
    fn site_target(&self) -> Option<(os::history::Browser, String, String)> {
        if !self.st.cfg.feeds.websites {
            return None;
        }
        let w = self.st.wins.iter().find(|w| w.hwnd == self.st.active)?;
        let browser = os::history::Browser::from_exe(&w.exe)?;
        let title = w.title.trim();
        (!title.is_empty()).then(|| (browser, title.to_string(), format!("{}\n{}", browser.key(), title)))
    }
    /// Ask for the website of the title in front when it changed. Only on a title change or the minute tick.
    fn site_lookup(&mut self) {
        let key = self.site_target().map(|t| t.2);
        if self.st.site_key == key {
            return;
        }
        self.st.site_key = key.clone();
        self.st.site_now = None;
        if let (Some((browser, title, key)), Some(_)) = (self.site_target(), key) {
            jobs::site(&self.link, browser, title, key);
        }
    }
    /// Give the time since the last look to the app that was in front, unless nobody was there.
    fn screen_time(&mut self) {
        let now = util::now();
        let secs = now - self.used.1;
        self.used.1 = now;
        if self.visible && (1..=300).contains(&secs) && util::idle_seconds() < 180 && !self.used.0.is_empty() {
            let id = self.used.0.clone();
            self.st.screen.add(self.st.today(), &id, secs);
            if let Some(site) = self.st.site_now.as_ref().filter(|_| self.site_target().map(|t| t.2) == self.st.site_key) {
                self.st.screen.add_site(self.st.today(), site, secs);
            }
            self.unsaved.screen = true;
            self.after(Tick::Save, 60_000);
            self.dirty |= topic::SCREEN;
        }
        self.site_lookup();
    }

    // Panels.

    pub fn panel(&self) -> Option<&What> {
        self.shown.panel.as_ref().map(|p| &p.what)
    }
    /// The screen to open something on when nobody said which.
    pub fn here(&self) -> isize {
        let (x, y) = util::cursor();
        let m = util::monitor_at(x, y);
        if self.screens.iter().any(|s| s.has_bar && s.m.id == m) {
            m
        } else {
            self.screens.iter().find(|s| s.has_bar).map_or(self.st.monitor, |s| s.m.id)
        }
    }
    pub fn screen(&self, id: isize) -> Option<&Overlay> {
        self.screens.iter().find(|s| s.m.id == id)
    }

    /// Open a panel. `from`: what it belongs to; found out when not given.
    pub fn open(&mut self, what: What, monitor: Option<isize>, from: Option<Rect>) {
        if matches!(self.grab, crate::input::Grab::Start { .. } | crate::input::Grab::FolderApp { .. }) {
            win::capture(None);
            self.let_go();
        }
        if what != What::Start {
            self.leave_start_hover();
            self.st.start_folder = None;
            self.st.apps_folder = None;
        }
        self.clear_tray_menu();
        self.close_menu();
        self.cancel(Tick::Unhover);
        self.close_hover_preview();
        // A screen that has just lost its bar cannot show anything.
        let monitor = monitor.filter(|m| self.screen(*m).is_some()).unwrap_or_else(|| match &self.shown.panel {
            Some(p) => p.monitor,
            None => self.here(),
        });
        let island = match &what {
            What::Widget(i) => *i,
            What::Weather | What::Calendar => Island::Status,
            What::Quick(_) => crate::overlay::panel_owner(&self.st, &what).unwrap_or(Island::Status),
            What::Start if floats(&self.st, monitor, &what) => Island::Apps,
            What::Windows(_) | What::BarFolder(_) => Island::Apps,
            _ => Island::Pill,
        };
        let button = if let What::BarFolder(id) = &what { self.folder_button(*id, monitor) } else { None };
        let from = from.or(button).or_else(|| {
            let s = self.screen(monitor)?;
            if !floats(&self.st, monitor, &what) {
                return Some(s.island(island).unwrap_or_else(|| s.anchor(&self.st)));
            }
            // Keyboard shortcuts and deeper Quick settings pages use the same button as a click.
            let target = if matches!(what, What::Quick(_)) { &What::Quick(Quick::Main) } else { &what };
            let Some(bar) = s.surface(Slot::Bar(island)).or_else(|| s.surface(Slot::Bar(Island::Pill))) else { return Some(s.anchor(&self.st)) };
            let button = bar.page.out.spots.iter().find(|b| matches!(&b.act, Act::Toggle(w) if w == target));
            Some(button.map_or(bar.rect, |b| b.r.offset(bar.rect.x, bar.rect.y)))
        });
        if let What::Settings(p) = &what {
            self.st.settings_page = *p;
        }
        let fresh = self.panel() != Some(&what);
        if self.panel() == Some(&What::Widget(Island::Disk)) && what != What::Widget(Island::Disk) {
            self.end_space();
        }
        // A scan begun from the merged system monitor belongs to that panel as well.
        if self.panel() == Some(&What::Widget(Island::System)) && self.st.space.is_some() && what != What::Widget(Island::System) {
            self.end_space();
        }
        if matches!(what, What::Windows(_)) {
            self.st.snaps = wins::snaps(&self.st.wins, &self.st.snaps);
        }
        let was = std::mem::take(&mut self.soft);
        // Panels reached from the settings keep the page they came from, so that their way back leads there.
        self.st.return_page = return_page(self.shown.panel.as_ref().map(|p| &p.what), &what);
        self.shown.panel = Some(Panel { what: what.clone(), monitor, from: from.unwrap_or(rect(0.0, 0.0, 0.0, 0.0)) });
        self.cover();
        if self.screen(monitor).is_some_and(|s| !s.has_bar) {
            self.aside();
        }
        // Before the keyboard: a hidden window cannot have it.
        self.leave_to_game();
        self.passing = None;
        self.shown.tip = None;
        self.st.monitor = monitor;
        self.show_focus(None);
        self.set_field(None);
        if matches!(what, What::Quick(Quick::Battery)) {
            self.battery_details();
        }
        if fresh {
            if what == What::Start {
                self.theirs.opened();
            }
            self.switch_cursor = matches!(what, What::Switcher).then(|| self.pointer());
        }
        // Choosing the page that is there already ends a search for a setting.
        if fresh || was || matches!(what, What::Settings(_)) {
            self.prepare(&what);
        }
        self.dirty |= topic::VIEW;
        if what != What::Switcher {
            return self.take_keyboard(monitor);
        }
        self.take_from_game(monitor);
        // A game can keep recentering the pointer until it loses foreground focus.
        if self.has_keyboard() {
            win::release_cursor();
            self.switch_cursor = Some(self.pointer());
        }
    }
    fn has_keyboard(&self) -> bool {
        let front = wins::foreground();
        self.screens.iter().any(|s| s.input == front)
    }
    /// Take the keyboard, and remember whose it was.
    fn take_keyboard(&mut self, monitor: isize) {
        let Some(h) = self.screen(monitor).map(|s| s.input).filter(|_| !self.run.hands_off) else { return };
        let front = wins::foreground();
        if front != h {
            if !self.screens.iter().any(|s| s.input == front) {
                self.before = front;
            }
            win::focus(h);
            if self.game {
                // Clicks in the game do not count.
                clicked();
                self.took_from_game = Some(Instant::now());
            }
        } else if self.before == 0 {
            // The click that opened it brought us forward already.
            self.before = self.st.active;
        }
    }
    /// The switcher hears the keys without the keyboard. But a game has to lose it as soon as somebody wants to leave: some are on top
    /// until they notice, and then put themselves in front of all ordinary windows. The chosen one has to come after that.
    pub fn take_from_game(&mut self, monitor: isize) {
        if !self.has_keyboard() && (self.game || !keys::SWITCHING.load(Relaxed) || wins::fullscreen(wins::foreground()).is_some() || win::cursor_confined()) {
            // A hidden window cannot have it.
            self.leave_to_game();
            self.take_keyboard(monitor);
        }
    }
    /// Where a folder of the bar is. One that was just made is not painted yet, but its apps are where it will be, and one
    /// without room is behind the button for more.
    fn folder_button(&self, id: u32, monitor: isize) -> Option<Rect> {
        let bar = self.screen(monitor)?.surface(Slot::Bar(Island::Apps))?;
        let apps = &self.st.bar_folder(id)?.apps;
        let find = |which: &dyn Fn(&Act) -> bool| bar.page.out.spots.iter().find(|s| which(&s.act)).map(|s| s.r.offset(bar.rect.x, bar.rect.y));
        find(&|a| matches!(a, Act::Toggle(What::BarFolder(f)) if *f == id))
            .or_else(|| find(&|a| a.app().is_some_and(|a| apps.contains(a))))
            .or_else(|| find(&|a| matches!(a, Act::Toggle(What::Widget(Island::Apps)))))
    }
    /// Open by pointing: no keyboard, and it leaves with the pointer.
    pub fn open_soft(&mut self, what: What, monitor: isize, from: Rect) {
        self.close_hover_preview();
        if matches!(what, What::Windows(_)) {
            self.st.snaps = wins::snaps(&self.st.wins, &self.st.snaps);
        }
        self.shown.panel = Some(Panel { what, monitor, from });
        self.shown.tip = None;
        self.soft = true;
        self.dirty |= topic::VIEW;
    }
    /// Say which of the tiles are being looked at. Nobody reads anything for the others.
    fn watch(&mut self, panel: Option<&What>) {
        let main = matches!(panel, Some(What::Quick(Quick::Main)));
        let has = |t| main && self.st.cfg.quick.tiles.contains(&t);
        let microphones = has(Tile::Microphones);
        let net = net::Watch { hotspot: has(Tile::Hotspot), ethernet: has(Tile::Ethernet), vpn: has(Tile::Vpn) || matches!(panel, Some(What::Quick(Quick::Vpn))) };
        if std::mem::replace(&mut self.microphones, microphones) != microphones {
            let _ = self.to.audio.send(audio::Cmd::WatchMicrophones(microphones));
        }
        if std::mem::replace(&mut self.watched, net) != net {
            let _ = self.to.net.send(net::Cmd::Watch(net));
        }
    }
    /// Have ready what a panel is going to show.
    fn prepare(&mut self, w: &What) {
        self.watch(Some(w));
        (self.st.mixer, self.st.output_list) = (false, false);
        self.st.outputs = None;
        if self.st.reads.is_none() && matches!(w, What::Clips | What::Shot | What::Home) {
            jobs::reads(&self.link);
        }
        if matches!(w, What::Quick(Quick::Main | Quick::Tray) | What::Widget(Island::Tray)) {
            tray::ask_again();
        }
        match w {
            What::Start => {
                self.st.start_folder = None;
                self.st.apps_folder = None;
                self.st.drafts.insert(Field::Search, TextBox::default());
                (self.st.results, self.st.selected) = (vec![], 0);
                self.st.can_hibernate = util::session::can_hibernate();
                self.st.open_folders.clear();
                self.st.user_picture = util::account_picture();
                if let Some((_, before, _)) = self.start_hover.take() {
                    // The first input may already be an IME composition on our bar window.
                    self.before = before;
                    self.st.field = Some(Field::Search);
                } else {
                    self.set_field(Some(Field::Search));
                }
                self.refresh_apps();
                if self.st.cfg.search.recent {
                    jobs::recent(&self.link);
                }
            }
            What::Clips => self.open_clips(),
            What::Home | What::Calendar => {
                // Without the music card there would be no button to leave them.
                if !self.st.cfg.home.media && self.st.tab == Tab::Lyrics {
                    self.st.tab = Tab::Stash;
                }
                self.st.day = self.st.today();
                self.st.unfolded = None;
                self.st.timer_more = false;
                self.st.now = util::local_now();
            }
            What::Quick(q) => {
                let _ = self.to.power.send(power::Pick::Refresh);
                let _ = self.to.light.send(power::Cmd::Refresh);
                match q {
                    Quick::Wifi | Quick::Bluetooth => {
                        self.forget_password();
                        self.after(Tick::Rescan, 0);
                    }
                    Quick::Aids => jobs::aids(&self.link),
                    Quick::Main => {
                        self.look_for_drives();
                        if self.st.cfg.quick.tiles.contains(&Tile::Accessibility) {
                            // So that they are there when somebody goes on to them.
                            jobs::aids(&self.link);
                        }
                        self.st.all_dark = util::all_dark();
                        // Until it is written down, our own change is the newer one.
                        if !self.waiting(Tick::Night) {
                            self.st.night = os::night::get();
                        }
                        let _ = self.to.net.send(net::Cmd::Refresh);
                        // Have the list ready before anybody goes on to the Wi-Fi page.
                        if self.st.net.wifi == Some(true) {
                            let _ = self.to.net.send(net::Cmd::Scan);
                        }
                        // The tile names the one that is connected.
                        let _ = self.to.net.send(net::Cmd::Devices);
                    }
                    _ => {}
                }
            }
            What::Update if self.st.update.release.is_none() => self.look_for_update(),
            What::Weather => self.st.forecast = 0,
            What::Switcher if self.switch_all.is_empty() => {
                let monitor = self.shown.panel.as_ref().map_or(self.st.monitor, |p| p.monitor);
                self.prepare_switch(monitor, false, false, false);
            }
            What::Widget(Island::Wallpaper) => jobs::wallpapers(&self.link),
            What::Widget(Island::Notifications) => {
                self.st.unfolded = None;
                self.st.now = util::local_now();
                self.to.notes(notify::Cmd::Look);
            }
            What::Widget(Island::Ai) => self.after(Tick::Limits, 0),
            What::Widget(Island::ScreenTime) => {
                self.st.screen_day = 0;
                self.screen_time();
            }
            What::Widget(i) if i.meter() => {
                self.st.top.clear();
                // How hard each program works needs two looks, as the processor's load does.
                self.looks = 0;
                self.later(Tick::Stats, 0);
            }
            What::Settings(_) => {
                self.st.drafts.remove(&Field::Find);
                let c = &self.st.cfg;
                for (f, t) in [(Field::Name, &c.general.name), (Field::Words, &c.pill.words), (Field::Engine, &c.search.own), (Field::Github, &c.feeds.github)] {
                    self.st.drafts.insert(f, TextBox::new(t));
                }
                self.st.autostart = crate::install::autostart();
                self.st.claude_ready = crate::install::claude_ready();
            }
            _ => {}
        }
    }
    /// Close any bar popover, while leaving the Settings window open next to the bar.
    pub fn close_popover(&mut self, back: bool) {
        if !keeps_open_on_bar(self.panel()) {
            self.close(back);
        }
    }
    /// Close what is open. `back`: return the keyboard to whoever had it.
    pub fn close(&mut self, back: bool) {
        self.leave_start_hover();
        self.end_peek();
        if matches!(self.grab, crate::input::Grab::Start { .. } | crate::input::Grab::FolderApp { .. }) {
            win::capture(None);
            self.let_go();
        }
        self.clear_tray_menu();
        self.close_menu();
        self.shown.tip = None;
        self.close_hover_preview();
        let Some(p) = self.shown.panel.take() else { return };
        (self.st.tray_pointed, self.st.tray_focused) = (None, None);
        self.cover();
        if self.screen(p.monitor).is_some_and(|s| !s.has_bar) {
            self.aside();
        }
        self.st.return_page = None;
        match p.what {
            What::Switcher => self.clear_switch(),
            What::Start => self.theirs.closed(),
            What::Widget(Island::Disk | Island::System) => self.end_space(),
            What::Settings(_) => self.st.settings_anchor = None,
            _ => {}
        }
        self.commit_field();
        self.set_field(None);
        self.st.start_folder = None;
        self.st.apps_folder = None;
        self.forget_password();
        self.st.only = None;
        if matches!(p.what, What::Welcome(_)) && !self.st.cfg.general.welcomed {
            self.set(|c| c.general.welcomed = true);
        }
        self.watch(None);
        self.show_focus(None);
        self.soft = false;
        self.switch_cursor = None;
        self.dirty |= topic::VIEW;
        self.later(Tick::Trim, 5000);
        self.let_keyboard_go(back);
    }
    /// `back`: return it to whoever had it.
    pub fn let_keyboard_go(&mut self, back: bool) {
        if back {
            self.hand_back();
        }
        self.before = 0;
        self.took_from_game = None;
        self.leave_to_game();
    }
    /// Go to a window, and only then close what is open. Without our window a game would have the keyboard back in between, see
    /// `take_from_game`.
    /// Remember that launching `id` from `monitor` should place its new window on that screen.
    pub fn plan_open(&mut self, id: &str, monitor: isize) {
        if self.st.cfg.bar.open_on_screen == OpenOnScreen::Off || monitor == 0 || id.is_empty() {
            return;
        }
        let now = Instant::now();
        self.pending_opens.retain(|p| p.expires_at > now);
        if self.pending_opens.len() >= 16 {
            self.pending_opens.remove(0);
        }
        let st = &self.st;
        let profile_exe = st.profile(id).map(|p| exe_hint_name(&p.start().0)).filter(|e| !e.is_empty());
        let app_exe = || st.app(id).map(|a| exe_hint_name(&a.target)).filter(|e| !e.is_empty());
        let win_exe = || st.wins.iter().find(|w| st.owner.get(&w.hwnd).is_some_and(|o| o == id)).map(|w| exe_hint_name(&w.exe)).filter(|e| !e.is_empty());
        let exe_hint = profile_exe.or_else(app_exe).or_else(win_exe).unwrap_or_else(|| exe_hint_name(id));
        let known = st.wins.iter().map(|w| w.hwnd).collect();
        self.pending_opens.push(PendingOpen { app_id: id.into(), exe_hint, monitor, known, expires_at: now + PENDING_OPEN_TTL });
    }
    pub fn go_to(&mut self, h: isize) {
        self.go_to_on(h, None);
    }
    /// The same, moving it onto `monitor` first when asked. Only when it really moved does it come forward by itself;
    /// otherwise it is brought forward as usual.
    pub fn go_to_on(&mut self, h: isize, monitor: Option<isize>) {
        if monitor.is_some_and(|m| wins::move_to_monitor(h, m)) {
            wins::front(h);
            self.after(Tick::Windows, 200);
        } else {
            wins::activate(h);
        }
        self.close(false);
    }
    /// While the switcher is open a click anywhere is about it, on every screen. It has no focus to lose that would tell of
    /// a click beside it.
    fn cover(&mut self) {
        let on = self.panel() == Some(&What::Switcher);
        for s in &mut self.screens {
            s.cover(&self.st, on);
        }
        if !self.run.hands_off {
            let inputs = self.screens.iter().filter(|_| on).map(|s| s.input).collect();
            win::switch_mouse(inputs);
        }
    }
    /// On the screen of a game nothing of ours takes clicks, unless it was called there. The bar on another screen
    /// still does: a click that went through it would hit whatever is behind, and take the game's screen for nothing.
    /// Round the corners of the maximised or snapped window in front, and put the previous one back. Only the window
    /// in front is touched, and only while the setting is on.
    fn round_maximised(&mut self) {
        let target = if self.st.cfg.bar.round_maximised && !self.game {
            let front = wins::foreground();
            wins::wants_round(front).then_some(front)
        } else {
            None
        };
        if self.rounded == target {
            return;
        }
        if let Some(old) = self.rounded.take() {
            wins::round_corner(old, false);
        }
        if let Some(h) = target {
            wins::round_corner(h, true);
            self.rounded = Some(h);
        }
    }
    fn leave_to_game(&self) {
        for s in &self.screens {
            let called = !self.soft && self.shown.panel.as_ref().is_some_and(|p| p.monitor == s.m.id) || self.waiting(Tick::Switcher) && self.switch_on == s.m.id;
            s.vanish(self.game && !called && taken(&self.covered, s.m.id));
        }
    }
    /// Return the keyboard to whoever had it, if it is still with us.
    fn hand_back(&mut self) {
        let mine = wins::foreground();
        if self.before != 0 && self.screens.iter().any(|s| s.input == mine) {
            // The window that was in front may be the one that was just closed.
            let next = Some(self.before).filter(|w| wins::exists(*w)).or_else(|| self.st.wins.iter().find(|w| !w.minimized && wins::exists(w.hwnd) && !wins::elsewhere(w.hwnd)).map(|w| w.hwnd));
            if let Some(w) = next {
                wins::activate(w);
            }
        }
        self.before = 0;
    }
    pub fn forget_password(&mut self) {
        (self.st.wifi_ask, self.st.wifi_open, self.st.wifi_forget) = (None, None, None);
        (self.st.wifi_show, self.st.unpair_ask) = (false, None);
        self.st.drafts.remove(&Field::WifiPassword);
    }
    pub fn close_menu(&mut self) {
        if self.shown.menu.take().is_some() {
            self.show_focus(None);
            self.dirty |= topic::VIEW;
        }
    }
    /// Put away the preview that floats above the extra-apps panel.
    pub fn close_hover_preview(&mut self) {
        if self.shown.hover_preview.take().is_some() {
            self.dirty |= topic::VIEW;
        }
    }
    /// Close the menu when nothing comes after it that would have the keyboard.
    pub fn leave_menu(&mut self) {
        self.close_menu();
        // An open panel goes on using it. One that opened by itself never had it.
        if self.shown.panel.is_none() || self.soft {
            self.hand_back();
        }
    }
    pub fn open_menu(&mut self, what: What, monitor: isize, x: f32, y: f32) {
        self.clear_tray_menu();
        self.close_hover_preview();
        // What was asked for another menu does not belong into this one.
        jobs::DOCUMENTS.next();
        if let What::Menu(Menu::App(id) | Menu::One(id, _)) = &what {
            self.st.jumps = if self.st.cfg.bar.jumps { ardor_platform::jumps::read(self.st.stands_for(id)) } else { vec![] };
            if self.st.cfg.bar.jumps {
                let recent = !has_recent(&self.st.jumps) && self.st.app(id).is_some() && ardor_platform::apps::opens_files(id);
                jobs::documents(&self.link, self.st.stands_for(id).to_string(), recent);
            }
        }
        if let What::Menu(Menu::App(id) | Menu::One(id, _)) = &what {
            let icon = self.tray_index(id);
            self.st.has_tray_menu = icon.is_some_and(|i| tray::reachable(&self.st.tray[i]));
            self.st.in_tray = icon.is_some() && self.windows_behind(id).is_empty();
        }
        if what == What::Menu(Menu::Fonts) {
            self.st.fonts = self.gfx.shared.families();
        }
        self.shown.tip = None;
        self.cancel(Tick::Tip);
        self.show_focus(None);
        match what {
            What::Menu(Menu::Power) => self.st.can_hibernate = util::session::can_hibernate(),
            What::Menu(Menu::Adapter) => self.st.adapters = stats::adapters(),
            What::Menu(Menu::Zones) => self.st.zones = os::zones::all(),
            _ => {}
        }
        self.shown.menu = Some(Panel { what, monitor, from: rect(x, y, 0.0, 0.0) });
        self.dirty |= topic::VIEW;
        self.take_keyboard(monitor);
    }
    /// Whether this is already open, in any of its variants.
    pub fn is_open(&self, w: &What, monitor: isize) -> bool {
        self.shown.panel.as_ref().is_some_and(|p| p.monitor == monitor && (p.what == *w || matches!((&p.what, w), (What::Quick(_), What::Quick(_)))))
    }

    // Things that happen to the user.

    fn notes(&mut self, e: notify::Event) {
        if self.to.notes.is_none() {
            // Read before they were switched off.
            return;
        }
        match e {
            notify::Event::Denied => {
                self.pending_notes.clear();
                self.banner = Default::default();
                self.st.notes_denied = true;
            }
            notify::Event::All { notes, new, checked } => {
                self.st.notes_denied = false;
                self.st.set_windows_notes(notes);
                self.st.prune_waiting();
                // Let Windows take a call or stop an alarm even before the session is unlocked.
                let needs_banner = |notes: &[notify::Note], ids: &[u32]| notes.iter().any(|n| n.asks && ids.contains(&n.id));
                let immediate = self.pending_notes.locked() && needs_banner(&self.st.notes, &new);
                let (new, unlocked) = self.pending_notes.receive(self.st.notes.iter().map(|n| n.id), new, checked);
                let asks = immediate || needs_banner(&self.st.notes, &new);
                let now = Instant::now();
                self.banner.retain_replay(now, self.st.notes.iter().map(|n| n.id));
                if unlocked && !new.is_empty() && !asks && wins::NO_BANNERS.load(Relaxed) {
                    self.banner.replayed(now, &new, wins::banner_duration());
                } else if !new.is_empty() {
                    self.banner.told(now);
                }
                // Even from an app that is muted. The banner may be a moment behind.
                if asks && !wins::let_banner() {
                    self.banner.asked(now);
                }
                // Pictures of people go when their messages do.
                let notes = &self.st.notes;
                self.st.icons.borrow_mut().retain(|k, _| k.strip_prefix(FACE).is_none_or(|p| notes.iter().any(|n| n.face.as_ref().is_some_and(|f| f.path == p))));
                // Newest first. On return show just one, leaving the rest in Home.
                let limit = if unlocked { 1 } else { usize::MAX };
                let fresh: Vec<_> = self.st.notes.iter().filter(|n| new.contains(&n.id) && !self.st.mutes(n) && !(unlocked && n.asks)).take(limit).cloned().collect();
                for n in fresh.into_iter().rev() {
                    self.toast(n);
                }
            }
        }
        self.banners();
        self.dirty |= topic::NOTES;
    }
    /// What we show needs no banner of Windows. While we may not read it, there is only the banner.
    fn banners(&self) {
        let off = self.st.cfg.hides_banners() && !self.st.notes_denied && !self.run.trial && !self.run.hands_off;
        if wins::NO_BANNERS.swap(off, Relaxed) && !off {
            wins::let_banner();
        }
    }
    /// Do others see the screen? Asked when there is something to tell, so nobody has to watch for it.
    fn shared(&self) -> bool {
        self.st.cfg.alerts.quiet_shared && os::privacy::shared()
    }
    /// Play the configured pill notification sound, unless muted or in automated checks.
    pub fn alert_sound(&self) {
        if self.run.hands_off || self.st.cfg.alerts.sound == ardor_core::config::AlertSound::Off {
            return;
        }
        let _ = self.to.audio.send(audio::Cmd::Alert(self.st.cfg.alerts.sound, self.st.cfg.alerts.sound_volume));
    }
    pub fn quiet(&self) -> bool {
        self.st.cfg.alerts.do_not_disturb || self.st.timers.focus().is_some_and(|t| t.paused.is_none()) || self.shared() || self.st.focus_active()
    }
    /// Keep motion and the screen in step with focus mode.
    fn sync_focus(&mut self, was_active: bool) {
        let active = self.st.focus_active();
        if active && !was_active && self.st.toast.as_ref().is_some_and(|t| t.note.id != 0 || matches!(t.to, To::Thread(_) | To::Update)) {
            self.st.toast = None;
        }
        let reduced = self.st.reduced_motion();
        if reduced != self.motion.reduced {
            self.motion.reduced = reduced;
            self.restyle();
        } else if active != was_active {
            self.dirty |= crate::views::topic::ALL;
        }
    }
    /// Let the pill say something.
    pub fn toast(&mut self, n: notify::Note) {
        // Tray balloons can precede the copy in Windows' list. Don't spend its
        // display time or mark its text as already shown behind the lock screen.
        if self.pending_notes.locked() {
            return;
        }
        // The same thing said twice: by a program and by the phone, or as a balloon that Windows
        // turns into a notification.
        let text = format!("{}\n{}", n.title, n.body);
        let again = self.said.0 == text && self.said.1.elapsed() < Duration::from_secs(4);
        if again && n.tray.is_some() && self.st.toast.as_ref().is_some_and(|t| self.st.same_message(&n, &t.note)) {
            // Windows was faster, but only the program itself says who wants to know about a click.
            self.st.toast.as_mut().unwrap().note.tray = n.tray.clone();
        }
        self.said = (text, Instant::now());
        if again || self.told_by_shot(&n.aumid) {
            return;
        }
        // Agents are told about by `agents`, which knows the thread. OpenCode has more to say than it writes down.
        if [Maker::T3, Maker::Copilot].iter().any(|m| self.st.cfg.alerts.of(*m) != Agents::Off && self.st.app_by(*m).is_some_and(|a| a.id == self.st.sender(&n))) {
            return;
        }
        if self.st.cfg.alerts.codes {
            if let Some(d) = ardor_core::codes::find(&format!("{}\n{}", n.title, n.body)) {
                let from = if n.title.is_empty() { n.app.clone() } else { n.title.clone() };
                self.st.forget_waiting(n.id);
                self.keep(StashKind::Code { code: d.clone(), from: from.clone() });
                if self.shared() {
                    return;
                }
                self.st.code = Some(Code { digits: d, from, copied: false, until: Instant::now() + CODE });
                self.st.told_on = self.teller();
                if !self.quiet() {
                    self.alert_sound();
                }
                self.dirty |= topic::PILL;
                return;
            }
        }
        if self.st.cfg.alerts.in_pill && !self.quiet() && !self.st.wait_to_tell(&n, Instant::now()) {
            self.tell_note(n);
        }
    }
    fn tell_note(&mut self, n: notify::Note) {
        let secs = Duration::from_secs(self.st.cfg.alerts.seconds as u64);
        let now = Instant::now();
        if self.st.toast.as_ref().is_some_and(|cur| cur.until > now && ardor_core::toast::weaker_phone_mirror(&cur.note.aumid, &cur.note.app, &cur.note.body, &n.aumid, &n.app, &n.title, &n.body)) {
            return;
        }
        self.st.toast = Some(Toast { note: n, until: now + secs, to: To::Sender });
        self.st.told_on = self.teller();
        self.alert_sound();
        self.dirty |= topic::NOTES;
    }
    /// Whoever only flashes says nothing, but can be named.
    fn flashes(&mut self, id: &str) {
        let told = self.st.toast.as_ref().is_some_and(|t| self.st.sender(&t.note) == id);
        let alerts = &self.st.cfg.alerts;
        if alerts.flashing && !told && !alerts.muted.iter().chain(&alerts.no_flash).any(|m| m == id) {
            let app = self.st.app_name(id);
            let body = tr("Wants your attention").into();
            self.toast(notify::Note { id: 0, app: app.clone(), aumid: id.into(), title: app, body, at: util::now(), face: None, click: None, source: None, tray: None, asks: false });
            if let Some(t) = self.st.toast.as_mut().filter(|t| t.note.aumid == id) {
                t.to = To::Flash;
            }
        }
    }
    /// An icon in the notification area went blank. Some messengers let it blink when somebody writes.
    fn blank(&mut self, i: tray::Icon) {
        self.after(Tick::Blinks, REST.as_millis() as u64);
        if !self.blinks.blank((i.hwnd, i.uid), Instant::now()) {
            return;
        }
        let id = self.app_behind(&i);
        if id.is_empty() || self.st.owner.get(&self.st.active) == Some(&id) {
            return;
        }
        self.poke(&id, Poke::Hop(LEAP));
        self.flashes(&id);
        self.st.blinking.insert(id, i);
        self.dirty |= topic::APPS;
    }
    fn app_behind(&self, i: &tray::Icon) -> String {
        self.st.app_of(util::process_path(tray::owner_pid(i)).unwrap_or_default())
    }
    /// The icon an app has in the notification area, unless it has several.
    pub fn icon_behind(&self, id: &str) -> Option<tray::Icon> {
        self.tray_index(id).map(|i| self.st.tray[i].clone())
    }
    pub fn tray_index(&self, id: &str) -> Option<usize> {
        unique_icon(self.st.tray.iter().map(|i| i.available() && self.app_behind(i) == id))
    }
    /// The screen that tells about what has just come; none if all of them do.
    fn teller(&self) -> Option<isize> {
        // With a bar only on the main screen, the setting for which screen is hidden and every bar tells.
        if !self.st.cfg.bar.all_screens {
            return None;
        }
        let on = match self.st.cfg.alerts.screen {
            TellOn::All => return None,
            TellOn::Main => self.st.main,
            TellOn::Used => {
                // What is in front may be the desktop, which is on all of them.
                let front = wins::foreground();
                let window = self.st.wins.iter().any(|w| w.hwnd == front) || self.screens.iter().any(|s| s.input == front);
                let at = self.pointer();
                if window {
                    wins::monitor_of(front)
                } else {
                    util::monitor_at(at.0, at.1)
                }
            }
        };
        self.screens.iter().any(|s| s.m.id == on).then_some(on)
    }
    /// A message of our own.
    pub fn say(&mut self, title: &str, body: &str) {
        let n = notify::Note {
            id: 0,
            app: ardor_core::APP.into(),
            aumid: String::new(),
            title: title.into(),
            body: body.into(),
            at: util::now(),
            face: None,
            click: None,
            source: None,
            tray: None,
            asks: false,
        };
        self.st.toast = Some(Toast { note: n, until: Instant::now() + Duration::from_secs(self.st.cfg.alerts.seconds as u64), to: To::Sender });
        self.st.told_on = self.teller();
        crate::uia::announce(self, &format!("{title} {body}"));
        self.dirty |= topic::NOTES;
    }
    /// Ease the hidden-tray arc towards shown or hidden, a frame at a time.
    fn tray_arc_tick(&mut self) {
        let target = if self.st.tray_near.is_some() { 1.0 } else { 0.0 };
        if !self.st.moves() {
            self.st.tray_arc = target;
            self.tray_arc_at = None;
            self.dirty |= topic::TRAY;
            return;
        }
        let now = Instant::now();
        let dt = self.tray_arc_at.replace(now).map_or(0.016, |t| now.saturating_duration_since(t).as_secs_f32().min(0.05));
        let speed = if target > self.st.tray_arc { 1.0 / 0.44 } else { 1.0 / 0.30 };
        let delta = target - self.st.tray_arc;
        let step = dt * speed;
        if delta.abs() <= step {
            self.st.tray_arc = target;
            self.tray_arc_at = None;
        } else {
            self.st.tray_arc += step * delta.signum();
            self.after(Tick::TrayArc, 16);
        }
        self.dirty |= topic::TRAY;
    }
    /// Whether the tray icons are shown in a panel, which has the keyboard. On the bar they leave it where it is.
    fn tray_in_panel(&self) -> bool {
        matches!(self.panel(), Some(What::Quick(Quick::Main) | What::Widget(Island::Tray)))
    }
    /// A tray app can only take focus for its menu if the foreground app grants it. Until the menu is gone the bar stays
    /// below it.
    pub fn begin_tray_menu(&mut self, input: isize, window: isize, pid: u32, grant_focus: bool) {
        if pid == 0 || self.run.hands_off {
            return;
        }
        let panel = self.tray_in_panel();
        if should_focus_tray_input(panel, grant_focus, wins::foreground() == input) {
            win::focus(input);
        }
        self.tray_menu = Some(TrayMenu { window, pid, input, focus: MenuFocus::Waiting });
        self.make_way(0);
        // On the bar nothing waits to be closed, so a slow program may take its time.
        self.later(Tick::TrayMenu, if panel { 1500 } else { 3000 });
        if wins::pid(util::hwnd(wins::foreground())) == pid {
            self.tray_foreground(false);
        }
    }

    pub fn prepare_tray_click(&mut self, input: isize) {
        self.clear_tray_menu();
        if !self.run.hands_off && self.tray_in_panel() && wins::foreground() != input {
            win::focus(input);
        }
    }

    fn keeps_tray_menu(&self, pid: u32, front: isize) -> bool {
        keeps_tray_menu(wins::stays(front), wins::menu_of(pid, |h| self.st.wins.iter().any(|w| w.hwnd == h)))
    }

    pub fn resume_tray_input(&mut self, input: isize) {
        if !self.run.hands_off && self.tray_in_panel() && self.tray_menu.as_ref().is_some_and(|menu| menu.input == input) && wins::foreground() != input {
            win::focus(input);
        }
    }

    /// Is the menu of a tray icon open, or about to be? The bar does not leave from under it.
    fn in_tray_menu(&self) -> bool {
        self.tray_menu.as_ref().is_some_and(|m| matches!(m.focus, MenuFocus::Waiting) || wins::menu_of(m.pid, |h| self.st.wins.iter().any(|w| w.hwnd == h)))
    }
    fn clear_tray_menu(&mut self) {
        self.tray_menu = None;
        self.cancel(Tick::TrayMenu);
        self.make_way(0);
    }
    /// What a tray icon opens may lie where the bar is, and not all of it stays on top by itself. The bar goes below it, but
    /// not below a window that is there to stay.
    fn make_way(&mut self, front: isize) {
        let menu = self.tray_menu.as_ref().filter(|m| front != 0 && m.focus == MenuFocus::App && self.keeps_tray_menu(m.pid, front));
        for s in &mut self.screens {
            s.make_way(if menu.is_some_and(|m| m.input == s.input) { front } else { 0 });
        }
    }

    fn tray_foreground(&mut self, settled: bool) {
        let Some(menu) = &mut self.tray_menu else { return };
        let front = wins::foreground();
        let foreground = if front == menu.input {
            Foreground::Panel
        } else if wins::pid(util::hwnd(front)) == menu.pid {
            Foreground::Owner
        } else {
            Foreground::Elsewhere
        };
        let settled = tray_wait_settled(menu.focus, foreground, settled, wins::stays(front));
        match menu.focus.change(foreground, settled, wins::exists(menu.window)) {
            tray_menu::Action::KeepWaiting => {}
            tray_menu::Action::TrackOwner => {
                menu.focus = MenuFocus::App;
                self.cancel(Tick::TrayMenu);
                self.make_way(front);
            }
            tray_menu::Action::WaitForExit => self.later(Tick::TrayMenu, 120),
            tray_menu::Action::Clear => self.clear_tray_menu(),
            tray_menu::Action::Close => self.close(false),
            tray_menu::Action::Restore => {
                let input = menu.input;
                self.clear_tray_menu();
                if self.tray_in_panel() {
                    win::focus(input);
                }
            }
        }
    }

    /// Programs draw them for the taskbar of Windows, sometimes only in black or only in white.
    fn tray_pictures(&self) {
        let mut icons = self.st.icons.borrow_mut();
        icons.retain(|k, _| !k.starts_with("tray:"));
        for (i, t) in self.st.tray.iter().enumerate() {
            let b = t.image.as_ref().map(|p| {
                let lit = if self.st.pal.dark { os::image::for_dark(p) } else { os::image::for_light(p) };
                Bitmap::new(p.w, p.h, lit.map_or_else(|| p.bgra.clone(), |l| l.bgra))
            });
            icons.insert(format!("tray:{i}"), b);
        }
    }
    fn tray(&mut self, e: tray::Event) {
        match e {
            tray::Event::Icons(mut v) => {
                // Without words of its own, an icon goes by the name of its program.
                for i in v.iter_mut().filter(|i| i.listed() && i.tip.trim().is_empty()) {
                    i.tip = self.st.app_name(&self.app_behind(i));
                }
                let blank = |i: &tray::Icon| i.image.as_ref().is_some_and(|p| p.bgra.iter().all(|b| *b == 0));
                let seen = |i: &tray::Icon| self.st.tray.iter().any(|o| (o.hwnd, o.uid) == (i.hwnd, i.uid) && !blank(o));
                let gone: Vec<_> = v.iter().filter(|i| i.available() && blank(i) && seen(i)).cloned().collect();
                self.st.tray = v;
                gone.into_iter().for_each(|i| self.blank(i));
                self.tray_pictures();
                self.dirty |= topic::TRAY;
            }
            tray::Event::Badges(all) => {
                self.st.badges = all.into_iter().map(|(w, p)| (w, Bitmap::new(p.w, p.h, p.bgra.clone()))).collect();
                self.dirty |= topic::APPS;
            }
            tray::Event::Progress(all) => {
                self.st.progress = all;
                self.dirty |= topic::APPS;
            }
            tray::Event::Balloon { hwnd, title, body, icon } => {
                // Its icon may be one from before we started, which nobody told us about.
                let path = util::process_path(tray::window_pid(hwnd)).unwrap_or_default();
                let id = self.st.tray_sender(&path);
                if !self.st.muted(&id, &path) {
                    let app = self.st.app_name(&id);
                    self.toast(notify::Note { id: 0, app, aumid: path, title, body, at: util::now(), face: None, click: None, source: None, tray: icon, asks: false });
                }
            }
        }
    }
    /// Say when a limit is nearly used up, and when it is back.
    fn limits(&mut self) {
        let now = util::now();
        let seats = usage::seats(&self.st.cfg.ai, &self.st.accounts);
        let mut news = vec![];
        for (p, seat) in self.st.accounts.iter().zip(seats) {
            for w in &p.windows {
                let is = w.current(now);
                let was = self.used_up.insert((p.id.clone(), w.label.clone(), w.length), is.used);
                if let Some(t) = was.and_then(|was| usage::turn(was, is.used)).filter(|_| seat != Showing::Hidden) {
                    news.push((p.name.clone(), t, is));
                }
            }
        }
        if self.st.cfg.ai.warn && !self.quiet() && !news.is_empty() {
            for (name, t, w) in news {
                let what = views::widgets::window_name(&w);
                let limit = |used| views::bar::limit(&self.st.cfg.ai, used);
                match t {
                    Turn::NearlyOut if w.resets_at > now => {
                        self.say(&pair(name, tr("limit nearly used up")), &pair(&what, limit(w.used) + comma() + &tr("resets in {}").replace("{}", &ardor_core::i18n::span(w.resets_at - now))))
                    }
                    Turn::NearlyOut => self.say(&pair(name, tr("limit nearly used up")), &pair(&what, limit(w.used))),
                    Turn::Fresh => self.say(&pair(name, tr("limit is back")), &what),
                }
            }
            self.alert_sound();
        }
    }
    /// Asks for the agents of a program when it has written something, or forgets them when nobody wants to know.
    fn look_at_agents(&mut self, by: Maker) {
        /// How often to look without a sign. A session of GitHub Copilot may be new, and one of any program may have died without a word.
        const AGAIN: Duration = Duration::from_secs(15);
        let of = &mut self.agents[by as usize];
        if self.st.cfg.alerts.of(by) == Agents::Off {
            if of.looked.is_some() {
                *of = Default::default();
                self.agents(by, None);
            }
            return;
        }
        let at = match by {
            Maker::T3 => vec![os::agents::root().and_then(|r| os::agents::stamp(&r))],
            Maker::Copilot => os::copilot::stamp(&of.files),
            Maker::OpenCode => vec![os::opencode::database().and_then(|f| os::opencode::stamp(&f))],
        };
        if at != of.at || of.looked.is_none_or(|t| by != Maker::T3 && t.elapsed() > AGAIN) {
            (of.at, of.looked) = (at, Some(Instant::now()));
            jobs::agents(&self.link, by);
        }
    }
    /// Agents have moved on. What matters most is told, unless the user is looking at it anyway.
    fn agents(&mut self, by: Maker, now: Option<Vec<Agent>>) {
        let known = std::mem::replace(&mut self.agents[by as usize].known, now.is_some());
        let now = now.unwrap_or_default();
        let all = self.st.agents.get_or_insert_default();
        let was: Vec<Agent> = all.extract_if(.., |a| a.by == by).collect();
        all.extend(now.iter().cloned());
        all.sort_by_key(|a| a.by as u8);
        if was == now {
            return;
        }
        self.dirty |= topic::APPS | topic::PILL;
        // What was there at the first look is no news.
        if !known {
            return;
        }
        let mut news = ardor_core::agents::news(&was, &now);
        news.retain(|a| a.phase.wanted(self.st.cfg.alerts.of(by)));
        let Some(a) = news.into_iter().max_by_key(|a| (a.phase.waits(), a.phase == Phase::Failed)).cloned() else { return };
        let app = self.st.program(&a).map_or(String::new(), |a| a.id.clone());
        let looking = match a.within[..] {
            [] => !app.is_empty() && self.st.owner.get(&self.st.active) == Some(&app),
            _ => self.st.window(&a).is_some_and(|w| w.hwnd == self.st.active),
        };
        let important = self.st.focus_active() && self.st.cfg.focus.important_agents && !self.st.cfg.alerts.do_not_disturb && (a.phase.waits() || a.phase == Phase::Failed);
        if looking || self.quiet() && !important {
            return;
        }
        let body = [views::bar::doing(a.phase), a.project.as_str()].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
        self.say(&a.title, &body);
        self.alert_sound();
        if let Some(t) = &mut self.st.toast {
            (t.note.app, t.note.aumid, t.to) = (by.name().into(), app, To::Thread(a.id));
        }
    }
    // New versions.

    /// The first moments of this copy. If it is an update, or one that had to be taken back, that is worth a word.
    fn arrived(&mut self) {
        let kept = file("timer.json");
        if kept.exists() {
            let mut first: KeptTimer = store::load(&kept);
            let more = std::mem::take(&mut first.more);
            for t in std::iter::once(first).chain(more).take(64) {
                let Some(ms) = t.now(util::now()) else { continue };
                let mut timer = Timer { paused: Some(Duration::from_millis(ms.max(0) as u64)), rest: t.rest, ..Timer::new(t.total, t.focus) };
                if !t.paused {
                    timer.go_on();
                }
                self.st.timers.start(timer);
            }
            if self.st.timers.is_empty() {
                let _ = std::fs::remove_file(kept);
            }
        }
        self.sync_focus(false);
        let was = self.memory.clone();
        let own = Version::own();
        let news = self.memory.begin(own);
        if self.memory != was {
            crate::install::refresh();
            let _ = store::save(&crate::update::memory_file(), &self.memory);
        }
        // Whoever has just updated may ask at once what is new. Otherwise there is no hurry, and maybe no network yet.
        self.after(Tick::Update, if news == Some(News::Updated) { 1000 } else { 40_000 });
        // By then the old copy has seen that this one is well.
        self.after(Tick::Clean, 40_000);
        let own = own.to_string();
        match news {
            Some(News::Updated) => self.say_update(&tr("Ardor is now {}").replace("{}", &own), tr("Click to see what is new")),
            Some(News::Failed(v)) => self.say_update(&tr("Ardor {} did not start").replace("{}", &v), &tr("So this is {} again").replace("{}", &own)),
            None => {}
        }
    }
    /// A word about a version; a click on it shows more.
    fn say_update(&mut self, title: &str, body: &str) {
        self.say(title, body);
        if let Some(t) = &mut self.st.toast {
            t.to = To::Update;
            t.until += Duration::from_secs(6);
        }
    }
    pub fn look_for_update(&mut self) {
        if !self.st.update.busy() {
            self.st.update.stage = Stage::Looking;
            self.dirty |= topic::UPDATE;
            crate::update::look(&self.link);
        }
        if self.st.cfg.general.updates {
            // The only start there is when this was switched on after the program had started.
            self.later(Tick::Update, LOOK);
        }
    }
    fn newest(&mut self, a: Answer) {
        let u = &mut self.st.update;
        if u.busy() {
            return;
        }
        let asked = u.stage == Stage::Looking;
        u.stage = Stage::Rest;
        match a {
            Answer::Newest(r) => (u.release, u.looked) = (Some(r), Some(util::local_now())),
            Answer::Nothing => u.looked = Some(util::local_now()),
            Answer::Silence => {
                if asked {
                    u.stage = Stage::Failed(tr("GitHub does not answer").into());
                }
                self.later(Tick::Update, 30 * 60_000);
            }
        }
        self.dirty |= topic::UPDATE;
        // Told once for each version, and not while somebody wants quiet. A later look tells it then.
        let Some(v) = self.st.update.newer().map(|r| r.version) else { return };
        let looking = asked || matches!(self.panel(), Some(What::Update));
        if (looking || !self.quiet() && !self.game) && self.memory.tell(v) {
            let _ = store::save(&crate::update::memory_file(), &self.memory);
            if looking {
                return;
            }
            self.say_update(&tr("Ardor {} is here").replace("{}", &v.to_string()), tr("Click to see what is new"));
            self.alert_sound();
        }
    }
    /// Written down at once, so that it goes on after an update, a restart of Windows or a crash.
    pub fn timer_changed(&mut self) {
        self.cancel(Tick::Second);
        self.dirty |= topic::TIMER;
        let kept = file("timer.json");
        let mut all =
            self.st.timers.iter().map(|t| KeptTimer { total: t.total, left: t.left().as_millis() as i64, at: util::now(), paused: t.paused.is_some(), focus: t.focus, rest: t.rest, more: vec![] });
        if let Some(first) = all.next() {
            let t = KeptTimer { more: all.collect(), ..first };
            let _ = store::save(&kept, &t);
        } else {
            let _ = std::fs::remove_file(kept);
        }
    }

    /// Tell about what will begin, for whoever wants that.
    /// Events whose reminder moment falls between `last` and `st.now`.
    fn remind(&mut self, last: i64) {
        let due = due_reminders(&self.st, last, util::now());
        if due.is_empty() {
            return;
        }
        let mut first = None;
        for (note, link) in due {
            let filed = self.st.push_own_note(note);
            first.get_or_insert((filed, link));
        }
        self.dirty |= topic::NOTES;
        if let Some((note, link)) = first.filter(|_| !self.shared()) {
            let _ = unsafe { windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONASTERISK) };
            self.say_long(&note.title, &note.body, To::Event(link));
            if let Some(t) = &mut self.st.toast {
                t.note = note;
            }
        }
    }
    /// Say something that somebody who has just left the desk should still find.
    fn say_long(&mut self, title: &str, body: &str, to: To) {
        self.say(title, body);
        if let Some(t) = &mut self.st.toast {
            (t.to, t.until) = (to, t.until.max(Instant::now() + Duration::from_secs(20)));
        }
    }
    fn timer_done(&mut self) {
        let over = self.st.timers.take_over();
        // Focus has the most to tell.
        let Some(t) = over.iter().find(|t| t.focus).or(over.first()) else { return };
        self.st.reset_timer_focus_choice();
        if self.st.cfg.home.ring {
            audio::ring(true);
        } else {
            let _ = unsafe { windows::Win32::System::Diagnostics::Debug::MessageBeep(MB_ICONASTERISK) };
        }
        let rest = if t.focus { self.st.cfg.home.break_minutes * 60 } else { 0 };
        let mut body = over.iter().map(|t| ardor_core::i18n::exact(t.total)).collect::<Vec<_>>().join(" · ");
        if rest > 0 {
            self.st.timers.start(Timer { rest: true, ..Timer::new(rest, false) });
            body = pair(tr("Break"), ardor_core::i18n::exact(rest));
        }
        // Nothing was said of them while they came.
        let since = util::now() - t.total;
        let missed = self.st.notes.iter().filter(|n| t.focus && n.at >= since && !self.st.mutes(n));
        let missed = ardor_core::toast::callers(&missed.map(|n| n.app.as_str()).collect::<Vec<_>>());
        if !missed.is_empty() {
            body = tr("Meanwhile: {}").replace("{}", &missed);
            self.st.tab = Tab::Notes;
        }
        self.say_long(if t.focus { tr("Focus is over") } else { tr("Time is up") }, &body, To::Timer(t.focus));
        self.timer_changed();
    }

    // Settings and files.

    /// Change the settings and do whatever follows from the change.
    pub fn set(&mut self, f: impl FnOnce(&mut Config)) {
        let was = self.st.cfg.clone();
        f(&mut self.st.cfg);
        self.changed(was);
    }
    /// Apart from `set`, or the program would hold a copy of all this for every one of its callers.
    fn changed(&mut self, was: Config) {
        self.st.cfg.repair();
        let now = self.st.cfg.clone();
        if was == now {
            return;
        }
        self.unsaved.config = true;
        self.after(Tick::Save, 400);
        if was.focus.with_timer != now.focus.with_timer {
            self.st.reset_timer_focus_choice();
        }
        if was.look != now.look || was.general.language != now.general.language || was.bar.round_icons != now.bar.round_icons || was.bar.backing_style != now.bar.backing_style {
            if was.look.font != now.look.font {
                self.gfx.shared.set_family(&now.look.font);
            }
            self.look();
            if (was.look.glass, was.look.saving) != (now.look.glass, now.look.saving) {
                self.wallpaper();
            }
            self.after(Tick::Restyle, 25);
        }
        if (was.bar.distance, was.bar.height) != (now.bar.distance, now.bar.height) {
            // The windows that end above the bar follow. While a slider is moved that waits.
            self.later(Tick::Settled, 300);
        }
        if was.general.size != now.general.size || self.screens.iter().any(|s| s.edge != self.st.edge_on(s.m.id)) || self.with_bar(&was) != self.with_bar(&now) {
            let open = self.shown.panel.clone();
            self.start_over();
            // Stay in the settings while trying things out.
            if let Some(p) = open {
                self.open(p.what, Some(p.monitor), None);
            }
        }
        let g = |c: &Config| {
            let g = &c.general;
            let hides: Vec<Hide> = self.st.displays.iter().map(|d| c.bar.hide_on(&d.key)).collect();
            let keys = (g.win_key, c.search.windows_start, g.alt_tab, g.media_keys, g.clips_key && c.feeds.clipboard, g.number_keys, g.search_key);
            (hides, g.replace_taskbar, keys, c.home.notifications, c.bar.reserve_space, c.bar.hide, c.bar.backing)
        };
        if g(&was) != g(&now) {
            self.take_over();
            self.look_around();
        } else if was.pill.changes != now.pill.changes || was.switcher.same_app != now.switcher.same_app {
            self.take_keys();
        }
        if !now.alerts.shots || !now.feeds.clipboard {
            self.drop_shot();
        }
        if was.bar.round_maximised != now.bar.round_maximised {
            self.round_maximised();
        }
        if was.feeds.websites != now.feeds.websites {
            if !now.feeds.websites {
                self.st.site_key = None;
                self.st.site_now = None;
            } else {
                self.site_lookup();
            }
            self.dirty |= topic::SCREEN;
        }
        if was.pill.quiet != now.pill.quiet {
            media::quiet(&now.pill.quiet);
            let _ = self.to.media.send(media::Cmd::Sessions);
        }
        if was.home.preferred_player != now.home.preferred_player {
            media::prefer(&now.home.preferred_player);
            let _ = self.to.media.send(media::Cmd::Sessions);
        }
        if was.alerts.downloads != now.alerts.downloads {
            os::downloads::stop();
            if now.alerts.downloads {
                os::downloads::watch(self.link.post(Msg::Downloaded));
            }
        }
        if was.pill != now.pill {
            self.lyrics();
        }
        if was.pill.level != now.pill.level {
            // The windows get what the bar no longer needs, or give it back.
            self.after(Tick::Settled, 0);
        }
        self.st.stash.most = Some(now.feeds.remember);
        if was.weather.town != now.weather.town {
            self.st.weather = None;
            self.st.towns.clear();
            // What is still on its way is about the town before.
            jobs::WEATHER.next();
            jobs::TOWNS.next();
            self.later(Tick::Weather, 0);
        }
        if was.weather.air != now.weather.air {
            self.later(Tick::Weather, 0);
        }
        if was.feeds.calendars != now.feeds.calendars {
            self.st.events.clear();
            jobs::CALENDARS.next();
            self.later(Tick::Calendars, 0);
        }
        if was.hides_banners() != now.hides_banners() {
            self.banner = Default::default();
        }
        if now.reads_notifications() != self.to.notes.is_some() {
            self.pending_notes.clear();
            self.to.notes(notify::Cmd::Stop);
            self.to.notes = now.reads_notifications().then(|| notify::start(self.link.post(Msg::Notes)));
            self.st.set_windows_notes(vec![]);
            self.st.notes_denied = false;
        }
        self.banners();
        if was.bar.badges != now.bar.badges {
            if let Some(old) = self.to.badges.take() {
                let _ = old.send(notify::Cmd::Stop);
            }
            self.to.badges = now.bar.badges.then(|| badges::start(self.link.post(Msg::Numbers)));
            self.st.numbers.clear();
        }
        if was.status.zones != now.status.zones {
            self.look_elsewhere();
        }
        if was.status.keyboard != now.status.keyboard {
            self.look_at_keyboard();
        }
        if was.search.recent_first != now.search.recent_first || (now.search.recent_apps && !was.search.recent_apps) {
            if was.search.recent_first != now.search.recent_first {
                self.st.screen.recent.clear();
            }
            if now.search.recent_first || now.search.recent_apps {
                // Start with the windows we have already seen, newest last.
                for h in self.recent.iter().rev() {
                    if let Some(id) = self.st.owner.get(h) {
                        let id = self.st.profile(id).map_or(id, |p| &p.app).clone();
                        if self.st.app(&id).is_some() {
                            self.st.screen.remember(&id);
                        }
                    }
                }
            }
            self.unsaved.screen = true;
        }
        if (was.search.folders, was.search.apps_as) != (now.search.folders, now.search.apps_as) {
            self.apps_at = None;
            self.refresh_apps();
            if !now.search.folders || now.search.apps_as != AppsAs::Grid {
                self.st.apps_folder = None;
            }
        }
        if Maker::ALL.iter().any(|m| was.alerts.of(*m) != now.alerts.of(*m)) {
            self.after(Tick::Agents, 0);
        }
        if was.ai != now.ai {
            self.watch_sources();
            self.after(Tick::Limits, 0);
        }
        if now.general.updates && !was.general.updates {
            self.look_for_update();
        }
        if was.feeds.github != now.feeds.github {
            self.st.github.clear();
            jobs::GITHUB.next();
            self.later(Tick::Github, 0);
        }
        if was.bar.folders != now.bar.folders {
            self.dirty |= topic::APPS;
        }
        let pins = |c: &Config| (c.bar.pins.clone(), c.bar.screen_pins.clone(), c.bar.apps_on);
        if pins(&was) != pins(&now)
            || was.bar.folders != now.bar.folders
            || was.bar.hidden_apps != now.bar.hidden_apps
            || was.bar.always_show != now.bar.always_show
            || was.bar.recent != now.bar.recent
        {
            self.windows();
        }
        if pins(&was) != pins(&now) || was.bar.start_pins != now.bar.start_pins {
            crate::search::pins_changed(&mut self.st);
        }
        if was.bar.adapter != now.bar.adapter {
            self.st.traffic.clear();
            self.later(Tick::Stats, 0);
        }
        let shows = |c: &Config, i| c.bar.zone(i).map(|_| (c.bar.disk, c.bar.gpu, c.bar.card.clone()));
        if [Island::System, Island::Disk, Island::Gpu].into_iter().any(|i| shows(&now, i).is_some() && shows(&now, i) != shows(&was, i)) {
            self.looks = 0;
            self.later(Tick::Stats, 0);
        }
        // What is lit up under the icons is as high as they are, and as the bar is deep.
        if was.bar.height != now.bar.height
            || was.bar.start_button != now.bar.start_button
            || was.bar.icons != now.bar.icons
            || was.bar.magnify != now.bar.magnify
            || was.bar.growth != now.bar.growth
            || was.bar.neighbours != now.bar.neighbours
            || was.bar.icon() != now.bar.icon()
        {
            self.after(Tick::Restyle, 0);
        }
        if now.bar.zone(Island::Wallpaper).is_some() && was.bar.zone(Island::Wallpaper).is_none() {
            self.wallpaper();
        }
        self.dirty = topic::ALL;
    }

    fn watch_sources(&mut self) {
        let files: Vec<&String> = self.st.cfg.ai.sources.iter().filter(|s| !s.starts_with("https://")).collect();
        self.sources.retain(|w| files.contains(&&w.0));
        for f in files {
            if !self.sources.iter().any(|w| w.0 == *f) {
                self.sources.push((f.clone(), jobs::watch_source(&self.link, f)));
            }
        }
    }
    /// Take over what somebody else wrote into the settings file, and leave the file as it is. What was changed in the program
    /// and is not written yet comes first.
    fn reread(&mut self) {
        let path = file(CONFIG);
        if self.unsaved.config || written(&path) == self.config_at {
            return;
        }
        // Not what is about to be replaced by our own newer one.
        self.writer.finish();
        let at = written(&path);
        if at.is_none() {
            return;
        }
        // Busy for a moment: whoever writes it may be halfway through.
        let Ok(bytes) = std::fs::read(&path) else { return self.after(Tick::Reread, 1000) };
        self.config_at = at;
        // In whatever way it was saved: the `>` of PowerShell writes what Notepad calls Unicode. What is no text changes nothing.
        if let Some(c) = ardor_core::store::text(&bytes).and_then(|t| Config::changed(&t)) {
            self.set(|now| *now = c);
            self.unsaved.config = false;
        }
    }

    pub fn save(&mut self) {
        let u = std::mem::take(&mut self.unsaved);
        let (st, to) = (&self.st, &self.writer);
        let mut ok = true;
        if u.config {
            ok &= st.cfg.text().and_then(|t| to.write(file(CONFIG), t.into_bytes(), Ok)).is_ok();
        }
        if u.todos {
            ok &= to.save(file(TODOS), &st.todos).is_ok();
        }
        if u.own {
            ok &= to.save(file(OWN), &st.own).is_ok();
        }
        if u.stash {
            ok &= serde_json::to_vec(&st.stash).is_ok_and(|b| to.write(file(STASH), b, vault::seal).is_ok());
        }
        if u.screen {
            ok &= to.save(file(SCREEN), &st.screen).is_ok();
        }
        if u.habits {
            ok &= to.save(file(HABITS), &st.habits).is_ok();
        }
        if !ok {
            // The disk may be full or busy; what is not written yet is not forgotten.
            self.unsaved = u;
            self.later(Tick::Save, 30_000);
        }
    }
    /// The same for a file that could not be written on the other thread.
    fn not_saved(&mut self, path: &Path) {
        let u = &mut self.unsaved;
        match path.file_name().and_then(|n| n.to_str()) {
            Some(CONFIG) => u.config = true,
            Some(TODOS) => u.todos = true,
            Some(OWN) => u.own = true,
            Some(STASH) => u.stash = true,
            Some(SCREEN) => u.screen = true,
            Some(HABITS) => u.habits = true,
            _ => return,
        }
        self.after(Tick::Save, 30_000);
    }
    /// Save, and wait for the disk: the program or the computer may be gone in a moment.
    pub fn save_now(&mut self) {
        self.save();
        self.writer.finish();
    }

    pub fn quit(&mut self) {
        self.quit = true;
    }
    fn leave(&mut self) {
        win::switch_mouse(Vec::new());
        self.end_peek();
        wins::let_banner();
        // From now on nobody is told that this copy is running, so another one can take its place.
        win::destroy(self.host);
        self.screen_time();
        // A draft still in a setting field, and a size whose tick has not come yet, are saved too.
        self.commit_field();
        if let Some(size) = self.st.size.take() {
            if self.st.cfg.general.size != size {
                self.st.cfg.general.size = size;
                self.st.cfg.repair();
                self.unsaved.config = true;
            }
        }
        self.save_now();
        self.stickies.end();
        audio::stop_listening();
        keys::stop();
        tray::stop();
        ardor_platform::indicator::stop();
        self.tray_hover.end();
        if let Some(h) = self.rounded.take() {
            wins::round_corner(h, false);
        }
        self.screens.clear();
        if !self.run.trial {
            taskbar::give_back(Duration::from_secs(2));
            self.rooms.clone().follow_soon();
        }
    }

    // For the parts of the program that live in other files.

    pub fn link_host(&self) -> isize {
        self.host
    }
    /// Whose keyboard it was before a panel took it, or 0.
    pub fn before(&self) -> isize {
        self.before
    }
}

/// Whether Ardor should step aside for a game.
/// While already stepped aside, keep hands off as long as a native Windows shell overlay (Start
/// menu, Search, Task View) holds foreground focus so a second `Win` press closes the native menu
/// instead of opening Ardor's bar and Start menu underneath it.
fn step_aside_game(enabled: bool, was_game: bool, covered: bool, front_is_game: bool, front_is_shell_overlay: bool) -> bool {
    enabled && (covered && front_is_game || was_game && front_is_shell_overlay)
}

/// Keep an auto-hidden bar visible while the pointer is near it, something on it is busy, or an
/// item is being dragged over it.
fn keep_revealed(near: bool, busy: bool, dropping: bool) -> bool {
    near || busy || dropping
}

/// Whether a stats answer about graphics cards should replace what is kept: when somebody asked, or when cards were named.
fn keep_gpu(asked: bool, cards: usize) -> bool {
    asked || cards > 0
}

/// Does a game have this screen? One that is not seen on any may have them all.
fn taken(covered: &[isize], screen: isize) -> bool {
    covered.is_empty() || covered.contains(&screen)
}

/// Start the interface and stay in it until the end.
pub fn start(run: Run) -> Result<()> {
    unsafe { RoInitialize(RO_INIT_SINGLETHREADED)? };
    // Animations need it for as long as the thread runs.
    let _queue =
        unsafe { CreateDispatcherQueueController(DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA })? };
    // For dragging things onto the bar.
    unsafe { windows::Win32::System::Ole::OleInitialize(None)? };
    App::new(run)?.main_loop();
    Ok(())
}

/// The windows that can cover something. `behind`: those the desktop was raised over.
fn in_sight<'a>(wins: &'a [wins::Win], behind: &'a [isize]) -> impl Iterator<Item = &'a wins::Win> {
    wins.iter().filter(|w| !w.minimized && !behind.contains(&w.hwnd) && !wins::elsewhere(w.hwnd))
}

fn active_levels(listening: bool, playing: bool, incoming: [f32; os::audio::BANDS]) -> Option<[f32; os::audio::BANDS]> {
    (listening && playing).then_some(incoming)
}

fn should_focus_tray_input(in_panel: bool, grant_focus: bool, already_focused: bool) -> bool {
    (in_panel || grant_focus) && !already_focused
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FlashAction {
    /// The flashing window (or its root owner) is already in front.
    Ignore,
    /// Another window of the active app flashed: mark the window without hopping or popping a pill notice.
    MarkOnly,
    /// A background app flashed: mark the window, hop its icon, and show the pill notice.
    Notify,
}

/// The app currently in front, using `front_pid` to recognise newly opened unowned dialogs before `Tick::Windows` runs.
fn active_app_id(st: &State, front: isize, front_root: isize, front_is_ours: bool, front_pid: u32) -> Option<String> {
    if front == 0 || front_is_ours {
        return st.owner.get(&st.active).cloned();
    }
    for h in [front_root, front] {
        if h != 0 {
            if let Some(id) = st.owner.get(&h) {
                return Some(id.clone());
            }
        }
    }
    if front_pid != 0 {
        if let Some(w) = st.wins.iter().find(|w| w.pid == front_pid) {
            return st.owner.get(&w.hwnd).cloned();
        }
    }
    None
}

/// How to respond to a `HSHELL_FLASH` for `flashing` (whose root owner is `flashing_root`).
fn flash_action(flashing: isize, flashing_root: isize, active: isize, front: isize, front_root: isize, flashing_app: Option<&str>, active_app: Option<&str>) -> FlashAction {
    let same_window = flashing == active || (flashing_root != 0 && flashing_root == active) || (front != 0 && (flashing == front || (flashing_root != 0 && flashing_root == front_root)));
    if same_window {
        return FlashAction::Ignore;
    }
    if flashing_app.is_some_and(|id| active_app == Some(id)) {
        return FlashAction::MarkOnly;
    }
    FlashAction::Notify
}

/// Whether the pointer is on what shows the current notification: the corner card, or the pill on a screen that shows
/// that notification and is not covered by a newer screenshot.
fn toast_pointed(st: &State, hovered: Option<(isize, Slot)>, now: Instant) -> bool {
    let Some(t) = &st.toast else { return false };
    match hovered {
        Some((monitor, Slot::Note)) => st.cfg.alerts.card != Corner::Off && st.tells(monitor),
        Some((monitor, Slot::Bar(Island::Pill))) => st.cfg.alerts.card == Corner::Off && st.tells(monitor) && !st.shot.is_some_and(|s| s.until > now && s.until > t.until),
        _ => false,
    }
}

/// Keeps a notification open while what shows it is pointed at, and clears it once its time is up.
fn expire_toast(st: &mut State, hovered: Option<(isize, Slot)>, now: Instant) {
    if toast_pointed(st, hovered, now) {
        if let Some(t) = &mut st.toast {
            t.until = t.until.max(now + Duration::from_secs(1));
        }
    }
    if st.toast.as_ref().is_some_and(|t| t.until <= now) {
        st.toast = None;
    }
}

/// Whether Settings stays open when clicking bar actions (apps, windows, desktops).
pub fn keeps_open_on_bar(panel: Option<&What>) -> bool {
    matches!(panel, Some(What::Settings(_)))
}
/// Whether a panel in the middle of the screen stays while another program comes to the front. The settings do not: they
/// would stand over that program until closed, and hold the bar up with them.
fn stays_in_the_middle(w: &What) -> bool {
    matches!(w, What::Welcome(_) | What::Switcher)
}

fn keeps_tray_menu(stays: bool, in_menu: bool) -> bool {
    !stays || in_menu
}
fn tray_click_closes(ours: bool, soft: bool, keeps_menu: bool) -> bool {
    !ours && !soft && !keeps_menu
}
fn tray_wait_settled(focus: MenuFocus, foreground: Foreground, settled: bool, stays: bool) -> bool {
    settled || (focus == MenuFocus::Waiting && foreground == Foreground::Elsewhere && stays)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// As Counter-Strike 2 does in exclusive full screen, with the window of Steam behind it.
    #[test]
    fn a_panel_survives_a_game_that_minimizes_itself() {
        let ms = |n| Some(Duration::from_millis(n));
        assert!(lost_to_nobody(ms(400), true, false));
        // A click elsewhere, a game that is still there, much later, or no game at all: the panel closes as always.
        assert!(!lost_to_nobody(ms(400), true, true));
        assert!(!lost_to_nobody(ms(400), false, false));
        assert!(!lost_to_nobody(ms(5000), true, false));
        assert!(!lost_to_nobody(None, true, false));
    }

    #[test]
    fn a_song_is_asked_for_once_its_length_is_known() {
        let mut t = crate::state::tests::track("player", true);
        let known = song_key(&t);
        t.duration += 1.0;
        assert_eq!(song_key(&t), known);
        t.duration = 0.0;
        assert_ne!(song_key(&t), known, "that there are no words for it counts only for now");
    }
    #[test]
    fn progress_ticks_only_while_a_line_can_move() {
        assert!(!progress_moves(true, 10.0, 0.0));
        assert!(!progress_moves(false, 10.0, 60.0));
        assert!(!progress_moves(true, 60.0, 60.0));
        assert!(progress_moves(true, 59.9, 60.0));
        assert!(progress_moves(true, 0.0, 60.0));
    }

    #[test]
    fn a_bar_next_to_a_game_is_still_measured() {
        assert_eq!(measure_every(true, false, true, 30), Some(5000));
        assert_eq!(measure_every(true, false, false, 30), Some(2000));
        assert_eq!(measure_every(false, true, true, 30), Some(1000));
        assert_eq!(measure_every(false, false, true, 30), None);
    }
    /// Such as when Win brings the bar back over a game.
    #[test]
    fn old_numbers_are_replaced_at_once() {
        assert_eq!(measure_every(true, false, true, 0), Some(0));
        assert_eq!(measure_every(true, false, true, 1), Some(250));
        assert_eq!(measure_every(true, false, true, 2), Some(5000));
    }

    #[test]
    fn every_screen_has_its_own_wallpaper() {
        let picture = |c: u8| os::image::Pixels { w: 1, h: 1, bgra: vec![c, c, c, 255] };
        let mut have = HashMap::new();
        assert!(replace_pictures(&mut have, vec![(1, picture(10)), (2, picture(20))]));
        assert_eq!((have[&1].bgra[0], have[&2].bgra[0]), (10, 20));
        assert!(!replace_pictures(&mut have, vec![(1, picture(10)), (2, picture(20))]), "nothing to draw again");
        // A slideshow changes one of them, then a screen is unplugged.
        assert!(replace_pictures(&mut have, vec![(1, picture(10)), (2, picture(30))]));
        assert_eq!((have[&1].bgra[0], have[&2].bgra[0]), (10, 30));
        assert!(replace_pictures(&mut have, vec![(1, picture(10))]) && !have.contains_key(&2));
    }

    #[test]
    fn a_game_behind_the_desktop_covers_nothing() {
        let win = |hwnd, minimized| wins::Win { hwnd, title: String::new(), aumid: String::new(), exe: String::new(), pid: 1, minimized, monitor: 1, topmost: false };
        let all = [win(1, true), win(2, false), win(3, false)];
        let seen = |behind: &[isize]| in_sight(&all, behind).map(|w| w.hwnd).collect::<Vec<_>>();
        assert_eq!((seen(&[]), seen(&[2])), (vec![2, 3], vec![3]));
    }

    #[test]
    fn step_aside_survives_native_start_menu_until_focus_leaves() {
        // Enter game mode when a fullscreen game covers a screen.
        assert!(step_aside_game(true, false, true, true, false));
        // Native Start opens over a borderless fullscreen game (still covered) -> stay stepped aside.
        assert!(step_aside_game(true, true, true, false, true));
        // Native Start opens after an exclusive fullscreen game minimizes (not covered) -> stay stepped aside.
        assert!(step_aside_game(true, true, false, false, true));
        // Focus leaves native Start for the desktop or a regular app -> exit game mode.
        assert!(!step_aside_game(true, true, false, false, false));
        assert!(!step_aside_game(true, true, true, false, false));
        // Native Start opened outside a game (or over a non-game fullscreen video) -> never enter game mode.
        assert!(!step_aside_game(true, false, false, false, true));
        assert!(!step_aside_game(true, false, true, false, true));
        // Disabling the setting exits game mode immediately even while native Start is open.
        assert!(!step_aside_game(false, true, true, true, false));
        assert!(!step_aside_game(false, true, true, false, true));
    }

    #[test]
    fn hidden_graphics_island_keeps_its_curve() {
        assert!(!keep_gpu(false, 0));
        assert!(keep_gpu(true, 0));
        assert!(keep_gpu(false, 1));
    }
    #[test]
    fn revealed_bar_stays_up_while_dropping() {
        assert!(!keep_revealed(false, false, false));
        assert!(keep_revealed(true, false, false));
        assert!(keep_revealed(false, true, false));
        assert!(keep_revealed(false, false, true));
    }
    #[test]
    fn a_game_has_only_the_screens_it_covers() {
        assert!(taken(&[1], 1) && !taken(&[1], 2));
        assert!(taken(&[], 1) && taken(&[], 2));
    }
    #[test]
    fn stale_levels_after_pause_are_ignored() {
        let live = [0.7, 0.5, 0.9, 0.4, 0.6];
        assert_eq!(active_levels(true, true, live), Some(live));
        assert_eq!(active_levels(false, false, live), None);
        assert_eq!(active_levels(true, false, live), None);
        assert_eq!(active_levels(false, true, live), None);
    }
    fn bat(percent: u8, charging: bool, plugged: bool, saver: bool, minutes: Option<u32>) -> power::Battery {
        power::Battery { percent, charging, plugged, saver, minutes }
    }

    #[test]
    fn power_source_changed_tracks_ac_saver_and_presence() {
        let dc = Some(bat(80, false, false, false, Some(240)));
        let ac = Some(bat(80, false, true, false, Some(240)));
        assert!(power_source_changed(dc, ac));
        assert!(power_source_changed(ac, dc));

        let dc_saver = Some(bat(80, false, false, true, Some(240)));
        assert!(power_source_changed(dc, dc_saver));
        assert!(power_source_changed(dc_saver, dc));

        assert!(power_source_changed(None, dc));
        assert!(power_source_changed(dc, None));
    }

    #[test]
    fn battery_shows_the_saver_that_only_a_notification_tells() {
        let off = Some(bat(80, false, false, false, Some(240)));
        let on = Some(bat(80, false, false, true, Some(240)));
        assert_eq!(with_saver(off, 0), off);
        // 1 is the older notification, 2 the newer one, see `Ev::Saver`.
        for told in 1..=3 {
            assert_eq!(with_saver(off, told), on);
            assert!(power_source_changed(off, with_saver(off, told)));
        }
        assert_eq!(with_saver(on, 0), on);
        assert_eq!(with_saver(None, 2), None);
    }

    #[test]
    fn power_source_changed_ignores_level_charging_or_none() {
        let base = Some(bat(80, false, false, false, Some(240)));
        assert!(!power_source_changed(base, Some(bat(79, false, false, false, Some(240)))));
        assert!(!power_source_changed(base, Some(bat(80, false, false, false, Some(230)))));
        assert!(!power_source_changed(base, Some(bat(80, true, false, false, Some(240)))));
        assert!(!power_source_changed(base, Some(bat(81, true, false, false, None))));
        assert!(!power_source_changed(None, None));
    }

    #[test]
    fn tray_input_focuses_on_panel_or_right_click_when_unfocused() {
        assert!(should_focus_tray_input(false, true, false));
        assert!(!should_focus_tray_input(false, false, false));
        assert!(should_focus_tray_input(true, false, false));
        assert!(!should_focus_tray_input(true, true, true));
        assert!(!should_focus_tray_input(false, true, true));
    }

    #[test]
    fn flash_ignores_active_window_and_owned_modal_dialogs() {
        // An owned modal dialog flashing while its owner is active.
        assert_eq!(flash_action(20, 10, 10, 20, 10, Some("app"), Some("app")), FlashAction::Ignore);
        // The owner flashing while its owned modal dialog is in front, even before `st.active` updates.
        assert_eq!(flash_action(10, 10, 99, 20, 10, Some("app"), Some("app")), FlashAction::Ignore);
        // An unowned warning dialog flashing while already in front, before `st.active` updates.
        assert_eq!(flash_action(20, 20, 10, 20, 20, Some("app"), Some("app")), FlashAction::Ignore);
        // Another window of the same active app (e.g. unowned warning dialog) does not trigger a pill notice.
        assert_eq!(flash_action(20, 20, 10, 10, 10, Some("app"), Some("app")), FlashAction::MarkOnly);
        // A different background app still notifies normally.
        assert_eq!(flash_action(30, 30, 10, 10, 10, Some("other"), Some("app")), FlashAction::Notify);
        // When the desktop is in front (`active_app == None`), a background app flash still notifies.
        assert_eq!(flash_action(10, 10, 99, 99, 99, Some("app"), None), FlashAction::Notify);
    }

    #[test]
    fn active_app_id_resolves_new_unowned_dialogs_without_matching_desktop() {
        let mut st = State::new(Config::default(), util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.wins.push(wins::Win { hwnd: 10, title: "Editor".into(), aumid: String::new(), exe: String::new(), pid: 4242, minimized: false, monitor: 1, topmost: false });
        st.owner.insert(10, "editor".into());
        st.active = 10;

        // Owned dialog whose root owner is in `st.owner`.
        assert_eq!(active_app_id(&st, 20, 10, false, 0).as_deref(), Some("editor"));
        // Brand-new unowned dialog not yet in `st.owner`, matched via its process ID.
        assert_eq!(active_app_id(&st, 21, 21, false, 4242).as_deref(), Some("editor"));
        // Desktop / shell foreground (`front_pid == 0`) does not fall back to stale `st.active`.
        assert_eq!(active_app_id(&st, 30, 30, false, 0), None);
        // Ardor's own overlay window falls back to `st.active`.
        assert_eq!(active_app_id(&st, 40, 40, true, 0).as_deref(), Some("editor"));
    }

    fn test_state_with_toast(until: Instant) -> State {
        let mut st = State::new(Config::default(), util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let note = notify::Note { id: 1, app: "Mail".into(), aumid: String::new(), title: "Hi".into(), body: "Body".into(), at: 0, face: None, click: None, source: None, tray: None, asks: false };
        st.toast = Some(Toast { note, until, to: To::Sender });
        st
    }

    #[test]
    fn pill_toast_stays_while_pill_is_pointed_at() {
        let now = Instant::now();
        let mut st = test_state_with_toast(now + Duration::from_secs(5));
        // Hovering early does not shorten the remaining duration.
        expire_toast(&mut st, Some((1, Slot::Bar(Island::Pill))), now);
        assert_eq!(st.toast.as_ref().map(|t| t.until), Some(now + Duration::from_secs(5)));

        // At timeout, hovering the pill keeps the notification visible.
        let at_end = now + Duration::from_secs(5);
        expire_toast(&mut st, Some((1, Slot::Bar(Island::Pill))), at_end);
        assert_eq!(st.toast.as_ref().map(|t| t.until), Some(at_end + Duration::from_secs(1)));

        // Moving to another island or leaving lets it dismiss once time is up.
        let after = at_end + Duration::from_secs(1);
        expire_toast(&mut st, Some((1, Slot::Bar(Island::Apps))), after);
        assert!(st.toast.is_none());
    }

    #[test]
    fn toast_hover_matches_screen_mode_and_shot_priority() {
        let now = Instant::now();

        // Multi-monitor: only a screen showing the toast holds it open.
        let mut st = test_state_with_toast(now);
        st.told_on = Some(1);
        expire_toast(&mut st, Some((1, Slot::Bar(Island::Pill))), now);
        assert!(st.toast.is_some());
        expire_toast(&mut st, Some((2, Slot::Bar(Island::Pill))), now + Duration::from_secs(1));
        assert!(st.toast.is_none());

        // Corner card mode: hovering the pill does not hold the card, hovering the card does.
        let mut st = test_state_with_toast(now);
        st.cfg.alerts.card = Corner::TopRight;
        st.told_on = Some(1);
        expire_toast(&mut st, Some((1, Slot::Note)), now);
        assert!(st.toast.is_some());
        expire_toast(&mut st, Some((1, Slot::Bar(Island::Pill))), now + Duration::from_secs(1));
        assert!(st.toast.is_none());

        // A newer screenshot covering the pill lets the hidden toast expire.
        let mut st = test_state_with_toast(now);
        st.shot = Some(Shot { id: 1, until: now + Duration::from_secs(5), away: false });
        expire_toast(&mut st, Some((1, Slot::Bar(Island::Pill))), now);
        assert!(st.toast.is_none());

        // An older screenshot behind the toast does not prevent holding the toast.
        let mut st = test_state_with_toast(now);
        st.shot = Some(Shot { id: 2, until: now, away: false });
        expire_toast(&mut st, Some((1, Slot::Bar(Island::Pill))), now);
        assert!(st.toast.is_some());
    }
    #[test]
    fn settings_stays_open_for_bar_actions_while_popovers_close() {
        assert!(keeps_open_on_bar(Some(&What::Settings(Page::General))));
        assert!(keeps_open_on_bar(Some(&What::Settings(Page::Bar))));
        assert!(!keeps_open_on_bar(Some(&What::Start)));
        assert!(!keeps_open_on_bar(Some(&What::Home)));
        assert!(!keeps_open_on_bar(Some(&What::Quick(Quick::Main))));
        assert!(!keeps_open_on_bar(Some(&What::Windows("Notes".into()))));
        assert!(!keeps_open_on_bar(Some(&What::Switcher)));
        assert!(!keeps_open_on_bar(None));
        // But it gives way when another program comes to the front; the first steps and the switcher stay.
        assert!(!stays_in_the_middle(&What::Settings(Page::General)));
        assert!(stays_in_the_middle(&What::Welcome(1)) && stays_in_the_middle(&What::Switcher));
    }

    #[test]
    fn tray_menu_helpers_distinguish_popups_from_regular_windows() {
        assert!(keeps_tray_menu(false, false));
        assert!(keeps_tray_menu(true, true));
        assert!(!keeps_tray_menu(true, false));

        assert!(!tray_click_closes(true, false, false));
        assert!(!tray_click_closes(false, true, false));
        assert!(!tray_click_closes(false, false, true));
        assert!(tray_click_closes(false, false, false));

        assert!(tray_wait_settled(MenuFocus::Waiting, Foreground::Elsewhere, false, true));
        assert!(!tray_wait_settled(MenuFocus::Waiting, Foreground::Elsewhere, false, false));
        assert!(!tray_wait_settled(MenuFocus::Waiting, Foreground::Panel, false, true));
        assert!(!tray_wait_settled(MenuFocus::App, Foreground::Elsewhere, false, true));
        assert!(tray_wait_settled(MenuFocus::App, Foreground::Elsewhere, true, true));
    }

    #[test]
    fn due_reminders_collects_events_and_own_entries() {
        let mut st = State::new(Config::default(), util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.now = 10_000;
        st.events.push(ardor_core::ics::Event { start: 10_600, end: 11_000, all_day: false, title: "Sync".into(), place: "Room 2".into(), link: Some("https://meet.example/sync".into()) });
        st.own.push(ardor_core::store::OwnEvent { start: 10_540, title: "Call".into() });
        assert!(due_reminders(&st, 9_940, 500).is_empty());

        st.cfg.home.remind_minutes = 10;
        let due = due_reminders(&st, 9_939, 500);
        assert_eq!(due.len(), 2);
        assert_eq!(due[0].0.title, "Call");
        assert_eq!(due[0].0.app, ardor_core::APP);
        assert!(due[0].0.aumid.is_empty());
        assert_eq!(due[0].0.click, None);
        assert_eq!(due[0].1, None);
        assert_eq!(due[1].0.title, "Sync");
        assert!(due[1].0.body.ends_with("Room 2"));
        assert_eq!(due[1].0.click, Some(ardor_core::toast::Click::Open("https://meet.example/sync".into())));
        assert_eq!(due[1].1.as_deref(), Some("https://meet.example/sync"));
    }

    #[test]
    fn pending_open_matches_new_windows_and_expires() {
        let now = Instant::now();
        let entry = |app_id: &str, exe_hint: &str, monitor, known: &[isize], ttl: Duration| PendingOpen {
            app_id: app_id.into(),
            exe_hint: exe_hint.into(),
            monitor,
            known: known.iter().copied().collect(),
            expires_at: now + ttl,
        };
        let mut q = vec![entry("Chrome", "chrome.exe", 2, &[10], Duration::from_secs(12)), entry("Discord.Discord", "", 3, &[], Duration::from_secs(12))];
        // Pre-existing window is ignored even when app id matches.
        assert_eq!(take_pending(&mut q, now, 10, "Chrome", "", r"C:\chrome.exe"), None);
        // Browser profile window matches its browser app id and consumes the entry.
        assert_eq!(take_pending(&mut q, now, 11, "Chrome.Profile1", "", r"C:\chrome.exe"), Some(2));
        assert_eq!(take_pending(&mut q, now, 12, "Chrome", "", r"C:\chrome.exe"), None);
        // Expired entries are pruned without matching.
        assert_eq!(take_pending(&mut q, now + Duration::from_secs(13), 20, "Discord.Discord", "", r"C:\Discord.exe"), None);
        assert!(q.is_empty());
        // Exe hint matches when owner differs, while Update.exe is not used as a hint.
        assert_eq!(exe_hint_name(r"C:\Apps\Update.exe"), "");
        assert_eq!(exe_hint_name(r#""C:\Tools\Code.exe""#), "code.exe");
        q.push(entry("custom", "code.exe", 4, &[], Duration::from_secs(12)));
        assert_eq!(take_pending(&mut q, now, 30, "other", "", r"C:\Users\me\Code.exe"), Some(4));
    }
}

fn unique_icon(matches: impl Iterator<Item = bool>) -> Option<usize> {
    let mut indices = matches.enumerate().filter_map(|(i, yes)| yes.then_some(i));
    indices.next().filter(|_| indices.next().is_none())
}

#[test]
fn an_app_menu_needs_exactly_one_matching_icon() {
    assert_eq!(unique_icon([false, false].into_iter()), None);
    assert_eq!(unique_icon([false, true].into_iter()), Some(1));
    assert_eq!(unique_icon([true, true].into_iter()), None);
}

/// The settings page a panel opened from there leads back to, if any.
fn return_page(from: Option<&What>, to: &What) -> Option<Page> {
    match to {
        What::Quick(Quick::Tray) | What::Update => match from {
            Some(What::Settings(page)) => Some(*page),
            _ => None,
        },
        _ => None,
    }
}

#[test]
fn tray_and_update_panels_opened_from_the_settings_lead_back_there() {
    let settings = What::Settings(Page::Islands);
    assert_eq!(return_page(Some(&settings), &What::Quick(Quick::Tray)), Some(Page::Islands));
    assert_eq!(return_page(Some(&settings), &What::Update), Some(Page::Islands));
    assert_eq!(return_page(Some(&What::Quick(Quick::Main)), &What::Quick(Quick::Tray)), None);
    assert_eq!(return_page(Some(&settings), &What::Home), None);
    assert_eq!(return_page(None, &What::Update), None);
}
