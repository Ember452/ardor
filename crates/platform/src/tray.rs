//! Notification-area icons. Programs send them to whatever window is called `Shell_TrayWnd`;
//! this one stands in front of Explorer's, keeps a copy, and passes every message on.
use crate::image::{self, Pixels};
use crate::shared::{Block, Lent};
use crate::util::{hwnd, id, text};
use crate::Post;
use ardor_core::config::tray_key;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, AtomicU64, Ordering::Relaxed};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use windows::core::*;
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::{WM_MOUSEHOVER, WM_MOUSELEAVE};
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Icon {
    pub hwnd: isize,
    pub uid: u32,
    guid: u128,
    /// Window handles, list positions and tooltips can all change during a session.
    pub pin_key: String,
    /// The key it had before it learned its GUID, so pins and hidden marks keep matching.
    legacy_pin_key: Option<String>,
    /// True while the entry comes solely from Explorer's toolbar without a live message.
    seeded: bool,
    pub tip: String,
    pub image: Option<std::sync::Arc<Pixels>>,
    pub hidden: bool,
    callback: u32,
    version: u32,
}

impl Icon {
    /// Icons shown in the background area and the pin chooser. Hiding by the program does not remove a
    /// background app from where users look for it.
    pub fn listed(&self) -> bool {
        !self.of_windows() && self.image.is_some()
    }

    /// Icons that may stand on the pinned bar.
    pub fn available(&self) -> bool {
        !self.hidden && self.listed()
    }

    /// Whether a pin, hidden or order entry names this icon, now or before it knew its GUID.
    pub fn matches_pin(&self, key: &str) -> bool {
        self.pin_key == key || self.legacy_pin_key.as_deref() == Some(key)
    }

    /// Every key this icon answers to.
    pub fn pin_keys(&self) -> impl Iterator<Item = &str> {
        std::iter::once(self.pin_key.as_str()).chain(self.legacy_pin_key.as_deref())
    }

    /// Volume, network, battery, notifications and microphone, which Windows itself puts there.
    pub fn of_windows(&self) -> bool {
        // Windows shell notification-area icons share `-23E3-4229-82C1-E41CB67D5B9C`.
        const TAIL: u128 = 0x9C5B_7DB6_1CE4_C182_4229_23E3;
        self.guid >> 32 == TAIL && matches!(self.guid as u32, 0x7820_AE73..=0x7820_AE76 | 0x7820_AE82)
    }

    fn matches(&self, guid: u128, hwnd: isize, uid: u32) -> bool {
        if guid != 0 {
            self.guid == guid
        } else {
            self.guid == 0 && self.hwnd == hwnd && self.uid == uid
        }
    }
}

fn pin_key(r: &Request, by_guid: bool) -> String {
    if by_guid {
        return format!("guid:{:032x}", r.guid);
    }
    let h = hwnd(r.hwnd);
    if let Some(path) = crate::util::process_path(crate::wins::pid(h)) {
        return tray_key(&format!("app:{}", crate::util::file_stem(&path).to_lowercase()), r.uid);
    }
    // A higher-integrity process may not allow a query for its executable.
    class_pin_key(h, r.uid)
}

fn class_pin_key(h: HWND, uid: u32) -> String {
    let mut name = [0u16; 256];
    let len = unsafe { GetClassNameW(h, &mut name) };
    tray_key(&format!("class:{}", String::from_utf16_lossy(&name[..len.max(0) as usize])), uid)
}

/// Keep the old key beside the new one when an icon learns its GUID, so pins and hidden marks from before still fit.
fn bind_guid(o: &mut Icon, r: &Request, guid: u128) {
    if o.guid == 0 && guid != 0 {
        let new_key = pin_key(r, true);
        if o.pin_key != new_key && o.legacy_pin_key.is_none() && !o.pin_key.is_empty() {
            o.legacy_pin_key = Some(std::mem::replace(&mut o.pin_key, new_key));
        } else {
            o.pin_key = new_key;
        }
        o.guid = guid;
    }
}

/// If another live icon already uses `base`, pick the lowest free slot (`<base>#2`, `<base>#3`, …)
/// so multiple icons from the same program can be pinned, hidden and ordered separately.
fn unique_pin_key(list: &[Icon], base: String) -> String {
    if !list.iter().any(|i| i.pin_key == base) {
        return base;
    }
    (2u32..).map(|n| format!("{base}#{n}")).find(|k| !list.iter().any(|i| i.pin_key == *k)).unwrap()
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Icons(Vec<Icon>),
    /// The small pictures programs put on their taskbar buttons, most often a number.
    Badges(Badges),
    /// How far they are with something, by window.
    Progress(HashMap<isize, Progress>),
    /// An old-style balloon: icon owner, title, text.
    Balloon {
        hwnd: isize,
        title: String,
        body: String,
        /// Unknown when it was there before us.
        icon: Option<Icon>,
    },
}

/// By window.
pub type Badges = HashMap<isize, Arc<Pixels>>;

/// How far a program is, such as with copying files, as it tells its taskbar button.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Progress {
    pub percent: u8,
    pub pace: Pace,
}
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pace {
    Going,
    Paused,
    Failed,
}

/// One request to add, change or remove an icon, as it travels between processes.
#[derive(Clone, Debug, PartialEq)]
struct Request {
    what: u32,
    hwnd: isize,
    uid: u32,
    flags: u32,
    callback: u32,
    hicon: isize,
    tip: String,
    state: u32,
    mask: u32,
    info: String,
    version: u32,
    title: String,
    guid: u128,
}
impl Request {
    /// The GUID, if it says that it names its icon by one.
    fn named(&self) -> u128 {
        if self.flags & NIF_GUID.0 != 0 {
            self.guid
        } else {
            0
        }
    }
    fn has_balloon(&self) -> bool {
        // Some programs probe the tray with text but no icon. A number alone
        // only means something together with the window that owns it.
        self.what <= MODIFY && self.flags & NIF_INFO.0 != 0 && !self.info.is_empty() && (self.hwnd != 0 || self.named() != 0)
    }
}
fn parse(b: &[u8]) -> Option<Request> {
    let u = |at: usize| b.get(at..at + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()));
    let s = |at: usize, n: usize| b.get(at..at + n * 2).map(|x| text(&x.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect::<Vec<_>>())).unwrap_or_default();
    if u(0)? != 0x3475_3423 {
        return None;
    }
    const N: usize = 8;
    Some(Request {
        what: u(4)?,
        // Handles travel as 32 bits and are sign-extended.
        hwnd: u(N + 4)? as i32 as isize,
        uid: u(N + 8)?,
        flags: u(N + 12)?,
        callback: u(N + 16)?,
        hicon: u(N + 20)? as i32 as isize,
        tip: s(N + 24, 128),
        state: u(N + 280).unwrap_or(0),
        mask: u(N + 284).unwrap_or(0),
        info: s(N + 288, 256),
        version: u(N + 800).unwrap_or(0),
        title: s(N + 804, 64),
        guid: b.get(N + 936..N + 952).map_or(0, |x| u128::from_le_bytes(x.try_into().unwrap())),
    })
}

/// An icon and its place on screen.
struct Located {
    hwnd: isize,
    uid: u32,
    guid: u128,
    place: RECT,
}
impl Located {
    fn new(i: &Icon, place: RECT) -> Self {
        Self { hwnd: i.hwnd, uid: i.uid, guid: i.guid, place }
    }
}
/// The one under the pointer, and the one clicked last: its menu stays after the pointer has gone.
static HOVERED: Mutex<Option<Located>> = Mutex::new(None);
static CLICKED: Mutex<Option<Located>> = Mutex::new(None);

/// A program asks where its icon is (`Shell_NotifyIconGetRect`), often to put a menu there. It asks
/// twice, for the corner and for the size. Explorer would name a place on its hidden taskbar.
/// Questions about icons that nobody touches still go to Explorer.
fn whereabouts(b: &[u8], icon: &Located) -> Option<isize> {
    let u = |at: usize| b.get(at..at + 4).map(|x| u32::from_le_bytes(x.try_into().unwrap()));
    if u(0)? != 0x3475_3423 {
        return None;
    }
    let guid = u128::from_le_bytes(b.get(24..40)?.try_into().unwrap());
    let same = if guid != 0 { guid == icon.guid } else { (u(16)? as i32 as isize, u(20)?) == (icon.hwnd, icon.uid) };
    let (x, y) = match u(4)? {
        1 => (icon.place.left, icon.place.top),
        2 => (icon.place.right - icon.place.left, icon.place.bottom - icon.place.top),
        _ => return None,
    };
    same.then_some(((y as i16 as i32) << 16 | x as u16 as i32) as isize)
}

const ADD: u32 = 0;
const MODIFY: u32 = 1;
const DELETE: u32 = 2;
const SETVERSION: u32 = 4;
const MAX_ICONS: usize = 256;

/// Last picture and metadata of icons that were removed, in case the same icon comes back without them (some
/// programs, such as WeChat, delete and re-add their icon around window changes).
#[derive(Default)]
struct RetiredCache {
    entries: Vec<Retired>,
}
struct Retired {
    pin_key: String,
    image: Option<std::sync::Arc<Pixels>>,
    tip: String,
    callback: u32,
    version: u32,
}
const RETIRED_MAX: usize = 64;
impl RetiredCache {
    fn remember(&mut self, icon: &Icon) {
        if icon.image.is_none() && icon.tip.is_empty() && icon.callback == 0 && icon.version == 0 {
            return;
        }
        self.entries.retain(|e| e.pin_key != icon.pin_key);
        if self.entries.len() >= RETIRED_MAX {
            self.entries.remove(0);
        }
        self.entries.push(Retired { pin_key: icon.pin_key.clone(), image: icon.image.clone(), tip: icon.tip.clone(), callback: icon.callback, version: icon.version });
    }

    /// Fill only empty fields; live values always win.
    fn restore(&self, icon: &mut Icon) -> bool {
        let Some(old) = self.entries.iter().rev().find(|e| e.pin_key == icon.pin_key) else { return false };
        let mut changed = false;
        if icon.image.is_none() && old.image.is_some() {
            icon.image = old.image.clone();
            changed = true;
        }
        if icon.tip.is_empty() && !old.tip.is_empty() {
            icon.tip = old.tip.clone();
            changed = true;
        }
        if icon.callback == 0 && old.callback != 0 {
            icon.callback = old.callback;
            changed = true;
        }
        if icon.version == 0 && old.version != 0 {
            icon.version = old.version;
            changed = true;
        }
        changed
    }
}

/// `NIM_SETVERSION` can arrive before `NIM_ADD`. Keep it so the icon still speaks version 4.
#[derive(Default)]
struct PendingVersions {
    entries: Vec<PendingVersion>,
}
struct PendingVersion {
    guid: u128,
    hwnd: isize,
    uid: u32,
    version: u32,
}
const PENDING_VERSIONS_MAX: usize = 64;
impl PendingVersions {
    fn remember(&mut self, r: &Request) {
        let guid = r.named();
        let same = |e: &PendingVersion| if guid != 0 { e.guid == guid } else { e.guid == 0 && e.hwnd == r.hwnd && e.uid == r.uid };
        if let Some(e) = self.entries.iter_mut().find(|e| same(e)) {
            e.version = r.version;
            return;
        }
        if self.entries.len() >= PENDING_VERSIONS_MAX {
            self.entries.remove(0);
        }
        self.entries.push(PendingVersion { guid, hwnd: r.hwnd, uid: r.uid, version: r.version });
    }

    fn take(&mut self, icon: &Icon) -> Option<u32> {
        let at = self.entries.iter().position(|e| if e.guid != 0 { e.guid == icon.guid } else { icon.guid == 0 && e.hwnd == icon.hwnd && e.uid == icon.uid })?;
        Some(self.entries.remove(at).version)
    }
}

#[derive(Default)]
struct IconLedger {
    retired: RetiredCache,
    versions: PendingVersions,
}

/// An icon still without a picture after its request; ask its window outside the host borrow.
#[derive(Debug, Clone, PartialEq, Eq)]
struct FallbackIcon {
    pin_key: String,
    hwnd: isize,
}

#[derive(Debug, Default, PartialEq)]
struct Applied {
    changed: bool,
    fallback: Option<FallbackIcon>,
}

