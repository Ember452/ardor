//! Everything the interface can show, and everything it can ask for.
use crate::ui::Badge;
use ardor_compose::Bitmap;
use ardor_core::agents::{Agent, Maker, Phase};
use ardor_core::aids::{Aid, Aids};
use ardor_core::calendars::{self, Day};
use ardor_core::color::{Color, Contrast, Palette};
use ardor_core::config::{Agents, Animations, AppsOn, AtRest, Border, Calendar, Config, Corner, DateShows, Edge, Glass, Hide, Island, Previews, Profile, Saving, Several, Tool, TrayDrop};
use ardor_core::date::{countdown, minutes, Date};
use ardor_core::edit::TextBox;
use ardor_core::feeds::{Town, Weather};
use ardor_core::folders;
use ardor_core::habits::Habits;
use ardor_core::i18n::{self, tr};
use ardor_core::ics::Event;
use ardor_core::jumps::Group;
use ardor_core::lyrics::{self, Line};
use ardor_core::release::{Release, Version};
use ardor_core::start::{Folder, StartPins, Tile};
use ardor_core::stash::{Sort, Stash};
use ardor_core::store::{OwnEvent, ScreenTime, Todo};
use ardor_core::tasks::{Aside, Task};
use ardor_core::usage::Plan;
use ardor_platform as os;
use ardor_platform::image::Pixels;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Something that can be shown in a piece of glass.
#[derive(Clone, Debug, PartialEq)]
pub enum What {
    Island(Island),
    Home,
    /// The music card of Home on its own.
    Player,
    /// The whole month, which the clock can open.
    Calendar,
    Start,
    StartFolder(u32),
    /// The apps in a folder of the bar.
    BarFolder(u32),
    Code,
    /// What was copied, to choose from.
    Clips,
    /// The screenshot that was just taken.
    Shot,
    /// A new version, and what is new in it.
    Update,
    Switcher,
    Quick(Quick),
    Widget(Island),
    Weather,
    /// Everything that plays, one by one.
    Players,
    /// The windows of one app.
    Windows(String),
    /// One of them, taken from there by the pointer.
    Carried(isize),
    Menu(Menu),
    Tip(String),
    /// A notification on a card in a corner of the screen.
    Note,
    /// Volume or brightness HUD at an edge of the screen.
    Level,
    Settings(Page),
    Welcome(u8),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quick {
    Main,
    Tray,
    Wifi,
    Bluetooth,
    Vpn,
    Sound,
    Power,
    Battery,
    /// Magnifier, Narrator and the like.
    Aids,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Menu {
    App(String),
    /// An app with an icon for each window, and this one.
    One(String, isize),
    /// The screens whose bar can have an app instead of this one.
    PinTo(String),
    StartApp(String),
    StartFolder(u32),
    /// A folder of all apps in the grid, by its name.
    AppsFolder(String),
    BarFolder(u32),
    /// The letters all apps begin with.
    Letters,
    /// Asks first: many uninstallers do not.
    Uninstall(String),
    File(String),
    Bar,
    /// The tools of Windows, as under Win+X.
    System,
    Power,
    /// The languages to choose from.
    Language,
    /// The calendars to choose from, for the months and as the second one.
    Calendar,
    SecondCalendar,
    /// The notification sounds to choose from.
    AlertSound,
    /// The typefaces to choose from.
    Fonts,
    /// The screens to change the settings for.
    Screens,
    /// The ways to show the date.
    Date,
    /// The layouts of the keyboard to choose from.
    Keyboard,
    /// What the pill can show at rest.
    AtRest,
    /// What the web is searched with.
    Engine,
    /// The drives the disk island can be about.
    Drive,
    /// The network adapters to measure.
    Adapter,
    /// The time zones that have no clock yet.
    Zones,
    /// The graphics cards.
    Card,
    RecycleBin,
    /// The question before a page of the settings starts over, or with About all of them.
    Reset(Page),
    /// The question before settings from a file take the place of what is set now.
    LoadSettings,
    /// The question before the islands go back to their places.
    ResetLayout,
    /// How much of the limits is on the bar.
    Limits,
    Stash(u64),
    /// Whoever sent a notification, or only flashed.
    Sender(String, String, bool),
    /// A program that may have nothing but its icon in the notification area.
    Tray(Option<u32>, String),
    /// The virtual desktops.
    Desktops,
    /// The sticky notes there are.
    Stickies,
    /// One from the list of those that take the most, and the question before it is ended. The list may look different by then.
    Program(os::stats::Process),
    End(os::stats::Process),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Look,
    Bar,
    /// What the islands are and show.
    Islands,
    /// The pill on its own, with the music in it.
    Pill,
    /// Their icons on the bar, their windows and the switching between them.
    Apps,
    Search,
    Home,
    Quick,
    /// Notifications, and the focus that quiets them.
    Alerts,
    /// The keys taken over from Windows, and what Win+V shows.
    Keys,
    Ai,
    General,
    About,
}
impl Page {
    /// In the order of the navigation, where General comes first and About stands apart at the bottom.
    pub const ALL: [Page; 13] = [Page::General, Page::Look, Page::Bar, Page::Islands, Page::Pill, Page::Apps, Page::Search, Page::Home, Page::Quick, Page::Alerts, Page::Keys, Page::Ai, Page::About];
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Stash,
    Todo,
    Notes,
    /// The words of the song.
    Lyrics,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Field {
    Search,
    FolderName,
    Todo,
    Agenda,
    Timer,
    WifiPassword,
    Town,
    Github,
    Calendar,
    /// A file or address with limits.
    Limits,
    Name,
    /// What the pill says at rest.
    Words,
    /// The address of a search engine of one's own.
    Engine,
    Filter,
    /// The search in what was copied.
    Clips,
    /// The search in the settings.
    Find,
    /// The process name of a game that leaves the bar to.
    Game,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Slide {
    Volume,
    Brightness(isize),
    Light,
    App(String),
    Seek,
    Tint,
    Shadows,
    Corners,
    Height,
    IconSize,
    IconGap,
    Growth,
    Recent,
    Distance,
    HideDelay,
    Size,
    AlertVolume,
    FullscreenReveal,
}
impl Slide {
    /// How far an arrow key moves it. Where there are only a few numbers, less than one of them would be rounded away.
    pub fn step(&self) -> f32 {
        match self {
            Slide::Recent => 1.0 / ardor_core::config::Bar::RECENT_MAX as f32,
            Slide::IconGap => 0.05,
            _ => 0.05,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Session {
    Lock,
    Sleep,
    Hibernate,
    SignOut,
    Restart,
    ShutDown,
}

/// A change to the settings.
pub type Change = Rc<dyn Fn(&mut Config)>;

/// Which programs of Claude tell its limits. Claude Code has to be connected; the app is read as well then.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Claude {
    Off,
    App,
    Code,
}

/// Modifier keys held when clicking an app or menu item.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Click {
    Plain,
    NewWindow,
    Admin,
}

impl Act {
    /// The app that an icon stands for.
    pub fn app(&self) -> Option<&String> {
        match self {
            Act::App(id) | Act::One(id, _) => Some(id),
            _ => None,
        }
    }
    /// What a left click becomes when Shift or Ctrl+Shift is held, as on the taskbar and Start of Windows.
    pub fn with_click(self, click: Click) -> Self {
        match click {
            Click::Admin => match self {
                Act::App(id) | Act::One(id, _) | Act::Launch(id) | Act::NewWindow(id) | Act::StartTile(Tile::App(id)) => Act::Admin(id),
                Act::Jump(exe, args, _) => Act::Jump(exe, args, true),
                other => other,
            },
            Click::NewWindow => match self {
                Act::App(id) | Act::One(id, _) => Act::NewWindow(id),
                other => other,
            },
            Click::Plain => self,
        }
    }
    /// What a button of the bar is in the arrangement: an app, or a folder with its key.
    pub fn button(&self) -> Option<String> {
        match self {
            Act::Toggle(What::BarFolder(id)) => Some(folders::key(*id)),
            _ => self.app().cloned(),
        }
    }
}

/// One of the players, with its cover ready to be drawn and the colour of that.
pub struct Playing {
    pub song: os::media::Song,
    pub cover: Option<(Arc<Pixels>, Rc<Bitmap>, Option<Color>)>,
}

/// What happens when something is clicked.
#[derive(Clone)]
pub enum Act {
    None,
    Open(What),
    /// Open a page of the settings at the row with that title, scrolled to and lit.
    SettingsHit(Page, String),
    Toggle(What),
    Close,
    App(String),
    /// Go to that second of the song.
    Seek(f64),
    /// The window of that app with the song that plays.
    Playing(String),
    /// One window of an app that has an icon for each.
    One(String, isize),
    Windows(String),
    Launch(String),
    Admin(String),
    /// Something the app itself offers in its menu: a program, what it is given, and whether as administrator.
    Jump(String, String, bool),
    /// A file, to be opened by the app whose menu it was in.
    Document(String, String),
    NewWindow(String),
    /// On the bar of that screen, and the same for the next.
    Pin(String, isize),
    Unpin(String, isize),
    /// Off the bar of the first screen and onto that of the second.
    MovePin(String, isize, isize),
    StartPin(String, bool),
    QuickLaunch(String, bool),
    StartTile(Tile),
    EditFolder(u32),
    Ungroup(u32),
    /// Put an app into a folder, or into a new one together with another.
    Group(String, Tile),
    /// Take over what is pinned in the Start menu of Windows.
    TakePins,
    /// Open or close a folder in the list of all apps.
    AppFolder(String),
    /// Back from a folder of all apps, in the grid.
    AppFolderBack,
    /// Pin a folder of all apps in Start under its name, or take it back.
    AppsFolderPin(String, bool),
    /// Go to a letter in all apps.
    Letter(char),
    MoveOut(u32, String),
    /// The same for the folders of the bar: put an app into one or together with another, take it out again, give the
    /// folder a name, take it apart.
    BarGroup(String, Tile),
    BarOut(String),
    NameBarFolder(u32),
    BarUngroup(u32),
    Uninstall(String),
    HideApp(String),
    ChooseIcon(String),
    ResetIcon(String),
    CloseApp(String),
    /// All programs of an app, or only that of one window.
    EndTask(String, Option<isize>),
    EndProcess(u32),
    EndProgram(os::stats::Process),
    Window(isize),
    ShowDesktop,
    /// Go to that virtual desktop, or look at the windows of all of them when it is on show already.
    Desktop(usize),
    NewDesktop,
    CloseDesktop,
    TaskView,
    EmptyRecycleBin,
    /// Say nothing more about that app, or only not when it flashes; or do it again.
    Hush(String, String, bool),
    /// Let go of the drive with that number, so that it can be pulled out.
    Eject(u32),
    CloseWindow(isize),
    /// Bring back the snap group of this window, with this one in front.
    Snap(isize),
    /// A sticky note: make one, show or put away the one with that number.
    Sticky(crate::sticky::Ask),
    /// One of several players: follow it, and show it large.
    Song(u64),
    /// Put it away without closing it, from its preview.
    MinimizeWindow(isize),
    Media(os::media::Cmd),
    Timer(i64),
    Focus,
    ToggleFocusMode,
    TimerPause(u32),
    TimerStop(u32),
    /// Show what it takes to set one more, or hide it.
    TimerMore,
    Stopwatch,
    /// Which of the system monitor's three readouts is open.
    SystemTab(u8),
    /// Open the disk cleaner that was chosen, or Windows Storage Sense.
    FreeSpace,
    /// Go on for five more minutes with what is over.
    Snooze,
    /// Go to a video call.
    Join(String),
    Tab(Tab),
    /// Change the settings for this screen, or for all.
    Only(Option<String>),
    /// Open or close a folded part of the settings, by its name.
    Fold(&'static str, bool),
    /// Copy it and put it where the user was writing.
    Paste(u64),
    StashCopy(u64),
    StashPin(u64),
    StashDelete(u64),
    StashClear,
    /// Copy the words in a picture.
    Words(String),
    /// Copy what the QR code in a picture says.
    ReadCode(String),
    /// Look at what is selected in the list with all the room there is, or go back to the list.
    Peek,
    Sort(Sort),
    /// Draw on a picture.
    Edit(String),
    TodoDone(usize),
    TodoDelete(usize),
    NoteOpen(u32),
    /// Show a thread of T3 Code.
    Agent(String),
    NoteDismiss(u32),
    NotesDismiss(Vec<u32>),
    /// Show all notifications of a sender, or only the newest again.
    Unfold(String),
    NotesClear,
    CopyCode,
    Day(Date),
    Forecast(usize),
    Month,
    EventDelete(usize),
    Field(Field),
    Submit(Field),
    Slide(Slide),
    Result(usize),
    Session(Session),
    Wifi(bool),
    RefreshWifi,
    RefreshLimits,
    Bluetooth(bool),
    Airplane(bool),
    Hotspot(bool),
    Ethernet(bool),
    /// Connect a VPN, or let it go.
    Vpn(String, bool),
    /// Measure the connection speed on demand, or stop the test.
    SpeedTest,
    SpeedCancel,
    /// Forget the stored website names and times.
    ForgetSites,
    /// Scan what takes up the space of this drive, open a folder in the result, or go back to the disks.
    DiskScan(char),
    SpaceOpen(String, String),
    SpaceBack,
    SpaceCancel,
    Night(bool),
    /// Magnifier and the like: switch it on or off.
    Aid(Aid, bool),
    /// Windows and the apps, not our own theme.
    AllDark(bool),
    /// Connect a paired device, or let it go.
    Device(u128, bool),
    Connect(String, bool),
    /// Shows what can be done with the network in use, or hides it.
    Network(String),
    Disconnect,
    /// Shows the password that is being typed, or hides it again.
    ShowPassword,
    /// Asks whether to forget this network, or stops asking.
    AskForget(Option<String>),
    Forget(String),
    /// Asks whether to forget the Bluetooth device with these, or stops asking.
    AskUnpair(Option<Vec<String>>),
    Unpair(Vec<String>),
    Output(String),
    Mixer,
    /// Show the other outputs, or only the one in use.
    OutputList,
    Mute,
    MuteApp(String, bool),
    /// Show the outputs for a program, or no longer.
    Outputs(String),
    /// Let a program play through that output, or without one through the same as the others.
    PlayThrough(String, String),
    /// Mute all microphones, or none.
    Quiet(bool),
    /// Choose and preview a notification sound.
    AlertSound(ardor_core::config::AlertSound),
    /// Preview a sample notification and sound in the pill.
    TestAlert,
    /// Type with this layout.
    Keyboard(isize),
    /// Toggle native / Latin mode (e.g. 中/英) of the active IME.
    KeyboardMode,
    Mode(os::power::Mode),
    Plan(u128),
    Tray(usize),
    TrayMenu(usize),
    AppMenu(String),
    Wallpaper(String),
    ScreenDay(i64),
    RunDialog,
    /// As administrator?
    Terminal(bool),
    Url(String),
    Reveal(String),
    /// Take a file off the list of those opened last. The file itself stays.
    Unlist(String),
    Copy(String),
    Town(Town),
    /// The weather is to be that of where the computer is.
    Here,
    Set(Change),
    Autostart(bool),
    /// Copy this program to the user's programs and go on from there.
    Install,
    /// Write the settings into a file of the user's choice, or take them from one.
    ChooseTool(Tool),
    KeepSettings,
    LoadSettings,
    Claude(Claude),
    /// Ask for a new version now.
    LookForUpdate,
    Update,
    ColorPicker,
    Quit,
    RestartExplorer,
}

#[derive(Clone, Debug, PartialEq)]
pub enum IconRef {
    Glyph(char),
    App(String),
    File(String),
}

#[derive(Clone)]
pub struct Hit {
    pub title: String,
    pub sub: String,
    pub icon: IconRef,
    pub act: Act,
    pub kind: &'static str,
    /// Further things to do: glyph, name, action.
    pub more: Vec<(char, &'static str, Act)>,
    pub score: i32,
}

#[derive(Clone, Debug)]
pub struct Timer {
    /// In seconds; 0 for a stopwatch.
    pub total: i64,
    /// When it ends, or for a stopwatch when it began.
    pub ends: Instant,
    pub paused: Option<Duration>,
    pub focus: bool,
    /// The break after focus.
    pub rest: bool,
    /// Tells it from the others. Given when it starts.
    pub id: u32,
}
impl Timer {
    pub fn new(secs: i64, focus: bool) -> Timer {
        Timer { total: secs, ends: Instant::now() + Duration::from_secs(secs.max(1) as u64), paused: None, focus, rest: false, id: 0 }
    }
    /// A stopwatch that has been going for so long.
    pub fn up(gone: Duration) -> Timer {
        let now = Instant::now();
        Timer { total: 0, ends: now.checked_sub(gone).unwrap_or(now), paused: None, focus: false, rest: false, id: 0 }
    }
    pub fn name(&self) -> &'static str {
        match self {
            t if t.focus => tr("Focus"),
            t if t.rest => tr("Break"),
            t if t.counts_up() => tr("Stopwatch"),
            _ => tr("Timer"),
        }
    }
    pub fn counts_up(&self) -> bool {
        self.total == 0
    }
    /// What is left, or what has passed on a stopwatch.
    pub fn left(&self) -> Duration {
        self.paused.unwrap_or_else(|| if self.counts_up() { self.ends.elapsed() } else { self.ends.saturating_duration_since(Instant::now()) })
    }
    pub fn over(&self) -> bool {
        !self.counts_up() && self.paused.is_none() && self.left().is_zero()
    }
    /// The time to show, and how much of the ring is full.
    pub fn shown(&self) -> (String, f32) {
        let left = self.left().as_secs_f32();
        if self.counts_up() {
            (countdown(left as i64), left % 60.0 / 60.0)
        } else {
            (countdown(left.ceil() as i64), left / self.total as f32)
        }
    }
    pub fn go_on(&mut self) {
        if let Some(t) = self.paused.take() {
            self.ends = if self.counts_up() { Timer::up(t).ends } else { Instant::now() + t };
        }
    }
}
/// The timers that are going. The pill shows the first one: of those that run the next to end, then a stopwatch, then those
/// that are paused. They change places only when one starts or ends, so that a button stays under the pointer.
#[derive(Clone, Debug, Default)]
pub struct Timers {
    all: Vec<Timer>,
}
impl std::ops::Deref for Timers {
    type Target = [Timer];
    fn deref(&self) -> &[Timer] {
        &self.all
    }
}
impl Timers {
    /// There is one stopwatch and one time to focus; a new one takes the place of the old one. Focus also ends the break.
    pub fn start(&mut self, mut t: Timer) {
        self.all.retain(|o| !(t.counts_up() && o.counts_up() || t.focus && (o.focus || o.rest)));
        t.id = self.all.iter().map(|o| o.id).max().unwrap_or(0) + 1;
        self.all.push(t);
        self.sort();
    }
    pub fn stop(&mut self, id: u32) {
        self.all.retain(|t| t.id != id);
        self.sort();
    }
    /// Hold it, or let it go on.
    pub fn pause(&mut self, id: u32) {
        if let Some(t) = self.all.iter_mut().find(|t| t.id == id) {
            if t.paused.is_some() {
                t.go_on();
            } else {
                t.paused = Some(t.left());
            }
        }
    }
    fn sort(&mut self) {
        self.all.sort_by_key(|t| (t.paused.is_some(), t.counts_up(), t.ends));
    }
    /// Those whose time is up are no longer among them.
    pub fn take_over(&mut self) -> Vec<Timer> {
        let (over, on) = std::mem::take(&mut self.all).into_iter().partition(|t| t.over());
        self.all = on;
        self.sort();
        over
    }
    pub fn focus(&self) -> Option<&Timer> {
        self.iter().find(|t| t.focus)
    }
    /// Milliseconds until there is something new to see: the next second of the first one that runs, or the end of any.
    pub fn next(&self) -> Option<u64> {
        let running = || self.iter().filter(|t| t.paused.is_none());
        let first = running().next()?;
        let left = first.left();
        let ms = left.subsec_millis() as u64;
        let second = if first.counts_up() {
            1002 - ms
        } else if ms > 988 || left.is_zero() {
            1
        } else {
            ms + 2
        };
        let end = running().filter(|t| !t.counts_up()).map(|t| t.left().as_millis() as u64 + 2).min();
        Some(end.map_or(second, |e| e.min(second)))
    }
}

/// High bit reserved for Ardor's own notifications so they never collide with Windows notification IDs or ephemeral `0`.
pub const OWN_NOTE: u32 = 1 << 31;

/// Something the pill says for a few seconds.
#[derive(Clone, Debug)]
pub struct Toast {
    pub note: os::notify::Note,
    pub until: Instant,
    /// Where a click leads.
    pub to: To,
}
#[derive(Clone, Debug, PartialEq)]
pub enum To {
    /// Whoever sent it.
    Sender,
    /// The same, but it only flashed.
    Flash,
    /// A thread of T3 Code.
    Thread(String),
    /// A file that was downloaded.
    File(String),
    Update,
    /// A timer that is over; whether it was one to focus.
    Timer(bool),
    /// Something in the calendar, with the address if it is a video call.
    Event(Option<String>),
}

/// What is known about new versions.
#[derive(Clone, Debug, Default)]
pub struct Update {
    /// The newest one, which may be the one that is running.
    pub release: Option<Release>,
    pub stage: Stage,
    /// When GitHub answered last, in local time.
    pub looked: Option<i64>,
}
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Rest,
    Looking,
    Fetching(f32),
    /// In place; this copy is about to end.
    Ready,
    Failed(String),
}
impl Update {
    /// A version newer than this one.
    pub fn newer(&self) -> Option<&Release> {
        self.release.as_ref().filter(|r| r.version > Version::own())
    }
    pub fn busy(&self) -> bool {
        matches!(self.stage, Stage::Fetching(_) | Stage::Ready)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Code {
    pub digits: String,
    pub from: String,
    pub copied: bool,
    pub until: Instant,
}

/// A screenshot the pill has on offer.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shot {
    pub id: u64,
    pub until: Instant,
    /// Its picture is still on the way there.
    pub away: bool,
}

/// The pill of one screen is pointed at while it shows music, and has keys for it. On an upright bar it lies down for the
/// pointer whatever it shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Keys {
    pub monitor: isize,
    /// How wide it was. It stays that way, or the keys would run away from the pointer with the next song.
    pub width: f32,
    /// Paused with them: the music stays, whatever else there is to show, so that it can go on.
    pub hold: bool,
}

/// Something small that has just changed: a sign, what it is, and how it is now.
#[derive(Clone, Debug, PartialEq)]
pub struct Hint {
    pub glyph: char,
    pub what: String,
    pub how: &'static str,
    pub until: Instant,
}

/// The app whose volume the pill shows, if it is not that of everything.
#[derive(Clone, Debug, PartialEq)]
pub struct Louder {
    pub app: String,
    pub exe: String,
    pub volume: f32,
    pub muted: bool,
    /// Until then it is said; an app can be louder while nothing else shows a level.
    pub until: Instant,
}

/// The brightness shown in the pill, which screen it belongs to (`None` = laptop panel), and until when.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Light {
    pub level: f32,
    pub monitor: Option<isize>,
    pub until: Instant,
}

/// How long paused music stays in the pill, where one can go on with it.
const SILENCE: Duration = Duration::from_secs(300);

/// What the pill is showing while closed; the first that applies.
#[derive(Clone, Debug, PartialEq)]
pub enum Pill {
    /// Agents that wait or work, when there is nothing else to tell.
    Agents,
    Volume,
    /// The language the keyboard has changed to.
    Keyboard,
    Light,
    /// Something small that has just changed.
    Hint,
    Toast,
    Shot,
    Code,
    Timer,
    Media,
    /// When it starts, and its title.
    Next(i64, String),
    Idle,
}

/// Start, end, title, place, number of an own event, address of its video call.
pub type Entry = (i64, i64, String, String, Option<usize>, Option<String>);

#[derive(Clone, Copy, PartialEq)]
pub enum QuickSource {
    AllApps,
    Shelf,
}

/// An app held for Quick Launch, from the list of all apps or from the row itself, and where it would land.
pub struct QuickDrag {
    pub id: String,
    pub source: QuickSource,
    pub target: Option<usize>,
}

/// A tray icon on the pointer. The settings change when it is let go.
/// What takes up the space of a disk, while a folder is scanned on a worker or its result is shown.
pub struct SpaceState {
    pub token: u64,
    pub drive: char,
    pub root: String,
    pub title: String,
    pub scanning: bool,
    pub cancel: Arc<std::sync::atomic::AtomicBool>,
    pub summary: Option<os::space::Summary>,
    pub scanned: u64,
    pub error: Option<String>,
    /// The folders above this one, with their results, at most a few so memory stays bounded.
    pub back: Vec<(String, String, os::space::Summary)>,
}

/// A speed test running on a worker of its own, and how far it has got.
pub struct SpeedRun {
    pub cancel: Arc<std::sync::atomic::AtomicBool>,
    pub stage: os::speed::Stage,
    pub progress: f32,
}

pub struct TrayDrag {
    pub key: String,
    /// Taken from the bar, not from a panel.
    pub pinned: bool,
    pub to: TrayDrop,
}
impl TrayDrag {
    /// The pins after letting go. From the bar into a panel is off the bar as well.
    pub fn pins(&self, bar: &mut ardor_core::config::Bar) {
        let off = self.pinned && matches!(self.to, TrayDrop::Among(_));
        bar.drop_tray(&self.key, if off { &TrayDrop::Out } else { &self.to });
    }
}

/// An app taken from the bar of one screen, while the pointer is on another. The settings change when it is let go.
pub struct AppDrag {
    pub id: String,
    pub from: isize,
    /// The screen whose bar it is over.
    pub to: Option<isize>,
    /// The order of the apps before.
    pub order: Vec<String>,
}

pub struct State {
    pub cfg: Config,
    pub look: os::util::SystemLook,
    /// The language is read from right to left, and so everything is laid out.
    pub rtl: bool,
    /// The day a week begins with in the region of Windows: 0 = Monday … 6 = Sunday.
    pub week: usize,
    /// While a contrast theme is on in Windows, its colours are the ones to use.
    pub contrast: Option<Contrast>,
    /// Windows smooths text with the colours of the pixels.
    pub cleartype: bool,
    pub pal: Palette,
    /// Taken from the wallpaper.
    pub accent: Color,
    /// Local time in seconds.
    pub now: i64,
    /// The clocks for other time zones.
    pub clocks: Vec<os::zones::Clock>,
    /// All time zones there are, as of when a list with them was needed.
    pub zones: Vec<os::zones::Zone>,
    pub user: String,
    /// The typefaces there are, as of when the list was opened.
    pub fonts: Vec<String>,
    /// The file of the picture of the account.
    pub user_picture: Option<String>,

    pub apps: Vec<os::apps::App>,
    pub wins: Vec<os::wins::Win>,
    /// Those of them on other virtual desktops, if Windows is set to show them in Alt+Tab only and not on the bar.
    pub away: Vec<isize>,
    /// Window → app id.
    pub owner: HashMap<isize, String>,
    /// Apps with windows that ask to be left out, and why. Those that are shown all the same are among them.
    pub left_out: Vec<(String, Aside)>,
    pub names: HashMap<String, String>,
    /// The profiles of browsers that have had a window, by the id of their button.
    pub profiles: HashMap<String, Profile>,
    pub active: isize,
    pub attention: HashSet<isize>,
    /// Apps whose icon in the notification area blinks, with that icon.
    pub blinking: HashMap<String, os::tray::Icon>,
    /// Apps that were closed, the last one first.
    pub closed: Vec<String>,
    /// The windows in the order they came.
    pub opened: Vec<isize>,
    /// What programs put on their taskbar buttons, by window.
    pub badges: HashMap<isize, Rc<Bitmap>>,
    /// How far programs are with something, by window.
    pub progress: HashMap<isize, os::tray::Progress>,
    /// The numbers of apps from the Store.
    pub numbers: os::badges::Numbers,
    pub tasks: Vec<Task>,
    /// How far each screen has scrolled its app strip. It lasts for the session and is not part of the order.
    pub app_views: HashMap<isize, ardor_core::layout::AppViewport>,
    /// What the app whose menu is open offers in it.
    pub jumps: Vec<Group>,
    /// The snap groups, looked for whenever the windows change.
    pub snaps: Vec<os::wins::Snap>,
    /// It runs without a window, but with an icon in the notification area.
    pub in_tray: bool,
    pub has_tray_menu: bool,
    pub order: Vec<String>,
    pub taskbar_pins: Vec<String>,
    /// The same pins as Windows keeps them.
    pub shortcuts: Vec<ardor_core::tasks::Shortcut>,
    pub icons: RefCell<HashMap<String, Option<Rc<Bitmap>>>>,
    pub wanted: RefCell<HashSet<String>>,

    pub track: Option<os::media::Track>,
    /// Since when it has been silent.
    pub silent: Option<Instant>,
    pub players: Vec<os::media::Player>,
    pub songs: Vec<Playing>,
    pub cover: Option<(Arc<Pixels>, Rc<Bitmap>, Option<Color>)>,
    pub levels: [f32; os::audio::BANDS],
    pub sound: os::audio::Sound,
    pub mixer: bool,
    /// Whether the list of outputs on the sound page is open.
    pub output_list: bool,
    /// The program whose outputs are shown, and the one that was chosen for it: empty if none was, `None` before it is known.
    pub outputs: Option<(String, Option<String>)>,
    pub net: os::net::Net,
    pub battery: Option<os::power::Battery>,
    /// Battery report details, read on demand and kept for a short while.
    pub battery_info: Option<os::power::BatteryInfo>,
    pub battery_info_at: Option<Instant>,
    pub battery_info_loading: bool,
    /// Not 0 while Windows saves energy, see `Ev::Saver`.
    pub saver: u8,
    pub can_hibernate: bool,
    pub screens: Vec<os::power::Screen>,
    pub mode: Option<os::power::Mode>,
    /// Whether Windows and the apps are dark.
    pub all_dark: bool,
    /// Whether night light is on, if we can tell.
    pub night: Option<bool>,
    pub plans: Vec<os::power::Plan>,
    pub in_use: os::privacy::InUse,
    /// The drives that can be pulled out, and the numbers of those that somebody wants to.
    pub drives: Vec<os::drives::Drive>,
    pub ejecting: Vec<u32>,
    /// What the keyboard types; without any layouts while nobody wants to know.
    pub keyboard: os::keyboard::Now,
    pub keyboard_until: Option<Instant>,

    pub stats: os::stats::Stats,
    pub memory_alert: ardor_core::alert::Alert,
    pub started: Instant,
    pub cpu: VecDeque<f32>,
    /// The load of the graphics card that is shown.
    pub gpu: ardor_core::gpu::Past,
    pub traffic: VecDeque<(f32, f32)>,
    /// Those to choose from, as they were when somebody last wanted to.
    pub adapters: Vec<os::stats::Adapter>,
    pub top: Vec<os::stats::Process>,
    /// The last speed test result, kept in memory only, and the one running now.
    pub speed: Option<os::speed::Report>,
    pub speed_run: Option<SpeedRun>,
    pub speed_error: Option<String>,
    pub speed_done: Option<Instant>,
    /// The disk space scan shown in the disks panel, if any. Dropped when that panel closes.
    pub space: Option<SpaceState>,

    pub notes: Vec<os::notify::Note>,
    own_notes: Vec<os::notify::Note>,
    next_own_note: u32,
    pub notes_denied: bool,
    /// The sender whose notifications are all listed.
    pub unfolded: Option<String>,
    pub toast: Option<Toast>,
    waiting: VecDeque<(u32, Instant)>,
    /// The threads of T3 Code, once they are known.
    pub agents: Option<Vec<Agent>>,
    pub code: Option<Code>,
    pub shot: Option<Shot>,
    pub volume_until: Option<Instant>,
    /// The app whose volume was just changed over its button, how loud it is, and until when its bubble says so.
    pub louder: Option<Louder>,
    /// A new song, or one that was stopped or went on, is shown until then.
    pub song_until: Option<Instant>,
    /// Until then the pill of an upright bar lies down for what has begun, see `pill_news`.
    pub told_until: Option<Instant>,
    /// The screen where a panel is open in the place an upright pill would lie down in.
    pub no_place: Cell<Option<isize>>,
    /// The words of the song that plays. None of them can be known, too; `None` means nobody has said yet.
    pub lyrics: Option<Arc<[Line]>>,
    /// The brightness shown in the pill, and until when.
    pub light: Option<Light>,
    pub hint: Option<Hint>,
    pub keys: Option<Keys>,
    /// The screen whose pill is wider than usual for the pointer, and how far it has grown, up to 1.
    pub pill_grown: Option<(isize, f32)>,
    /// The screen whose tray island the pointer is near, so the hidden-tray arc can show.
    pub tray_near: Option<isize>,
    /// How much of the tray arc shows, from 0 to 1.
    pub tray_arc: f32,
    /// How bright the panel is in percent, if Windows tells.
    pub bright: Option<u8>,
    pub tray: Vec<os::tray::Icon>,
    /// The tray icon the pointer is on in a panel, and the one the keyboard is on.
    pub tray_pointed: Option<String>,
    pub tray_focused: Option<String>,
    pub tray_drag: Option<TrayDrag>,
    pub app_drag: Option<AppDrag>,

    pub weather: Option<Weather>,
    /// The day whose hours the weather shows.
    pub forecast: usize,
    pub towns: Vec<Town>,
    pub events: Vec<Event>,
    pub own: Vec<OwnEvent>,
    pub todos: Vec<Todo>,
    pub stash: Stash,
    /// They live on a thread of their own.
    pub stickies: crate::sticky::Shared,
    pub screen: ScreenTime,
    /// The browser window title the last website lookup was for, and the website found for it.
    pub site_key: Option<String>,
    pub site_now: Option<String>,
    pub habits: Habits,
    pub accounts: Vec<Plan>,
    pub found: crate::jobs::Found,
    /// A manual limits refresh is waiting for its answer.
    pub limits_busy: bool,
    pub github: Vec<(Date, u8, u32)>,
    pub update: Update,
    /// A small picture of the desktop of each screen.
    pub desktops: std::collections::HashMap<isize, Rc<Bitmap>>,
    /// The virtual desktops, known while the bar has something to do with them.
    pub desks: os::desks::Desks,
    /// Magnifier and the like, as they were when quick settings opened or when one was switched here.
    pub aids: Aids,
    pub wallpapers: Vec<String>,
    pub recent: Vec<(String, String)>,
    pub timers: Timers,
    /// Another timer is being set next to those that are going.
    pub timer_more: bool,
    /// A manual choice takes precedence over a running focus timer.
    focus_mode: Option<bool>,

    // The interface itself.
    pub tab: Tab,
    pub system_tab: u8,
    pub day: Date,
    pub month: bool,
    pub drafts: BTreeMap<Field, TextBox>,
    pub field: Option<Field>,
    pub results: Vec<Hit>,
    pub start_folder: Option<u32>,
    /// The folders that are open in the list of all apps.
    pub open_folders: std::collections::BTreeSet<String>,
    /// The folder of all apps that the grid is inside, by its name.
    pub apps_folder: Option<String>,
    pub pin_drag: Option<ardor_core::start::Drag>,
    pub quick_drag: Option<QuickDrag>,
    /// The button of the bar that an icon is held over, and whether letting go makes the two a folder.
    pub group_onto: Option<(String, bool)>,
    /// The folder of the bar whose name is being typed.
    pub naming: Option<u32>,
    /// What the list of copied things shows, and which part of them.
    pub clips: Vec<u64>,
    pub sort: Sort,
    /// Which of them, in search, in that list and in the switcher.
    pub selected: usize,
    /// What is selected in that list has all the room.
    pub peek: bool,
    /// Whether Windows can read words in pictures; asked when it first matters.
    pub reads: Option<bool>,
    pub screen_day: i64,
    /// The network whose password is asked for.
    pub wifi_ask: Option<String>,
    /// Whether that password can be read while it is typed.
    pub wifi_show: bool,
    /// The network in use, when it was clicked.
    pub wifi_open: Option<String>,
    /// The network that is forgotten if somebody says yes.
    pub wifi_forget: Option<String>,
    /// The Bluetooth device that somebody is about to forget.
    pub unpair_ask: Option<Vec<String>>,
    pub switch: Vec<isize>,
    /// The window under the pointer in the switcher.
    pub pointed: Option<isize>,
    pub monitor: isize,
    /// The main one of the screens with a bar.
    pub main: isize,
    /// All screens with a bar.
    pub bars: Vec<isize>,
    /// All that are connected, the main one first, with a bar or without.
    pub displays: Vec<Display>,
    /// The one the settings are changed for, if not for all of them.
    pub only: Option<String>,
    /// Where the slider for the size is, until everything is that large.
    pub size: Option<f32>,
    /// The only screen that tells about the newest notification or code; none if all of them do.
    pub told_on: Option<isize>,
    pub claude_ready: bool,
    pub autostart: bool,
    /// This is the copy that `--install` made.
    pub installed: bool,
    /// How far the settings were moved from the middle of the screen.
    pub settings_at: (f32, f32),
    /// The settings page shown last, so reopening returns to it.
    pub settings_page: Page,
    /// The title of a row of the settings that was chosen in a search: it is scrolled to and lit while it is set.
    pub settings_anchor: Option<String>,
    /// The settings page a panel opened from there returns to, such as the tray icons or the update notes.
    pub return_page: Option<Page>,
    /// Whether a folded part of the settings is open or closed, as somebody last left it, by its name. A part that is not in
    /// here is open while something in it is not as it was at first, or while something is looked for, and closed otherwise.
    pub folds: BTreeMap<&'static str, bool>,
}

/// A screen, as the settings list it.
#[derive(Clone, Debug, PartialEq)]
pub struct Display {
    pub monitor: isize,
    /// Stays the same when the computer or the screen starts again.
    pub key: String,
    pub name: String,
}
impl Display {
    /// Two of the same make get a number, from left to right.
    pub fn list(all: &[os::util::Monitor], names: &HashMap<String, os::util::MonitorName>) -> Vec<Display> {
        let name = |m: &os::util::Monitor| match names.get(&m.name) {
            Some(n) if !n.label.is_empty() => n.label.clone(),
            _ => tr("Screen {}").replace("{}", m.name.trim_start_matches(|c: char| !c.is_ascii_digit())),
        };
        let path = |m: &os::util::Monitor| names.get(&m.name).map(|n| &n.path);
        let display = |m: &os::util::Monitor| {
            let label = name(m);
            let same = || all.iter().filter(|o| name(o) == label);
            let before = same().filter(|o| (o.x, o.y) < (m.x, m.y)).count();
            Display {
                monitor: m.id,
                // Some virtual screens share one path. Their names in Windows are different.
                key: path(m).filter(|p| all.iter().filter(|o| path(o) == Some(*p)).count() == 1).unwrap_or(&m.name).clone(),
                name: if same().count() > 1 { format!("{label} ({})", before + 1) } else { label },
            }
        };
        all.iter().map(display).collect()
    }
}

/// A row in the list of notifications.
pub struct NoteRow {
    /// Which one it is.
    pub i: usize,
    /// The older ones of the same sender.
    pub behind: Vec<u32>,
    /// What unfolds them, on the newest one.
    pub group: Option<String>,
    /// All of that sender are listed.
    pub open: bool,
}
impl State {
    pub fn new(cfg: Config, look: os::util::SystemLook) -> State {
        let accent = ardor_core::color::rgb(0x7aa2f7);
        let now = os::util::local_now();
        State {
            pal: Palette::new(true, accent, cfg.look.tint),
            cfg,
            look,
            rtl: false,
            week: 0,
            contrast: None,
            cleartype: false,
            accent,
            now,
            clocks: vec![],
            zones: vec![],
            user: String::new(),
            fonts: vec![],
            user_picture: None,
            apps: vec![],
            wins: vec![],
            away: vec![],
            owner: Default::default(),
            left_out: vec![],
            names: Default::default(),
            profiles: Default::default(),
            active: 0,
            attention: Default::default(),
            blinking: Default::default(),
            closed: vec![],
            opened: vec![],
            badges: Default::default(),
            progress: Default::default(),
            numbers: Default::default(),
            agents: None,
            tasks: vec![],
            app_views: HashMap::new(),
            jumps: vec![],
            stickies: Default::default(),
            songs: vec![],
            snaps: vec![],
            in_tray: false,
            has_tray_menu: false,
            order: vec![],
            taskbar_pins: vec![],
            shortcuts: vec![],
            icons: Default::default(),
            wanted: Default::default(),
            track: None,
            silent: None,
            players: vec![],
            cover: None,
            levels: Default::default(),
            sound: Default::default(),
            mixer: false,
            output_list: false,
            outputs: None,
            net: Default::default(),
            battery: None,
            battery_info: None,
            battery_info_at: None,
            battery_info_loading: false,
            saver: 0,
            can_hibernate: false,
            screens: vec![],
            mode: None,
            all_dark: false,
            night: None,
            plans: vec![],
            drives: vec![],
            ejecting: vec![],
            in_use: Default::default(),
            keyboard: Default::default(),
            keyboard_until: None,
            stats: Default::default(),
            memory_alert: ardor_core::alert::Alert::new(),
            started: Instant::now(),
            cpu: Default::default(),
            gpu: Default::default(),
            traffic: Default::default(),
            adapters: vec![],
            top: vec![],
            speed: None,
            speed_run: None,
            speed_error: None,
            speed_done: None,
            space: None,
            notes: vec![],
            own_notes: vec![],
            next_own_note: 1,
            notes_denied: false,
            unfolded: None,
            toast: None,
            waiting: VecDeque::new(),
            code: None,
            shot: None,
            volume_until: None,
            louder: None,
            song_until: None,
            told_until: None,
            no_place: Cell::new(None),
            lyrics: None,
            light: None,
            hint: None,
            keys: None,
            pill_grown: None,
            tray_near: None,
            tray_arc: 0.0,
            bright: None,
            tray: vec![],
            tray_pointed: None,
            tray_focused: None,
            tray_drag: None,
            app_drag: None,
            weather: None,
            forecast: 0,
            towns: vec![],
            events: vec![],
            own: vec![],
            todos: vec![],
            stash: Default::default(),
            screen: Default::default(),
            site_key: None,
            site_now: None,
            habits: Default::default(),
            accounts: vec![],
            found: Default::default(),
            limits_busy: false,
            github: vec![],
            update: Update::default(),
            desktops: Default::default(),
            desks: Default::default(),
            aids: Default::default(),
            wallpapers: vec![],
            recent: vec![],
            timers: Timers::default(),
            timer_more: false,
            focus_mode: None,
            tab: Tab::Stash,
            system_tab: 0,
            day: Date::of(now),
            month: false,
            drafts: Default::default(),
            field: None,
            results: vec![],
            start_folder: None,
            open_folders: Default::default(),
            apps_folder: None,
            pin_drag: None,
            quick_drag: None,
            group_onto: None,
            naming: None,
            clips: vec![],
            sort: Sort::All,
            selected: 0,
            peek: false,
            reads: None,
            screen_day: 0,
            wifi_ask: None,
            wifi_show: false,
            wifi_open: None,
            wifi_forget: None,
            unpair_ask: None,
            switch: vec![],
            pointed: None,
            monitor: 0,
            main: 0,
            bars: vec![],
            displays: vec![],
            only: None,
            size: None,
            told_on: None,
            claude_ready: false,
            autostart: false,
            installed: false,
            settings_at: (0.0, 0.0),
            // The first page of the navigation, so that the first look starts at the top of it.
            settings_page: Page::General,
            settings_anchor: None,
            return_page: None,
            folds: BTreeMap::new(),
        }
    }
    /// Whether things move, or are where they belong at once.
    pub fn moves(&self) -> bool {
        match self.cfg.look.animations {
            Animations::Windows => self.look.animations,
            Animations::On => true,
            Animations::Off => false,
        }
    }
    /// Whether to go easy on the battery: calm, with the wallpaper as glass, and nothing that keeps moving.
    pub fn saving(&self) -> bool {
        match self.cfg.look.saving {
            Saving::Windows => self.saver != 0,
            Saving::Always => true,
            Saving::Never => false,
        }
    }
    /// Without transparency in Windows there is nothing to blur, and a contrast theme wants a plain background.
    pub fn solid_glass(&self) -> bool {
        !self.look.transparency || self.contrast.is_some() || self.cfg.look.glass == Glass::Solid
    }
    /// What text is drawn on with ClearType, if Windows uses it. See `Palette::ground`.
    pub fn ground(&self) -> Option<Color> {
        self.pal.ground(self.solid_glass()).filter(|_| self.cleartype)
    }
    /// The colours for everything.
    pub fn colour(&mut self, dark: bool, accent: Color) {
        if let Some(c) = self.contrast {
            self.pal = Palette::contrast(c);
            return;
        }
        let look = &self.cfg.look;
        let mode = match look.glass {
            Glass::Frosted => ardor_core::color::GlassMode::Frosted,
            Glass::Liquid => ardor_core::color::GlassMode::Liquid,
            _ => ardor_core::color::GlassMode::Normal,
        };
        self.pal = Palette::styled(dark, accent, look.tint, look.preset.scheme(), mode);
        let line = match look.border {
            Border::Normal => return,
            Border::Clear if dark => Color::WHITE.alpha(0.45),
            Border::Clear => Color::BLACK.alpha(0.30),
            Border::Off => Color::WHITE.alpha(0.0),
        };
        self.pal.rim = (line, line.alpha(line.a * 0.6));
    }
    pub fn today(&self) -> Date {
        Date::of(self.now)
    }
    pub fn h24(&self) -> bool {
        use ardor_core::config::Clock;
        match self.cfg.general.clock {
            Clock::Auto => self.look.h24,
            Clock::H24 => true,
            Clock::H12 => false,
        }
    }
    /// The day weeks begin with: 0 = Monday … 6 = Sunday.
    pub fn first_day(&self) -> usize {
        use ardor_core::config::Week;
        match self.cfg.general.week {
            Week::Auto => self.week,
            Week::Monday => 0,
            Week::Saturday => 5,
            Week::Sunday => 6,
        }
    }
    pub fn clock(&self, minutes: i64) -> String {
        ardor_core::date::clock(minutes, self.h24())
    }
    /// What a clock for another time zone shows: the time, and the day if it is not the same.
    pub fn elsewhere(&self, c: &os::zones::Clock) -> (String, &'static str) {
        let at = self.now + c.ahead;
        let day = Date::of(at);
        (self.clock(minutes(at)), if day == self.today() { "" } else { i18n::weekday_alone(day.weekday()) })
    }
    /// All of them in words, one after the other.
    pub fn other_clocks(&self) -> Vec<String> {
        let line = |c: &os::zones::Clock| {
            let (time, day) = self.elsewhere(c);
            i18n::pair(&c.name, [day, &time].join(" ").trim_start())
        };
        self.clocks.iter().map(line).collect()
    }
    /// Whether dots stand for what is typed here.
    pub fn masked(&self, f: Field) -> bool {
        f == Field::WifiPassword && !self.wifi_show
    }
    /// The time at `secs` as the bar shows it.
    pub fn bar_clock(&self, secs: i64) -> String {
        if self.cfg.status.seconds {
            ardor_core::date::clock_seconds(secs, self.h24())
        } else {
            self.clock(ardor_core::date::minutes(secs))
        }
    }
    /// A day in the calendar that months go by. `None` for the Gregorian one, about which nobody needs to be asked.
    fn dated(&self, day: Date) -> Option<Rc<Day>> {
        let of = self.cfg.general.calendar;
        (of != Calendar::Gregorian).then(|| os::calendars::day(of, day))?
    }
    /// And in the second one, if there is one.
    pub fn second(&self, day: Date) -> Option<Rc<Day>> {
        let of = self.cfg.general.second_calendar;
        (of != self.cfg.general.calendar).then(|| os::calendars::day(of, day))?
    }
    /// `24`, `Thursday, December 24` and `December 2026`, in the calendar in use.
    pub fn day_number(&self, day: Date) -> String {
        self.dated(day).map_or_else(|| day.d.to_string(), |d| d.number.clone())
    }
    pub fn long_date(&self, day: Date) -> String {
        self.dated(day).map_or_else(|| i18n::long_date(day), |d| i18n::weekday_and_day(day.weekday(), &d.number, &d.month))
    }
    pub fn month_year(&self, day: Date) -> String {
        self.dated(day).map_or_else(|| i18n::month_year(day), |d| i18n::month_and_year(&d.title, &d.year))
    }
    /// The first day of the month a day is in, and how many days that has.
    pub fn month_of(&self, day: Date) -> (Date, i64) {
        calendars::month(day, |d| self.dated(d)?.number.parse().ok()).unwrap_or((Date::new(day.y, day.m, 1), day.month_len() as i64))
    }
    /// Today as the bar would show it.
    pub fn bar_date(&self, how: DateShows) -> String {
        let (day, d) = (self.today(), ardor_core::i18n::weekday_alone(self.today().weekday()));
        // Windows writes a date in the calendar of the region, which may be another one.
        let short = || self.dated(day).map_or_else(|| os::util::short_date(day), |d| d.digits.clone());
        match how {
            DateShows::Day => format!("{d} {}", self.day_number(day)),
            DateShows::Windows => short(),
            DateShows::Full => format!("{d} {}", short()),
            DateShows::Off => String::new(),
        }
    }
    pub fn draft(&self, f: Field) -> &str {
        self.drafts.get(&f).map_or("", |t| t.text.as_str())
    }
    /// What is in a field right now, including a composition an input method has not committed yet.
    pub fn query(&self, f: Field) -> std::borrow::Cow<'_, str> {
        match self.drafts.get(&f) {
            Some(t) if t.composing() => std::borrow::Cow::Owned(t.display_text()),
            Some(t) => std::borrow::Cow::Borrowed(t.text.as_str()),
            None => std::borrow::Cow::Borrowed(""),
        }
    }
    /// Which of the listed clips to begin with: the one copied last. Those kept for good stand above
    /// it. In a search the best is always the first.
    pub fn newest(&self) -> usize {
        let kept = |id: &u64| self.stash.get(*id).is_some_and(|i| i.pinned);
        self.clips.iter().position(|id| !kept(id)).filter(|_| self.draft(Field::Clips).trim().is_empty()).unwrap_or(0)
    }
    /// The picture for an app or file, or nothing yet; a missing one is asked for.
    pub fn icon(&self, key: &str) -> Option<Rc<Bitmap>> {
        let key = self.profile(key).map_or(key, |p| if p.icon.is_empty() { &p.app } else { &p.icon });
        let icons = self.icons.borrow();
        match icons.get(key) {
            Some(i) => i.clone(),
            None => {
                self.wanted.borrow_mut().insert(key.to_string());
                None
            }
        }
    }
    /// The picture for an app: the one chosen for it, or its own as long as that one is not there.
    pub fn app_icon(&self, id: &str) -> Option<Rc<Bitmap>> {
        self.cfg.bar.icons.get(id).and_then(|p| self.icon(p)).or_else(|| self.icon(id))
    }
    /// The app behind a notification. Some programs send theirs under a name of their own.
    pub fn sender(&self, n: &os::notify::Note) -> String {
        if Path::new(&n.aumid).is_absolute() {
            return self.tray_sender(&n.aumid);
        }
        self.sender_of(&n.aumid, &n.app)
    }
    pub fn tray_sender(&self, path: &str) -> String {
        let id = self.app_of(path.into());
        if self.app(&id).is_some_and(|a| a.shared) {
            return path.into();
        }
        id
    }
    /// Is nothing to be said about it?
    pub fn mutes(&self, n: &os::notify::Note) -> bool {
        !self.cfg.alerts.muted.is_empty() && self.muted(&self.sender(n), &n.aumid)
    }
    pub fn muted(&self, id: &str, raw: &str) -> bool {
        self.cfg.alerts.muted.iter().any(|saved| self.same_sender(saved, id, raw))
    }
    pub fn same_sender(&self, saved: &str, id: &str, raw: &str) -> bool {
        if saved == raw || saved == id {
            return true;
        }
        let Some(path) = self.sender_path(saved) else { return false };
        let matches = |key| self.sender_path(key).is_some_and(|p| path.eq_ignore_ascii_case(&p));
        matches(raw) || raw != id && matches(id)
    }
    // A tray balloon can arrive before the list of installed apps, leaving us only its executable.
    fn sender_path(&self, id: &str) -> Option<String> {
        if Path::new(id).is_absolute() {
            return Some(id.into());
        }
        let app = self.app(id);
        if app.is_some_and(|a| a.shared) {
            return None;
        }
        os::apps::sender_exe(id).or_else(|| app.filter(|a| Path::new(&a.target).is_absolute()).map(|a| a.target.clone()))
    }
    pub fn sender_of(&self, id: &str, name: &str) -> String {
        let apps: Vec<(&str, &str)> = self.apps.iter().map(|a| (a.id.as_str(), a.name.as_str())).collect();
        ardor_core::toast::sender(id, name, &apps).to_string()
    }
    /// The list of notifications: the newest of each sender with the others behind it. With one sender there is nothing
    /// to keep apart.
    pub fn note_rows(&self) -> Vec<NoteRow> {
        let from: Vec<_> = self.notes.iter().map(|n| format!("{}\n{}\n{}", self.sender(n), n.app, n.source.as_deref().unwrap_or(""))).collect();
        let groups = ardor_core::toast::groups(&from);
        let row = |i| NoteRow { i, behind: vec![], group: None, open: false };
        if groups.len() < 2 {
            return (0..from.len()).map(row).collect();
        }
        let mut out = vec![];
        for g in groups {
            let key = &from[g[0]];
            let open = self.unfolded.as_ref() == Some(key);
            let behind = g[1..].iter().map(|i| self.notes[*i].id).collect();
            out.push(NoteRow { behind, group: (g.len() > 1).then(|| key.clone()), open, ..row(g[0]) });
            if open {
                out.extend(g[1..].iter().map(|i| NoteRow { open, ..row(*i) }));
            }
        }
        out
    }
    /// Is `filed` what Windows made of `balloon`, a message that came with a tray icon? Another app with the same words
    /// is not meant; a sender that is no app has no name to borrow.
    pub fn same_message(&self, balloon: &os::notify::Note, filed: &os::notify::Note) -> bool {
        let from = self.sender(filed);
        (&balloon.title, &balloon.body) == (&filed.title, &filed.body) && (balloon.at - filed.at).abs() <= 5 && (from == self.sender(balloon) || self.app(&from).is_none())
    }
    /// The app a program is part of, or else the program itself.
    pub fn app_of(&self, exe: String) -> String {
        let apps: Vec<(&str, &str)> = self.apps.iter().map(|a| (a.id.as_str(), a.target.as_str())).collect();
        ardor_core::tasks::match_app("", &exe, &apps).map_or(exe, |i| self.apps[i].id.clone())
    }
    /// How loud an app is, for a moment after that was changed over its button.
    pub fn loudness(&self, id: &str) -> Option<String> {
        let v = self.louder.as_ref().filter(|l| l.app == id && l.until > Instant::now())?.volume;
        Some(format!("{} · {}", self.app_name(id), crate::views::bar::percent(v)))
    }
    /// What a bubble that is there already says from now on. An app that shows its windows has none with its name.
    pub fn bubble(&self, act: &Act, tip: Option<&String>, monitor: isize) -> Option<String> {
        let named = !matches!(act, Act::App(id) if self.previewed(id, monitor));
        act.app().and_then(|id| self.loudness(id)).or_else(|| tip.filter(|_| named).cloned())
    }
    pub fn app_name(&self, id: &str) -> String {
        if let Some(a) = self.app(id) {
            return a.name.clone();
        }
        if let Some(p) = self.profile(id) {
            return p.name.clone();
        }
        self.names.get(id).cloned().unwrap_or_else(|| os::util::file_stem(id))
    }
    pub fn app(&self, id: &str) -> Option<&os::apps::App> {
        self.apps.iter().find(|a| a.id == id)
    }
    /// The picture of a task button. A pin that stands for more than a program, as one of the consoles
    /// does, shows the icon of its shortcut, which is the one Windows shows as well.
    pub fn task_icon<'a>(&'a self, t: &'a Task) -> &'a str {
        ardor_core::tasks::pin_file(&t.id, &self.shortcuts)
    }
    /// The profile of a browser that a button stands for, if it is one without a shortcut on the taskbar.
    pub fn profile(&self, id: &str) -> Option<&Profile> {
        self.profiles.get(id).or_else(|| self.cfg.bar.profiles.get(id))
    }
    /// The profile that is behind the button of its browser while it is the only one open, else what the button is itself.
    pub fn stands_for<'a>(&'a self, id: &'a str) -> &'a str {
        let first = self.wins.iter().find(|w| self.owner.get(&w.hwnd).is_some_and(|o| o == id));
        first.map(|w| w.aumid.as_str()).filter(|a| self.profiles.contains_key(*a)).unwrap_or(id)
    }
    pub fn pins(&self) -> &[String] {
        self.cfg.bar.pins.as_deref().unwrap_or(&self.taskbar_pins)
    }
    /// Under which name a bar has pins of its own. The others share those of the main one.
    pub fn pins_of(&self, monitor: isize) -> Option<&str> {
        (monitor != self.main && self.own_only(monitor)).then(|| self.key(monitor))
    }
    /// What is pinned on the bar of a screen.
    pub fn pins_on(&self, monitor: isize) -> &[String] {
        match self.pins_of(monitor) {
            Some(k) => self.cfg.bar.screen_pins.get(k).map_or(&[], |v| v),
            None => self.pins(),
        }
    }
    /// The pins of a bar once an app has gone from one to another.
    pub fn pins_moved(&self, monitor: isize, id: &str, from: isize, to: isize) -> Vec<String> {
        let mut pins = self.pins_on(monitor).to_vec();
        if monitor == from {
            pins.retain(|p| p != id);
        } else if monitor == to {
            if !pins.iter().any(|p| p == id) {
                pins.push(id.to_owned());
            }
            pins.sort_by_key(|p| self.order.iter().position(|o| o == p).unwrap_or(usize::MAX));
        }
        pins
    }
    /// The screens an app can be pinned to, if their bars have pins of their own.
    pub fn pin_screens(&self) -> Vec<&Display> {
        let own = self.bars.iter().any(|m| self.pins_of(*m).is_some());
        self.choice().iter().filter(|d| own && self.bars.contains(&d.monitor)).collect()
    }
    /// What is pinned on any of the bars there are.
    pub fn all_pins(&self) -> Vec<String> {
        ardor_core::tasks::together(std::iter::once(self.pins()).chain(self.bars.iter().map(|m| self.pins_on(*m))))
    }
    pub fn bar_folder(&self, id: u32) -> Option<&Folder> {
        self.cfg.bar.folders.iter().find(|f| f.id == id)
    }
    /// The picture on the bar that stands for an app, or for one window of it: its own, or that of its folder.
    pub fn stands_in(&self, key: &str) -> String {
        let within = |id: &str| folders::holding(&self.cfg.bar.folders, id).map(|f| folders::key(f.id));
        within(key).or_else(|| within(key.rsplit_once('#')?.0)).unwrap_or_else(|| key.to_string())
    }
    /// The apps behind a button that is a folder. Windows are only those the button has.
    fn members(&self, t: &Task) -> Option<Vec<Task>> {
        let f = self.bar_folder(folders::of_key(&t.id)?)?;
        let own = |id: &String| {
            let all = self.tasks.iter().find(|t| t.id == *id)?;
            Some(Task { windows: all.windows.iter().copied().filter(|w| t.windows.contains(w)).collect(), ..all.clone() })
        };
        Some(f.apps.iter().filter_map(own).collect())
    }
    /// The apps in a folder, for the panel on a screen.
    pub fn in_folder(&self, id: u32, monitor: isize) -> Vec<Task> {
        let shown = |a: &String| {
            let t = self.tasks.iter().find(|t| t.id == *a)?;
            Some(Task { windows: self.windows_on(a, monitor).iter().map(|w| w.hwnd).collect(), ..t.clone() })
        };
        self.bar_folder(id).map_or(vec![], |f| f.apps.iter().filter_map(shown).collect())
    }
    pub fn start_pins(&self) -> StartPins {
        self.cfg.bar.start_pins.clone().unwrap_or_else(|| StartPins::from_bar(self.pins()))
    }
    pub fn start_folder(&self) -> Option<&Folder> {
        self.cfg.bar.start_pins.as_ref()?.folder(self.start_folder?)
    }
    /// Whether the bar of a screen leaves out what is on the others.
    fn own_only(&self, monitor: isize) -> bool {
        let on = self.cfg.bar.apps_on;
        self.bars.len() > 1 && (on == AppsOn::Own || on == AppsOn::MainAndOwn && monitor != self.main)
    }
    /// Whether a window counts as being on a screen. Those on a screen without a bar are with the main one, or no bar had them.
    fn belongs(&self, w: &os::wins::Win, monitor: isize) -> bool {
        w.monitor == monitor || monitor == self.main && !self.bars.contains(&w.monitor)
    }
    /// The screens that can differ from each other. One alone follows the settings for all of them.
    pub fn choice(&self) -> &[Display] {
        if self.cfg.bar.all_screens && self.displays.len() > 1 {
            &self.displays
        } else {
            &[]
        }
    }
    pub fn only(&self) -> Option<&Display> {
        self.choice().iter().find(|d| Some(&d.key) == self.only.as_ref())
    }
    /// What the settings call a screen.
    pub fn key(&self, monitor: isize) -> &str {
        self.choice().iter().find(|d| d.monitor == monitor).map_or("", |d| &d.key)
    }
    pub fn edge_on(&self, monitor: isize) -> Edge {
        self.cfg.bar.edge_on(self.key(monitor))
    }
    pub fn floats_on(&self, monitor: isize) -> bool {
        self.cfg.bar.floats_on(self.key(monitor))
    }
    pub fn has_horizontal_bar(&self) -> bool {
        if self.bars.is_empty() {
            !self.cfg.bar.edge.upright()
        } else {
            self.bars.iter().any(|&m| !self.edge_on(m).upright())
        }
    }
    pub fn hide_on(&self, monitor: isize) -> Hide {
        self.cfg.bar.hide_on(self.key(monitor))
    }
    /// The islands of a screen, from left to right.
    pub fn islands_on(&self, monitor: isize) -> impl Iterator<Item = Island> + '_ {
        let key = self.key(monitor);
        let hide_mem = self.cfg.bar.memory_alert && !self.memory_alert.visible();
        self.cfg.bar.islands().filter(move |i| self.cfg.bar.is_on(*i, key) && (*i != Island::Memory || !hide_mem))
    }
    pub fn focus_timer_running(&self) -> bool {
        self.timers.focus().is_some_and(|t| t.paused.is_none())
    }
    fn focus_from_timer(&self) -> bool {
        self.cfg.focus.with_timer && self.focus_timer_running()
    }
    pub fn focus_active(&self) -> bool {
        self.focus_mode == Some(true) || self.focus_mode.is_none() && self.focus_from_timer()
    }
    pub fn toggle_focus_mode(&mut self) {
        let next = !self.focus_active();
        self.focus_mode = (next != self.focus_from_timer()).then_some(next);
    }
    pub fn reset_timer_focus_choice(&mut self) {
        if self.focus_mode == Some(false) {
            self.focus_mode = None;
        }
    }
    pub fn reduced_motion(&self) -> bool {
        !self.look.animations || self.focus_active() && self.cfg.focus.reduced_motion
    }
    pub fn shows_island(&self, i: Island) -> bool {
        !self.focus_active() || self.cfg.focus.shows_island(i)
    }
    /// The app buttons of one screen. A folder is one of them, whatever the windows of its apps do.
    pub fn tasks_on(&self, monitor: isize) -> Vec<Task> {
        let all = self.apps_on(monitor);
        let all = if self.cfg.bar.several == Several::Apart { ardor_core::tasks::apart(all, &self.opened) } else { all };
        let all = if self.focus_active() {
            let shows = |id: &str| self.cfg.focus.shows_app(id) || folders::of_key(id).is_some_and(|f| self.bar_folder(f).is_some_and(|f| f.apps.iter().any(|a| self.cfg.focus.shows_app(a))));
            all.into_iter().filter(|t| shows(&t.id)).collect::<Vec<_>>()
        } else {
            all
        };
        folders::gather(all, &self.cfg.bar.folders)
    }
    /// Drawing and hit testing both clamp the offset to the room there is now, before the next layout has come.
    pub fn app_start(&self, ctx: crate::ui::Ctx, count: usize) -> f32 {
        let start = self.app_views.get(&ctx.monitor).map_or(0.0, |view| view.start());
        start.min(count.saturating_sub(ctx.apps) as f32)
    }
    /// A number key counts apps, so with a button for each window it has to become the place of the real button.
    pub fn reveal_app(&mut self, ctx: crate::ui::Ctx, app: &Task) -> bool {
        let tasks = self.tasks_on(ctx.monitor);
        // As with turn_to, choosing the app in use again goes to its last window. The buttons are in the order they opened.
        let target = if self.cfg.bar.several != Several::Apart {
            None
        } else if app.windows.contains(&self.active) && !os::wins::minimized(self.active) {
            app.windows.last()
        } else {
            app.windows.first()
        };
        let Some(index) = tasks.iter().position(|t| t.id == app.id && target.is_none_or(|w| t.windows.contains(w))) else { return false };
        let view = self.app_views.entry(ctx.monitor).or_default();
        view.resize(tasks.len(), ctx.apps);
        view.reveal(index)
    }
    /// The programs behind the windows of an app, or behind one of them: each window can have its own.
    /// The programs behind the windows of an app on this desktop, or behind one of them: each window can have its own.
    pub fn programs(&self, id: &str, window: Option<isize>) -> Vec<u32> {
        let own = |w: &&os::wins::Win| self.owner.get(&w.hwnd).is_some_and(|o| o == id) && window.map_or(!self.away.contains(&w.hwnd), |h| h == w.hwnd);
        let mut pids: Vec<u32> = self.wins.iter().filter(own).map(|w| w.pid).collect();
        pids.sort_unstable();
        pids.dedup();
        pids
    }
    /// The window that a button stands for, if each has its own.
    pub fn one(&self, t: &Task) -> Option<&os::wins::Win> {
        let w = t.windows.first().filter(|_| self.cfg.bar.several == Several::Apart && folders::of_key(&t.id).is_none())?;
        self.wins.iter().find(|x| x.hwnd == *w)
    }
    /// The picture on the bar that a window of an app has: that of the app, or one of its own.
    pub fn icon_of(&self, id: &str, window: isize) -> String {
        if self.cfg.bar.several == Several::Apart {
            format!("{id}#{window}")
        } else {
            id.to_string()
        }
    }
    /// The pinned tray icons, as they would be if the one on the pointer were let go now.
    pub fn tray_pins(&self) -> Vec<usize> {
        let mut bar = std::borrow::Cow::Borrowed(&self.cfg.bar);
        if let Some(d) = self.tray_drag.as_ref().filter(|d| d.to != TrayDrop::Keep) {
            d.pins(bar.to_mut());
        }
        let of = |key: &String| (0..self.tray.len()).filter(|i| self.tray[*i].available() && self.tray[*i].matches_pin(key)).collect::<Vec<_>>();
        bar.tray_pins.iter().flat_map(of).collect()
    }
    /// The graphics card an island or panel on that screen is about: the chosen one, which comes first, or the one of
    /// the screen, or else the busiest, which comes first as well.
    pub fn card_on(&self, monitor: isize) -> Option<&os::stats::Gpu> {
        let all = &self.stats.gpus;
        let chosen = all.first().filter(|g| g.name == self.cfg.bar.card);
        let here = || ardor_core::gpu::of_screen(all.iter().map(|g| g.screens.as_slice()), monitor).map(|i| &all[i]);
        chosen.or_else(here).or(all.first())
    }
    /// The names of the graphics cards. Two of the same model cannot be told apart.
    pub fn cards(&self) -> Vec<&str> {
        let mut all: Vec<&str> = self.stats.gpus.iter().map(|g| g.name.as_str()).collect();
        all.sort_unstable();
        all.dedup();
        all
    }
    /// The key the settings already use for this tray icon, or its own if none do. An icon that was pinned before it
    /// knew its GUID is known by the key it had then.
    pub fn tray_cfg_key(&self, i: usize) -> String {
        let Some(t) = self.tray.get(i) else { return String::new() };
        let bar = &self.cfg.bar;
        [&bar.tray_pins, &bar.tray_hidden, &bar.tray_words, &bar.tray_order].into_iter().flat_map(|keys| keys.iter()).find(|k| t.matches_pin(k)).cloned().unwrap_or_else(|| t.pin_key.clone())
    }
    /// What a pinned tray icon says next to it, if that was asked for. The name of its program alone is nothing new, and an
    /// upright bar has no room.
    pub fn tray_words(&self, i: usize, monitor: isize) -> Option<(String, String)> {
        let t = self.tray.get(i).filter(|t| !self.edge_on(monitor).upright() && t.pin_keys().any(|k| self.cfg.bar.has_tray_words(k)))?;
        let tip = t.tip.trim().to_lowercase();
        let new = !tip.is_empty() && !self.apps.iter().any(|a| a.name.to_lowercase() == tip);
        new.then(|| ardor_core::config::tray_words(&t.tip))
    }
    /// All tray icons somebody wants to see, in their order for the panels.
    pub fn tray_icons(&self) -> Vec<usize> {
        let bar = &self.cfg.bar;
        let mut all: Vec<usize> = (0..self.tray.len()).filter(|i| self.tray[*i].listed() && !bar.tray_hidden.iter().any(|k| self.tray[*i].matches_pin(k))).collect();
        all.sort_by_key(|i| bar.tray_order.iter().position(|k| self.tray[*i].matches_pin(k)).unwrap_or(usize::MAX));
        if let Some(TrayDrag { key, to: TrayDrop::Among(there), .. }) = &self.tray_drag {
            let at = |k: &String| all.iter().position(|i| self.tray[*i].matches_pin(k));
            if let (Some(from), Some(to)) = (at(key), at(there)) {
                ardor_core::layout::move_item(&mut all, from, to);
            }
        }
        all
    }
    /// The apps of one screen.
    pub fn apps_on(&self, monitor: isize) -> Vec<Task> {
        // As it would be if the one on the pointer were let go now.
        let pins = match &self.app_drag {
            Some(AppDrag { id, from, to: Some(to), .. }) => self.pins_moved(monitor, id, *from, *to),
            _ => self.pins_on(monitor).to_vec(),
        };
        let mut apps = if !self.own_only(monitor) {
            let others = self.bars.iter().any(|m| self.pins_of(*m).is_some());
            if others {
                ardor_core::tasks::all_but(&self.tasks, &pins)
            } else {
                self.tasks.clone()
            }
        } else {
            ardor_core::tasks::only(&self.tasks, &pins, |h| self.wins.iter().any(|w| w.hwnd == h && self.belongs(w, monitor)))
        };
        if self.cfg.bar.running_only {
            apps.retain(Task::running);
        }
        apps
    }
    /// The windows an app button of that screen stands for, front to back. If they are all elsewhere, those.
    /// Whether somebody who points at this app gets to see its windows.
    pub fn previewed(&self, id: &str, monitor: isize) -> bool {
        let n = self.windows_on(id, monitor).len();
        match self.cfg.bar.previews {
            Previews::Always => n > 0,
            Previews::Several => n > 1,
            Previews::Never => false,
        }
    }
    pub fn windows_on(&self, id: &str, monitor: isize) -> Vec<&os::wins::Win> {
        let all: Vec<_> = self.wins.iter().filter(|w| self.owner.get(&w.hwnd).is_some_and(|o| o == id) && !self.away.contains(&w.hwnd)).collect();
        let own: Vec<_> = all.iter().copied().filter(|w| self.belongs(w, monitor)).collect();
        if own.is_empty() || !self.own_only(monitor) {
            all
        } else {
            own
        }
    }
    /// The snap groups an app button of that screen is in, each with its window there.
    pub fn snaps_on(&self, id: &str, monitor: isize) -> Vec<(&os::wins::Snap, isize)> {
        let own = self.windows_on(id, monitor);
        self.snaps
            .iter()
            .filter(|s| s.windows.iter().all(|(h, _)| self.wins.iter().any(|w| w.hwnd == *h)))
            .filter_map(|s| Some((s, s.windows.iter().find(|(h, _)| own.iter().any(|w| w.hwnd == *h))?.0)))
            .collect()
    }
    /// What may be the program of a player, by the names it goes by, and the folder of its package.
    fn programs_of(&self, source: &str) -> (Vec<(&str, &str)>, &str) {
        let app = self.apps.iter().find(|a| a.id.eq_ignore_ascii_case(source));
        let windows = self.wins.iter().flat_map(|w| [w.aumid.as_str(), self.owner.get(&w.hwnd).map_or("", String::as_str)].map(|id| (id, w.exe.as_str())));
        (windows.chain(app.map(|a| (a.id.as_str(), a.target.as_str()))).collect(), app.map_or("", |a| a.place.trim_end_matches('\\')))
    }
    /// The one in the mixer that is this player, if it is certain.
    pub fn session_of(&self, source: &str) -> Option<&os::audio::Session> {
        let (programs, place) = self.programs_of(source);
        let mixer = &self.sound.sessions;
        let exe = ardor_core::tasks::media_audio(source, mixer.iter().map(|s| s.exe.as_str()), programs.into_iter(), place)?;
        mixer.iter().find(|s| s.exe == exe)
    }
    /// Tells the program of this player from others that make a sound, as things are now.
    pub fn which_plays(&self, source: &str) -> os::audio::Which {
        let (programs, place) = self.programs_of(source);
        let programs: Vec<_> = programs.into_iter().map(|(id, exe)| (id.to_string(), exe.to_string())).collect();
        let (source, place) = (source.to_string(), place.to_string());
        Box::new(move |files| {
            // A program can be in there more than once.
            let mut files = files.to_vec();
            files.sort_unstable();
            files.dedup();
            let programs = programs.iter().map(|(id, exe)| (id.as_str(), exe.as_str()));
            ardor_core::tasks::media_audio(&source, files.into_iter(), programs, &place).map(str::to_string)
        })
    }
    /// Of the small things that change the pill says only the last one.
    pub fn hush(&mut self) {
        (self.volume_until, self.light, self.hint, self.keyboard_until) = (None, None, None, None);
    }
    /// The music, if the pill is to show it.
    pub fn music(&self) -> Option<&os::media::Track> {
        self.track.as_ref().filter(|t| self.heard(t))
    }
    fn heard(&self, t: &os::media::Track) -> bool {
        self.cfg.pill.music && !self.cfg.pill.quiet.contains(&t.app)
    }
    pub fn lyric_time(&self) -> Option<f64> {
        let track = self.music()?;
        Some(lyrics::display_time(&track.app, track.now()))
    }
    /// The number of the line that is being sung.
    pub fn line(&self) -> Option<usize> {
        lyrics::line_at(self.lyrics.as_ref()?, self.lyric_time()?)
    }
    // The corner card has its own space. Only a message in the pill also waits for
    // the volume indicator, a screenshot or a sign-in code to go away.
    fn busy_telling(&self, now: Instant) -> bool {
        self.toast.as_ref().is_some_and(|t| t.until > now)
            || self.cfg.alerts.card == Corner::Off
                && [self.volume_until, self.keyboard_until, self.light.map(|l| l.until), self.hint.as_ref().map(|h| h.until), self.shot.map(|s| s.until), self.code.as_ref().map(|c| c.until)]
                    .into_iter()
                    .flatten()
                    .any(|until| until > now)
    }
    pub fn prune_waiting(&mut self) {
        self.waiting.retain(|(id, _)| self.notes.iter().any(|n| n.id == *id));
    }
    pub fn forget_waiting(&mut self, id: u32) {
        self.waiting.retain(|(i, _)| *i != id);
    }
    // A burst of messages often arrives in one read. Keep the usual last-wins
    // behaviour between desktop apps, and replace a visible message in place.
    pub fn wait_to_tell(&mut self, n: &os::notify::Note, now: Instant) -> bool {
        use ardor_core::toast::from_phone;
        let active = self.toast.as_ref().filter(|t| t.until > now);
        if n.id == 0 || active.is_some_and(|t| t.note.id == n.id) {
            return false;
        }
        if !(from_phone(&n.aumid) && self.busy_telling(now) || active.is_some_and(|t| from_phone(&t.note.aumid))) {
            return false;
        }
        self.forget_waiting(n.id);
        if self.waiting.len() == 6 {
            self.waiting.pop_front();
        }
        self.waiting.push_back((n.id, now));
        true
    }
    // Only keep IDs. When the existing pill timer fires, check the latest inbox.
    pub fn waiting_note(&mut self, now: Instant) -> Option<os::notify::Note> {
        if self.waiting.is_empty() {
            return None;
        }
        if self.notes_denied || !self.cfg.alerts.in_pill || self.cfg.alerts.do_not_disturb || self.notes.is_empty() {
            self.waiting.clear();
            return None;
        }
        if self.busy_telling(now) {
            return None;
        }
        while let Some((id, at)) = self.waiting.pop_front() {
            if now.duration_since(at) >= Duration::from_secs(30) {
                continue;
            }
            if let Some(n) = self.notes.iter().find(|n| n.id == id && !self.mutes(n)) {
                return Some(n.clone());
            }
        }
        None
    }

    /// Is this a screen that tells about what is new?
    pub fn tells(&self, monitor: isize) -> bool {
        self.told_on.is_none_or(|m| m == monitor)
    }
    /// The corner of that screen that has a card for the newest notification now.
    pub fn card(&self, monitor: isize) -> Option<Corner> {
        let there = self.tells(monitor) && self.toast.as_ref().is_some_and(|t| t.until > Instant::now());
        Some(self.cfg.alerts.card).filter(|c| there && *c != Corner::Off)
    }
    /// Volume or brightness when currently active, for the full-screen edge HUD.
    pub fn level(&self) -> Option<Pill> {
        let now = Instant::now();
        if self.volume_until.is_some_and(|t| t > now) {
            Some(Pill::Volume)
        } else if self.light.is_some_and(|l| l.until > now) {
            Some(Pill::Light)
        } else {
            None
        }
    }
    /// Several things play at once.
    pub fn stacked(&self) -> bool {
        self.songs.iter().filter(|p| p.song.player.playing).count() > 1
    }
    /// What the pill of that screen shows.
    pub fn pill(&self, monitor: isize) -> Pill {
        let now = Instant::now();
        if self.volume_until.is_some_and(|t| t > now) {
            Pill::Volume
        } else if self.light.is_some_and(|l| l.until > now) {
            Pill::Light
        } else if self.keyboard_until.is_some_and(|t| t > now) && self.keyboard.layout().is_some() {
            Pill::Keyboard
        } else if self.hint.as_ref().is_some_and(|h| h.until > now) {
            Pill::Hint
        } else {
            self.pill_below(monitor)
        }
    }
    /// Is the pill on its way to another width? Then what lies on it goes where it is put at once, or it would lag behind.
    pub fn pill_moving(&self) -> bool {
        self.pill_grown.is_some_and(|g| g.1 > 0.0 && g.1 < 1.0)
    }
    /// What it shows when that moment is over.
    pub fn pill_below(&self, monitor: isize) -> Pill {
        let now = Instant::now();
        let toast = self.toast.as_ref().map(|t| t.until).filter(|t| *t > now && self.tells(monitor) && self.cfg.alerts.card == Corner::Off);
        let shot = self.shot.map(|s| s.until).filter(|t| *t > now);
        if shot.is_some() && shot > toast {
            // Of these two whichever came last.
            Pill::Shot
        } else if toast.is_some() {
            Pill::Toast
        } else if self.tells(monitor) && self.code.as_ref().is_some_and(|c| c.until > now) {
            Pill::Code
        } else if self.music().is_some() && self.song_until.is_some_and(|t| t > now) {
            Pill::Media
        } else {
            self.pill_rest()
        }
    }
    /// What it shows when nothing has just happened. That can last for hours.
    pub fn pill_rest(&self) -> Pill {
        if !self.timers.is_empty() {
            Pill::Timer
        } else if self.focus_active() {
            Pill::Idle
        } else if self.music().is_some_and(|t| t.playing || self.keys.is_some_and(|k| k.hold)) {
            Pill::Media
        } else if let Some((start, title)) = self.next_event() {
            Pill::Next(start, title.into())
        } else if !self.busy_agents().is_empty() {
            Pill::Agents
        } else if self.music().is_some() && self.gives_way().is_none_or(|t| t > Instant::now()) {
            Pill::Media
        } else {
            Pill::Idle
        }
    }
    /// Between two songs Windows reports a pause, or nothing at all, for a moment. Whether that is worth waiting for: the
    /// pill would show something else in between. `open`: somebody is looking at the button, which must answer at once.
    pub fn between_songs(&self, next: Option<&os::media::Track>, open: bool) -> bool {
        let Some(now) = &self.track else { return false };
        let Some(next) = next else { return true };
        let news = self.cfg.home.new_songs && self.heard(next);
        !open && now.playing && !next.playing && now.app == next.app && (news || self.next_event().is_some() || !self.busy_agents().is_empty())
    }
    /// How long the pill shows what has become of the music, if that is news.
    pub fn song_news(&self, next: Option<&os::media::Track>) -> Option<Duration> {
        let (was, is) = (self.track.as_ref()?, next.filter(|t| self.cfg.home.new_songs && self.heard(t))?);
        if (&was.title, &was.artist, &was.app) != (&is.title, &is.artist, &is.app) {
            is.playing.then_some(Duration::from_millis(2500))
        } else {
            let jumped = (is.now() - was.now()).abs() >= 1.5;
            (was.playing != is.playing && !jumped).then_some(Duration::from_millis(1500))
        }
    }
    /// When silent music leaves the pill to what the user has chosen to see there. The greeting has always waited for its end.
    pub fn gives_way(&self) -> Option<Instant> {
        self.silent.filter(|_| self.cfg.pill.at_rest != AtRest::Greeting).map(|t| t + SILENCE)
    }
    /// What the pill of an upright bar tells in full once, and then in short. `None`: nothing, or something that says so itself.
    pub fn pill_news(&self) -> Option<String> {
        match self.pill_rest() {
            Pill::Timer => self.timers.first().map(|t| format!("timer{}{}", t.focus, t.total)),
            Pill::Agents => self.busy_agents().first().map(|a| format!("{}{}", a.id, a.phase.waits())),
            Pill::Next(start, title) => Some(format!("{start}{title}")),
            Pill::Media => Some("music".into()),
            _ => None,
        }
    }
    /// Whether the pill of an upright bar lies down over the windows to say all it has to say. What goes on for longer has
    /// done so when it was new, and does it again while it is pointed at.
    pub fn pill_lies(&self, monitor: isize) -> bool {
        let (what, now) = (self.pill(monitor), Instant::now());
        let news = [self.told_until, self.song_until.filter(|_| what == Pill::Media)].into_iter().flatten().any(|t| t > now);
        let more = what != self.pill_rest() || news || self.keys.is_some_and(|k| k.monitor == monitor);
        self.edge_on(monitor).upright() && what != Pill::Idle && more && self.no_place.get() != Some(monitor)
    }
    /// Whether the pill of that screen shows only the cover of its music. A new song brings the rest for a moment, and the pointer as long
    /// as it is there.
    pub fn only_cover(&self, monitor: isize) -> bool {
        let told = if self.edge_on(monitor).upright() { self.pill_lies(monitor) } else { self.song_until.is_some_and(|t| t > Instant::now()) || self.keys.is_some_and(|k| k.monitor == monitor) };
        self.cfg.pill.cover && !told
    }
    /// Whether the pill stays off the bar, as it has nothing to say.
    pub fn pill_away(&self, monitor: isize) -> bool {
        self.cfg.pill.at_rest == AtRest::Nothing && self.pill(monitor) == Pill::Idle
    }
    /// T3 Code, if it is installed.
    pub fn t3(&self) -> Option<&os::apps::App> {
        self.app_by(Maker::T3)
    }
    /// The app agents of this kind belong to. One that is a command in a terminal has none.
    pub fn app_by(&self, by: Maker) -> Option<&os::apps::App> {
        by.apps().iter().find_map(|n| self.apps.iter().find(|a| a.name.starts_with(n)))
    }
    /// The window an agent works in, if it is known which processes run it: an app of its own, or the terminal.
    pub fn window(&self, a: &Agent) -> Option<&os::wins::Win> {
        a.within.iter().find_map(|p| self.wins.iter().find(|w| w.pid == *p))
    }
    /// The app that stands for an agent.
    pub fn program(&self, a: &Agent) -> Option<&os::apps::App> {
        self.app_by(a.by).or_else(|| self.app(self.owner.get(&self.window(a)?.hwnd)?))
    }
    /// The agents that wait for the user, or else those at work, if that is of interest.
    pub fn busy_agents(&self) -> Vec<&Agent> {
        let all = || self.agents.iter().flatten();
        let waiting: Vec<_> = all().filter(|a| a.phase.waits()).collect();
        if waiting.is_empty() {
            all().filter(|a| a.phase == Phase::Working && self.cfg.alerts.of(a.by) == Agents::All).collect()
        } else {
            waiting
        }
    }
    /// What an app wears on its icon: the picture of its first window that has one, or else its number.
    pub fn badge(&self, t: &Task) -> Option<Badge> {
        if !self.cfg.bar.badges {
            return None;
        }
        if let Some(all) = self.members(t) {
            // Numbers add up. Anything else only says that there is something.
            let all: Vec<Badge> = all.iter().filter_map(|t| self.badge(t)).collect();
            let number = |b: &Badge| if let Badge::Number(n) = b { n.parse::<u32>().ok() } else { None };
            let sum: Option<u32> = all.iter().map(number).sum();
            return (!all.is_empty()).then(|| Badge::Number(sum.map_or(String::new(), |n| if n > 99 { "99+".into() } else { n.to_string() })));
        }
        let number = |id: &str| self.numbers.get(&id.to_lowercase()).cloned();
        let of_window = || self.wins.iter().filter(|w| t.windows.contains(&w.hwnd)).find_map(|w| number(&w.aumid));
        let picture = t.windows.iter().find_map(|w| self.badges.get(w)).cloned();
        picture.map(Badge::Picture).or_else(|| number(&t.id).or_else(of_window).map(Badge::Number))
    }
    /// How far an app is with something; of several windows the one that will take longest. Less than one per
    /// cent is nothing to show: a program can say that it is at work and never get anywhere.
    pub fn progress(&self, t: &Task) -> Option<os::tray::Progress> {
        let seen = |p: &&os::tray::Progress| self.cfg.bar.badges && (p.percent > 0 || p.pace != os::tray::Pace::Going);
        t.windows.iter().filter_map(|w| self.progress.get(w)).filter(seen).min_by_key(|p| p.percent).copied()
    }
    /// Does a program want the user?
    pub fn alert(&self, t: &Task) -> bool {
        if let Some(all) = self.members(t) {
            return all.iter().any(|t| self.alert(t));
        }
        let here = |a: &Agent| match a.within[..] {
            [] => !t.windows.is_empty() && self.app_by(a.by).is_some_and(|p| p.id == t.id),
            _ => self.window(a).is_some_and(|w| t.windows.contains(&w.hwnd)),
        };
        self.blinking.contains_key(&t.id) || t.windows.iter().any(|w| self.attention.contains(w)) || self.agents.iter().flatten().any(|a| a.phase.waits() && here(a))
    }
    /// Does any of those on the bar there, or one that only has an icon in the notification area?
    pub fn alerts(&self, monitor: isize) -> bool {
        !self.blinking.is_empty() || self.tasks_on(monitor).iter().any(|t| self.alert(t))
    }
    /// The first event starting within the hour, own ones included.
    fn next_event(&self) -> Option<(i64, &str)> {
        let events = self.events.iter().filter(|e| !e.all_day).map(|e| (e.start, e.title.as_str()));
        // Without a time they are kept at midnight.
        let own = self.own.iter().filter(|e| minutes(e.start) != 0).map(|e| (e.start, e.title.as_str()));
        events.chain(own).filter(|e| (self.now - 300..=self.now + 3600).contains(&e.0)).min_by_key(|e| e.0)
    }
    /// The address of the video call that starts then, once it is time to go there.
    pub fn call(&self, start: i64) -> Option<&String> {
        self.events.iter().filter(|e| e.start == start && start - self.now <= 600).find_map(|e| e.link.as_ref())
    }
    /// What there is on one day: events of the calendars, and own ones with their numbers.
    fn planned(&self, day: Date) -> (impl Iterator<Item = &Event>, impl Iterator<Item = (usize, &OwnEvent)>) {
        let (a, b) = (day.at(0), day.add(1).at(0));
        (self.events.iter().filter(move |e| e.start < b && e.end.max(e.start + 1) > a), self.own.iter().enumerate().filter(move |(_, e)| e.start >= a && e.start < b))
    }
    /// How many that are, for the dots under a day. More than `most` are not counted.
    pub fn count(&self, day: Date, most: usize) -> usize {
        let (events, own) = self.planned(day);
        events.map(drop).chain(own.map(drop)).take(most).count()
    }
    /// Events of one day, own ones included, in order.
    pub fn agenda(&self, day: Date) -> Vec<Entry> {
        let (a, b) = (day.at(0), day.add(1).at(0));
        let (events, own) = self.planned(day);
        let mut v: Vec<_> = events.map(|e| (if e.all_day { a } else { e.start }, if e.all_day { b } else { e.end }, e.title.clone(), e.place.clone(), None, e.link.clone())).collect();
        v.extend(own.map(|(i, e)| (e.start, e.start, e.title.clone(), String::new(), Some(i), None)));
        v.sort_by(|a, b| a.0.cmp(&b.0).then(a.2.cmp(&b.2)));
        v
    }
    /// The day so many leaves of the calendar further: months when a `whole` one is open, otherwise weeks.
    pub fn leaf(&self, n: i64, whole: bool) -> Date {
        if whole {
            calendars::further(self.day, n, |d| self.dated(d)?.number.parse().ok()).unwrap_or_else(|| self.day.add_months(n as i32))
        } else {
            self.day.add(n * 7)
        }
    }
    /// The one on show first: it may know about a tray icon.
    pub fn note(&self, id: u32) -> Option<&os::notify::Note> {
        self.toast.iter().map(|t| &t.note).chain(&self.notes).find(|n| n.id == id)
    }
    pub fn unread(&self) -> usize {
        self.notes.len()
    }
    pub fn is_own_note(id: u32) -> bool {
        id & OWN_NOTE != 0
    }
    pub fn push_own_note(&mut self, mut n: os::notify::Note) -> os::notify::Note {
        n.id = OWN_NOTE | (self.next_own_note & !OWN_NOTE);
        self.next_own_note = self.next_own_note.wrapping_add(1);
        self.own_notes.push(n.clone());
        self.notes.push(n.clone());
        self.notes.sort_by_key(|x| std::cmp::Reverse((x.at, x.id)));
        n
    }
    pub fn set_windows_notes(&mut self, mut v: Vec<os::notify::Note>) {
        v.extend(self.own_notes.iter().cloned());
        v.sort_by_key(|x| std::cmp::Reverse((x.at, x.id)));
        self.notes = v;
    }
    pub fn remove_note(&mut self, id: u32) {
        if Self::is_own_note(id) {
            self.own_notes.retain(|n| n.id != id);
        }
        self.notes.retain(|n| n.id != id);
    }
    pub fn clear_notes(&mut self) {
        self.own_notes.clear();
        self.notes.clear();
    }
    /// Which panel a click on the pill opens for its current state.
    /// Centralized here so future pill modes can each declare their own panel or fall back to Home.
    pub fn pill_panel(&self, pill: &Pill) -> What {
        match pill {
            Pill::Media if self.cfg.pill.player => What::Player,
            Pill::Next(_, _) if self.cfg.status.calendar => What::Calendar,
            _ => What::Home,
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    fn with(apps: Vec<os::apps::App>) -> State {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.apps = apps;
        st
    }
    #[test]
    fn movement_and_saving_follow_windows_unless_told_otherwise() {
        let mut st = with(vec![]);
        for windows in [true, false] {
            (st.look.animations, st.saver) = (windows, if windows { 2 } else { 0 });
            let mut now = |a, s| {
                (st.cfg.look.animations, st.cfg.look.saving) = (a, s);
                (st.moves(), st.saving())
            };
            assert_eq!(now(Animations::Windows, Saving::Windows), (windows, windows));
            assert_eq!(now(Animations::On, Saving::Always), (true, true));
            assert_eq!(now(Animations::Off, Saving::Never), (false, false));
        }
    }
    #[test]
    fn an_app_keeps_its_own_icon_until_the_chosen_one_is_there() {
        let mut st = with(vec![]);
        st.cfg.bar.icons.insert("app".into(), "chosen.png".into());
        let (own, chosen) = (Bitmap::new(1, 1, vec![0; 4]), Bitmap::new(1, 1, vec![255; 4]));
        st.icons.borrow_mut().insert("app".into(), Some(own.clone()));
        assert!(Rc::ptr_eq(&st.app_icon("app").unwrap(), &own));
        assert!(st.wanted.borrow().contains("chosen.png"));
        for (file, seen) in [(None, &own), (Some(chosen.clone()), &chosen)] {
            st.icons.borrow_mut().insert("chosen.png".into(), file);
            assert!(Rc::ptr_eq(&st.app_icon("app").unwrap(), seen));
        }
    }
    #[test]
    fn a_program_is_not_taken_for_an_app_without_one() {
        let app = |id: &str, target: &str| os::apps::App { id: id.into(), target: target.into(), ..Default::default() };
        let st = with(vec![app("Store!App", ""), app("Maker.Game", r"C:\Game\GameLauncher.exe")]);
        for (exe, id) in [("", ""), (r"C:\Game\Bin\Game.exe", "Maker.Game"), (r"C:\Other\o.exe", r"C:\Other\o.exe")] {
            assert_eq!(st.app_of(exe.into()), id);
        }
    }
    #[test]
    fn a_message_is_known_again_by_its_words_and_its_sender() {
        let mut st = with(["Mail", "Chat"].map(|id| os::apps::App { id: id.into(), name: id.into(), ..Default::default() }).into());
        let note = |id, aumid: &str, body: &str, at| os::notify::Note {
            id,
            app: String::new(),
            aumid: aumid.into(),
            title: "Hi".into(),
            body: body.into(),
            at,
            face: None,
            click: None,
            source: None,
            asks: false,
            tray: None,
        };
        let balloon = note(0, "Mail", "there", 100);
        let filed = [note(1, "Mail", "there", 101), note(2, "Some.Program", "there", 100), note(3, "Chat", "there", 100), note(4, "Mail", "you", 100), note(5, "Mail", "there", 90)];
        assert_eq!(filed.map(|n| st.same_message(&balloon, &n)), [true, true, false, false, false]);
        // An app is quiet with all of its senders, and one that is in no list goes by its own name.
        st.cfg.alerts.muted = vec!["Mail".into(), "Some.Program".into()];
        assert_eq!(["Mail", "Mail.Work", "Some.Program", "Chat"].map(|a| st.mutes(&note(1, a, "", 0))), [true, true, true, false]);

        let exe = r"C:\Tools\Mem Reduct\memreduct.exe";
        st.apps = vec![os::apps::App { id: "MemReduct".into(), target: exe.into(), ..Default::default() }];
        st.cfg.alerts.muted = vec![r"C:\Tools\Mem Reduct\MemReduct.exe".into()];
        assert!(st.mutes(&note(1, "MemReduct", "", 0)));
        st.apps[0].shared = true;
        assert!(!st.mutes(&note(1, "MemReduct", "", 0)));
        st.apps[0].shared = false;
        st.cfg.alerts.muted = vec!["MemReduct".into()];
        assert!(st.mutes(&note(0, exe, "", 0)));
        st.apps[0].name = "memreduct".into();
        let mut other = note(0, r"D:\Other\memreduct.exe", "", 0);
        other.app = "memreduct".into();
        assert!(!st.mutes(&other));

        st.apps[0].target = r"C:\Tools\Mem Reduct\Update.exe".into();
        let child = r"C:\Tools\Mem Reduct\app-1.2\memreduct.exe";
        st.cfg.alerts.muted = vec![child.into()];
        let tray = note(0, child, "", 0);
        assert_eq!(st.sender(&tray), "MemReduct");
        assert!(st.mutes(&tray));

        st.apps.clear();
        let id = r"{6D809377-6AF0-444B-8957-A3773F02200E}\Mem Reduct\memreduct.exe";
        let path = os::apps::sender_exe(id).unwrap();
        assert!(path.ends_with(r"\Mem Reduct\memreduct.exe"));
        st.cfg.alerts.muted = vec![id.into()];
        assert!(st.mutes(&note(0, &path, "", 0)));
        st.cfg.alerts.muted = vec![path];
        assert!(st.mutes(&note(1, id, "", 0)));
        st.apps.push(os::apps::App { id: "Launcher".into(), name: "Mem Reduct".into(), target: r"C:\Tools\Update.exe".into(), ..Default::default() });
        let mut filed = note(1, id, "", 0);
        filed.app = "Mem Reduct".into();
        assert!(st.mutes(&filed));
    }
    #[test]
    fn running_only_follows_each_bar_without_changing_the_pins() {
        let mut st = with(vec![]);
        (st.main, st.bars) = (1, vec![1, 2]);
        st.taskbar_pins = vec!["closed".into(), "other".into()];
        st.tasks = vec![
            Task { id: "closed".into(), windows: vec![], pinned: true },
            Task { id: "other".into(), windows: vec![10], pinned: true },
            Task { id: "here".into(), windows: vec![11, 12], pinned: false },
            Task { id: "recent".into(), ..Default::default() },
        ];
        for (hwnd, monitor) in [(10, 2), (11, 1), (12, 1)] {
            st.wins.push(os::wins::Win { hwnd, title: String::new(), aumid: String::new(), exe: String::new(), pid: 1, minimized: false, monitor, topmost: false });
        }
        let all = st.apps_on(1);
        let ids = |tasks: Vec<Task>| tasks.into_iter().map(|t| (t.id, t.windows)).collect::<Vec<_>>();
        st.cfg.bar.running_only = true;
        assert_eq!(ids(st.apps_on(1)), ids(all[1..3].to_vec()));
        st.cfg.bar.apps_on = AppsOn::Own;
        assert_eq!(ids(st.apps_on(1)), ids(all[2..3].to_vec()));
        assert_eq!(ids(st.apps_on(2)), ids(all[1..2].to_vec()));
        st.cfg.bar.several = Several::Apart;
        assert_eq!(st.tasks_on(1).iter().map(|t| t.windows[0]).collect::<Vec<_>>(), [11, 12]);
        st.cfg.bar.running_only = false;
        st.cfg.bar.apps_on = AppsOn::Everywhere;
        assert_eq!(st.apps_on(1), all);
        assert_eq!(st.pins(), ["closed", "other"]);
    }
    #[test]
    fn a_second_screen_shows_what_is_on_it() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        (st.main, st.bars) = (1, vec![1, 2]);
        for (hwnd, id, monitor) in [(10, "a", 1), (11, "a", 2), (12, "b", 1)] {
            st.wins.push(os::wins::Win { hwnd, title: "x".into(), aumid: id.into(), exe: String::new(), pid: 1, minimized: false, monitor, topmost: false });
            st.owner.insert(hwnd, id.into());
        }
        let task = |id: &str, windows: &[isize], pinned| Task { id: id.into(), windows: windows.to_vec(), pinned };
        st.taskbar_pins = vec!["pin".into()];
        st.tasks = vec![task("pin", &[], true), task("a", &[10, 11], false), task("b", &[12], false)];
        let shown = |st: &State, m| st.tasks_on(m).iter().map(|t| format!("{}{}", t.id, t.windows.len())).collect::<Vec<_>>().join(" ");
        let windows = |st: &State, id, m| st.windows_on(id, m).iter().map(|w| w.hwnd).collect::<Vec<_>>();
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "pin0 a2 b1".into()));
        st.cfg.bar.apps_on = AppsOn::MainAndOwn;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a2 b1".into(), "a1".into()));
        assert_eq!((windows(&st, "a", 1), windows(&st, "a", 2)), (vec![10, 11], vec![11]));
        assert_eq!(windows(&st, "b", 2), [12], "better the one elsewhere than a second one");
        st.cfg.bar.apps_on = AppsOn::Own;
        assert_eq!((shown(&st, 1), shown(&st, 2)), ("pin0 a1 b1".into(), "a1".into()));
        // Nor may a window on a screen without a bar go missing.
        st.wins.push(os::wins::Win { hwnd: 13, title: "x".into(), aumid: "c".into(), exe: String::new(), pid: 1, minimized: false, monitor: 3, topmost: false });
        st.owner.insert(13, "c".into());
        st.tasks.push(task("c", &[13], false));
        assert_eq!((shown(&st, 1), shown(&st, 2), windows(&st, "c", 1)), ("pin0 a1 b1 c1".into(), "a1".into(), vec![13]));
        // With a single bar nothing is left out.
        st.bars = vec![1];
        assert_eq!(shown(&st, 1), "pin0 a2 b1 c1");
        st.cfg.bar.several = Several::Apart;
        st.opened = vec![11, 10];
        assert_eq!(shown(&st, 1), "pin0 a1 a1 b1 c1");
        assert_eq!(st.tasks_on(1).iter().filter_map(|t| st.one(t)).map(|w| w.hwnd).collect::<Vec<_>>(), [11, 10, 12, 13]);
    }
    #[test]
    fn focus_mode_follows_the_timer_without_overwriting_bar_preferences() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.cfg.focus.with_timer = true;
        st.cfg.focus.selected_apps_only = true;
        st.cfg.focus.apps.push("Notes".into());
        st.cfg.focus.hidden_islands.push(Island::Memory);
        for id in ["Notes", "Mail"] {
            st.tasks.push(Task { id: id.into(), windows: vec![], pinned: true });
        }
        st.timers.start(Timer { ends: Instant::now() + Duration::from_secs(60), ..Timer::new(60, true) });
        assert!(st.focus_active());
        assert!(st.reduced_motion());
        assert!(!st.shows_island(Island::Memory));
        assert_eq!(st.tasks_on(1)[0].id, "Notes");
        assert_eq!(st.tasks_on(1).len(), 1);
        assert!(matches!(st.pill(1), Pill::Timer));
        st.toggle_focus_mode();
        assert!(!st.focus_active(), "manual off overrides the current timer");
        st.reset_timer_focus_choice();
        assert!(st.focus_active());
        let id = st.timers.focus().unwrap().id;
        st.timers.pause(id);
        assert!(!st.focus_active());
        assert_eq!(st.tasks_on(1).len(), 2);
        st.toggle_focus_mode();
        st.timers.stop(id);
        assert!(st.focus_active());
        assert_eq!(st.tasks_on(1).len(), 1);
        st.toggle_focus_mode();
        assert!(!st.reduced_motion());
        assert!(st.shows_island(Island::Memory));
        assert_eq!(st.tasks_on(1).len(), 2);
    }