/// Apply a request. Returns whether the list changed, or `None` if there was no such icon.
fn apply(list: &mut Vec<Icon>, r: &Request, image: impl Fn(isize) -> Option<Pixels>, alive: impl Fn(isize) -> bool, ledger: &mut IconLedger, removed: impl FnOnce(Icon)) -> Option<Applied> {
    let guid = r.named();
    let by_guid = guid != 0;
    // A program may have an icon named by GUID and one by number, with the same number in both. Only when a change fits none
    // of them is it for the one whose GUID was left out this time.
    let same = |i: &Icon| guid == 0 && r.what != ADD && (i.hwnd, i.uid) == (r.hwnd, r.uid);
    let seeded_match = || (by_guid && r.hwnd != 0).then(|| list.iter().position(|i| i.seeded && i.guid == 0 && i.hwnd == r.hwnd && i.uid == r.uid)).flatten();
    let at = list.iter().position(|i| i.matches(guid, r.hwnd, r.uid)).or_else(|| list.iter().position(same)).or_else(seeded_match);
    match r.what {
        DELETE => at.map(|i| {
            let old = list.remove(i);
            ledger.retired.remember(&old);
            removed(old);
            Applied { changed: true, fallback: None }
        }),
        SETVERSION => match at {
            Some(i) => {
                let _ = ledger.versions.take(&list[i]);
                let o = &mut list[i];
                if by_guid {
                    bind_guid(o, r, guid);
                }
                if r.hwnd != 0 {
                    (o.hwnd, o.uid) = (r.hwnd, r.uid);
                }
                // Clicks are sent from a copy of the list, which has to learn it too.
                let changed = std::mem::replace(&mut o.version, r.version) != r.version;
                Some(Applied { changed, fallback: None })
            }
            None => {
                ledger.versions.remember(r);
                None
            }
        },
        ADD | MODIFY => {
            if r.what == MODIFY && at.is_none() {
                return None;
            }
            let created = at.is_none();
            let i = match at {
                Some(i) => i,
                None => {
                    // Drop icons whose window is already gone, so an app that crashes and restarts
                    // before the next 2-second sweep keeps its original pin key instead of getting `#2`.
                    list.retain(|i| alive(i.hwnd));
                    if list.len() >= MAX_ICONS {
                        return None;
                    }
                    let key = unique_pin_key(list, pin_key(r, by_guid));
                    list.push(Icon { hwnd: r.hwnd, uid: r.uid, guid, pin_key: key, ..Default::default() });
                    list.len() - 1
                }
            };
            let before = list[i].clone();
            let o = &mut list[i];
            o.seeded = false;
            if by_guid {
                bind_guid(o, r, guid);
            }
            // A program that names its icon by GUID may leave its window out of later requests.
            // Keep the one we know, or the icon is taken for dead and removed.
            if r.hwnd != 0 {
                (o.hwnd, o.uid) = (r.hwnd, r.uid);
            }
            if r.flags & NIF_MESSAGE.0 != 0 {
                o.callback = r.callback;
            }
            if r.flags & NIF_TIP.0 != 0 {
                o.tip = r.tip.clone();
            }
            if r.flags & NIF_ICON.0 != 0 {
                // No picture is one half of blinking. The icon keeps its place until the other half comes.
                if let (0, Some(p)) = (r.hicon, &mut o.image) {
                    std::sync::Arc::make_mut(p).bgra.fill(0);
                } else if r.hicon != 0 {
                    if let Some(p) = image(r.hicon) {
                        if o.image.as_deref() != Some(&p) {
                            o.image = Some(p.into());
                        }
                    }
                }
            }
            if r.flags & NIF_STATE.0 != 0 && r.mask & NIS_HIDDEN.0 != 0 {
                o.hidden = r.state & NIS_HIDDEN.0 != 0;
            }
            ledger.retired.restore(o);
            if o.version == 0 {
                if let Some(v) = ledger.versions.take(o) {
                    o.version = v;
                }
            }
            let fallback = (o.image.is_none() && r.flags & NIF_ICON.0 != 0 && o.hwnd != 0).then(|| FallbackIcon { pin_key: o.pin_key.clone(), hwnd: o.hwnd });
            Some(Applied { changed: before != list[i] || created, fallback })
        }
        _ => Some(Applied::default()),
    }
}

/// A program that was running before us sent its icon to Explorer, and may from then on only change it. Such a change can say
/// all there is to know, and then the icon is taken over.
fn adopt(list: &mut Vec<Icon>, r: &Request, image: impl Fn(isize) -> Option<Pixels>, alive: impl Fn(isize) -> bool, ledger: &mut IconLedger) -> Option<Applied> {
    let all = NIF_MESSAGE.0 | NIF_ICON.0;
    (r.hwnd != 0 && r.flags & all == all).then(|| apply(list, &Request { what: ADD, ..r.clone() }, image, alive, ledger, drop)).flatten()
}

/// On TaskbarCreated some programs (e.g. Proton VPN) delete their icon before adding it
/// again. The delete can come to us and the add go to Explorer's new window.
#[derive(Default)]
struct Restart {
    bar: isize,
    wait: u8,
    removed: Vec<Removed>,
}
struct Removed {
    guid: u128,
    hwnd: isize,
    uid: u32,
    pid: u32,
}
impl Restart {
    fn remember(&mut self, i: &Icon, owner: impl Fn(isize) -> u32) {
        // A delete can precede the first tick of a restart. Ignore ordinary deletes
        // while the taskbar from the last tick is still alive.
        if !i.available() || (self.wait == 0 && owner(self.bar) != 0) {
            return;
        }
        let pid = owner(i.hwnd);
        if pid != 0 && pid != std::process::id() {
            self.removed.push(Removed { guid: i.guid, hwnd: i.hwnd, uid: i.uid, pid });
        }
    }

    /// Once the new taskbar has settled, ask only owners whose icons never came back.
    fn tick(&mut self, bar: isize, in_front: bool, icons: &[Icon], pid: impl Fn(isize) -> u32) -> Vec<isize> {
        if bar != self.bar {
            self.bar = bar;
            self.wait = 2;
            return vec![];
        }
        if self.wait == 0 {
            self.removed.clear();
            return vec![];
        }
        self.wait -= 1;
        if self.wait > 0 {
            return vec![];
        }
        let mut ask = vec![];
        for r in self.removed.drain(..) {
            if bar == 0 || !in_front || icons.iter().any(|i| i.matches(r.guid, r.hwnd, r.uid)) {
                continue;
            }
            if !ask.contains(&r.hwnd) && pid(r.hwnd) == r.pid {
                ask.push(r.hwnd);
            }
        }
        ask
    }
}

/// While Explorer's window is in front, icons go there and never reach us. Afterwards the programs without an
/// icon here are asked again. Only live icons with a picture count as present: blank placeholders and icons
/// seeded from Explorer (which lack version/GUID metadata) must not silence the ask.
fn without_icon(windows: impl IntoIterator<Item = isize>, icons: &[Icon], who: impl Fn(isize) -> (u32, isize)) -> Vec<isize> {
    let known: Vec<_> = icons.iter().filter(|i| i.listed() && !i.seeded).map(|i| who(i.hwnd)).chain([(std::process::id(), 0)]).collect();
    windows.into_iter().filter(|w| !known.contains(&who(*w))).collect()
}
/// Who answers for the icon of a window: its program. Only the windows of Explorer know nothing of each other, such as those
/// for Bluetooth and the volume, so there each answers for itself.
fn who(explorer: u32, pid: impl Fn(isize) -> u32) -> impl Fn(isize) -> (u32, isize) {
    move |w| match pid(w) {
        p if p == explorer => (p, w),
        p => (p, 0),
    }
}

/// After taking the taskbar back from Explorer, ask the missing owners and refresh the known callbacks once.
fn reask_after_raise(pending: Vec<isize>, missing: impl IntoIterator<Item = isize>, known: impl IntoIterator<Item = isize>, ours: u32, explorer: u32, pid: impl Fn(isize) -> u32) -> Vec<isize> {
    let mut out = pending;
    let mut push = |w: isize| {
        if !out.contains(&w) {
            out.push(w);
        }
    };
    for w in missing {
        push(w);
    }
    for w in known {
        let p = pid(w);
        if p != 0 && p != ours && p != explorer {
            push(w);
        }
    }
    out
}

/// How often each window was asked for its icon. Most programs never had one, so there has to be an end to it. What is new
/// since is asked like any other.
#[derive(Default)]
struct Asked {
    blind: HashMap<isize, u8>,
    /// Last time a window confirmed by Explorer (`NIM_MODIFY`) was asked again, regardless of blind tries.
    confirmed: HashMap<isize, Instant>,
}
const TRIES: u8 = 8;
const CONFIRMED_COOLDOWN: Duration = Duration::from_secs(2);
impl Asked {
    /// May this one be asked once more?
    fn again(&mut self, w: isize) -> bool {
        let n = self.blind.entry(w).or_default();
        let more = *n < TRIES;
        *n += more as u8;
        more
    }
    /// Explorer just confirmed `w` owns a real icon we missed. Bypass the blind cap (rate-limited so
    /// animated icons are not spammed).
    fn confirmed_missing(&mut self, w: isize, now: Instant) -> bool {
        if self.confirmed.get(&w).is_some_and(|t| now.duration_since(*t) < CONFIRMED_COOLDOWN) {
            return false;
        }
        self.confirmed.insert(w, now);
        true
    }
    /// `windows` are all there are; the others are forgotten.
    fn missing(&mut self, windows: Vec<isize>, icons: &[Icon], who: impl Fn(isize) -> (u32, isize)) -> Vec<isize> {
        let there: HashSet<isize> = windows.iter().copied().collect();
        self.blind.retain(|w, _| there.contains(w));
        self.confirmed.retain(|w, _| there.contains(w));
        without_icon(windows, icons, who).into_iter().filter(|w| self.again(*w)).collect()
    }
}

/// Keep the badge of a window, or take it away. Says whether anything changed.
fn put_badge(all: &mut Badges, window: isize, image: Option<Pixels>) -> bool {
    match image {
        Some(p) if all.get(&window).is_some_and(|old| **old == p) => false,
        Some(p) => {
            all.insert(window, p.into());
            true
        }
        None => all.remove(&window).is_some(),
    }
}

/// Keep what a window says about its progress. Says whether anything changed that can be seen.
fn put_progress(all: &mut HashMap<isize, Progress>, window: isize, m: u32, l: isize) -> bool {
    let was = all.get(&window).copied();
    let now = match (m, TBPFLAG(l as i32)) {
        // A number alone starts it, too.
        (DONE, _) => Some(Progress { percent: (l.clamp(0, WHOLE) * 100 / WHOLE) as u8, pace: was.map_or(Pace::Going, |p| p.pace) }),
        (_, TBPF_NORMAL) => Some(Progress { percent: was.map_or(0, |p| p.percent), pace: Pace::Going }),
        (_, TBPF_PAUSED) => Some(Progress { percent: was.map_or(100, |p| p.percent), pace: Pace::Paused }),
        (_, TBPF_ERROR) => Some(Progress { percent: was.map_or(100, |p| p.percent), pace: Pace::Failed }),
        // Finished, or at work without knowing for how long.
        _ => None,
    };
    match now {
        Some(p) => all.insert(window, p),
        None => all.remove(&window),
    };
    was != now
}

const SEED_COOLDOWN: Duration = Duration::from_millis(1500);
const WM_APP_SEEDED: u32 = WM_APP + 1;

#[derive(Default)]
struct SeedGate {
    last_bar: isize,
    last_scan: Option<Instant>,
    pending: bool,
}

impl SeedGate {
    fn bar_changed(&self, bar: isize) -> bool {
        bar != 0 && bar != self.last_bar
    }

    /// True when a scan may start now. Otherwise the request is remembered and coalesced into one trailing
    /// scan, so a recovery request inside the cooldown is never silently lost.
    fn request(&mut self, now: Instant, bar: isize, force: bool) -> bool {
        let cooled = self.last_scan.is_none_or(|t| now.saturating_duration_since(t) >= SEED_COOLDOWN);
        if force || self.bar_changed(bar) || cooled {
            if bar != 0 {
                self.last_bar = bar;
            }
            self.last_scan = Some(now);
            self.pending = false;
            true
        } else {
            self.pending = true;
            false
        }
    }

    /// True once when a pending trailing scan has cooled down.
    fn take_due(&mut self, now: Instant) -> bool {
        if !self.pending {
            return false;
        }
        if self.last_scan.is_some_and(|t| now.saturating_duration_since(t) < SEED_COOLDOWN) {
            return false;
        }
        self.pending = false;
        self.last_scan = Some(now);
        true
    }
}

struct SeedJob {
    generation: u64,
    target: isize,
}

static SEED_GEN: AtomicU64 = AtomicU64::new(0);
static SEEDED: Mutex<Option<(u64, Vec<Icon>)>> = Mutex::new(None);

struct Host {
    icons: Vec<Icon>,
    ledger: IconLedger,
    badges: Badges,
    progress: HashMap<isize, Progress>,
    post: Post<Event>,
    restart: Restart,
    asked: Asked,
    seed_gate: SeedGate,
    seed_tx: Sender<SeedJob>,
    /// How many of `CALLS` are over.
    calls: usize,
}
impl Host {
    /// The windows to be asked for their icon once more.
    fn missing(&mut self) -> Vec<isize> {
        let explorer = explorer().map_or(0, crate::wins::pid);
        self.asked.missing(owners(), &self.icons, who(explorer, window_pid))
    }

    fn dispatch_seed(&mut self, target: HWND) {
        let generation = SEED_GEN.fetch_add(1, Relaxed) + 1;
        let _ = self.seed_tx.send(SeedJob { generation, target: id(target) });
    }

    fn request_seed(&mut self, target: HWND, bar: isize, force: bool) {
        if self.seed_gate.request(Instant::now(), bar, force) {
            self.dispatch_seed(target);
        }
    }

    fn seed_bar_changed(&self, bar: isize) -> bool {
        self.seed_gate.bar_changed(bar)
    }

    fn seed_tick(&mut self, target: HWND) {
        if self.seed_gate.take_due(Instant::now()) {
            self.dispatch_seed(target);
        }
    }
}
thread_local!(static HOST: RefCell<Option<Host>> = const { RefCell::new(None) });
static WINDOW: AtomicIsize = AtomicIsize::new(0);

fn explorer() -> Option<HWND> {
    crate::taskbar::explorer_bars().into_iter().next()
}
/// Explorer sends this to whichever window is called `Shell_TrayWnd` while it starts its taskbar.
/// Forwarded with `SendMessage`, Explorer runs the startup inside our synchronous send and
/// aborts; posted, Explorer handles it in its own loop, as it expects.
const START_TASKBAR: u32 = 0x574;
fn forward(m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let Some(h) = explorer() else { return LRESULT(0) };
    if m == START_TASKBAR {
        let _ = unsafe { PostMessageW(Some(h), m, w, l) };
        return LRESULT(0);
    }
    pass(h, m, w, l)
}
fn pass(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    let mut out = 0usize;
    unsafe {
        SendMessageTimeoutW(h, m, w, l, SMTO_ABORTIFHUNG | SMTO_NOTIMEOUTIFNOTHUNG, 1500, Some(&mut out));
    }
    LRESULT(out as isize)
}

#[repr(C)]
#[derive(Clone, Copy)]
struct AppBarDataV2 {
    size: u32,
    hwnd: u32,
    callback: u32,
    edge: u32,
    rect: RECT,
    param: i64,
}

impl AppBarDataV2 {
    /// Only if it says itself that it is one.
    fn from(b: &[u8]) -> Option<Self> {
        let whole = b.len() == size_of::<Self>();
        whole.then(|| unsafe { std::ptr::read_unaligned(b.as_ptr() as *const Self) }).filter(|d| d.size as usize == size_of::<Self>())
    }
    fn bytes(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self as *const _ as *const u8, size_of::<Self>()) }
    }
}
#[repr(C)]
#[derive(Clone, Copy)]
struct AppBarMsg {
    data: AppBarDataV2,
    message: u32,
    _pad0: u32,
    shared: i64,
    source_pid: u32,
    _pad1: u32,
}

/// Explorer's taskbar is set to hide itself while ours is there, but it never comes back at the edge. Told that it waits
/// there, Windows Terminal leaves a gap for it when maximised, and so does Chromium, which asks for the state as well.
unsafe fn answer_appbar(w: WPARAM, c: &COPYDATASTRUCT) -> LRESULT {
    let Some(bar) = explorer() else { return LRESULT(0) };
    let answer = unsafe { forward_appbar(bar, w, c) };
    if answer.0 == 0 || !crate::taskbar::hidden() {
        return answer;
    }
    match unsafe { appbar(c) } {
        Some(msg) => told(&msg, answer, crate::taskbar::explorer_bars),
        None => answer,
    }
}
/// The answer of Explorer without its hidden taskbar. Bars of other programs that hide are a different matter.
fn told(msg: &AppBarMsg, answer: LRESULT, bars: impl Fn() -> Vec<HWND>) -> LRESULT {
    match msg.message {
        ABM_GETAUTOHIDEBAR | ABM_GETAUTOHIDEBAREX if names(answer, &bars()) => LRESULT(0),
        ABM_GETSTATE if msg.data.param != crate::taskbar::OURSELVES as i64 => LRESULT(answer.0 & !(ABS_AUTOHIDE as isize)),
        _ => answer,
    }
}
/// Is a window among these? Only the lower half of a handle counts, and an answer may bring no more along.
fn names(answer: LRESULT, bars: &[HWND]) -> bool {
    bars.iter().any(|b| id(*b) as u32 == answer.0 as u32)
}
unsafe fn appbar(c: &COPYDATASTRUCT) -> Option<AppBarMsg> {
    (!c.lpData.is_null() && c.cbData as usize == size_of::<AppBarMsg>()).then(|| unsafe { std::ptr::read_unaligned(c.lpData as *const AppBarMsg) })
}

/// `SHAppBarMessage` shares its `APPBARDATA` with the process of the first taskbar, which is ours. So it is shared again with
/// Explorer, and Explorer's answer goes back to who asked (`ABM_QUERYPOS`, `ABM_SETPOS` and `ABM_GETTASKBARPOS`).
unsafe fn forward_appbar(bar: HWND, w: WPARAM, c: &COPYDATASTRUCT) -> LRESULT {
    let raw = || pass(bar, WM_COPYDATA, w, LPARAM(c as *const _ as isize));
    let Some(msg) = (unsafe { appbar(c) }).filter(|m| m.shared != 0) else { return raw() };
    // Windows always names the process of the taskbar it asks. Nobody but us can be meant here, and with another name Explorer
    // could follow a wrong number.
    if msg.source_pid != std::process::id() {
        return LRESULT(0);
    }
    let Some(block) = Block::open(msg.shared as isize) else { return raw() };
    let Some(mut data) = block.read(size_of::<AppBarDataV2>()).and_then(|b| AppBarDataV2::from(&b)) else { return raw() };
    let Some(answer) = ask_explorer(bar, w, msg, &mut data) else { return raw() };
    block.write(data.bytes());
    answer
}
/// Ask with data that is shared with Explorer, and take over what Explorer makes of it. `None` if it cannot be shared.
fn ask_explorer(bar: HWND, w: WPARAM, msg: AppBarMsg, data: &mut AppBarDataV2) -> Option<LRESULT> {
    let pid = crate::wins::pid(bar);
    let lent = Lent::new(data.bytes(), pid)?;
    let mut msg = AppBarMsg { shared: lent.number() as i64, source_pid: pid, ..msg };
    let c = COPYDATASTRUCT { dwData: 0, cbData: size_of::<AppBarMsg>() as u32, lpData: &mut msg as *mut _ as *mut c_void };
    let answer = pass(bar, WM_COPYDATA, w, LPARAM(&c as *const _ as isize));
    if let Some(d) = lent.read(size_of::<AppBarDataV2>()).and_then(|b| AppBarDataV2::from(&b)) {
        *data = d;
    }
    Some(answer)
}
/// `SHAppBarMessage(ABM_SETPOS)` for a bar of ours. That would come by our own taskbar with an address in our memory, and
/// there is no telling it from one that another program made up. Says whether Explorer was asked.
pub(crate) fn set_appbar(d: &APPBARDATA) -> bool {
    explorer().is_some_and(|bar| set_appbar_at(bar, d))
}
fn set_appbar_at(bar: HWND, d: &APPBARDATA) -> bool {
    let mut data = AppBarDataV2 { size: size_of::<AppBarDataV2>() as u32, hwnd: id(d.hWnd) as u32, callback: d.uCallbackMessage, edge: d.uEdge, rect: d.rc, param: d.lParam.0 as i64 };
    let msg = AppBarMsg { data, message: ABM_SETPOS, _pad0: 0, shared: 0, source_pid: 0, _pad1: 0 };
    ask_explorer(bar, WPARAM(d.hWnd.0 as usize), msg, &mut data).is_some()
}

/// Programs look on the first taskbar for the window that keeps the list of tasks. Without it `ITaskbarList` refuses to
/// work at all, which some programs do not survive.
const TASKS: PCWSTR = w!("TaskbandHWND");
/// Where the one of Explorer is noted on its taskbar while ours takes its place.
const REAL: PCWSTR = w!("Ardor.Tasks");
/// The class of ours, and the window itself.
const OURS: &str = "ArdorTasks";
static LIST: AtomicIsize = AtomicIsize::new(0);
/// `ITaskbarList3::SetOverlayIcon`: a window and its icon. Like the icons themselves, not documented.
const OVERLAY: u32 = WM_USER + 79;
/// How far it is, out of `WHOLE`, and how it is going (`SetProgressValue`, `SetProgressState`).
const DONE: u32 = WM_USER + 64;
const PACE: u32 = WM_USER + 65;
const WHOLE: isize = 65534;

/// A list of tasks that is there and not ours, nor that of a copy before.
unsafe fn foreign(h: HANDLE) -> Option<HWND> {
    let h = HWND(h.0);
    (unsafe { IsWindow(Some(h)) }.as_bool() && crate::wins::class(h) != OURS).then_some(h)
}
unsafe fn noted(bar: HWND) -> Option<HWND> {
    unsafe { foreign(GetPropW(bar, REAL)) }
}
/// Explorer's own list of tasks. It has a new one whenever it starts again.
fn real_tasks() -> Option<HWND> {
    thread_local!(static KNOWN: Cell<isize> = const { Cell::new(0) });
    let known = hwnd(KNOWN.get());
    unsafe {
        if IsWindow(Some(known)).as_bool() {
            return Some(known);
        }
        let bar = explorer()?;
        let real = noted(bar).or_else(|| foreign(GetPropW(bar, TASKS)))?;
        KNOWN.set(id(real));
        Some(real)
    }
}
/// Explorer can lift its taskbar to where no other program may follow, and then it is the first one that programs find.
/// So it names our list of tasks as well. What it had is noted beside it, for whoever has to put it back.
unsafe fn stand_in(ours: isize) {
    unsafe {
        let Some(bar) = explorer().filter(|_| ours != 0) else { return };
        let now = GetPropW(bar, TASKS);
        if now.0 as isize == ours {
            return;
        }
        if let Some(real) = foreign(now) {
            let _ = SetPropW(bar, REAL, Some(HANDLE(real.0)));
        }
        if noted(bar).is_some() {
            let _ = SetPropW(bar, TASKS, Some(HANDLE(ours as _)));
        }
    }
}
/// Give Explorer its own list of tasks back. Safe to call at any time, from any process.
pub fn return_tasks() {
    unsafe {
        let Some(bar) = explorer() else { return };
        if let Some(real) = noted(bar).filter(|_| foreign(GetPropW(bar, TASKS)).is_none()) {
            let _ = SetPropW(bar, TASKS, Some(HANDLE(real.0)));
        }
        let _ = RemovePropW(bar, REAL);
    }
}

/// Stands in for Explorer's list of tasks: looks at the badges and passes everything on, so Explorer has them too.
unsafe extern "system" fn tasks_proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if m < WM_USER {
        return unsafe { DefWindowProcW(h, m, w, l) };
    }
    if let DONE | PACE = m {
        let news = HOST.with_borrow_mut(|host| {
            let host = host.as_mut()?;
            put_progress(&mut host.progress, w.0 as isize, m, l.0).then(|| (host.post.clone(), host.progress.clone()))
        });
        if let Some((post, all)) = news {
            post(Event::Progress(all));
        }
    }
    if m == OVERLAY {
        // The icon belongs to the program and may be gone once it has its answer.
        let image = if l.0 != 0 { image::from_hicon(HICON(l.0 as _)) } else { None };
        badges(|all| put_badge(all, w.0 as isize, image));
    }
    real_tasks().map_or(LRESULT(0), |real| pass(real, m, w, l))
}
/// Change them, and tell if anything did.
fn badges(change: impl FnOnce(&mut Badges) -> bool) {
    let news = HOST.with_borrow_mut(|host| {
        let host = host.as_mut()?;
        change(&mut host.badges).then(|| (host.post.clone(), host.badges.clone()))
    });
    if let Some((post, all)) = news {
        post(Event::Badges(all));
    }
}
const RAISE: usize = 1;
const CALL: usize = 2;
/// Not every program hears the first call, above all while Windows is still starting. Seconds between the ones after it.
const CALLS: [u32; 3] = [3, 12, 40];
/// Somebody looks at the icons, and one may be missing.
const LOOK: usize = 3;

/// Windows that may have an icon. Many programs keep it in one that only takes messages, which no broadcast reaches.
fn owners() -> Vec<isize> {
    let mut all = crate::wins::all();
    let mut last = None;
    while let Ok(h) = unsafe { FindWindowExW(Some(HWND_MESSAGE), last, None, None) } {
        all.push(h);
        last = Some(h);
        // The order can change while we walk through it.
        if all.len() > 20_000 {
            break;
        }
    }
    all.into_iter().map(id).collect()
}
/// Ask programs to add their icon again. Posted, so one that hangs cannot hold us up.
fn call(owners: Vec<isize>) {
    let created = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) };
    for w in owners {
        let _ = unsafe { PostMessageW(Some(hwnd(w)), created, WPARAM(0), LPARAM(0)) };
    }
}

/// Seed icons that already live in Explorer's notification-area toolbars (main + overflow), so programs that
/// never answer `TaskbarCreated` or only send `NIM_MODIFY` still appear.
#[cfg(target_pointer_width = "64")]
#[repr(C)]
#[derive(Clone, Copy)]
struct TbButton64 {
    _i_bitmap: i32,
    id_command: i32,
    fs_state: u8,
    _fs_style: u8,
    _reserved: [u8; 6],
    dw_data: usize,
    i_string: isize,
}

#[cfg(target_pointer_width = "64")]
#[repr(C)]
#[derive(Clone, Copy)]
struct ExplorerTrayData {
    hwnd: usize,
    uid: u32,
    callback: u32,
    _reserved0: u32,
    _reserved1: u32,
    hicon: usize,
}

#[cfg(target_pointer_width = "64")]
const TB_GETBUTTON_MSG: u32 = 0x0417;
#[cfg(target_pointer_width = "64")]
const TB_BUTTONCOUNT_MSG: u32 = 0x0418;
#[cfg(target_pointer_width = "64")]
const TB_GETBUTTONTEXTW_MSG: u32 = 0x044B;