    #[test]
    fn a_folder_is_one_button_that_tells_what_its_apps_do() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        (st.main, st.bars) = (1, vec![1]);
        for (hwnd, id) in [(10, "a"), (11, "c"), (12, "c")] {
            st.wins.push(os::wins::Win { hwnd, title: "x".into(), aumid: id.into(), exe: String::new(), pid: 1, minimized: false, monitor: 1, topmost: false });
            st.owner.insert(hwnd, id.into());
        }
        let task = |id: &str, windows: &[isize]| Task { id: id.into(), windows: windows.to_vec(), pinned: true };
        st.tasks = vec![task("a", &[10]), task("b", &[]), task("c", &[11, 12])];
        st.cfg.bar.folders = vec![Folder { id: 4, name: "Work".into(), apps: vec!["c".into(), "b".into()], windows: false }];
        let shown = |st: &State| st.tasks_on(1).iter().map(|t| format!("{}{}", t.id, t.windows.len())).collect::<Vec<_>>().join(" ");
        assert_eq!(shown(&st), "a1 folder:42");
        assert_eq!(st.in_folder(4, 1), [task("c", &[11, 12]), task("b", &[])]);
        st.cfg.bar.several = Several::Apart;
        assert_eq!(shown(&st), "a1 folder:42");
        let all = st.tasks_on(1);
        assert!(st.one(&all[1]).is_none() && !st.alert(&all[1]) && st.badge(&all[1]).is_none());
        assert_eq!(["a", "b", "c#11", "a#10"].map(|k| st.stands_in(k)), ["a", "folder:4", "folder:4", "a#10"]);
        // What an app says can be seen on its folder.
        st.numbers.extend([("b".into(), "3".into()), ("c".into(), "98".into())]);
        st.attention.insert(12);
        assert!(st.alert(&all[1]) && !st.alert(&all[0]));
        assert!(matches!(st.badge(&all[1]), Some(Badge::Number(n)) if n == "99+"));
        st.numbers.insert("b".into(), String::new());
        assert!(matches!(st.badge(&all[1]), Some(Badge::Number(n)) if n.is_empty()));
    }
    #[test]
    fn screens_are_told_apart() {
        let m = |id, n: u8, x| os::util::Monitor { id, name: format!(r"\\.\DISPLAY{n}"), x, y: 0, w: 1920, h: 1080, scale: 1.0, primary: id == 1 };
        let all = [m(1, 1, 0), m(2, 2, -1920), m(3, 3, 1920), m(4, 4, 3840), m(5, 5, 5760)];
        let name = |n: u8, path: &str, label: &str| (format!(r"\\.\DISPLAY{n}"), os::util::MonitorName { path: path.into(), label: label.into() });
        let names = HashMap::from([name(1, "p1", "Desk"), name(2, "p2", "Desk"), name(3, "p3", ""), name(4, "twin", "Glasses"), name(5, "twin", "Remote")]);
        let v = Display::list(&all, &names);
        assert_eq!(v.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["Desk (2)", "Desk (1)", "Screen 3", "Glasses", "Remote"]);
        assert_eq!(v.iter().map(|d| d.key.as_str()).collect::<Vec<_>>(), ["p1", "p2", "p3", r"\\.\DISPLAY4", r"\\.\DISPLAY5"]);
    }
    #[test]
    fn what_is_said_of_one_screen_counts_beside_others() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let display = |monitor, key: &str| Display { monitor, key: key.into(), name: key.into() };
        st.displays = vec![display(1, "desk"), display(2, "tv")];
        st.cfg.bar.on_screen("tv", |s| (s.hide, s.without) = (Some(Hide::Always), vec![Island::Status]));
        st.only = Some("tv".into());
        assert_eq!((st.hide_on(1), st.hide_on(2), st.only().map(|d| d.monitor)), (Hide::Never, Hide::Always, Some(2)));
        assert_eq!((st.islands_on(1).count(), st.islands_on(2).count()), (8, 7));
        // Alone, a screen without a clock would be the only one there is.
        st.displays.remove(0);
        assert_eq!((st.hide_on(2), st.islands_on(2).count(), st.only()), (Hide::Never, 8, None));
    }
    #[test]
    fn the_calendar_turns_by_what_it_shows() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.day = Date::new(2026, 1, 31);
        assert_eq!(st.leaf(-1, false), Date::new(2026, 1, 24));
        assert_eq!([st.leaf(1, true), st.leaf(-2, true)], [Date::new(2026, 2, 28), Date::new(2025, 11, 30)]);
        assert_eq!(st.month_of(st.day), (Date::new(2026, 1, 1), 31));
        // The months of Iran begin between ours: this is 31 Ordibehesht, and Mehr has only 30 days.
        st.cfg.general.calendar = Calendar::Persian;
        st.day = Date::new(2026, 5, 21);
        assert_eq!((st.month_of(st.day), st.day_number(st.day).as_str()), ((Date::new(2026, 4, 21), 31), "31"));
        assert_eq!([st.leaf(1, true), st.leaf(5, true), st.leaf(1, false)], [Date::new(2026, 6, 21), Date::new(2026, 10, 22), Date::new(2026, 5, 28)]);
        // The same one twice says nothing.
        st.cfg.general.second_calendar = Calendar::Persian;
        assert_eq!(st.second(st.day), None);
    }
    #[test]
    fn phone_messages_wait_for_the_pill_and_use_only_the_latest_text() {
        let mut st = with(vec![]);
        let now = Instant::now();
        st.cfg.alerts.in_pill = true;
        let phone = |id| os::notify::Note {
            id,
            app: "Phone Link".into(),
            aumid: format!("Microsoft.YourPhone_8wekyb3d8bbwe!Chat{id}"),
            title: "Chat".into(),
            body: String::new(),
            at: 0,
            face: None,
            click: None,
            source: None,
            tray: None,
            asks: false,
        };
        st.notes = (1..=5).map(phone).collect();
        assert!(!st.wait_to_tell(&phone(1), now));
        st.toast = Some(Toast { note: phone(1), until: now + Duration::from_secs(3), to: To::Sender });
        assert!(!st.wait_to_tell(&phone(1), now));
        for id in [2, 3, 4, 4, 5] {
            assert!(st.wait_to_tell(&phone(id), now));
        }
        assert!(st.waiting_note(now).is_none());
        st.notes.retain(|n| n.id != 2);
        st.cfg.alerts.muted.push(phone(3).aumid);
        st.notes.iter_mut().find(|n| n.id == 4).unwrap().body = "Updated".into();
        let later = now + Duration::from_secs(4);
        assert_eq!(st.waiting_note(later).unwrap().body, "Updated");
        assert_eq!(st.waiting_note(later).unwrap().id, 5);
        assert!(st.waiting_note(later).is_none());
        st.volume_until = Some(later);
        st.cfg.alerts.card = Corner::Off;
        st.toast = None;
        assert!(st.wait_to_tell(&phone(4), now));
        assert!(st.waiting_note(now + Duration::from_secs(31)).is_none());
        for id in 1..10 {
            assert!(st.wait_to_tell(&phone(id), now));
        }
        assert_eq!(st.waiting.len(), 6);
        st.prune_waiting();
        assert_eq!(st.waiting.len(), 2);
        st.cfg.alerts.do_not_disturb = true;
        assert!(st.waiting_note(later).is_none());
        assert!(st.waiting.is_empty());
    }

    #[test]
    fn a_stale_notification_click_cannot_open_a_different_toast() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let note =
            |id| os::notify::Note { id, app: String::new(), aumid: String::new(), title: String::new(), body: String::new(), at: 0, face: None, click: None, source: None, tray: None, asks: false };
        st.notes.push(note(1));
        st.toast = Some(Toast { note: note(2), until: Instant::now(), to: To::Sender });
        assert_eq!(st.note(1), Some(&note(1)));
        assert_eq!(st.note(2), Some(&note(2)));
        st.notes.clear();
        assert_eq!(st.note(1), None);
    }
    #[test]
    fn own_notes_survive_windows_refreshes_and_dismiss_cleanly() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let note = |id, at, title: &str| os::notify::Note {
            id,
            app: ardor_core::APP.into(),
            aumid: String::new(),
            title: title.into(),
            body: String::new(),
            at,
            face: None,
            click: None,
            source: None,
            tray: None,
            asks: false,
        };
        let r1 = st.push_own_note(note(0, 200, "Standup"));
        let r2 = st.push_own_note(note(0, 100, "Lunch"));
        assert!(State::is_own_note(r1.id) && State::is_own_note(r2.id));
        assert_ne!(r1.id, r2.id);

        st.set_windows_notes(vec![note(5, 300, "Newest"), note(6, 150, "Middle")]);
        assert_eq!(st.notes.iter().map(|n| n.title.as_str()).collect::<Vec<_>>(), ["Newest", "Standup", "Middle", "Lunch"]);

        st.remove_note(r1.id);
        assert_eq!(st.notes.iter().map(|n| n.title.as_str()).collect::<Vec<_>>(), ["Newest", "Middle", "Lunch"]);

        st.set_windows_notes(vec![]);
        assert_eq!(st.notes.iter().map(|n| n.title.as_str()).collect::<Vec<_>>(), ["Lunch"]);

        st.clear_notes();
        assert!(st.notes.is_empty());
        st.set_windows_notes(vec![]);
        assert!(st.notes.is_empty());
    }
    #[test]
    fn news_is_told_on_one_screen_or_on_all() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let until = Instant::now() + Duration::from_secs(60);
        st.code = Some(Code { digits: "482913".into(), from: "Bank".into(), copied: false, until });
        assert_eq!([st.pill(1), st.pill(2)], [Pill::Code, Pill::Code]);
        st.told_on = Some(2);
        assert_eq!([st.pill(1), st.pill(2)], [Pill::Idle, Pill::Code]);
        // The volume belongs to whoever turns it, wherever they look.
        st.volume_until = Some(until);
        assert_eq!([st.pill(1), st.pill(2)], [Pill::Volume, Pill::Volume]);
    }
    #[test]
    fn the_volume_of_an_app_is_said_at_its_button_and_not_in_the_pill() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let rest = st.pill(1);
        st.louder = Some(Louder { app: "player".into(), exe: "player.exe".into(), volume: 0.4, muted: false, until: Instant::now() + Duration::from_secs(60) });
        assert_eq!((st.loudness("player").as_deref(), st.loudness("other")), (Some("player · 40%"), None));
        // The pill would push the button away from under the pointer.
        assert_eq!(st.pill(1), rest);
        // It takes the place of the name, which comes back only where the app does not show its windows instead.
        let (act, name) = (Act::App("player".into()), "player".to_string());
        assert_eq!(st.bubble(&act, Some(&name), 1).as_deref(), Some("player · 40%"));
        st.louder = Some(Louder { app: "player".into(), exe: "player.exe".into(), volume: 0.4, muted: false, until: Instant::now() });
        assert_eq!(st.bubble(&act, Some(&name), 1), Some(name.clone()));
        st.wins.push(os::wins::Win { hwnd: 1, title: "x".into(), aumid: "player".into(), exe: String::new(), pid: 1, minimized: false, monitor: 1, topmost: false });
        st.owner.insert(1, "player".into());
        assert_eq!(st.bubble(&act, Some(&name), 1), None);
    }
    #[test]
    fn a_stopwatch_counts_up_and_never_ends() {
        let mut t = Timer::up(Duration::from_secs(75));
        assert_eq!((t.shown().0.as_str(), t.over()), ("1:15", false));
        t.paused = Some(Duration::from_secs(90));
        t.go_on();
        assert_eq!((t.shown().0.as_str(), t.paused), ("1:30", None));
        assert!(Timer { ends: Instant::now(), ..Timer::new(60, false) }.over());
    }
    #[test]
    fn several_timers_run_next_to_each_other() {
        let mut all = Timers::default();
        let totals = |t: &Timers| t.iter().map(|t| t.total).collect::<Vec<_>>();
        assert_eq!(all.next(), None);
        for t in [Timer::new(600, false), Timer::up(Duration::ZERO), Timer::new(60, false), Timer::new(1500, true)] {
            all.start(t);
        }
        assert_eq!(totals(&all), [60, 600, 1500, 0]);
        let ids: std::collections::HashSet<u32> = all.iter().map(|t| t.id).collect();
        assert_eq!(ids.len(), 4);
        all.start(Timer::up(Duration::from_secs(5)));
        all.start(Timer::new(1200, true));
        assert_eq!(totals(&all), [60, 600, 1200, 0], "one stopwatch and one focus");
        let first = all[0].id;
        all.pause(first);
        assert_eq!(totals(&all), [60, 600, 1200, 0], "nothing moves away from under the pointer");
        assert!(all[0].paused.is_some() && all.next().is_some());
        all.start(Timer::new(300, false));
        assert_eq!(totals(&all), [300, 600, 1200, 0, 60]);
        all.stop(all[1].id);
        assert_eq!(totals(&all), [300, 1200, 0, 60]);
        all.start(Timer { ends: Instant::now(), ..Timer::new(7, false) });
        assert!(all.next().is_some_and(|ms| ms <= 2));
        assert_eq!(all.take_over().iter().map(|t| t.total).collect::<Vec<_>>(), [7]);
        assert_eq!(all.len(), 4);
    }
    #[test]
    fn focus_ends_the_break() {
        let mut all = Timers::default();
        all.start(Timer { rest: true, ..Timer::new(300, false) });
        all.start(Timer::new(300, false));
        all.start(Timer::new(1500, true));
        assert!(all.len() == 2 && all.focus().is_some() && all.iter().all(|t| !t.rest));
    }
    #[test]
    fn the_end_of_any_timer_is_on_time() {
        let mut all = Timers::default();
        let in_ms = |ms| Instant::now() + Duration::from_millis(ms);
        all.start(Timer { ends: in_ms(400), ..Timer::new(60, false) });
        all.pause(all[0].id);
        assert_eq!(all.next(), None, "nothing to do while it is paused");
        all.start(Timer::up(Duration::from_millis(100)));
        assert!(all.next().is_some_and(|ms| (700..=902).contains(&ms)));
        all.start(Timer { ends: in_ms(5300), ..Timer::new(60, false) });
        all.start(Timer { ends: in_ms(5100), ..Timer::new(60, false) });
        assert!(all.next().is_some_and(|ms| ms <= 102));
    }
    #[test]
    fn news_is_in_the_pill_or_on_a_card() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let note = os::notify::Note { id: 1, app: "a".into(), aumid: String::new(), title: "b".into(), body: String::new(), at: 0, face: None, click: None, source: None, tray: None, asks: false };
        st.toast = Some(Toast { note, until: Instant::now() + Duration::from_secs(60), to: To::Sender });
        assert!(st.pill(1) == Pill::Toast && st.card(1).is_none());
        st.cfg.alerts.card = Corner::TopRight;
        assert!(st.pill(1) == Pill::Idle && st.card(1) == Some(Corner::TopRight));
        st.told_on = Some(2);
        assert_eq!([st.card(1), st.card(2)], [None, Some(Corner::TopRight)]);
    }
    pub fn track(app: &str, playing: bool) -> os::media::Track {
        let (title, artist) = ("Northern Lights".into(), "The Quiet Hours".into());
        os::media::Track {
            app: app.into(),
            title,
            artist,
            cover: None,
            playing,
            position: 0.0,
            duration: 200.0,
            at: Instant::now(),
            can_next: true,
            can_prev: true,
            can_seek: true,
            repeat: os::media::Repeat::Off,
            can_repeat: false,
            shuffle: false,
            can_shuffle: false,
            source: Some(0),
            sources: 1,
        }
    }
    #[test]
    fn the_pill_of_an_upright_bar_lies_down_only_to_tell() {
        use ardor_core::config::Edge;
        let look = os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        st.track = Some(track("player", true));
        let soon = Some(Instant::now() + Duration::from_secs(60));
        st.volume_until = soon;
        assert!(!st.pill_lies(1), "it always does on the others");
        for edge in [Edge::Left, Edge::Right] {
            (st.cfg.bar.edge, st.volume_until) = (edge, soon);
            assert!(st.pill_lies(1) && st.pill_lies(2));
            // A panel is open there, on one of the screens.
            st.no_place.set(Some(1));
            assert!(!st.pill_lies(1) && st.pill_lies(2));
            (st.volume_until, st.no_place) = (None, Cell::new(None));
            assert!(!st.pill_lies(1), "music can go on for hours");
            st.told_until = soon;
            assert!(st.pill_lies(1));
            (st.told_until, st.keys) = (None, Some(Keys { monitor: 2, width: 200.0, hold: false }));
            assert!(!st.pill_lies(1) && st.pill_lies(2), "where it is pointed at");
            st.keys = None;
        }
        let playing = st.pill_news();
        assert!(playing.is_some());
        st.track = None;
        assert_eq!((st.pill_news(), st.pill_lies(1)), (None, false));
        assert_ne!(playing, st.pill_news());
    }
    #[test]
    fn a_new_song_and_the_pointer_bring_more_than_the_cover() {
        use ardor_core::config::Edge;
        let look = os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        st.track = Some(track("player", true));
        assert!(!st.only_cover(1), "only for who wants it");
        st.cfg.pill.cover = true;
        for edge in Edge::ALL.iter().copied() {
            st.cfg.bar.edge = edge;
            assert!(st.only_cover(1));
            st.keys = Some(Keys { monitor: 2, width: 200.0, hold: false });
            assert_eq!((st.only_cover(1), st.only_cover(2)), (true, false), "where it is pointed at");
            (st.keys, st.song_until) = (None, Some(Instant::now() + Duration::from_secs(60)));
            assert!(!st.only_cover(1));
            st.song_until = Some(Instant::now());
            assert!(st.only_cover(1));
        }
    }
    #[test]
    fn the_pill_keeps_the_song_until_the_next_one() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        assert!(!st.between_songs(None, false));
        st.track = Some(track("a", true));
        let (paused, other) = (track("a", false), track("b", false));
        assert!(st.between_songs(None, false) && !st.between_songs(Some(&track("a", true)), false));
        assert!(!st.between_songs(Some(&paused), false), "the song stays in the pill anyway");
        st.now = Date::new(2026, 12, 24).at(14 * 60 + 30);
        st.own = vec![OwnEvent { title: "Dentist".into(), start: st.now + 600 }];
        assert!(st.between_songs(Some(&paused), false));
        assert!(!st.between_songs(Some(&paused), true) && !st.between_songs(Some(&other), false));
    }
    #[test]
    fn a_new_song_is_shown_for_a_moment_if_that_is_wanted() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let song = |title: &str, playing| os::media::Track { title: title.into(), ..track("a", playing) };
        let (a, b) = (song("One", true), song("Two", true));
        assert!(st.song_news(Some(&a)).is_none(), "it was already playing when Ardor began");
        st.track = Some(a.clone());
        assert!(st.song_news(Some(&b)).is_none(), "nobody asked for it");
        st.cfg.home.new_songs = true;
        assert!(st.between_songs(Some(&song("One", false)), false), "a brief pause while seeking waits");
        assert!(st.song_news(Some(&b)).is_some() && st.song_news(Some(&song("One", false))).is_some());
        assert!(st.song_news(Some(&os::media::Track { position: 30.0, ..song("One", false) })).is_none(), "seeking is not a pause");
        assert!(st.song_news(Some(&a)).is_none() && st.song_news(None).is_none());
        st.cfg.pill.quiet = vec!["a".into()];
        assert!(st.song_news(Some(&b)).is_none(), "the pill leaves this player out");
        st.cfg.pill.quiet.clear();
        st.timers.start(Timer { ends: Instant::now(), ..Timer::new(60, false) });
        assert!(st.pill(0) == Pill::Timer);
        st.song_until = Some(Instant::now() + Duration::from_secs(9));
        assert!(st.pill(0) == Pill::Media);
    }
    #[test]
    fn music_that_is_left_out_is_not_in_the_pill() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.track = Some(track("video", true));
        assert_eq!(st.pill(0), Pill::Media);
        st.cfg.pill.quiet = vec!["video".into()];
        assert_eq!(st.pill(0), Pill::Idle);
        st.track = Some(track("songs", false));
        assert_eq!(st.pill(0), Pill::Media);
        st.cfg.pill.music = false;
        assert_eq!(st.pill(0), Pill::Idle);
    }
    #[test]
    fn music_paused_in_the_pill_stays_there() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.track = Some(track("player", false));
        st.events = vec![Event { title: "Dentist".into(), place: String::new(), start: st.now + 600, end: st.now + 1200, all_day: false, link: None }];
        assert!(matches!(st.pill(0), Pill::Next(..)));
        st.keys = Some(Keys { monitor: 1, width: 200.0, hold: true });
        assert_eq!(st.pill(0), Pill::Media);
        st.track = None;
        assert!(matches!(st.pill(0), Pill::Next(..)));
    }
    #[test]
    fn silent_music_gives_way_to_what_was_chosen() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.track = Some(track("player", false));
        let ago = |s| Instant::now().checked_sub(Duration::from_secs(s));
        st.silent = ago(400);
        assert_eq!(st.pill(0), Pill::Media);
        st.cfg.pill.at_rest = AtRest::Nothing;
        assert!(st.pill_away(0));
        st.silent = ago(20);
        assert_eq!((st.pill(0), st.pill_away(0)), (Pill::Media, false));
        st.track = None;
        assert!(st.pill_away(0));
        st.volume_until = Some(Instant::now() + Duration::from_secs(60));
        assert!(!st.pill_away(0));
    }
    #[test]
    fn previews_can_be_kept_for_apps_with_several_windows() {
        let mut st = with(vec![]);
        for (hwnd, app) in [(1, "one"), (2, "two"), (3, "two")] {
            st.owner.insert(hwnd, app.into());
            st.wins.push(os::wins::Win { hwnd, title: String::new(), aumid: String::new(), exe: String::new(), pid: 1, minimized: false, monitor: 1, topmost: false });
        }
        let mut shown = |p| {
            st.cfg.bar.previews = p;
            ["none", "one", "two"].map(|id| st.previewed(id, 1))
        };
        assert_eq!(shown(Previews::Always), [false, true, true]);
        assert_eq!(shown(Previews::Several), [false, false, true]);
        assert_eq!(shown(Previews::Never), [false; 3]);
    }
    #[test]
    fn an_app_wears_the_badge_of_one_of_its_windows() {
        let mut st = with(vec![]);
        let task = |id: &str, windows: &[isize]| Task { id: id.into(), windows: windows.to_vec(), pinned: true };
        let b = Bitmap::new(1, 1, vec![255; 4]);
        st.badges.insert(11, b.clone());
        assert!(st.badge(&task("a", &[10, 11])) == Some(Badge::Picture(b)));
        assert!(st.badge(&task("a", &[10])).is_none() && st.badge(&task("a", &[])).is_none());
        // An app from the Store has a number instead, also without a window.
        st.numbers.insert("shop.chat_x!app".into(), "3".into());
        assert!(st.badge(&task("Shop.Chat_x!App", &[])) == Some(Badge::Number("3".into())));
        st.cfg.bar.badges = false;
        assert!(st.badge(&task("Shop.Chat_x!App", &[])).is_none() && st.badge(&task("a", &[11])).is_none(), "switched off");
    }
    #[test]
    fn an_app_shows_the_work_that_will_take_longest() {
        let mut st = with(vec![]);
        let at = |percent| os::tray::Progress { percent, pace: os::tray::Pace::Going };
        st.progress = [(2, at(98)), (3, at(12)), (9, at(5))].into();
        let mut of = |windows: &[isize], on| {
            st.cfg.bar.badges = on;
            st.progress(&Task { id: "a".into(), windows: windows.to_vec(), pinned: false }).map(|p| p.percent)
        };
        assert_eq!((of(&[1, 2, 3], true), of(&[1, 2], true), of(&[1], true), of(&[2], false)), (Some(12), Some(98), None, None));
        // At work, but nothing to show for it yet.
        st.cfg.bar.badges = true;
        st.progress = [(4, at(0)), (5, os::tray::Progress { percent: 0, pace: os::tray::Pace::Paused }), (6, at(1))].into();
        let of = |windows: &[isize]| st.progress(&Task { id: "a".into(), windows: windows.to_vec(), pinned: false }).map(|p| p.percent);
        assert_eq!((of(&[4]), of(&[5]), of(&[4, 6])), (None, Some(0), Some(1)));
    }
    #[test]
    fn an_arrow_key_takes_one_recent_app_more_or_less() {
        use ardor_core::config::Bar;
        let after = |n: u8, by: f32| Bar::recent_at((n as f32 / Bar::RECENT_MAX as f32 + by * Slide::Recent.step()).clamp(0.0, 1.0));
        for n in 0..Bar::RECENT_MAX {
            assert_eq!((after(n, 1.0), after(n + 1, -1.0)), (n + 1, n));
        }
        assert_eq!((after(0, -1.0), after(Bar::RECENT_MAX, 1.0)), (0, Bar::RECENT_MAX));
    }
    #[test]
    fn a_pinned_profile_is_known_without_a_window() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let p = |name: &str, icon: &str| Profile { app: "B".into(), name: name.into(), icon: icon.into(), command: "b.exe".into() };
        st.cfg.bar.profiles.insert("B.2".into(), p("Work", r"C:\2.ico"));
        assert_eq!(st.app_name("B.2"), "Work");
        assert!(st.icon("B.2").is_none() && st.wanted.borrow().contains(r"C:\2.ico"), "its own picture is asked for");
        // An open window knows better.
        st.profiles.insert("B.2".into(), p("Renamed", ""));
        assert_eq!(st.app_name("B.2"), "Renamed");
        assert!(st.icon("B.2").is_none() && st.wanted.borrow().contains("B"));
    }
    #[test]
    fn the_player_is_told_from_a_call() {
        let look = os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        let (player, call) = (r"C:\Apps\Player.exe", r"C:\Apps\Call.exe");
        let win = |hwnd, aumid: &str, exe: &str| os::wins::Win { hwnd, title: String::new(), aumid: aumid.into(), exe: exe.into(), pid: 1, minimized: false, monitor: 1, topmost: false };
        st.wins = vec![win(1, "Music.App", player), win(2, "Call.App", call)];
        let which = st.which_plays("Music.App");
        assert_eq!(which(&["", call, player, player]).as_deref(), Some(player), "several sounds of one program");
        assert_eq!(which(&[call]), None, "not a call when the player is not there");
        assert_eq!(st.which_plays("Unknown")(&[call, player]), None);
    }
    #[test]
    fn a_holiday_lasts_all_day() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let d = Date::new(2026, 12, 24);
        assert_eq!(st.count(d, 3), 0);
        st.events = vec![Event { title: "Holiday".into(), place: String::new(), start: d.at(0), end: d.add(2).at(0), all_day: true, link: None }];
        for day in [d, d.add(1)] {
            let v = st.agenda(day);
            assert_eq!((v.len(), v[0].0, v[0].1), (1, day.at(0), day.add(1).at(0)));
        }
        assert!(st.agenda(d.add(2)).is_empty());
        st.own = (0..5).map(|h| OwnEvent { title: "x".into(), start: d.at(h * 60) }).collect();
        assert_eq!([st.count(d, 3), st.count(d, 9), st.count(d.add(1), 3), st.count(d.add(2), 3)], [3, 6, 1, 0]);
    }
    #[test]
    fn volume_and_brightness_use_edge_hud_only_when_configured() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        assert_eq!((st.pill(1), st.level()), (Pill::Idle, None));
        let soon = Instant::now() + Duration::from_secs(60);
        st.volume_until = Some(soon);
        assert_eq!((st.pill(1), st.level()), (Pill::Volume, Some(Pill::Volume)));
        st.volume_until = None;
        st.light = Some(Light { level: 0.62, monitor: None, until: soon });
        assert_eq!((st.pill(1), st.level()), (Pill::Light, Some(Pill::Light)));
    }
    #[test]
    fn the_pill_shows_events_of_your_own() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let d = Date::new(2026, 12, 24);
        let own = |title: &str, start| OwnEvent { title: title.into(), start };
        st.now = d.at(14 * 60 + 30);
        st.own = vec![own("Later", d.at(16 * 60)), own("Dentist", d.at(15 * 60))];
        assert_eq!(st.pill(0), Pill::Next(d.at(15 * 60), "Dentist".into()));
        st.events = vec![Event { title: "Call".into(), place: String::new(), start: d.at(14 * 60 + 45), end: d.at(15 * 60), all_day: false, link: None }];
        assert_eq!(st.pill(0), Pill::Next(d.at(14 * 60 + 45), "Call".into()));
        // One without a time is kept at midnight, and does not start then.
        st.now = d.at(23 * 60 + 30);
        st.own = vec![own("Birthday", d.add(1).at(0))];
        assert_eq!(st.next_event(), None);
    }

    #[test]
    fn memory_alert_gates_memory_island_without_overriding_off_screens() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        let has_mem = |st: &State| st.islands_on(0).any(|i| i == Island::Memory);
        assert!(has_mem(&st));
        st.cfg.bar.memory_alert = true;
        assert!(!has_mem(&st));
        st.memory_alert.update(0, Some(0.90), false, ardor_core::alert::Rule::MEMORY);
        st.memory_alert.update(10_000, Some(0.90), false, ardor_core::alert::Rule::MEMORY);
        assert!(has_mem(&st));
        st.cfg.bar.put(Island::Memory, None);
        assert!(!has_mem(&st));
    }

    #[test]
    fn a_second_screen_has_pins_of_its_own() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        (st.main, st.bars) = (1, vec![1, 2]);
        st.displays = [(1, "desk"), (2, "tv")].map(|(monitor, key)| Display { monitor, key: key.into(), name: key.into() }).to_vec();
        st.cfg.bar.set_pins(None, vec!["a".into(), "b".into()]);
        st.cfg.bar.set_pins(Some("tv"), vec!["b".into(), "c".into()]);
        let shown = |st: &mut State| {
            let pins = st.all_pins();
            st.tasks = ardor_core::tasks::arrange(&mut st.order, &pins, &[], &[]);
            [1, 2].map(|m| st.tasks_on(m).iter().map(|t| t.id.as_str()).collect::<String>())
        };
        assert_eq!(shown(&mut st), ["ab", "ab"], "with every app on every bar they are all the same");
        assert!(st.pin_screens().is_empty());
        for on in [AppsOn::Own, AppsOn::MainAndOwn] {
            st.cfg.bar.apps_on = on;
            assert_eq!(shown(&mut st), ["ab", "bc"]);
            assert_eq!((st.pins_of(1), st.pins_of(2)), (None, Some("tv")));
            assert_eq!(st.pin_screens().iter().map(|d| d.monitor).collect::<Vec<_>>(), [1, 2]);
            assert_eq!([1, 2].map(|m| st.pins_moved(m, "b", 1, 2).concat()), ["a", "bc"], "it was there already");
            // On its way from one to the other it is shown where it would be.
            st.app_drag = Some(AppDrag { id: "a".into(), from: 1, to: None, order: vec![] });
            assert_eq!(shown(&mut st), ["ab", "bc"]);
            st.app_drag.as_mut().unwrap().to = Some(2);
            assert_eq!(shown(&mut st), ["b", "abc"]);
            st.app_drag = Some(AppDrag { id: "c".into(), from: 2, to: Some(1), order: vec![] });
            assert_eq!(shown(&mut st), ["abc", "b"]);
            st.app_drag = None;
        }
        // Without the main one, the other takes its place. What it had comes back with the screen.
        (st.main, st.bars) = (2, vec![2]);
        assert_eq!(shown(&mut st)[1], "ab");
    }
    #[test]
    fn query_includes_active_ime_preedit() {
        let mut st = State::new(Config::default(), os::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        assert_eq!(st.query(Field::Search), "");
        st.drafts.entry(Field::Search).or_default().set_preedit("zalo", 4);
        assert_eq!(st.query(Field::Search), "zalo");
        assert_eq!(st.draft(Field::Search), "");
        let t = st.drafts.entry(Field::Search).or_default();
        t.commit_preedit("zalo");
        t.insert(" ");
        t.set_preedit("pc", 2);
        assert_eq!(st.query(Field::Search), "zalo pc");
        st.drafts.get_mut(&Field::Search).unwrap().preedit = None;
        assert_eq!(st.query(Field::Search), "zalo ");
    }
    #[test]
    fn click_modifiers_open_new_window_or_run_as_administrator() {
        assert!(matches!(Act::App("a".into()).with_click(Click::Plain), Act::App(id) if id == "a"));
        assert!(matches!(Act::App("a".into()).with_click(Click::NewWindow), Act::NewWindow(id) if id == "a"));
        assert!(matches!(Act::App("a".into()).with_click(Click::Admin), Act::Admin(id) if id == "a"));
        assert!(matches!(Act::One("a".into(), 7).with_click(Click::NewWindow), Act::NewWindow(id) if id == "a"));
        assert!(matches!(Act::One("a".into(), 7).with_click(Click::Admin), Act::Admin(id) if id == "a"));
        assert!(matches!(Act::Launch("a".into()).with_click(Click::Admin), Act::Admin(id) if id == "a"));
        assert!(matches!(Act::NewWindow("a".into()).with_click(Click::Admin), Act::Admin(id) if id == "a"));
        assert!(matches!(Act::StartTile(Tile::App("a".into())).with_click(Click::Admin), Act::Admin(id) if id == "a"));
        assert!(matches!(Act::StartTile(Tile::Folder(3)).with_click(Click::Admin), Act::StartTile(Tile::Folder(3))));
        assert!(matches!(Act::Jump("cmd.exe".into(), "/k".into(), false).with_click(Click::Admin), Act::Jump(exe, args, true) if exe == "cmd.exe" && args == "/k"));
        assert!(matches!(Act::Jump("cmd.exe".into(), "/k".into(), false).with_click(Click::NewWindow), Act::Jump(exe, args, false) if exe == "cmd.exe" && args == "/k"));
        assert!(matches!(Act::Close.with_click(Click::Admin), Act::Close));
    }
}