/// Only Explorer's own process in this session is read: a stand-in of another process or session is refused.
#[cfg(target_pointer_width = "64")]
fn is_our_explorer(pid: u32) -> bool {
    use windows::Win32::System::RemoteDesktop::ProcessIdToSessionId;
    use windows::Win32::System::Threading::GetCurrentProcessId;
    let ours_pid = unsafe { GetCurrentProcessId() };
    if pid == 0 || pid == ours_pid {
        return false;
    }
    let (mut ours, mut theirs) = (0u32, 0u32);
    unsafe {
        let _ = ProcessIdToSessionId(ours_pid, &mut ours);
        let _ = ProcessIdToSessionId(pid, &mut theirs);
    }
    if ours == 0 || ours != theirs {
        return false;
    }
    // Same account: a process of another user in this session must not be read.
    let same_user = crate::util::process_sid(pid).zip(crate::util::own_sid()).is_some_and(|(a, b)| a.eq_ignore_ascii_case(&b));
    if !same_user {
        return false;
    }
    // And only the Explorer that comes with Windows, not one started from somewhere else.
    crate::util::process_path(pid).is_some_and(|p| p.to_lowercase() == crate::util::explorer().to_lowercase())
}

#[cfg(target_pointer_width = "64")]
fn read_explorer_toolbar(tb: HWND, exe_cache: &mut HashMap<u32, Option<String>>) -> Vec<Icon> {
    use windows::Win32::System::Diagnostics::Debug::ReadProcessMemory;
    use windows::Win32::System::Memory::{VirtualAllocEx, VirtualFreeEx, MEM_COMMIT, MEM_RELEASE, MEM_RESERVE, PAGE_READWRITE};
    use windows::Win32::System::Threading::{OpenProcess, PROCESS_VM_OPERATION, PROCESS_VM_READ};

    const TEXT_OFFSET: usize = 64;
    const TEXT_MAX_CHARS: usize = 512;

    let mut out = vec![];
    unsafe {
        let mut pid = 0u32;
        GetWindowThreadProcessId(tb, Some(&mut pid));
        if !is_our_explorer(pid) {
            return out;
        }
        let mut count_raw = 0usize;
        if SendMessageTimeoutW(tb, TB_BUTTONCOUNT_MSG, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 1000, Some(&mut count_raw)).0 == 0 {
            return out;
        }
        let count = count_raw.min(256);
        if count == 0 {
            return out;
        }
        let Ok(proc_h) = OpenProcess(PROCESS_VM_READ | PROCESS_VM_OPERATION, false, pid) else {
            return out;
        };
        let remote = VirtualAllocEx(proc_h, None, 4096, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
        if remote.is_null() {
            let _ = CloseHandle(proc_h);
            return out;
        }
        let remote_text = (remote as *mut u8).add(TEXT_OFFSET) as *mut c_void;
        let mut buf = [0u16; TEXT_MAX_CHARS];

        for idx in 0..count {
            let mut res = 0usize;
            if SendMessageTimeoutW(tb, TB_GETBUTTON_MSG, WPARAM(idx), LPARAM(remote as isize), SMTO_ABORTIFHUNG, 500, Some(&mut res)).0 == 0 || res == 0 {
                continue;
            }
            let mut btn = std::mem::MaybeUninit::<TbButton64>::zeroed();
            let mut read = 0usize;
            if ReadProcessMemory(proc_h, remote, btn.as_mut_ptr() as *mut c_void, size_of::<TbButton64>(), Some(&mut read)).is_err() || read < size_of::<TbButton64>() {
                continue;
            }
            let btn = btn.assume_init();
            if btn.dw_data == 0 {
                continue;
            }
            let mut td = std::mem::MaybeUninit::<ExplorerTrayData>::zeroed();
            if ReadProcessMemory(proc_h, btn.dw_data as *const c_void, td.as_mut_ptr() as *mut c_void, size_of::<ExplorerTrayData>(), Some(&mut read)).is_err() || read < size_of::<ExplorerTrayData>()
            {
                continue;
            }
            let td = td.assume_init();
            if td.hwnd == 0 {
                continue;
            }
            let owner = hwnd(td.hwnd as isize);
            if !IsWindow(Some(owner)).as_bool() {
                continue;
            }
            let owner_pid = window_pid(td.hwnd as isize);
            if owner_pid == 0 || owner_pid == pid || owner_pid == std::process::id() {
                // Skip dead owners, Explorer's own system icons (volume/network/battery), and ourselves.
                continue;
            }
            let mut tip = String::new();
            let mut tlen_raw = 0usize;
            if SendMessageTimeoutW(tb, TB_GETBUTTONTEXTW_MSG, WPARAM(btn.id_command as usize), LPARAM(remote_text as isize), SMTO_ABORTIFHUNG, 250, Some(&mut tlen_raw)).0 != 0 {
                let tlen = tlen_raw as isize;
                if tlen > 0 {
                    let chars = (tlen as usize).min(TEXT_MAX_CHARS);
                    buf[..chars].fill(0);
                    if ReadProcessMemory(proc_h, remote_text, buf.as_mut_ptr() as *mut c_void, chars * 2, Some(&mut read)).is_ok() && read >= 2 {
                        tip = text(&buf[..(read / 2).min(chars)]);
                    }
                }
            }
            if tip.is_empty() && btn.i_string > 0x10000 {
                // Explorer stores notification tooltips as remote UTF-16 pointers in iString.
                for chars in [256usize, 64] {
                    buf[..chars].fill(0);
                    if ReadProcessMemory(proc_h, btn.i_string as *const c_void, buf.as_mut_ptr() as *mut c_void, chars * 2, Some(&mut read)).is_ok() && read >= 2 {
                        tip = text(&buf[..(read / 2).min(chars)]);
                        break;
                    }
                }
            }
            let img = if td.hicon != 0 { image::from_hicon(HICON(td.hicon as _)).map(std::sync::Arc::new) } else { None };
            let exe = exe_cache.entry(owner_pid).or_insert_with(|| crate::util::process_path(owner_pid));
            let pk = match exe.as_deref() {
                Some(path) => tray_key(&format!("app:{}", crate::util::file_stem(path).to_lowercase()), td.uid),
                None => class_pin_key(owner, td.uid),
            };
            // `TBSTATE_HIDDEN` on Explorer's toolbar only marks overflow layout, never `NIS_HIDDEN`.
            out.push(Icon { hwnd: td.hwnd as isize, uid: td.uid, guid: 0, pin_key: pk, legacy_pin_key: None, seeded: true, tip, image: img, hidden: false, callback: td.callback, version: 0 });
        }

        let _ = VirtualFreeEx(proc_h, remote, 0, MEM_RELEASE);
        let _ = CloseHandle(proc_h);
    }
    out
}

#[cfg(not(target_pointer_width = "64"))]
fn read_explorer_toolbar(_tb: HWND, _exe_cache: &mut HashMap<u32, Option<String>>) -> Vec<Icon> {
    vec![]
}

fn dedup_seeded(out: &mut Vec<Icon>, icon: Icon) {
    if let Some(existing) = out.iter_mut().find(|e| e.hwnd == icon.hwnd && e.uid == icon.uid) {
        if existing.image.is_none() && icon.image.is_some() {
            existing.image = icon.image;
        }
        if existing.tip.is_empty() && !icon.tip.is_empty() {
            existing.tip = icon.tip;
        }
        if existing.callback == 0 && icon.callback != 0 {
            existing.callback = icon.callback;
        }
    } else {
        out.push(icon);
    }
}

fn read_explorer_icons() -> Vec<Icon> {
    let mut out = vec![];
    let mut toolbars = vec![];
    let mut exe_cache = HashMap::new();
    unsafe {
        if let Some(ex) = explorer() {
            if let Ok(notify) = FindWindowExW(Some(ex), None, w!("TrayNotifyWnd"), None) {
                if let Ok(pager) = FindWindowExW(Some(notify), None, w!("SysPager"), None) {
                    if let Ok(tb) = FindWindowExW(Some(pager), None, w!("ToolbarWindow32"), None) {
                        toolbars.push(tb);
                    }
                }
            }
        }
        if let Ok(ov) = FindWindowW(w!("NotifyIconOverflowWindow"), None) {
            if let Ok(tb) = FindWindowExW(Some(ov), None, w!("ToolbarWindow32"), None) {
                toolbars.push(tb);
            }
        }
    }
    for tb in toolbars {
        for icon in read_explorer_toolbar(tb, &mut exe_cache) {
            dedup_seeded(&mut out, icon);
        }
    }
    out
}

fn merge_seeded(list: &mut Vec<Icon>, seeded: Vec<Icon>) -> bool {
    let mut changed = false;
    for mut icon in seeded {
        if let Some(existing) = list.iter_mut().find(|e| e.hwnd == icon.hwnd && e.uid == icon.uid) {
            if existing.image.is_none() && icon.image.is_some() {
                existing.image = icon.image.clone();
                changed = true;
            }
            if existing.tip.is_empty() && !icon.tip.is_empty() {
                existing.tip = icon.tip.clone();
                changed = true;
            }
            if existing.callback == 0 && icon.callback != 0 {
                existing.callback = icon.callback;
                changed = true;
            }
            if existing.seeded {
                if icon.image.is_some() && existing.image.as_deref() != icon.image.as_deref() {
                    existing.image = icon.image;
                    changed = true;
                }
                if !icon.tip.is_empty() && existing.tip != icon.tip {
                    existing.tip = icon.tip;
                    changed = true;
                }
            }
        } else if list.len() < MAX_ICONS {
            icon.pin_key = unique_pin_key(list, icon.pin_key);
            list.push(icon);
            changed = true;
        }
    }
    changed
}

unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match m {
            WM_COPYDATA => {
                if l.0 == 0 {
                    return LRESULT(0);
                }
                let c = &*(l.0 as *const COPYDATASTRUCT);
                if c.dwData == 3 && !c.lpData.is_null() {
                    let bytes = std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize);
                    let look = |i: &Mutex<Option<Located>>| i.lock().unwrap().as_ref().and_then(|i| whereabouts(bytes, i));
                    if let Some(at) = look(&HOVERED).or_else(|| look(&CLICKED)) {
                        return LRESULT(at);
                    }
                }
                let through = if c.dwData == 0 { answer_appbar(w, c) } else { forward(m, w, l) };
                if c.dwData != 1 || c.lpData.is_null() {
                    return through;
                }
                let bytes = std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize);
                let Some(r) = parse(bytes) else { return through };
                let mut ok = through;
                let mut events = vec![];
                let mut ask = vec![];
                let mut fallback = None;
                HOST.with_borrow_mut(|host| {
                    let Some(host) = host else { return };
                    let image = |i| image::from_hicon(HICON(i as _));
                    let result = {
                        let Host { icons, ledger, restart, .. } = &mut *host;
                        apply(icons, &r, image, crate::wins::exists, ledger, |i| restart.remember(&i, window_pid))
                    };
                    match result {
                        Some(a) => {
                            ok = LRESULT(1);
                            fallback = a.fallback;
                            if a.changed {
                                events.push((host.post.clone(), Event::Icons(host.icons.clone())));
                            }
                        }
                        None => {
                            // A change for an icon we do not know may be one that was there before us.
                            if matches!(r.what, MODIFY | DELETE | SETVERSION) {
                                host.request_seed(h, 0, false);
                            }
                            // Explorer knows this icon, so it is a real one that we missed. Its program hears that there is none, and
                            // may add it in the proper way, with all we cannot learn from a change.
                            if r.what == MODIFY && through.0 != 0 {
                                ok = LRESULT(0);
                                let adopted = {
                                    let Host { icons, ledger, .. } = &mut *host;
                                    adopt(icons, &r, image, crate::wins::exists, ledger)
                                };
                                if let Some(a) = adopted {
                                    fallback = a.fallback;
                                    if a.changed {
                                        events.push((host.post.clone(), Event::Icons(host.icons.clone())));
                                    }
                                }
                                if r.hwnd != 0 && host.asked.confirmed_missing(r.hwnd, Instant::now()) {
                                    ask.push(r.hwnd);
                                }
                            }
                        }
                    }
                    if r.has_balloon() {
                        let icon = host.icons.iter().find(|i| i.matches(r.named(), r.hwnd, r.uid)).cloned();
                        // Without a window, it is the one that came with the icon.
                        let hwnd = if r.hwnd != 0 { r.hwnd } else { icon.as_ref().map_or(0, |i| i.hwnd) };
                        events.push((host.post.clone(), Event::Balloon { hwnd, title: r.title.clone(), body: r.info.clone(), icon }));
                    }
                });
                // Ask the window only outside the borrow: SendMessageTimeout can deliver messages here.
                if let Some(fb) = fallback {
                    if let Some(p) = crate::wins::icon(fb.hwnd) {
                        let found = HOST.with_borrow_mut(|host| {
                            let host = host.as_mut()?;
                            let icon = host.icons.iter_mut().find(|i| i.pin_key == fb.pin_key && i.image.is_none())?;
                            icon.image = Some(p.into());
                            Some((host.post.clone(), host.icons.clone()))
                        });
                        if let Some((p, icons)) = found {
                            p(Event::Icons(icons));
                        }
                    }
                }
                for (p, e) in events {
                    p(e);
                }
                call(ask);
                ok
            }
            WM_APP_SEEDED => {
                let Some((generation, seeded)) = SEEDED.lock().unwrap().take() else { return LRESULT(0) };
                if generation != SEED_GEN.load(Relaxed) {
                    return LRESULT(0);
                }
                let ev = HOST.with_borrow_mut(|host| {
                    let host = host.as_mut()?;
                    merge_seeded(&mut host.icons, seeded).then(|| (host.post.clone(), host.icons.clone()))
                });
                if let Some((p, i)) = ev {
                    p(Event::Icons(i));
                }
                LRESULT(0)
            }
            WM_TIMER if w.0 == CALL => {
                let ask = HOST.with_borrow_mut(|host| {
                    let host = host.as_mut()?;
                    host.calls += 1;
                    let _ = match CALLS.get(host.calls) {
                        Some(s) => SetTimer(Some(h), CALL, s * 1000, None) != 0,
                        None => KillTimer(Some(h), CALL).is_ok(),
                    };
                    Some(host.missing())
                });
                call(ask.unwrap_or_default());
                LRESULT(0)
            }
            WM_TIMER if w.0 == LOOK => {
                let bar = explorer().map_or(0, id);
                let ask = HOST.with_borrow_mut(|host| {
                    let host = host.as_mut()?;
                    host.request_seed(h, bar, false);
                    Some(host.missing())
                });
                call(ask.unwrap_or_default());
                LRESULT(0)
            }
            WM_TIMER => {
                let bar = explorer().map_or(0, id);
                // A new Explorer has a new list.
                stand_in(LIST.load(Relaxed));
                badges(|all| {
                    let n = all.len();
                    all.retain(|w, _| crate::wins::exists(*w));
                    n != all.len()
                });
                HOST.with_borrow_mut(|host| host.iter_mut().for_each(|host| host.progress.retain(|w, _| crate::wins::exists(*w))));
                // Explorer raises its own window now and then; whoever is in front gets the icons.
                let mut first = FindWindowW(w!("Shell_TrayWnd"), None).ok();
                let mut back = false;
                if first.is_some_and(|f| f != h) {
                    let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                    first = FindWindowW(w!("Shell_TrayWnd"), None).ok();
                    back = first == Some(h);
                }
                let mut ask = vec![];
                let dead = HOST.with_borrow_mut(|host| {
                    let host = host.as_mut()?;
                    let n = host.icons.len();
                    host.icons.retain(|i| IsWindow(Some(hwnd(i.hwnd))).as_bool());
                    if bar != host.restart.bar {
                        host.asked = Asked::default();
                    }
                    ask = host.restart.tick(bar, first == Some(h), &host.icons, window_pid);
                    if back {
                        let missing = host.missing();
                        ask = reask_after_raise(std::mem::take(&mut ask), missing, host.icons.iter().filter(|i| i.listed()).map(|i| i.hwnd), std::process::id(), window_pid(bar), window_pid);
                        host.request_seed(h, bar, false);
                    } else if host.seed_bar_changed(bar) {
                        host.request_seed(h, bar, true);
                    } else if !ask.is_empty() {
                        host.request_seed(h, bar, false);
                    }
                    host.seed_tick(h);
                    (n != host.icons.len()).then(|| (host.post.clone(), host.icons.clone()))
                });
                if let Some((p, i)) = dead {
                    p(Event::Icons(i));
                }
                call(ask);
                if back {
                    // Until now Explorer has answered for its taskbar itself.
                    crate::taskbar::look_again();
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                let _ = DestroyWindow(h);
                LRESULT(0)
            }
            WM_DESTROY => {
                HOST.set(None);
                return_tasks();
                let _ = RemovePropW(h, TASKS);
                PostQuitMessage(0);
                LRESULT(0)
            }
            // Everything else that programs ask of the taskbar goes to the real one.
            _ if m >= WM_USER => forward(m, w, l),
            _ => DefWindowProcW(h, m, w, l),
        }
    }
}

/// Start collecting icons. Programs are asked to send theirs again.
pub fn start(post: Post<Event>) {
    if WINDOW.load(Relaxed) != 0 {
        return;
    }
    crate::util::thread("tray", move || unsafe {
        let Ok(hi) = GetModuleHandleW(None) else { return };
        let wc = WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi.into(), lpszClassName: w!("Shell_TrayWnd"), ..Default::default() };
        RegisterClassW(&wc);
        let (seed_tx, seed_rx) = mpsc::channel::<SeedJob>();
        crate::util::thread("tray-seed", move || {
            while let Ok(mut job) = seed_rx.recv() {
                while let Ok(newer) = seed_rx.try_recv() {
                    job = newer;
                }
                let icons = read_explorer_icons();
                if job.generation == SEED_GEN.load(Relaxed) {
                    *SEEDED.lock().unwrap() = Some((job.generation, icons));
                    let _ = PostMessageW(Some(hwnd(job.target)), WM_APP_SEEDED, WPARAM(0), LPARAM(0));
                }
            }
        });
        HOST.set(Some(Host {
            icons: vec![],
            ledger: IconLedger::default(),
            badges: Badges::new(),
            progress: HashMap::new(),
            post,
            restart: Restart::default(),
            asked: Asked::default(),
            seed_gate: SeedGate::default(),
            seed_tx,
            calls: 0,
        }));
        let Ok(h) = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, w!("Shell_TrayWnd"), None, WS_POPUP, 0, 0, 0, 0, None, None, Some(hi.into()), None) else { return };
        // Programs look for the notification area inside.
        let _ = CreateWindowExW(Default::default(), w!("Static"), None, WS_CHILD, 0, 0, 0, 0, Some(h), None, Some(hi.into()), None);
        // Programs running as administrator are allowed to talk to us, and so are the ones below. If it is us who run as
        // administrator, the one below is Explorer, with what it tells its own taskbar.
        let open = |h| {
            for m in [WM_COPYDATA].into_iter().chain(WM_USER..WM_USER + 1024) {
                let _ = ChangeWindowMessageFilterEx(h, m, MSGFLT_ALLOW, None);
            }
        };
        open(h);
        let class = HSTRING::from(OURS);
        let wc = WNDCLASSW { lpfnWndProc: Some(tasks_proc), hInstance: hi.into(), lpszClassName: PCWSTR(class.as_ptr()), ..Default::default() };
        RegisterClassW(&wc);
        let tasks = CreateWindowExW(Default::default(), &class, None, Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, Some(hi.into()), None).ok();
        if let Some(t) = tasks {
            open(t);
            LIST.store(id(t), Relaxed);
            stand_in(id(t));
        }
        if let Some(t) = tasks.or_else(real_tasks) {
            let _ = SetPropW(h, TASKS, Some(HANDLE(t.0)));
        }
        let bar = explorer().map_or(0, id);
        HOST.with_borrow_mut(|host| {
            if let Some(host) = host {
                host.restart.bar = bar;
                host.request_seed(h, bar, true);
            }
        });
        let _ = SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        WINDOW.store(id(h), Relaxed);
        SetTimer(Some(h), RAISE, 2000, None);
        let _ = SendNotifyMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("TaskbarCreated")), WPARAM(0), LPARAM(0));
        // And for their badges. Some set them again when they hear of a new button, others wait until theirs changes.
        let _ = SendNotifyMessageW(HWND_BROADCAST, RegisterWindowMessageW(w!("TaskbarButtonCreated")), WPARAM(0), LPARAM(0));
        // What is maximised may have asked Explorer already.
        crate::taskbar::look_again();
        SetTimer(Some(h), CALL, CALLS[0] * 1000, None);
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).as_bool() {
            DispatchMessageW(&m);
        }
        HOST.set(None);
        if let Some(t) = tasks {
            LIST.store(0, Relaxed);
            let _ = DestroyWindow(t);
        }
        let _ = UnregisterClassW(&class, Some(hi.into()));
        WINDOW.store(0, Relaxed);
        let _ = UnregisterClassW(w!("Shell_TrayWnd"), Some(hi.into()));
    });
}
/// Ask the programs without an icon once more, as long as they were not asked too often already.
pub fn ask_again() {
    let h = WINDOW.load(Relaxed);
    if h != 0 {
        let _ = unsafe { PostMessageW(Some(hwnd(h)), WM_TIMER, WPARAM(LOOK), LPARAM(0)) };
    }
}
pub fn stop() {
    let h = WINDOW.load(Relaxed);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(Some(hwnd(h)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        for _ in 0..100 {
            if WINDOW.load(Relaxed) == 0 {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Click {
    Left,
    /// The second click; the first was already sent.
    Double,
    Right,
    Middle,
}

/// How the icon's owner is told what happened to it, which depends on the version it asked for.
fn wording(i: &Icon, msg: u32, x: i32, y: i32) -> (WPARAM, LPARAM) {
    if i.version >= 4 {
        (WPARAM(((y as u16 as usize) << 16) | x as u16 as usize), LPARAM(((i.uid << 16) | msg) as isize))
    } else {
        (WPARAM(i.uid as usize), LPARAM(msg as isize))
    }
}
fn valid_callback(callback: u32) -> bool {
    (WM_USER..=0xFFFF).contains(&callback)
}
fn tell_raw(hwnd_raw: isize, callback: u32, w: WPARAM, l: LPARAM) {
    if !valid_callback(callback) {
        return;
    }
    let _ = unsafe { SendNotifyMessageW(hwnd(hwnd_raw), callback, w, l) };
}
fn tell(i: &Icon, msg: u32, x: i32, y: i32) {
    let (w, l) = wording(i, msg, x, y);
    tell_raw(i.hwnd, i.callback, w, l);
}
pub fn reachable(i: &Icon) -> bool {
    valid_callback(i.callback) && crate::wins::exists(i.hwnd)
}
/// Tell the icon's owner that its message was clicked. False if there is nobody to tell.
pub fn balloon_clicked(i: &Icon) -> bool {
    let there = reachable(i);
    if there {
        let (x, y) = crate::util::cursor();
        let _ = unsafe { AllowSetForegroundWindow(owner_pid(i)) };
        tell(i, NIN_BALLOONUSERCLICK, x, y);
    }
    there
}

/// The icon under the pointer. Some programs show more than a tooltip then, and look only at that moment how things are.
#[derive(Default)]
pub struct Hover {
    /// With the place of the pointer, and whether it has rested there.
    over: Option<(Icon, (i32, i32), bool)>,
}
impl Hover {
    pub fn to(&mut self, i: &Icon, x: i32, y: i32, place: RECT) {
        // The picture, the text and the place in the list may change meanwhile.
        let same = |o: &Icon| (o.hwnd, o.uid, o.guid, o.callback, o.version) == (i.hwnd, i.uid, i.guid, i.callback, i.version);
        if !self.over.as_ref().is_some_and(|o| same(&o.0)) {
            self.end();
            if !reachable(i) {
                return;
            }
            self.over = Some((i.clone(), (i32::MIN, 0), false));
        }
        let Some((_, at, _)) = &mut self.over else { return };
        // Known before the owner hears of the pointer, since it may ask at once.
        *HOVERED.lock().unwrap() = Some(Located::new(i, place));
        if std::mem::replace(at, (x, y)) != (x, y) {
            tell(i, WM_MOUSEMOVE, x, y);
        }
    }
    /// The pointer has rested there for as long as it takes to show a tooltip.
    pub fn rest(&mut self) {
        if let Some((i, (x, y), rested @ false)) = &mut self.over {
            *rested = true;
            tell(i, WM_MOUSEHOVER, *x, *y);
            if i.version >= 4 {
                tell(i, NIN_POPUPOPEN, *x, *y);
            }
        }
    }
    pub fn end(&mut self) {
        let Some((i, (x, y), rested)) = self.over.take() else { return };
        *HOVERED.lock().unwrap() = None;
        tell(&i, WM_MOUSELEAVE, x, y);
        if rested && i.version >= 4 {
            tell(&i, NIN_POPUPCLOSE, x, y);
        }
    }
}

/// Tell the icon's owner it was clicked at a point on screen. `place`: where the icon itself is.
pub fn click(i: &Icon, c: Click, x: i32, y: i32, place: RECT) {
    unsafe {
        if !reachable(i) {
            return;
        }
        *CLICKED.lock().unwrap() = Some(Located::new(i, place));
        // Allow helper/child processes of multi-process tray apps to take foreground focus for their menus.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let send = |msg| tell(i, msg, x, y);
        let send_v4 = |msg: u32| {
            let w = WPARAM(((y as u16 as usize) << 16) | x as u16 as usize);
            let l = LPARAM(((i.uid << 16) | msg) as isize);
            tell_raw(i.hwnd, i.callback, w, l);
        };
        let unknown_version = i.seeded && i.version == 0;
        send(WM_MOUSEMOVE);
        match c {
            Click::Left => {
                send(WM_LBUTTONDOWN);
                send(WM_LBUTTONUP);
                if i.version >= 3 {
                    send(NIN_SELECT);
                } else if unknown_version {
                    send_v4(NIN_SELECT);
                }
            }
            Click::Double => {
                send(WM_LBUTTONDBLCLK);
                send(WM_LBUTTONUP);
            }
            Click::Right => {
                send(WM_RBUTTONDOWN);
                send(WM_RBUTTONUP);
                if i.version >= 3 {
                    send(WM_CONTEXTMENU);
                } else if unknown_version {
                    send_v4(WM_CONTEXTMENU);
                }
            }
            Click::Middle => {
                send(WM_MBUTTONDOWN);
                send(WM_MBUTTONUP);
            }
        }
    }
}
pub fn window_pid(w: isize) -> u32 {
    crate::wins::pid(hwnd(w))
}
pub fn owner_pid(i: &Icon) -> u32 {
    window_pid(i.hwnd)
}
pub fn double_click_time() -> std::time::Duration {
    std::time::Duration::from_millis(unsafe { GetDoubleClickTime() } as u64)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::shared::tests::{Other, WRONG};
    fn wire(what: u32, uid: u32, flags: u32, tip: &str) -> Vec<u8> {
        let mut b = vec![0u8; 8 + 956];
        let mut put = |at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        put(0, 0x3475_3423);
        put(4, what);
        put(8 + 4, 0xFFFF_FF00);
        put(8 + 8, uid);
        put(8 + 12, flags);
        put(8 + 16, 1234);
        for (i, u) in tip.encode_utf16().enumerate() {
            b[8 + 24 + i * 2..][..2].copy_from_slice(&u.to_le_bytes());
        }
        b
    }
    fn changed(o: Option<Applied>) -> Option<bool> {
        o.map(|a| a.changed)
    }
    fn go_apply(list: &mut Vec<Icon>, r: &Request, image: impl Fn(isize) -> Option<Pixels>, ledger: &mut IconLedger, removed: impl FnOnce(Icon)) -> Option<bool> {
        changed(apply(list, r, image, |_| true, ledger, removed))
    }
    #[test]
    fn a_balloon_must_identify_a_tray_icon() {
        let mut b = wire(MODIFY, 7, NIF_INFO.0, "");
        b[296] = b'b';
        b[812] = b'a';
        assert!(parse(&b).unwrap().has_balloon(), "a real icon may have the same short text");
        b[12..16].fill(0);
        b[24..28].fill(0);
        assert!(!parse(&b).unwrap().has_balloon(), "a number without an owner identifies no icon");
        b[944] = 1;
        assert!(!parse(&b).unwrap().has_balloon(), "an unused GUID field can contain anything");
        b[20..24].copy_from_slice(&(NIF_INFO.0 | NIF_GUID.0).to_le_bytes());
        assert!(parse(&b).unwrap().has_balloon(), "a GUID by itself can identify the icon");
        b[296] = 0;
        assert!(!parse(&b).unwrap().has_balloon(), "an empty message withdraws a balloon");
    }
    #[test]
    fn life_of_an_icon() {
        let mut l = vec![];
        let mut ledger = IconLedger::default();
        let mut go = |l: &mut Vec<Icon>, b: Vec<u8>| changed(apply(l, &parse(&b).unwrap(), |_| None, |_| true, &mut ledger, drop));
        assert_eq!(go(&mut l, wire(MODIFY, 7, 5, "x")), None, "changing an unknown icon fails");
        assert_eq!(go(&mut l, wire(ADD, 7, 5, "Zażółć")), Some(true));
        assert_eq!((l[0].tip.as_str(), l[0].hwnd, l[0].callback), ("Zażółć", -256, 1234));
        assert_eq!(go(&mut l, wire(MODIFY, 7, 4, "Zażółć")), Some(false), "same tip, nothing to redraw");
        let mut version = wire(SETVERSION, 7, 0, "");
        version[8 + 800] = 4;
        assert_eq!(go(&mut l, version.clone()), Some(true), "clicks are sent differently now");
        assert_eq!((l[0].version, go(&mut l, version)), (4, Some(false)));
        assert_eq!(go(&mut l, wire(DELETE, 7, 0, "")), Some(true));
        assert!(l.is_empty());
    }
    /// Its program was there before us, and only ever changes it.
    #[test]
    fn a_change_that_says_everything_brings_the_icon() {
        let mut l = vec![];
        let mut ledger = IconLedger::default();
        let mut go = |l: &mut Vec<Icon>, flags| adopt(l, &parse(&wire(MODIFY, 7, flags, "x")).unwrap(), |_| None, |_| true, &mut ledger).is_some_and(|a| a.changed);
        assert!(!go(&mut l, NIF_TIP.0 | NIF_MESSAGE.0), "no picture");
        assert!(!go(&mut l, NIF_TIP.0 | NIF_ICON.0), "nobody to tell about clicks");
        assert!(l.is_empty());
        assert!(go(&mut l, 7));
        assert_eq!((l[0].uid, l[0].callback, l[0].tip.as_str()), (7, 1234, "x"));
        assert_eq!(go_apply(&mut l, &parse(&wire(ADD, 7, 7, "x")).unwrap(), |_| None, &mut ledger, drop), Some(false), "added properly later, it stays one icon");
    }
    #[test]
    fn a_click_is_told_in_the_way_that_was_asked_for() {
        let icon = |version| Icon { uid: 7, version, ..Default::default() };
        assert_eq!(wording(&icon(3), NIN_BALLOONUSERCLICK, 5, 6), (WPARAM(7), LPARAM(0x405)));
        assert_eq!(wording(&icon(4), NIN_BALLOONUSERCLICK, 5, -1), (WPARAM(0xFFFF_0005), LPARAM(0x7_0405)));
    }
    /// As Proton VPN does it: the window comes with the icon and is left out afterwards.
    #[test]
    fn an_icon_named_by_guid_keeps_its_window() {
        let named = |what: u32, window: u32, state: u32| {
            let mut b = wire(what, 0, NIF_GUID.0 | NIF_STATE.0, "");
            let mut put = |at: usize, v: u32| b[8 + at..][..4].copy_from_slice(&v.to_le_bytes());
            put(4, window);
            put(280, state);
            put(284, NIS_HIDDEN.0);
            put(936, 0x5048_7227);
            b
        };
        let mut l = vec![];
        let mut ledger = IconLedger::default();
        let mut go = |l: &mut Vec<Icon>, b: Vec<u8>| changed(apply(l, &parse(&b).unwrap(), |_| None, |_| true, &mut ledger, drop));
        assert_eq!(go(&mut l, named(ADD, 67296, NIS_HIDDEN.0)), Some(true));
        let key = l[0].pin_key.clone();
        assert_eq!(go(&mut l, named(MODIFY, 0, 0)), Some(true), "it comes out of hiding");
        assert_eq!((l.len(), l[0].hwnd, l[0].hidden), (1, 67296, false));
        go(&mut l, named(DELETE, 67296, 0));
        go(&mut l, named(ADD, 72951, 0));
        assert_eq!(l[0].pin_key, key);
    }
    #[test]
    fn an_icon_by_number_leaves_the_one_by_guid_alone() {
        let mut l = vec![];
        let mut ledger = IconLedger::default();
        let mut go = |l: &mut Vec<Icon>, what: u32, guid: u128, tip: &str| {
            let flags = NIF_TIP.0 | if guid != 0 { NIF_GUID.0 } else { 0 };
            changed(apply(l, &Request { guid, ..parse(&wire(what, 7, flags, tip)).unwrap() }, |_| None, |_| true, &mut ledger, drop))
        };
        go(&mut l, ADD, 5, "Named");
        go(&mut l, MODIFY, 0, "Renamed");
        assert_eq!((l.len(), l[0].tip.as_str()), (1, "Renamed"), "it left out the GUID");
        go(&mut l, ADD, 0, "Numbered");
        assert_eq!(l.len(), 2);
        go(&mut l, DELETE, 0, "");
        assert_eq!((l.len(), l[0].tip.as_str()), (1, "Renamed"));
    }
    #[test]
    fn icons_from_the_same_app_get_separate_pin_keys() {
        let mut l = vec![];
        let mut ledger = IconLedger::default();
        let req = |what: u32, hwnd: isize, uid: u32, tip: &str| Request { hwnd, ..parse(&wire(what, uid, NIF_TIP.0, tip)).unwrap() };
        // Large numbers (> 0xFFFF) collapse to `:any`, as with sensor icons on one window.
        go_apply(&mut l, &req(ADD, 10, 0x10001, "Main"), |_| None, &mut ledger, drop);
        go_apply(&mut l, &req(ADD, 10, 0x10002, "CPU"), |_| None, &mut ledger, drop);
        go_apply(&mut l, &req(ADD, 10, 0x10003, "GPU"), |_| None, &mut ledger, drop);
        let base = l[0].pin_key.clone();
        assert!(base.ends_with(":any"), "{base}");
        assert_eq!(l[1].pin_key, format!("{base}#2"));
        assert_eq!(l[2].pin_key, format!("{base}#3"));
        // Modifying an icon keeps its key, and removing another does not shift it.
        go_apply(&mut l, &req(MODIFY, 10, 0x10002, "CPU 55C"), |_| None, &mut ledger, drop);
        go_apply(&mut l, &req(DELETE, 10, 0x10001, ""), |_| None, &mut ledger, drop);
        assert_eq!((l[0].tip.as_str(), l[0].pin_key.as_str()), ("CPU 55C", format!("{base}#2").as_str()));
        // A new icon reuses the lowest free slot.
        go_apply(&mut l, &req(ADD, 10, 0x10004, "Main again"), |_| None, &mut ledger, drop);
        assert_eq!(l[2].pin_key, base);
        // Separate callback windows using the same small number also get separate keys.
        let mut same_uid = vec![];
        go_apply(&mut same_uid, &req(ADD, 20, 1, "Account 1"), |_| None, &mut ledger, drop);
        go_apply(&mut same_uid, &req(ADD, 21, 1, "Account 2"), |_| None, &mut ledger, drop);
        assert_ne!(same_uid[0].pin_key, same_uid[1].pin_key);
        assert_eq!(same_uid[1].pin_key, format!("{}#2", same_uid[0].pin_key));
        // An app that crashes (no DELETE) and restarts before the 2-second sweep keeps its original key.
        let mut crashed = vec![];
        changed(apply(&mut crashed, &req(ADD, 30, 1, "Before crash"), |_| None, |h| h == 30, &mut ledger, drop));
        let original = crashed[0].pin_key.clone();
        changed(apply(&mut crashed, &req(ADD, 31, 1, "After crash"), |_| None, |h| h == 31, &mut ledger, drop));
        assert_eq!((crashed.len(), crashed[0].hwnd, crashed[0].pin_key.as_str()), (1, 31, original.as_str()));
    }
    #[test]
    fn ask_once_for_an_icon_that_went_to_explorer() {
        let mut restart = Restart { bar: 10, ..Default::default() };
        let owner = |h| if h == 42 { 7 } else { 0 };
        let icon = Icon { hwnd: 42, guid: 123, image: Some(Pixels { w: 1, h: 1, bgra: vec![0; 4] }.into()), ..Default::default() };
        let mut list = vec![icon.clone()];
        let mut delete = parse(&wire(DELETE, 0, NIF_GUID.0, "")).unwrap();
        delete.hwnd = 0;
        delete.guid = 123;
        // The old bar is gone, but we haven't had a timer tick yet.
        let mut ledger = IconLedger::default();
        assert_eq!(go_apply(&mut list, &delete, |_| None, &mut ledger, |i| restart.remember(&i, owner)), Some(true));
        assert!(list.is_empty());
        assert_eq!(restart.removed.len(), 1);
        assert!(restart.tick(0, true, &list, owner).is_empty());
        assert!(restart.tick(0, true, &list, owner).is_empty());
        assert!(restart.tick(11, false, &list, owner).is_empty());
        restart.remember(&Icon { guid: 456, ..icon }, owner);
        assert!(restart.tick(12, false, &list, owner).is_empty());
        assert!(restart.tick(12, true, &list, owner).is_empty());
        assert_eq!(restart.tick(12, true, &list, owner), [42], "one message even for two icons");
        assert!(restart.tick(12, true, &list, owner).is_empty());
    }
    #[test]
    fn ask_again_only_who_has_no_icon() {
        // Two windows each of a program whose icon came and one whose icon did not, and one of our own.
        let owner = |h| match h {
            1 | 2 => 7,
            3 | 4 => 8,
            _ => std::process::id(),
        };
        let img = Some(Pixels { w: 1, h: 1, bgra: vec![255; 4] }.into());
        let icon = Icon { hwnd: 2, image: img.clone(), ..Default::default() };
        assert_eq!(without_icon(1..=5, std::slice::from_ref(&icon), who(0, owner)), [3, 4]);
        // A hidden but listable icon still counts; a blank placeholder or Explorer-seeded icon must not silence the ask.
        let hidden = Icon { hwnd: 2, image: img.clone(), hidden: true, ..Default::default() };
        assert_eq!(without_icon(1..=5, &[hidden], who(0, owner)), [3, 4]);
        let seeded = Icon { hwnd: 2, image: img, seeded: true, ..Default::default() };
        assert_eq!(without_icon(1..=5, &[seeded], who(0, owner)), [1, 2, 3, 4]);
        let blank = Icon { hwnd: 2, ..Default::default() };
        assert_eq!(without_icon(1..=5, &[blank], who(0, owner)), [1, 2, 3, 4]);
        assert_eq!(without_icon(1..=5, &[], who(0, owner)), [1, 2, 3, 4]);
        assert_eq!(without_icon(1..=5, &[icon], who(7, owner)), [1, 3, 4], "in Explorer, the icon of one window says nothing about another");
        assert!(valid_callback(WM_USER) && valid_callback(WM_APP) && valid_callback(0xC001) && valid_callback(0xFFFF));
        assert!(!valid_callback(0) && !valid_callback(WM_USER - 1) && !valid_callback(0x1_0000));
    }
    #[test]
    fn nobody_is_asked_for_an_icon_forever() {
        let mut asked = Asked::default();
        let owner = |h| (h as u32 + 1_000_000, 0);
        for _ in 0..TRIES {
            assert_eq!(asked.missing(vec![1, 2], &[], owner), [1, 2]);
        }
        assert!(asked.missing(vec![1, 2], &[], owner).is_empty());
        // Once Explorer proves window 1 actually owns a tray icon, we still ask it (rate-limited).
        let now = Instant::now();
        assert!(asked.confirmed_missing(1, now));
        assert!(!asked.confirmed_missing(1, now + Duration::from_secs(1)));
        assert!(asked.confirmed_missing(1, now + Duration::from_secs(3)));
        assert_eq!(asked.missing(vec![2, 3], &[], owner), [3], "a program that has just started");
        assert_eq!(asked.missing(vec![1, 2], &[], owner), [1], "another window by the same name");
    }
    #[test]
    fn skip_normal_deletes_returned_icons_and_reused_windows() {
        let mut restart = Restart { bar: 10, ..Default::default() };
        let icon = Icon { hwnd: 42, guid: 123, image: Some(Pixels { w: 1, h: 1, bgra: vec![0; 4] }.into()), ..Default::default() };
        restart.remember(&icon, |_| 7);
        assert!(restart.removed.is_empty(), "old taskbar still alive");
        let owner = |h| if h == 10 { 0 } else { 7 };
        restart.remember(&icon, owner);
        restart.remember(&Icon { hwnd: 43, guid: 0, ..icon.clone() }, owner);
        assert_eq!(restart.removed.len(), 2);
        let list = [Icon { hwnd: 44, ..icon }];
        for _ in 0..3 {
            assert!(restart.tick(11, true, &list, |h| if h == 43 { 8 } else { 7 }).is_empty());
        }
        assert!(restart.removed.is_empty());
    }
    #[test]
    fn a_program_learns_where_its_icon_was_clicked() {
        let ask = |what: u32, window: u32, uid: u32, guid: u128| {
            let mut b: Vec<u8> = [0x3475_3423, what, 40, 0, window, uid].iter().flat_map(|v: &u32| v.to_le_bytes()).collect();
            b.extend(guid.to_le_bytes());
            b
        };
        // On a screen to the left of the main one.
        let mut i = Located { hwnd: -256, uid: 7, guid: 0, place: RECT { left: -300, top: 1030, right: -268, bottom: 1062 } };
        let pair = |v: Option<isize>| v.map(|v| (v as i16, (v >> 16) as i16));
        assert_eq!(pair(whereabouts(&ask(1, 0xFFFF_FF00, 7, 0), &i)), Some((-300, 1030)));
        assert_eq!(pair(whereabouts(&ask(2, 0xFFFF_FF00, 7, 0), &i)), Some((32, 32)), "the size and not the other corner");
        assert_eq!(whereabouts(&ask(1, 0xFFFF_FF00, 8, 0), &i), None, "another icon");
        assert_eq!(whereabouts(&ask(1, 0, 0, 5), &i), None);
        i.guid = 5;
        assert_eq!(pair(whereabouts(&ask(1, 0, 0, 5), &i)), Some((-300, 1030)));
        assert_eq!(whereabouts(&ask(1, 0, 0, 5)[..30], &i), None);
        assert_eq!(whereabouts(&[], &i), None);
    }
    #[test]
    fn an_icon_that_returns_without_a_picture_keeps_the_last_picture() {
        let mut list = vec![];
        let mut ledger = IconLedger::default();
        let img = Pixels { w: 1, h: 1, bgra: vec![1, 2, 3, 255] };
        let add = || {
            let mut b = wire(ADD, 7, NIF_GUID.0 | NIF_ICON.0 | NIF_TIP.0, "WeCom");
            let mut put = |at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
            put(8 + 20, 1234);
            b[8 + 936..8 + 952].copy_from_slice(&0x1122_3344_5566_7788_99aa_bbcc_ddee_ff00u128.to_le_bytes());
            parse(&b).unwrap()
        };
        // The first add has a real icon.
        assert_eq!(go_apply(&mut list, &add(), |_| Some(img.clone()), &mut ledger, drop), Some(true));
        assert!(list[0].available());
        // WeCom deletes it and adds it again without an image.
        let mut delete = add();
        delete.what = DELETE;
        assert_eq!(go_apply(&mut list, &delete, |_| None, &mut ledger, drop), Some(true));
        assert!(list.is_empty());
        let mut again = add();
        again.hicon = 0;
        assert_eq!(go_apply(&mut list, &again, |_| None, &mut ledger, drop), Some(true));
        assert!(list[0].available());
        assert!(list[0].image.is_some());
        assert_eq!(list[0].tip, "WeCom");
    }
    #[test]
    fn a_blinking_icon_keeps_its_place() {
        let mut l = vec![];
        let mut ledger = IconLedger::default();
        let mut go = |what, hicon| {
            let r = Request { hicon, ..parse(&wire(what, 7, NIF_ICON.0, "")).unwrap() };
            apply(&mut l, &r, |i| (i != 0).then(|| Pixels { w: 1, h: 1, bgra: vec![255; 4] }), |_| true, &mut ledger, drop);
            (l[0].available(), l[0].image.as_ref().map(|p| p.bgra[0]))
        };
        assert_eq!(go(ADD, 0), (false, None));
        assert_eq!(go(MODIFY, 1), (true, Some(255)));
        assert_eq!(go(MODIFY, 0), (true, Some(0)));
        assert_eq!(go(MODIFY, 1), (true, Some(255)));
    }
    #[test]
    fn an_icon_hears_of_the_pointer() {
        const CALLBACK: u32 = WM_APP + 8;
        thread_local!(static GOT: RefCell<Vec<(usize, isize)>> = const { RefCell::new(vec![]) });
        unsafe extern "system" fn hear(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            if m == CALLBACK {
                GOT.with_borrow_mut(|v| v.push((w.0, l.0 & 0xFFFF)));
            }
            unsafe { DefWindowProcW(h, m, w, l) }
        }
        let h = unsafe {
            let wc = WNDCLASSW { lpfnWndProc: Some(hear), lpszClassName: w!("ArdorTrayTest"), ..Default::default() };
            RegisterClassW(&wc);
            CreateWindowExW(Default::default(), wc.lpszClassName, None, Default::default(), 0, 0, 0, 0, Some(HWND_MESSAGE), None, None, None).unwrap()
        };
        let mut i = Icon { hwnd: id(h), callback: CALLBACK, uid: 3, version: 4, ..Default::default() };
        let mut hover = Hover::default();
        let place = RECT { left: -40, ..Default::default() };
        hover.to(&i, -30, 20, place);
        assert_eq!(HOVERED.lock().unwrap().as_ref().map(|l| l.place), Some(place));
        i.tip = "new".into();
        hover.to(&i, -30, 20, place);
        hover.rest();
        hover.rest();
        hover.end();
        hover.end();
        assert!(HOVERED.lock().unwrap().is_none());
        i.version = 0;
        hover.to(&i, 5, 6, place);
        hover.rest();
        hover.end();
        let _ = unsafe { DestroyWindow(h) };
        let got = GOT.take();
        assert_eq!(got[0], (0x0014_FFE2, WM_MOUSEMOVE as isize));
        let said: Vec<u32> = got.iter().map(|g| g.1 as u32).collect();
        assert_eq!(said, [WM_MOUSEMOVE, WM_MOUSEHOVER, NIN_POPUPOPEN, WM_MOUSELEAVE, NIN_POPUPCLOSE, WM_MOUSEMOVE, WM_MOUSEHOVER, WM_MOUSELEAVE]);
        assert_eq!(got[5].0, 3);
    }
    #[test]
    fn badges_come_change_and_go() {
        let mut all = Badges::new();
        let number = |n: u8| Some(Pixels { w: 1, h: 1, bgra: vec![n; 4] });
        assert!(!put_badge(&mut all, 7, None), "there was none");
        assert!(put_badge(&mut all, 7, number(1)));
        assert!(!put_badge(&mut all, 7, number(1)), "the same one again, nothing to draw");
        assert!(put_badge(&mut all, 7, number(2)) && all[&7].bgra[0] == 2);
        assert!(put_badge(&mut all, 7, None) && all.is_empty());
    }
    #[test]
    fn progress_grows_pauses_and_ends() {
        let mut all = HashMap::new();
        let mut go = |m, l| (put_progress(&mut all, 7, m, l), all.get(&7).map(|p| (p.percent, p.pace)));
        assert_eq!(go(PACE, TBPF_INDETERMINATE.0 as isize), (false, None), "no number to show");
        assert_eq!(go(DONE, WHOLE / 2), (true, Some((50, Pace::Going))));
        assert_eq!(go(DONE, WHOLE / 2 + 1), (false, Some((50, Pace::Going))), "less than one per cent more");
        assert_eq!(go(PACE, TBPF_PAUSED.0 as isize), (true, Some((50, Pace::Paused))));
        assert_eq!(go(DONE, WHOLE * 9), (true, Some((100, Pace::Paused))));
        assert_eq!(go(PACE, 0), (true, None));
    }
    #[test]
    fn rubbish_is_refused() {
        assert_eq!(parse(&[]), None);
        assert_eq!(parse(&[1; 40]), None);
        assert!(parse(&wire(ADD, 1, 0, "a")[..40]).is_some_and(|r| r.tip.is_empty()));
    }
    #[test]
    fn only_the_hidden_taskbar_is_no_bar_that_waits() {
        let bars = [hwnd(0x1_04D2), hwnd(-0x7FFF_FF00)];
        assert!(names(LRESULT(0x1_04D2), &bars));
        assert!(names(LRESULT(0x8000_0100), &bars), "without the sign");
        assert!(!names(LRESULT(0x1_04D3), &bars), "the bar of another program");
        assert!(!names(LRESULT(0x1_04D2), &[]));
    }
    #[test]
    fn nobody_leaves_room_for_the_hidden_taskbar() {
        let asks = |message, param, answer| {
            let data = AppBarDataV2 { size: 40, hwnd: 0, callback: 0, edge: 3, rect: RECT::default(), param };
            told(&AppBarMsg { data, message, _pad0: 0, shared: 0, source_pid: 42, _pad1: 0 }, LRESULT(answer), || vec![hwnd(0x1_04D2)]).0
        };
        let (hides, both) = (ABS_AUTOHIDE as isize, (ABS_AUTOHIDE | ABS_ALWAYSONTOP) as isize);
        assert_eq!([asks(ABM_GETSTATE, 0, hides), asks(ABM_GETSTATE, 0, both)], [0, ABS_ALWAYSONTOP as isize]);
        assert_eq!(asks(ABM_GETSTATE, crate::taskbar::OURSELVES as i64, hides), hides, "we have to know");
        assert_eq!([asks(ABM_GETAUTOHIDEBAR, 0, 0x1_04D2), asks(ABM_GETAUTOHIDEBAREX, 0, 0x1_04D3)], [0, 0x1_04D3]);
        assert_eq!(asks(ABM_GETTASKBARPOS, 0, 1), 1);
    }
    #[test]
    fn appbar_wire_layout_matches_windows() {
        assert_eq!(size_of::<AppBarDataV2>(), 40);
        assert_eq!(size_of::<AppBarMsg>(), 64);
        assert_eq!(std::mem::offset_of!(AppBarDataV2, rect), 16);
        assert_eq!(std::mem::offset_of!(AppBarMsg, message), 40);
        assert_eq!(std::mem::offset_of!(AppBarMsg, shared), 48);
        assert_eq!(std::mem::offset_of!(AppBarMsg, source_pid), 56);
        let data = strip(7);
        assert_eq!(AppBarDataV2::from(data.bytes()).unwrap().bytes(), data.bytes());
        assert!(AppBarDataV2::from(&data.bytes()[..39]).is_none() && AppBarDataV2::from(&[0; 40]).is_none());
        assert!(AppBarDataV2::from(AppBarDataV2 { size: 48, ..data }.bytes()).is_none());
    }

    /// A question about a strip along the edge, as `SHAppBarMessage` asks it.
    fn strip(hwnd: u32) -> AppBarDataV2 {
        AppBarDataV2 { size: 40, hwnd, callback: 0, edge: ABE_BOTTOM, rect: RECT { left: 1, top: 2, right: 3, bottom: 4 }, param: 0 }
    }
    fn question(shared: isize, source_pid: u32) -> AppBarMsg {
        AppBarMsg { data: strip(7), message: ABM_SETPOS, _pad0: 0, shared: shared as i64, source_pid, _pad1: 0 }
    }
    /// The message goes to `to` with this in it.
    fn sent<R>(msg: &AppBarMsg, to: impl FnOnce(&COPYDATASTRUCT) -> R) -> R {
        to(&COPYDATASTRUCT { dwData: 0, cbData: size_of::<AppBarMsg>() as u32, lpData: msg as *const _ as *mut c_void })
    }
    fn bytes(msg: &AppBarMsg) -> &[u8] {
        unsafe { std::slice::from_raw_parts(msg as *const _ as *const u8, size_of::<AppBarMsg>()) }
    }
    /// What the taskbar of Explorer in a test has heard: the message, and the block with it if there was one to be read.
    static HEARD: Mutex<Vec<(AppBarMsg, Option<AppBarDataV2>)>> = Mutex::new(vec![]);
    /// It answers 5 without a block, 7 with one, which it changes, and 9 if it cannot be read.
    unsafe extern "system" fn explorers(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        if m != WM_COPYDATA {
            return unsafe { DefWindowProcW(h, m, w, l) };
        }
        let Some(msg) = (unsafe { appbar(&*(l.0 as *const COPYDATASTRUCT)) }) else { return LRESULT(1) };
        let block = Block::open(msg.shared as isize);
        let data = block.as_ref().and_then(|b| AppBarDataV2::from(&b.read(40)?));
        if let Ok(mut all) = HEARD.lock() {
            all.push((msg, data));
        }
        match (block, data) {
            _ if msg.shared == 0 => LRESULT(5),
            (Some(b), Some(mut d)) => {
                d.rect.left += 1000;
                b.write(d.bytes());
                LRESULT(7)
            }
            _ => LRESULT(9),
        }
    }
    unsafe fn bar(class: PCWSTR, proc: unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT, parent: Option<HWND>) -> HWND {
        unsafe {
            let me: HINSTANCE = GetModuleHandleW(None).unwrap().into();
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: me, lpszClassName: class, ..Default::default() });
            let h = CreateWindowExW(Default::default(), class, None, WS_POPUP, 0, 0, 0, 0, parent, None, Some(me), None).unwrap();
            // Another test may have been first with the class.
            SetWindowLongPtrW(h, GWLP_WNDPROC, proc as *const () as isize);
            h
        }
    }
    const EXPLORER: PCWSTR = w!("ArdorTestExplorer");

    #[test]
    fn a_question_about_app_bars_with_a_wrong_block_ends_nobody() {
        let me = std::process::id();
        unsafe {
            let real = bar(EXPLORER, explorers, Some(HWND_MESSAGE));
            let ask = |msg: &AppBarMsg| {
                HEARD.lock().unwrap().clear();
                let answer = sent(msg, |c| forward_appbar(real, WPARAM(7), c)).0;
                (answer, HEARD.lock().unwrap().iter().map(|m| bytes(&m.0) == bytes(msg)).collect::<Vec<_>>())
            };
            assert_eq!(ask(&question(0, me)), (5, vec![true]), "most of them come without a block");
            for n in WRONG {
                assert_eq!(ask(&question(n, me)), (9, vec![true]), "{n:x} goes on as it came");
                for pid in [0, 4, me + 4, u32::MAX] {
                    assert_eq!(ask(&question(n, pid)), (0, vec![]), "{n:x} of {pid}");
                }
            }
            let mine = strip(7);
            assert_eq!(ask(&question(&mine as *const _ as isize, me)).0, 9, "nobody else knows whose address that is");
            assert_eq!(mine.rect.left, 1);
            let other = Other::new();
            for short in [&[1u8][..], &[0xFF; 39], &strip(7).bytes()[4..]] {
                let block = other.lend(short);
                assert_eq!(ask(&question(block.number(), me)), (9, vec![true]));
                assert_eq!(block.read(short.len()).as_deref(), Some(short), "it is as it was");
            }
            // Half of the message is none.
            let half = COPYDATASTRUCT { dwData: 0, cbData: 32, lpData: bytes(&question(0xC001, 4)).as_ptr() as _ };
            assert_eq!(forward_appbar(real, WPARAM(7), &half).0, 1);
            let none = COPYDATASTRUCT { dwData: 0, cbData: 64, lpData: std::ptr::null_mut() };
            assert!(appbar(&none).is_none());
            DestroyWindow(real).unwrap();
        }
    }

    #[test]
    fn windows_microphone_and_status_icons_are_left_out() {
        let icon = |guid: [u8; 16]| {
            let mut b = wire(ADD, 101, NIF_GUID.0 | NIF_ICON.0 | NIF_TIP.0, "App is using your microphone");
            b[8 + 20..8 + 24].copy_from_slice(&1u32.to_le_bytes());
            b[8 + 936..8 + 952].copy_from_slice(&guid);
            let mut l = vec![];
            let mut ledger = IconLedger::default();
            apply(&mut l, &parse(&b).unwrap(), |_| Some(Pixels { w: 1, h: 1, bgra: vec![255; 4] }), |_| true, &mut ledger, drop);
            l.pop().unwrap()
        };
        let shell = |first: u32| {
            let mut g = [0u8; 16];
            g[..4].copy_from_slice(&first.to_le_bytes());
            g[4..].copy_from_slice(&[0xE3, 0x23, 0x29, 0x42, 0x82, 0xC1, 0xE4, 0x1C, 0xB6, 0x7D, 0x5B, 0x9C]);
            icon(g)
        };
        for first in [0x7820_AE73, 0x7820_AE74, 0x7820_AE75, 0x7820_AE76, 0x7820_AE82] {
            let i = shell(first);
            assert!(i.of_windows() && !i.available(), "0x{first:08X} belongs to Windows' status indicators");
        }
        for first in [0x7820_AE78, 0x7820_AE81] {
            let i = shell(first);
            assert!(!i.of_windows() && i.available(), "0x{first:08X} should stay in the tray");
        }
        // Another GUID that only happens to share the first 32 bits must stay visible.
        let mut foreign = [0u8; 16];
        foreign[..4].copy_from_slice(&0x7820_AE82u32.to_le_bytes());
        foreign[4] = 0x01;
        let other = icon(foreign);
        assert!(!other.of_windows() && other.available());
    }
    #[test]
    fn seeded_icon_binds_guid_and_preserves_pin_key() {
        let mut list = vec![Icon { hwnd: 0x100, uid: 7, guid: 0, pin_key: "app:chat:7".into(), seeded: true, tip: "Chat".into(), ..Default::default() }];
        let mut ledger = IconLedger::default();
        let req = |what: u32, flags: u32, version: u32| {
            let mut b = wire(what, 7, flags | NIF_GUID.0, "Chat 2");
            let mut put = |at: usize, v: u32| b[8 + at..][..4].copy_from_slice(&v.to_le_bytes());
            put(4, 0x100);
            put(800, version);
            put(936, 0xABCD_1234);
            parse(&b).unwrap()
        };
        assert_eq!(go_apply(&mut list, &req(SETVERSION, 0, 4), |_| None, &mut ledger, drop), Some(true));
        assert_eq!((list[0].guid, list[0].version), (0xABCD_1234, 4));
        assert!(list[0].matches_pin("app:chat:7"));
        assert!(list[0].matches_pin(&list[0].pin_key));
        let mut no_hwnd = req(MODIFY, NIF_TIP.0, 0);
        no_hwnd.hwnd = 0;
        assert_eq!(go_apply(&mut list, &no_hwnd, |_| None, &mut ledger, drop), Some(true));
        assert_eq!(list[0].tip, "Chat 2");
        assert!(!list[0].seeded);
        assert_eq!(go_apply(&mut list, &req(DELETE, 0, 0), |_| None, &mut ledger, drop), Some(true));
        assert!(list.is_empty());
    }
    #[test]
    fn dedup_and_merge_seeded_fill_missing_fields() {
        let img = std::sync::Arc::new(Pixels { w: 1, h: 1, bgra: vec![1, 2, 3, 4] });
        let mut deduped = vec![];
        dedup_seeded(&mut deduped, Icon { hwnd: 10, uid: 1, seeded: true, ..Default::default() });
        dedup_seeded(&mut deduped, Icon { hwnd: 10, uid: 1, seeded: true, tip: "App".into(), image: Some(img.clone()), callback: 99, ..Default::default() });
        assert_eq!(deduped.len(), 1);
        assert_eq!((deduped[0].tip.as_str(), deduped[0].callback, deduped[0].image.is_some()), ("App", 99, true));

        let mut live = vec![Icon { hwnd: 10, uid: 1, seeded: false, hidden: true, tip: String::new(), image: None, callback: 0, ..Default::default() }];
        assert!(merge_seeded(&mut live, vec![Icon { hwnd: 10, uid: 1, seeded: true, tip: "App".into(), image: Some(img.clone()), callback: 77, ..Default::default() }]));
        assert!(live[0].hidden, "live hidden flag stays authoritative");
        assert_eq!((live[0].tip.as_str(), live[0].callback, live[0].image.is_some()), ("App", 77, true));
        assert!(!merge_seeded(&mut live, vec![Icon { hwnd: 10, uid: 1, seeded: true, tip: "Other".into(), image: Some(img), callback: 88, ..Default::default() }]));
        assert_eq!((live[0].tip.as_str(), live[0].callback), ("App", 77));
    }
    #[test]
    fn seed_gate_debounces_and_fires_on_bar_change() {
        let mut g = SeedGate::default();
        let t0 = Instant::now();
        assert!(g.request(t0, 100, true));
        assert!(!g.request(t0 + Duration::from_millis(200), 100, false), "debounced inside cooldown");
        assert!(!g.take_due(t0 + Duration::from_millis(300)), "trailing scan waits for cooldown");
        assert!(g.request(t0 + Duration::from_millis(200), 200, false), "Explorer taskbar handle changed");
        assert!(!g.request(t0 + Duration::from_millis(500), 200, false));
        assert!(g.take_due(t0 + SEED_COOLDOWN + Duration::from_millis(600)), "trailing scan fires once");
        assert!(!g.take_due(t0 + SEED_COOLDOWN + Duration::from_millis(700)), "only once");
        assert!(g.request(t0 + SEED_COOLDOWN * 2 + Duration::from_millis(1000), 200, false), "cooldown elapsed");
    }
    #[cfg(target_pointer_width = "64")]
    #[test]
    fn explorer_toolbar_wire_layout_matches_windows() {
        assert_eq!(size_of::<TbButton64>(), 32);
        assert_eq!(std::mem::offset_of!(TbButton64, fs_state), 8);
        assert_eq!(std::mem::offset_of!(TbButton64, dw_data), 16);
        assert_eq!(std::mem::offset_of!(TbButton64, i_string), 24);
        assert_eq!(std::mem::offset_of!(ExplorerTrayData, hwnd), 0);
        assert_eq!(std::mem::offset_of!(ExplorerTrayData, uid), 8);
        assert_eq!(std::mem::offset_of!(ExplorerTrayData, callback), 12);
        assert_eq!(std::mem::offset_of!(ExplorerTrayData, hicon), 24);
    }
    #[test]
    #[ignore = "reads live Explorer notification area toolbars"]
    fn seed_from_explorer_live() {
        let icons = read_explorer_icons();
        println!("Seeded {} icons from Explorer:", icons.len());
        for i in &icons {
            println!("  pin_key={} hwnd=0x{:X} uid={} img={} tip={:?}", i.pin_key, i.hwnd, i.uid, i.image.is_some(), i.tip);
        }
        assert!(!icons.is_empty());
    }
    #[test]
    fn raising_after_explorer_reasks_known_callbacks_without_duplicates() {
        let own = 100;
        let explorer = 200;
        let pid = |h: isize| match h {
            42 | 43 => 7,
            50 => 8,
            60 => own,
            70 => explorer,
            _ => 0,
        };
        let ask = reask_after_raise(vec![43, 10], [10, 50], [42, 42, 43, 60, 70, 99], own, explorer, pid);
        assert_eq!(ask, [43, 10, 50, 42], "known callbacks are added once, own/explorer/unknown skipped");
    }
    #[test]
    fn listed_ignores_hidden_but_available_does_not() {
        let img = std::sync::Arc::new(Pixels { w: 1, h: 1, bgra: vec![1, 2, 3, 255] });
        let mut icon = Icon { hwnd: 10, uid: 1, image: Some(img), ..Default::default() };
        assert!(icon.listed() && icon.available());
        icon.hidden = true;
        assert!(icon.listed(), "background area still lists a program-hidden icon");
        assert!(!icon.available(), "pinned bar respects app hidden");
        icon.image = None;
        assert!(!icon.listed() && !icon.available());
    }
    #[test]
    fn setversion_before_add_is_replayed() {
        let mut list = vec![];
        let mut ledger = IconLedger::default();
        let mut sv = wire(SETVERSION, 3, 0, "");
        let mut put = |at: usize, v: u32| sv[8 + at..][..4].copy_from_slice(&v.to_le_bytes());
        put(4, 0x300);
        put(800, 4);
        let sv = parse(&sv).unwrap();
        assert_eq!(go_apply(&mut list, &sv, |_| None, &mut ledger, drop), None);
        let mut add = wire(ADD, 3, NIF_TIP.0, "Chat");
        let mut put = |at: usize, v: u32| add[8 + at..][..4].copy_from_slice(&v.to_le_bytes());
        put(4, 0x300);
        let add = parse(&add).unwrap();
        assert_eq!(go_apply(&mut list, &add, |_| None, &mut ledger, drop), Some(true));
        assert_eq!(list[0].version, 4);
    }
    #[test]
    fn tray_icon_list_is_bounded() {
        let mut list = vec![];
        let mut ledger = IconLedger::default();
        for uid in 0..300u32 {
            let r = parse(&wire(ADD, uid, 0, "")).unwrap();
            let got = apply(&mut list, &r, |_| None, |_| true, &mut ledger, |_| {});
            assert_eq!(got.is_some(), uid < 256);
        }
        assert_eq!(list.len(), 256);
        let modify = parse(&wire(MODIFY, 0, NIF_TIP.0, "updated")).unwrap();
        assert_eq!(go_apply(&mut list, &modify, |_| None, &mut ledger, |_| {}), Some(true));
        assert_eq!(list[0].tip, "updated");
    }
}
