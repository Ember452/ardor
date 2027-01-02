//! The bar: the islands and the pill at rest.
use crate::state::*;
use crate::ui::*;
use ardor_compose::painter::Shared;
use ardor_compose::Align;
use ardor_core::agents::{Maker, Phase};
use ardor_core::bluetooth::{rings, DeviceKind};
use ardor_core::color::{Color, Palette};
use ardor_core::config::{
    Ai, AtRest, Bar, Count, DateShows, Desks, Detail, DiskShows, Edge, GpuShows, Island, ItemSize, Marks, Meters, Percentage, PillWidth, Several, Showing, StartButton, Status, Symbol,
};
use ardor_core::date::{countdown, minutes, Date};
use ardor_core::feeds::Sky;
use ardor_core::folders;
use ardor_core::i18n::{comma, pair, plural, span, tr};
use ardor_core::stash::StashKind;
use ardor_core::usage::{seats, Plan, Window};
use ardor_core::{rect, Rect};
use ardor_platform::media::Cmd;
use ardor_platform::stats::{Disk, Gpu};
use ardor_platform::tray::Pace;

/// How high the islands are, or how wide on an upright bar.
pub fn high(st: &State) -> f32 {
    st.cfg.bar.height
}
/// The same for the pill, when it stands a little higher than the others.
pub fn pill_high(st: &State) -> f32 {
    st.cfg.bar.height + 6.0
}
/// How much of the bar an app takes. A chosen gap sits between the icons; without one the slot keeps the automatic
/// room of the icon and the bar height.
pub fn slot(st: &State) -> f32 {
    match st.cfg.bar.icon_gap {
        gap if gap > 0.0 => st.cfg.bar.icon() + gap,
        _ => (st.cfg.bar.icon() + 10.0).max(42.0),
    }
}
/// The space at both ends of the pill while it names the language of the keyboard, and the most a name can take.
const KEYBOARD_PAD: f32 = 20.0;
const KEYBOARD_NAME: f32 = 320.0;
/// How far the highlight of Start can rise before its island cuts it off.
pub const START_ROOM: f32 = 3.0;
/// The sprite of the mark, among those of the apps, and the picture for it among the chosen ones.
pub const START: &str = "start:";
pub const BIN: &str = "shell:RecycleBinFolder";
/// What is around the picture of a screenshot in the pill.
const SHOT_GAP: f32 = 6.0;
pub const SHOT_ROUND: f32 = 10.0;
/// The most room for what a tray icon says.
const TRAY_WORDS_W: f32 = 260.0;
/// The most room for words of one's own.
const WORDS_W: f32 = 320.0;
pub const CODE_SIZE: (f32, f32) = (400.0, 196.0);

/// Lays things out along the bar: from left to right, or `down`. Without a painter it only measures.
struct Flow<'u, 'a, 'p> {
    ui: Option<&'u mut Ui<'a, 'p>>,
    sh: &'u Shared,
    c: Palette,
    /// How far it has got, and how thick the island is.
    x: f32,
    h: f32,
    down: bool,
    /// The chosen layout of the island, which scales its gaps, and the room kept at both ends.
    mode: ItemSize,
    pad: f32,
    #[cfg(test)]
    drawn: Vec<Rect>,
}
impl<'u, 'a, 'p> Flow<'u, 'a, 'p> {
    /// An island that runs down is as wide as others are high, so texts have a line each.
    fn new(ui: Option<&'u mut Ui<'a, 'p>>, sh: &'u Shared, st: &State, ctx: Ctx, i: Island) -> Flow<'u, 'a, 'p> {
        let down = st.edge_on(ctx.monitor).upright() && (i != Island::Pill || !st.pill_lies(ctx.monitor));
        let h = match i {
            Island::Pill if down => {
                if dot_at_rest(st, &st.pill(ctx.monitor)) {
                    high(st)
                } else {
                    pill_h(st)
                }
            }
            Island::Pill => pill_height(st, ctx.monitor),
            _ => high(st),
        };
        let mode = st.cfg.bar.item_size(i);
        let mut f = Flow { ui, ..Flow::plain(sh, st.pal, h, down) };
        f.set_mode(mode);
        f
    }
    fn plain(sh: &'u Shared, c: Palette, h: f32, down: bool) -> Flow<'u, 'a, 'p> {
        Flow {
            ui: None,
            sh,
            c,
            x: 0.0,
            h,
            down,
            mode: ItemSize::Normal,
            pad: 0.0,
            #[cfg(test)]
            drawn: vec![],
        }
    }
    fn set_mode(&mut self, mode: ItemSize) {
        self.mode = mode;
        self.pad = mode.pad();
        self.x = self.pad;
    }
    fn size(&self) -> (f32, f32) {
        let along = (self.x + self.pad).ceil();
        if self.down {
            (self.h, along)
        } else {
            (along, self.h)
        }
    }
    /// All from there to here, but not the outermost `side` of it.
    fn since(&self, from: f32, side: f32) -> Rect {
        if self.down {
            rect(side, from, self.h - 2.0 * side, self.x - from)
        } else {
            rect(from, side, self.x - from, self.h - 2.0 * side)
        }
    }
    fn add(&mut self, w: f32, f: impl FnOnce(&mut Ui<'a, 'p>, Rect)) {
        let r = if self.down { rect(0.0, self.x, self.h, w) } else { rect(self.x, 0.0, w, self.h) };
        #[cfg(test)]
        self.drawn.push(r);
        if let Some(ui) = &mut self.ui {
            f(ui, r);
        }
        self.x += w;
    }
    fn gap(&mut self, w: f32) {
        self.x += w * self.mode.gap_scale();
    }
    fn text(&mut self, s: &str, size: f32, weight: u16, col: Color) {
        self.sized(s, s, size, weight, col);
    }
    /// Text in the space `like` would take, so that the island does not twitch with every digit.
    fn sized(&mut self, s: &str, like: &str, size: f32, weight: u16, col: Color) {
        if self.down {
            // Smaller, if it has to be, but with the same height.
            let fit = (self.h - 7.0) / self.wide(s, size, weight).max(self.wide(like, size, weight)).max(1.0);
            return self.add((size * 1.2).ceil(), |ui, r| ui.center(s, r, (size * fit.min(1.0) * 4.0).floor().max(32.0) / 4.0, weight, col));
        }
        let w = self.wide(s, size, weight).max(self.wide(like, size, weight)).ceil() + 1.0;
        let sh = self.sh;
        self.add(w, |ui, r| {
            // Each in the middle of the island, two sizes next to each other could be a pixel apart. What is bigger stands alone.
            let up = if size < 14.0 { sh.baseline(s, size, weight) - sh.baseline("0", 13.0, 400) } else { 0.0 };
            ui.text(s, r.offset(0.0, -up), size, weight, col)
        });
    }
    fn wide(&self, s: &str, size: f32, weight: u16) -> f32 {
        self.sh.measure(s, size, weight, None).0
    }
    fn icon(&mut self, glyph: char, size: f32, col: Color) {
        self.add(size + 2.0, |ui, r| ui.p.icon(glyph, r, size, col));
    }
    /// Between a sign and its number. They are closer below each other.
    fn step(&mut self, w: f32) {
        self.x += (if self.down { 2.0 } else { w }) * self.mode.gap_scale();
    }
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, i: Island) -> (f32, f32) {
    let mut f = Flow::new(None, sh, st, ctx, i);
    island(&mut f, st, ctx, i);
    let (w, h) = f.size();
    // A cover alone stays as small as it gets, whatever width was chosen for the rest.
    let short = i == Island::Pill && st.pill(ctx.monitor) == Pill::Media && st.only_cover(ctx.monitor);
    match pill_target(st, ctx).filter(|_| i == Island::Pill && !f.down && !short) {
        Some(to) => (w.max(to), h),
        None => (w, h),
    }
}
/// The width of the pill that is asked for while it says nothing that needs more.
const MEDIUM: f32 = 260.0;
/// How wide the pill is to be, if anything was chosen. A dot and nothing stay as small as they are.
pub fn pill_target(st: &State, ctx: Ctx) -> Option<f32> {
    let small = st.pill(ctx.monitor) == Pill::Idle && matches!(st.cfg.pill.at_rest, AtRest::Dot | AtRest::Nothing);
    let wide = match st.cfg.pill.width {
        PillWidth::AsIs => return None,
        PillWidth::Home => true,
        PillWidth::Medium => false,
        PillWidth::Grows => false,
    };
    // On its way to the wide one, or back.
    let grown = st.pill_grown.filter(|g| st.cfg.pill.width == PillWidth::Grows && g.0 == ctx.monitor).map_or(0.0, |g| g.1);
    let to = if wide { super::home::W } else { MEDIUM + (super::home::W - MEDIUM) * grown };
    (!small).then(|| to.min(ctx.w * 0.9).floor())
}
/// Whether the pill is resting as a single dot, so it aligns with the other islands.
fn dot_at_rest(st: &State, what: &Pill) -> bool {
    *what == Pill::Idle && st.cfg.pill.at_rest == AtRest::Dot
}
/// How much of an upright bar the pill keeps, whatever it says and however large it is for that.
pub fn pill_slot(st: &State, sh: &Shared) -> f32 {
    let what = st.pill_rest();
    let h = if dot_at_rest(st, &what) { high(st) } else { pill_h(st) };
    let mut f = Flow::plain(sh, st.pal, h, true);
    f.set_mode(st.cfg.bar.item_size(Island::Pill));
    brief(&mut f, st, what);
    f.size().1
}
/// How wide the pill is when it lies and says all it has to say, also while it does not.
pub fn pill_width(st: &State, sh: &Shared, ctx: Ctx) -> f32 {
    let mut f = Flow::plain(sh, st.pal, pill_h(st), false);
    f.set_mode(st.cfg.bar.item_size(Island::Pill));
    pill(&mut f, st, ctx, false);
    let opened = match st.music() {
        // Its title was not to be seen before, so it needs a place beside the keys. The words may still be on their way.
        Some(t) if st.cfg.pill.cover && st.pill(ctx.monitor) == Pill::Media => {
            let words = st.cfg.pill.lyrics && t.duration > 0.0 && st.lyrics.as_ref().is_none_or(|l| !l.is_empty());
            match st.cfg.pill.keys {
                true => COVER + title_width(sh, t).max(TITLE).max(if words { lyric_width(ctx).min(BESIDE) } else { 0.0 }) + keys_room(t),
                false if words => COVER + lyric_width(ctx) + WAVE,
                false => 0.0,
            }
        }
        _ => 0.0,
    };
    (f.x + f.pad).max(opened).ceil().max(pill_target(st, ctx).unwrap_or(0.0))
}
/// How high the pill is, or how wide on an upright bar, while it tells nothing that needs more.
pub fn pill_h(st: &State) -> f32 {
    if st.cfg.pill.level {
        high(st)
    } else {
        pill_high(st)
    }
}
pub fn pill_height(st: &State, monitor: isize) -> f32 {
    match st.pill(monitor) {
        Pill::Toast => pill_h(st).max(62.0),
        what if dot_at_rest(st, &what) => high(st),
        _ => pill_h(st),
    }
}
pub fn draw(ui: &mut Ui, i: Island) {
    let (st, ctx) = (ui.st, ui.ctx);
    let (sh, upright) = (ui.p.shared(), st.edge_on(ctx.monitor).upright());
    // The music pill washes its glass in the colour of the cover, softly and only while it shows media.
    let album = (i == Island::Pill && st.pill(ctx.monitor) == Pill::Media).then(|| cover_tint(st)).flatten();
    if let Some(album) = album {
        let a = ui.p.area();
        let round = super::radius(st, &What::Island(i), (a.w, a.h));
        let dark = ui.c.dark;
        let wash = |t: f32| album.alpha(if dark { 0.26 } else { 0.18 } * t);
        ui.p.fill_gradient(a, round, &[(0.0, wash(1.0)), (1.0, wash(0.68))], false);
    }
    if let Some(whole) = whole(st, i, ctx.monitor) {
        let a = ui.p.area();
        let s = ui.spot(a, &whole.0, super::radius(st, &What::Island(i), (a.w, a.h)), whole.1);
        let toast = st.toast.as_ref().filter(|_| i == Island::Pill && st.pill(ctx.monitor) == Pill::Toast);
        s.alt = toast.and_then(|t| super::note::about(st, &t.note, t.to == To::Flash)).unwrap_or(Act::Open(What::Menu(Menu::Bar)));
        if i == Island::TaskView {
            s.alt = Act::Open(What::Menu(Menu::Desktops));
        }
        s.detail = detail(st, i, ctx.monitor);
        s.take = match st.pill(ctx.monitor) {
            Pill::Shot if i == Island::Pill => st.shot.map(|s| s.id),
            Pill::Toast if i == Island::Pill => offered(st),
            _ => None,
        };
        s.tip = match i {
            // A number alone says neither which limit it is nor whether that much is used or left.
            Island::Ai => Some(s.detail.clone()).filter(|d| !d.is_empty()),
            Island::ShowDesktop | Island::Switcher => Some(s.label.clone()),
            Island::TaskView => Some(s.label.clone()),
            Island::StickyNotes => Some(s.label.clone()),
            // What was left out, and which number it is.
            i if i.meter() && (upright || st.cfg.bar.meters != Meters::Full) => Some(format!("{} · {}", s.label, s.detail)),
            Island::ScreenTime | Island::Github | Island::Notifications if upright => Some([s.label.as_str(), &s.detail].join(" · ").trim_end_matches(" · ").into()),
            Island::Pill if st.pill(ctx.monitor) != Pill::Idle => None,
            Island::Pill if st.cfg.pill.at_rest == AtRest::Dot => Some(s.label.clone()),
            Island::Pill if upright => Some(s.detail.clone()),
            _ => None,
        };
    }
    let whole = ui.out.spots.len();
    let mut f = Flow::new(Some(ui), sh, st, ctx, i);
    // What does not fill the width that was asked for stands in its middle. The media fill it, and the picture of a
    // screenshot stays where it flies to.
    if i == Island::Pill && !f.down && !matches!(st.pill(ctx.monitor), Pill::Media | Pill::Shot) {
        if let Some(to) = pill_target(st, ctx) {
            let mut said = Flow::new(None, sh, st, ctx, i);
            island(&mut said, st, ctx, i);
            f.x = ((to - said.size().0) / 2.0).max(0.0).floor() + f.pad;
        }
    }
    island(&mut f, st, ctx, i);
    // The highlights inside are as round as the island around them. Those in the pill stay: some of its buttons have a shape of their own.
    if i != Island::Pill {
        for s in &mut ui.out.spots[whole..] {
            s.glow = s.glow.map(|r| r * st.cfg.look.corners / 100.0);
        }
    }
}

/// The meters, which need no new picture while what they say stays the same.
pub fn meters(st: &State) -> [(u32, String); 6] {
    use super::topic::*;
    [(MEMORY, Island::Memory), (CPU, Island::Cpu), (GPU, Island::Gpu), (DISKS, Island::Disk), (TRAFFIC, Island::Network), (CPU | MEMORY | DISKS, Island::System)].map(|(t, i)| {
        // Each screen may have a card of its own, so all of them count.
        let says = match i {
            Island::Gpu => cards_on_bars(st).map(|g| card_says(st, shows(st, Some(g)))).collect::<Vec<_>>().join(" "),
            _ => detail(st, i, 0),
        };
        (t, says)
    })
}
/// Those with a curve. It moves on even then.
pub fn curves(st: &State) -> u32 {
    use super::topic::*;
    match st.cfg.bar.meters {
        _ if !st.has_horizontal_bar() => 0,
        Meters::Full if cards_on_bars(st).any(|g| shows(st, Some(g)).1 == GpuShows::Load) => CPU | GPU | TRAFFIC,
        Meters::Full => CPU | TRAFFIC,
        _ => 0,
    }
}
/// The letter of all drives together.
const ALL: char = '*';
/// What the disk island is about. Several drives are as busy as the busiest.
pub fn disk(st: &State) -> Option<Disk> {
    let mut all = st.cfg.bar.drives(&st.stats.disks, |d| d.letter).iter().cloned();
    let one = all.next()?;
    Some(all.fold(one, |a, d| Disk { letter: ALL, free: a.free + d.free, total: a.total + d.total, busy: a.busy.max(d.busy), ..a }))
}
/// The graphics card, and what there is to tell about it. Not every one knows its temperature.
fn gpu(st: &State, monitor: isize) -> (Option<&Gpu>, GpuShows) {
    shows(st, st.card_on(monitor))
}
fn shows<'a>(st: &State, g: Option<&'a Gpu>) -> (Option<&'a Gpu>, GpuShows) {
    (g, if g.is_some_and(|g| g.celsius.is_none()) && st.cfg.bar.gpu == GpuShows::Temperature { GpuShows::Load } else { st.cfg.bar.gpu })
}
/// The downloaded file the pill tells about, in the list of what was copied.
pub fn offered(st: &State) -> Option<u64> {
    let To::File(p) = &st.toast.as_ref()?.to else { return None };
    st.stash.items.iter().find(|i| matches!(&i.kind, StashKind::Files(f) if f[..] == [p.clone()])).map(|i| i.id)
}

fn card_says(st: &State, card: (Option<&Gpu>, GpuShows)) -> String {
    match card {
        (None, _) => String::new(),
        (Some(g), GpuShows::Load) => percent(g.load),
        (Some(g), GpuShows::Memory) => percent(part(g.used, g.total)) + comma() + &bytes(g.used),
        (Some(g), GpuShows::Temperature) => g.celsius.map(|t| temperature(st, t)).unwrap_or_default(),
    }
}
/// The cards some island can be about: the first, and those with a screen.
fn cards_on_bars(st: &State) -> impl Iterator<Item = &Gpu> {
    st.stats.gpus.iter().enumerate().filter(|(i, g)| *i == 0 || !g.screens.is_empty()).map(|c| c.1)
}

/// What an island says, in words.
fn detail(st: &State, i: Island, monitor: isize) -> String {
    let s = &st.stats;
    match i {
        Island::System => {
            let mem = if s.mem_total > 0 { percent(part(s.mem_used, s.mem_total)) } else { String::new() };
            let disk_s = disk(st).map(|d| bytes(d.free)).unwrap_or_default();
            [percent(s.cpu), mem, disk_s].into_iter().filter(|x| !x.is_empty()).collect::<Vec<_>>().join(" · ")
        }
        Island::Memory if s.mem_total > 0 => percent(part(s.mem_used, s.mem_total)) + comma() + &bytes(s.mem_used),
        Island::Cpu => percent(s.cpu),
        Island::Gpu => card_says(st, gpu(st, monitor)),
        Island::Disk if st.cfg.bar.disk == DiskShows::Speed => {
            let read: f64 = s.disks.iter().map(|d| d.read).sum();
            let write: f64 = s.disks.iter().map(|d| d.write).sum();
            format!("↓ {}  ↑ {}", speed(&st.cfg.bar, read), speed(&st.cfg.bar, write))
        }
        Island::Disk => disk(st).map_or(String::new(), |d| {
            let which = if d.letter == ALL { String::new() } else { format!("{}: ", d.letter) };
            which
                + &match st.cfg.bar.disk {
                    DiskShows::Free => tr("{} free").replace("{}", &bytes(d.free)),
                    DiskShows::Activity => tr("{} active").replace("{}", &percent(d.busy)),
                    DiskShows::Speed => unreachable!(),
                }
        }),
        Island::Network => format!("{} {}{}{} {}", tr("Download"), speed(&st.cfg.bar, s.down), comma(), tr("Upload"), speed(&st.cfg.bar, s.up)),
        Island::Ai => {
            let all: Vec<_> = on_bar(st)
                .flat_map(|(p, all)| {
                    let b = p.balance.as_ref().filter(|_| all.is_empty()).map(|b| pair(&p.name, tr("{} left").replace("{}", &b.text())));
                    all.into_iter().map(|w| pair(format!("{} {}", p.name, super::widgets::window_name(&w)), limit(&st.cfg.ai, w.used))).chain(b)
                })
                .collect();
            all.join(comma())
        }
        Island::ScreenTime => span(st.screen.total(Date::of(st.now))),
        Island::Notifications => st.unread().to_string(),
        Island::Pill if st.pill(monitor) == Pill::Idle => match &st.weather {
            Some(w) if st.cfg.pill.at_rest == AtRest::Weather => degrees(st, w.temp) + comma() + super::widgets::sky_name(w.sky),
            _ => resting(st),
        },
        _ => String::new(),
    }
}

/// The disk part of the system capsule: how full its ring is, the number, and what the number stands for.
pub fn system_disk(st: &State) -> (f32, String, &'static str) {
    let d = disk(st).unwrap_or_default();
    let used = if d.total > 0 { 1.0 - part(d.free, d.total) } else { 0.0 };
    match st.cfg.bar.disk {
        DiskShows::Free => (used, bytes(d.free), tr("free")),
        DiskShows::Activity => (d.busy, percent(d.busy), tr("Disk")),
        DiskShows::Speed => {
            let read: f64 = st.stats.disks.iter().map(|d| d.read).sum();
            (d.busy, format!("↓ {}", speed(&st.cfg.bar, read)), tr("Speeds"))
        }
    }
}

/// Islands that are one big button: what they are called and what they open.
fn whole(st: &State, i: Island, monitor: isize) -> Option<(String, Act)> {
    let w = |s: &'static str| Some((tr(s).to_string(), Act::Toggle(What::Widget(i))));
    match i {
        Island::Pill => {
            let down = st.edge_on(monitor).upright() && !st.pill_lies(monitor);
            let pill = st.pill(monitor);
            match &pill {
                Pill::Toast => Some(super::note::whole(st.toast.as_ref()?)),
                Pill::Agents => Some(match st.busy_agents()[..] {
                    [a] => (pair(&a.title, doing(a.phase)), Act::Agent(a.id.clone())),
                    [a, ..] if a.by != Maker::T3 => (a.by.name().into(), Act::Agent(a.id.clone())),
                    _ => ("T3 Code".into(), st.t3().map_or(Act::Toggle(What::Home), |a| Act::App(a.id.clone()))),
                }),
                Pill::Hint => Some((st.hint.as_ref().map(|h| format!("{} {}", h.what, h.how).trim().into())?, Act::Toggle(What::Home))),
                Pill::Shot => Some((tr("Screenshot").into(), Act::Open(What::Shot))),
                Pill::Code => Some((pair(tr("Copy"), &st.code.as_ref()?.digits), Act::CopyCode)),
                Pill::Media => Some((st.track.as_ref().map(|t| format!("{} – {}", t.title, t.artist))?, Act::Toggle(st.pill_panel(&pill)))),
                Pill::Volume if !down => None,
                Pill::Volume => Some(match &st.louder {
                    Some(l) => (format!("{} {}", if l.muted { tr("Unmute") } else { tr("Mute") }, st.app_name(&l.app)), Act::MuteApp(l.exe.clone(), !l.muted)),
                    None => (if st.sound.muted { tr("Unmute") } else { tr("Mute") }.into(), Act::Mute),
                }),
                Pill::Light => None,
                _ => {
                    let target = st.pill_panel(&pill);
                    let label = if target == What::Calendar { tr("Calendar") } else { tr("Home") };
                    Some((label.to_string(), Act::Toggle(target)))
                }
            }
        }
        Island::Memory => w("Memory"),
        Island::Cpu => w("Processor"),
        Island::Gpu => w("Graphics card"),
        Island::Disk => w("Disks"),
        Island::Network => w("Network"),
        Island::Ai => w("AI limits"),
        Island::Github => w("GitHub"),
        Island::ScreenTime => w("Screen time"),
        Island::Wallpaper => w("Wallpaper"),
        Island::Notifications => w("Notifications"),
        Island::Switcher => Some((super::settings::island_name(i).into(), Act::Toggle(What::Switcher))),
        Island::TaskView => Some((super::settings::island_name(i).into(), Act::TaskView)),
        Island::StickyNotes => Some((super::settings::island_name(i).into(), Act::Open(What::Menu(Menu::Stickies)))),
        Island::ShowDesktop => Some((super::settings::island_name(i).into(), Act::ShowDesktop)),
        Island::Status | Island::System | Island::Apps | Island::Tray | Island::Desktops => None,
    }
}

/// The AI accounts on the bar, each with the limits that stand for it. One that has none has a balance.
fn on_bar(st: &State) -> impl Iterator<Item = (&Plan, Vec<Window>)> {
    st.accounts.iter().zip(seats(&st.cfg.ai, &st.accounts)).filter(|x| x.1 == Showing::Bar).map(|(p, _)| (p, p.shown(&st.cfg.ai, utc(st))))
}
/// Limits around each other, the first one outside, in this colour until one is nearly used up.
fn limit_rings(ui: &Ui, r: Rect, all: &[Window], radius: f32, width: f32, quiet: Color) {
    for (i, w) in all.iter().enumerate() {
        let (c, v) = (&ui.c, w.used / 100.0);
        let col = if v > 0.8 { load_color(c, v) } else { quiet };
        ui.p.ring(r.cx(), r.cy(), radius - (width + 1.4) * i as f32, width, ui.st.cfg.ai.shown(v), col, load_track(c, v));
    }
}

/// 0–1, also of nothing.
pub fn part(used: u64, total: u64) -> f32 {
    used as f32 / total.max(1) as f32
}
pub fn percent(v: f32) -> String {
    ardor_core::i18n::percent((v.clamp(0.0, 1.0) * 100.0).round() as u32)
}
/// The same with a digit after the point next to nothing and next to all, so that a little is not taken for none.
pub fn fine(v: f32) -> String {
    let p = v.clamp(0.0, 1.0) as f64 * 100.0;
    if p > 0.0 && p < 1.0 || p > 99.0 && p < 100.0 {
        ardor_core::i18n::percent(tenths(p.clamp(0.1, 99.9)))
    } else {
        percent(v)
    }
}
pub fn load_color(c: &Palette, v: f32) -> Color {
    if v > 0.92 {
        c.bad
    } else if v > 0.8 {
        c.warn
    } else {
        c.accent
    }
}
/// The empty part next to it. That is all there is to see of a limit with nothing left, so it has to say so.
pub fn load_track(c: &Palette, v: f32) -> Color {
    if v > 0.8 {
        load_color(c, v).alpha(0.3)
    } else {
        c.track
    }
}
pub fn words(ai: &Ai) -> &'static str {
    if ai.count == Count::Left {
        tr("{} left")
    } else {
        tr("{} used")
    }
}
/// How far a limit is used, in words.
pub fn limit(ai: &Ai, used: f32) -> String {
    words(ai).replace("{}", &fine(ai.shown(used / 100.0)))
}
/// Bytes in a second, told in bits if that is what is wanted.
pub fn speed(bar: &Bar, v: f64) -> String {
    if !bar.bits {
        return format!("{}{}", bytes(v as u64), tr("/s"));
    }
    // Not in steps of 1024: that is how connections are sold and Windows tells their speed.
    let (v, unit) = match v * 8.0 {
        v if v >= 1e9 => (v / 1e9, tr("Gbps")),
        v if v >= 1e6 => (v / 1e6, tr("Mbps")),
        v => (v / 1e3, tr("Kbps")),
    };
    let v = if v >= 100.0 || unit == tr("Kbps") { format!("{v:.0}") } else { tenths(v) };
    format!("{v} {unit}")
}
/// One that is as wide as they usually get, so that the island does not change its size all the time.
fn wide_speed(bar: &Bar) -> String {
    speed(bar, if bar.bits { 11.1e6 } else { 93.1e6 })
}

const PAIR_SIZE: f32 = 10.0;
const PAIR_LINE: f32 = 16.0;

/// Two small lines of a stat, such as the percentage and used memory of the memory island.
/// The top line is a little larger; it is moved down to keep the top edge where it was.
fn stat_pair(f: &mut Flow, top: &str, top_like: &str, bottom: &str, bottom_like: &str) {
    const TOP_SIZE: f32 = 12.0;
    let c = f.c;
    let top_w = f.sh.measure(top, TOP_SIZE, 600, None).0.max(f.sh.measure(top_like, TOP_SIZE, 600, None).0).ceil() + 1.0;
    let bottom_w = f.sh.measure(bottom, PAIR_SIZE, 400, None).0.max(f.sh.measure(bottom_like, PAIR_SIZE, 400, None).0).ceil() + 1.0;
    let w = top_w.max(bottom_w);
    let (top, bottom) = (top.to_string(), bottom.to_string());
    f.add(w, move |ui, r| {
        ui.p.text(&top, rect(r.x, r.cy() - PAIR_LINE + 1.0, w, PAIR_LINE), Ui::style(TOP_SIZE, 600, c.text, Align::Left));
        ui.p.text(&bottom, rect(r.x, r.cy(), w, PAIR_LINE), Ui::style(PAIR_SIZE, 400, c.dim, Align::Left));
    });
}

/// Recent traffic as a small filled curve while the network is up.
fn network_activity(f: &mut Flow, st: &State) {
    const W: f32 = 38.0;
    const H: f32 = 24.0;
    let c = f.c;
    let online = st.net.online;
    let mut hist: Vec<f32> = st.traffic.iter().map(|(d, u)| d + u).collect();
    if hist.len() > 32 {
        hist.drain(..hist.len() - 32);
    }
    let peak = hist.iter().copied().fold(64.0 * 1024.0, f32::max);
    let mut values = vec![0.0f32; 32 - hist.len().min(32)];
    values.extend(hist.iter().map(|v| (v / peak).sqrt().clamp(0.0, 1.0)));
    f.add(W, move |ui, r| {
        if !online {
            ui.p.icon(g::OFFLINE, r, 16.0, c.bad);
            return;
        }
        let area = rect(r.x, r.cy() - H / 2.0 + 2.0, W, H - 4.0);
        ui.p.chart(area, &values, 1.44, c.accent, true);
    });
}

/// Two small lines of network speed, upload above download.
fn net_speed_pair(f: &mut Flow, up: f64, down: f64, bar: &Bar) {
    let c = f.c;
    let glyph_w = ['↑', '↓'].into_iter().map(|g| f.sh.measure(&g.to_string(), PAIR_SIZE, 600, None).0).fold(0.0, f32::max).ceil() + 3.0;
    let like = wide_speed(bar);
    let value_w = f.sh.measure(&like, PAIR_SIZE, 400, None).0.ceil() + 1.0;
    let (up, down) = (speed(bar, up), speed(bar, down));
    f.add(glyph_w + value_w, move |ui, r| {
        let top = r.cy() - PAIR_LINE;
        for (i, (glyph, v)) in [('↑', &up), ('↓', &down)].into_iter().enumerate() {
            let line = rect(r.x, top + i as f32 * PAIR_LINE, r.w, PAIR_LINE);
            ui.p.text(&glyph.to_string(), rect(line.x, line.y, glyph_w, PAIR_LINE), Ui::style(PAIR_SIZE, 600, c.accent, Align::Left));
            ui.p.text(v, rect(line.x + glyph_w, line.y, value_w, PAIR_LINE), Ui::style(PAIR_SIZE, 400, c.text, Align::Left));
        }
    });
}

/// Two small lines of transfer speed, write above read, for the disk island.
fn speed_pair(f: &mut Flow, write: f64, read: f64, bar: &Bar) {
    let c = f.c;
    let glyph_w = ['↑', '↓'].into_iter().map(|g| f.sh.measure(&g.to_string(), PAIR_SIZE, 600, None).0).fold(0.0, f32::max).ceil() + 3.0;
    let like = wide_speed(bar);
    let value_w = f.sh.measure(&like, PAIR_SIZE, 400, None).0.ceil() + 1.0;
    let (up, down) = (speed(bar, write), speed(bar, read));
    f.add(glyph_w + value_w, move |ui, r| {
        let top = r.cy() - PAIR_LINE;
        for (i, (glyph, v)) in [('↑', &up), ('↓', &down)].into_iter().enumerate() {
            let line = rect(r.x, top + i as f32 * PAIR_LINE, r.w, PAIR_LINE);
            ui.p.text(&glyph.to_string(), rect(line.x, line.y, glyph_w, PAIR_LINE), Ui::style(PAIR_SIZE, 600, c.accent, Align::Left));
            ui.p.text(v, rect(line.x + glyph_w, line.y, value_w, PAIR_LINE), Ui::style(PAIR_SIZE, 400, c.text, Align::Left));
        }
    });
}

/// Stands for the graphics card, for which the font has no sign.
const CARD: char = '\0';
fn sign(ui: &Ui, glyph: char, r: Rect, size: f32, col: Color) {
    if glyph != CARD {
        return ui.p.icon(glyph, r, size, col);
    }
    // A board with two fans, and its connector below.
    let k = size / 15.0;
    let (w, line) = (1.2 * k.max(0.8), |x, y, w, h| rect(r.cx() + x * k, r.cy() + y * k, w * k, h * k));
    ui.p.stroke(line(-7.5, -5.0, 15.0, 9.5), 1.8 * k, w, col);
    for x in [-5.7, 0.7] {
        ui.p.stroke(line(x, -2.8, 5.0, 5.0), 2.5 * k, w, col);
    }
    ui.p.fill(line(-5.0, 5.3, 6.5, 1.6), 0.5 * k, col);
}
fn gauge(f: &mut Flow, v: f32, glyph: char) {
    let c = f.c;
    f.add(24.0, |ui, r| {
        ui.p.ring(r.cx(), r.cy(), 11.0, 2.4, v, load_color(&c, v), c.track);
        sign(ui, glyph, r, 10.0, c.dim);
    });
}
/// The last `n` loads.
pub fn curve(ui: &Ui, r: Rect, loads: &std::collections::VecDeque<f32>, n: usize, width: f32) {
    let last = loads.back().copied().unwrap_or(0.0);
    let all: Vec<f32> = std::iter::repeat_n(0.0, n.saturating_sub(loads.len())).chain(loads.iter().skip(loads.len().saturating_sub(n)).copied()).collect();
    ui.p.chart(r, &all, width, load_color(&ui.c, last), true);
}

pub fn sky_glyph(s: Sky, day: bool) -> &'static str {
    match s {
        Sky::Clear if day => "☀️",
        Sky::Clear => "🌙",
        Sky::Partly if day => "⛅",
        Sky::Partly | Sky::Cloudy => "☁️",
        Sky::Fog => "🌫️",
        Sky::Rain => "🌧️",
        Sky::Snow => "🌨️",
        Sky::Storm => "⛈️",
    }
}
fn in_units(st: &State, t: f32) -> (i32, &'static str) {
    let (t, unit) = if st.cfg.weather.units == ardor_core::config::Units::Fahrenheit { (t * 1.8 + 32.0, "°F") } else { (t, "°C") };
    (t.round() as i32, unit)
}
pub fn degrees(st: &State, t: f32) -> String {
    format!("{}°", in_units(st, t).0)
}
/// That of a part of the computer. Beside loads and sizes the unit is part of it.
pub fn temperature(st: &State, t: f32) -> String {
    let (t, unit) = in_units(st, t);
    format!("{t} {unit}")
}
pub fn net_glyph(st: &State) -> char {
    let n = &st.net;
    if n.name.is_empty() {
        g::OFFLINE
    } else if n.wireless {
        g::WIFI[n.bars.min(4) as usize]
    } else {
        g::ETHERNET
    }
}
/// What keeps a connection from the internet.
pub fn cut_off(st: &State) -> Option<&'static str> {
    let n = &st.net;
    (!n.online && !n.name.is_empty()).then(|| if n.portal { tr("Sign-in needed") } else { tr("No internet") })
}
pub fn volume_glyph(st: &State) -> char {
    if st.sound.muted {
        g::MUTE
    } else {
        loud(st.sound.volume)
    }
}
pub fn loud(v: f32) -> char {
    // The steps follow the percentage that is shown, rounded: 0 % is crossed out, from 1 % there is a wave.
    match (v * 100.0).round() as u32 {
        0 => g::MUTE,
        1..=33 => g::VOLUME[1],
        34..=66 => g::VOLUME[2],
        _ => g::VOLUME[3],
    }
}
/// Draws the battery in the style chosen for the bar. The classic one uses the system glyphs; the others are drawn
/// from simple shapes so that they keep their shape at every size and on every theme.
pub fn draw_battery(p: &ardor_compose::Painter, r: Rect, b: &ardor_platform::power::Battery, style: ardor_core::config::BatteryStyle, ink: Color, c: &Palette) {
    use ardor_core::config::BatteryStyle::*;
    if style == Classic {
        p.icon(battery_glyph(b), r, 17.0, ink);
        return;
    }
    let fill = b.percent.min(100) as f32 / 100.0;
    let body = if style == Upright { rect(r.cx() - 5.5, r.cy() - 9.0, 11.0, 15.0) } else { rect(r.cx() - 9.5, r.cy() - 5.5, 16.0, 11.0) };
    let nub = if style == Upright { rect(body.cx() - 2.5, body.y - 2.5, 5.0, 2.5) } else { rect(body.right(), body.cy() - 2.5, 2.5, 5.0) };
    let line = ink.alpha(if c.dark { 0.55 } else { 0.45 });
    p.fill(body, 3.0, line.alpha(0.22));
    p.stroke(body, 3.0, 1.2, line);
    p.fill(nub, 1.0, line);
    match style {
        Segmented => {
            let (gap, cells) = (2.0, 4);
            let cell = (body.w - 4.0 - gap * (cells as f32 - 1.0)) / cells as f32;
            for i in 0..cells {
                if (i as f32 + 0.5) / cells as f32 > fill {
                    break;
                }
                let x = body.x + 2.0 + i as f32 * (cell + gap);
                p.fill(rect(x, body.y + 2.0, cell, body.h - 4.0), 1.0, ink);
            }
        }
        _ => {
            if fill > 0.0 {
                let inner = body.inset(2.0, 2.0);
                if style == Upright {
                    p.fill(rect(inner.x, inner.bottom() - inner.h * fill, inner.w, inner.h * fill), 1.5, ink);
                } else {
                    p.fill(rect(inner.x, inner.y, inner.w * fill, inner.h), 1.5, ink);
                }
            }
        }
    }
    if b.charging {
        let mark = r.center(11.0, 11.0);
        p.fill(mark, 5.5, c.solid.alpha(0.9));
        p.icon(g::BOLT, mark, 9.0, battery_color(b, c, ink));
    } else if b.plugged {
        // Connected, but no longer charging: a small dot on the body says so.
        p.circle(body.right() - 2.5, body.y + 2.5, 1.6, battery_color(b, c, ink));
    }
}

pub fn battery_glyph(b: &ardor_platform::power::Battery) -> char {
    let i = (b.percent as usize + 5) / 10;
    if b.plugged {
        g::CHARGING[i.min(10)]
    } else if b.saver {
        g::SAVER[i.min(10)]
    } else {
        g::BATTERY[i.min(10)]
    }
}

/// What stands out about a battery. `rest` is for one that is simply there.
pub fn battery_color(b: &ardor_platform::power::Battery, c: &Palette, rest: Color) -> Color {
    if b.percent <= 10 && !b.plugged {
        c.bad
    } else if b.saver {
        c.warn
    } else if b.charging {
        c.good
    } else {
        rest
    }
}

pub fn device_glyph(k: DeviceKind) -> char {
    match k {
        DeviceKind::Other => g::BLUETOOTH,
        DeviceKind::Headphones => g::HEADPHONES,
        DeviceKind::Speaker => g::SPEAKER,
        DeviceKind::Keyboard => g::KEYBOARD,
        DeviceKind::Mouse => g::MOUSE,
        DeviceKind::Gamepad => g::GAMEPAD,
        DeviceKind::Phone => g::PHONE,
    }
}
/// The battery of a device is nobody's business until it runs out.
pub fn device_color(percent: u8, c: &Palette) -> Color {
    match percent {
        0..=10 => c.bad,
        11..=Status::LOW => c.warn,
        _ => c.dim,
    }
}

/// The ring around the battery of a device, in colour at every step of the way: red when it is nearly gone, amber at a
/// fifth, and green when it is full, with the colours between them blended for everything in between.
pub fn device_ring(percent: u8, c: &Palette) -> Color {
    let v = percent.min(100) as f32 / 100.0;
    if v <= 0.2 {
        c.bad.mix(c.warn, v / 0.2)
    } else {
        c.warn.mix(c.good, (v - 0.2) / 0.8)
    }
}

/// The symbols that open the quick settings, from left to right.
fn symbols(st: &State) -> Vec<Symbol> {
    let all = [
        (Symbol::Microphone, !st.in_use.microphone.is_empty()),
        (Symbol::Camera, !st.in_use.camera.is_empty()),
        (Symbol::Network, true),
        (Symbol::Sound, true),
        (Symbol::Battery, st.battery.is_some()),
    ];
    all.into_iter().filter(|(s, there)| *there && st.cfg.status.shows(*s)).map(|(s, _)| s).collect()
}
/// Is there always one of them to click on? What is only in use now and then does not count.
pub fn opens_quick(st: &State) -> bool {
    symbols(st).iter().any(|s| !matches!(s, Symbol::Microphone | Symbol::Camera))
}
/// What one symbol says on its own.
fn symbol_text(st: &State, s: Symbol) -> Option<String> {
    let net = || st.net.name.clone() + &cut_off(st).map_or(String::new(), |why| comma().to_string() + why);
    match s {
        Symbol::Microphone => Some(tr("{} is listening").replace("{}", &st.app_name(st.in_use.microphone.first()?))),
        Symbol::Camera => Some(pair(tr("Camera in use"), st.app_name(st.in_use.camera.first()?))),
        Symbol::Network if st.net.flight => Some([tr("Airplane mode"), &net()].join(" ").trim_end().to_string()),
        Symbol::Network if cut_off(st).is_some() => Some(net()),
        Symbol::Network if st.net.name.is_empty() => Some(tr("Not connected").to_string()),
        Symbol::Network => {
            let mut out = st.net.name.clone();
            // The Wi-Fi network it goes through, when something else is the connection in front.
            if let Some(w) = st.net.wifi_name.as_deref().filter(|w| !w.is_empty() && !w.eq_ignore_ascii_case(&out)) {
                if !out.is_empty() {
                    out.push('\n');
                }
                out.push_str(w);
            }
            Some(out)
        }
        Symbol::Sound => Some(volume_words(st)),
        Symbol::Battery => st.battery.as_ref().map(|b| ardor_core::i18n::percent(b.percent) + comma() + &super::quick::battery(b)),
        _ => None,
    }
}
/// What they say, in words.
pub fn status(st: &State) -> Vec<String> {
    let mut out: Vec<String> = if st.cfg.alerts.do_not_disturb { vec![tr("Quiet").to_string()] } else { vec![] };
    out.extend(symbols(st).into_iter().filter_map(|s| symbol_text(st, s)));
    out
}

fn volume_words(st: &State) -> String {
    if st.sound.muted {
        tr("Muted").into()
    } else {
        format!("{} {}", tr("Volume"), percent(st.sound.volume))
    }
}
/// What the pill shows as a level for a moment, in words.
pub fn level_words(st: &State, monitor: isize) -> Option<String> {
    Some(match (st.pill(monitor), &st.louder, st.light) {
        (Pill::Volume, Some(l), _) => format!("{} · {}", st.app_name(&l.app), percent(if l.muted { 0.0 } else { l.volume })),
        (Pill::Volume, None, _) => volume_words(st),
        (Pill::Light, _, Some(l)) => format!("{} {}", tr("Brightness"), percent(l.level)),
        _ => return None,
    })
}

/// The pinned icons, and how many of them a screen has room for. Without the arrow one place is for the number of the others.
fn pinned_tray(st: &State, ctx: Ctx) -> (Vec<usize>, usize) {
    let (pins, slots) = (st.tray_pins(), ((st.edge_on(ctx.monitor).turn((ctx.w, ctx.h)).0 * 0.18 / 32.0) as usize).max(2));
    let visible = if pins.len() > slots && !st.cfg.bar.tray_arrow { slots - 1 } else { pins.len().min(slots) };
    (pins, visible)
}
/// What is behind the arrow.
pub fn other_tray(st: &State, ctx: Ctx) -> Vec<usize> {
    let (pins, visible) = pinned_tray(st, ctx);
    let mut all = if st.cfg.bar.tray_arrow { st.tray_icons() } else { vec![] };
    all.retain(|i| !pins[..visible].contains(i));
    all
}

/// The edge of the screen the bar is at, for what is painted: in a language that is read from right to left the painter turns
/// both sides around, but an upright bar stays where it is.
fn edge(st: &State, monitor: isize) -> Edge {
    match st.edge_on(monitor) {
        Edge::Left if st.rtl => Edge::Right,
        Edge::Right if st.rtl => Edge::Left,
        e => e,
    }
}
/// The middle of a slot, so long along the bar and so deep.
fn cell(slot: Rect, edge: Edge, long: f32, deep: f32) -> Rect {
    let (w, h) = edge.turn((long, deep));
    slot.center(w, h)
}

fn tray(f: &mut Flow, st: &State, ctx: Ctx) {
    let ((pins, visible), arrow) = (pinned_tray(st, ctx), st.cfg.bar.tray_arrow);
    let others = !other_tray(st, ctx).is_empty();
    if pins.is_empty() && !others {
        return;
    }
    let edge = edge(st, ctx.monitor);
    let arc = others && arrow;
    let near = st.tray_near == Some(ctx.monitor);
    f.gap(5.0);
    for &i in &pins[..visible] {
        let Some((name, end)) = st.tray_words(i, ctx.monitor) else {
            f.add(32.0, |ui, r| super::quick::tray_icon(ui, i, r.center(32.0, 32.0)));
            continue;
        };
        let last = f.wide(&end, 12.5, 500).ceil() + 1.0;
        let first = (f.wide(&name, 12.5, 500).ceil() + 1.0).min((TRAY_WORDS_W - last).max(40.0));
        f.add(32.0 + first + last + 8.0, |ui, r| {
            let mut q = r.center(r.w, 32.0);
            super::quick::tray_button(ui, i, q, q.cut_left(32.0));
            ui.text(&name, q.cut_left(first), 12.5, 500, ui.c.text);
            ui.text(&end, q.cut_left(last), 12.5, 500, ui.c.dim);
        });
    }
    if arc {
        f.add(8.0, |ui, r| {
            // The place to open them stays, however faint the arc is at the moment.
            let t = st.tray_arc.clamp(0.0, 1.0);
            let eased = t * t * (3.0 - 2.0 * t);
            if eased > 0.001 && (near || st.tray_near.is_none()) {
                // Along the rounded end of the tray glass, a little inside its border.
                let cap = (high(st) / 2.0).min(24.0) * st.cfg.look.corners / 100.0;
                let radius = (cap - 3.2).max(1.0);
                let (x, y, from, to) = match edge {
                    Edge::Bottom | Edge::Top => (r.right() - cap, r.cy(), 0.25, 0.25),
                    Edge::Left | Edge::Right => (r.cx(), r.bottom() - cap, 0.5, 0.5),
                };
                let half = (6.4 * (0.86 + 0.14 * eased) / radius).min(0.9).asin() / std::f32::consts::TAU;
                ui.p.arc(x, y, radius, 1.0, from - half, to + half, ui.c.faint.alpha(0.26 * eased));
            }
            let q = cell(r, edge, 8.0, 26.0);
            let s = ui.spot(q, tr("In the background"), 11.0, Act::Toggle(What::Widget(Island::Tray)));
            s.alt = Act::Open(What::Quick(Quick::Tray));
            s.tip = Some(tr("In the background").into());
        });
    }
    if visible < pins.len() && !arrow {
        f.add(36.0, |ui, r| {
            let q = cell(r, edge, 36.0, 32.0);
            ui.center(&format!("+{}", pins.len() - visible), q, 12.0, 600, ui.c.dim);
            ui.spot(q, tr("In the background"), 11.0, Act::Toggle(What::Quick(Quick::Main)));
        });
    }
    f.gap(if arc { 0.0 } else { 5.0 });
}

/// What a virtual desktop is called.
pub fn desk_name(st: &State, n: usize) -> String {
    match st.desks.all.get(n).map_or("", |d| &d.name) {
        "" => tr("Desktop {}").replace("{}", &(n + 1).to_string()),
        name => format!("{} · {name}", n + 1),
    }
}
fn desks(f: &mut Flow, st: &State, ctx: Ctx) {
    let (c, edge) = (f.c, st.edge_on(ctx.monitor));
    f.gap(8.0);
    for (n, d) in st.desks.all.iter().enumerate() {
        let on = n == st.desks.shown;
        let w = if st.cfg.bar.desktops == Desks::Numbers || on { 26.0 } else { 18.0 };
        f.add(w, |ui, r| {
            let name = desk_name(st, n);
            let s = ui.spot(cell(r, edge, w, 30.0), &name, 10.0, Act::Desktop(n));
            s.alt = Act::Open(What::Menu(Menu::Desktops));
            s.role = Role::Radio(on);
            s.tip = Some(name);
            if st.cfg.bar.desktops == Desks::Dots {
                let (w, col) = if on { (20.0, c.accent) } else { (7.0, c.faint) };
                // It keeps its identity, so it stretches when it becomes the one that is shown.
                return ui.out.sprites.push(Sprite { key: format!("desk:{}", d.id), r: cell(r, edge, w, 7.0), draw: Drawn::Dot(col), badge: None, magnify: false });
            }
            if on {
                ui.p.fill(r.center(22.0, 22.0), 11.0, c.accent);
            }
            ui.center(&(n + 1).to_string(), r, 12.0, 600, if on { c.on_accent } else { c.dim });
        });
    }
    f.gap(8.0);
}

/// The two rounded windows of Task View: one behind, low on the left, and one in front, high on the right.
fn task_view_boxes(r: Rect) -> (Rect, Rect) {
    let (w, h, shift) = (12.0, 10.0, 4.0);
    let (x, y) = (r.cx() - (w + shift) / 2.0, r.cy() - (h + shift) / 2.0);
    (rect(x, y + shift, w, h), rect(x + shift, y, w, h))
}
/// The mark of Task View in the colours of the bar. In a contrast theme the windows are outlined, so they stay two.
fn task_view(ui: &Ui, r: Rect) {
    let c = ui.c;
    let (back, front) = task_view_boxes(r);
    let round = 2.6;
    match c.edge {
        Some(edge) => {
            ui.p.fill(back, round, c.solid);
            ui.p.stroke(back, round, 1.0, edge);
            ui.p.fill(front, round, c.text);
            ui.p.stroke(front, round, 1.0, c.solid);
        }
        None => {
            ui.p.fill(back, round, c.dim);
            ui.p.fill(front, round, c.text);
        }
    }
}

/// One number with a ring around the sign, or all by itself. Then its colour has to say when it is too much.
fn short(f: &mut Flow, form: Meters, glyph: char, v: f32, says: &str, like: &str) {
    let c = f.c;
    if form == Meters::Number {
        let w = f.wide(says, 13.0, 600).max(f.wide(like, 13.0, 600)).ceil() + 1.0;
        return f.add(w, |ui, r| ui.center(says, r, 13.0, 600, if v > 0.8 { load_color(&c, v) } else { c.text }));
    }
    gauge(f, v, glyph);
    f.step(6.0);
    f.sized(says, like, 13.0, 600, c.text);
}
/// How much of some memory is taken.
fn filled(f: &mut Flow, form: Meters, glyph: char, used: u64, total: u64) {
    let v = part(used, total);
    if form != Meters::Full {
        return short(f, form, glyph, v, &percent(v), &percent(1.0));
    }
    gauge(f, v, glyph);
    f.gap(8.0);
    stat_pair(f, &percent(v), &percent(1.0), &bytes(used), &bytes(total));
}
/// How hard something works, now and lately. `None`: nobody knows.
fn busy(f: &mut Flow, form: Meters, glyph: char, load: Option<f32>, lately: &std::collections::VecDeque<f32>) {
    let (c, says) = (f.c, load.map_or("–".into(), percent));
    if form != Meters::Full {
        return short(f, form, glyph, load.unwrap_or(0.0), &says, &percent(1.0));
    }
    f.add(17.0, |ui, r| sign(ui, glyph, r, 15.0, c.dim));
    f.gap(7.0);
    f.sized(&says, &percent(1.0), 13.0, 600, c.text);
    f.gap(8.0);
    f.add(52.0, |ui, r| curve(ui, rect(r.x, 11.0, r.w, r.h - 22.0), lately, 30, 1.6));
}

fn system_seg<'a, 'p>(f: &mut Flow<'_, 'a, 'p>, tab: u8, label: &str, det: String, form: Meters, draw: impl FnOnce(&mut Flow<'_, 'a, 'p>)) {
    let from = f.x;
    let pad = if f.down {
        5.0
    } else if form == Meters::Number {
        6.0
    } else {
        7.0
    };
    f.gap(pad);
    draw(f);
    f.gap(pad);
    let r = f.since(from, if f.down { 3.5 } else { 3.0 });
    if let Some(ui) = &mut f.ui {
        let sp = ui.spot(r, label, 15.0, Act::SystemTab(tab));
        sp.alt = Act::Open(What::Menu(Menu::Bar));
        sp.tip = Some(if det.is_empty() { label.into() } else { format!("{label} · {det}") });
        sp.detail = det;
    }
}

fn system_capsule(f: &mut Flow, st: &State, form: Meters) {
    let c = f.c;
    let s = &st.stats;
    let cpu_v = s.cpu.clamp(0.0, 1.0);
    let mem_v = part(s.mem_used, s.mem_total);
    let (disk_v, disk_top, disk_sub) = system_disk(st);
    let cpu_text = percent(cpu_v);
    let mem_text = percent(mem_v);
    const GB: u64 = 1 << 30;
    let mem_used_text = bytes(s.mem_used);
    let mem_like = bytes(s.mem_total / GB * GB + GB * 4 / 5);

    let cpu_detail = percent(cpu_v);
    let mem_detail = detail(st, Island::Memory, 0);
    let disk_detail = detail(st, Island::Disk, 0);

    if f.down {
        let ring_row = |f: &mut Flow, v: f32, glyph: char, text: &str| {
            f.add(22.0, |ui, r| {
                ui.p.ring(r.cx(), r.cy(), 10.0, 2.2, v, load_color(&c, v), c.track);
                sign(ui, glyph, r, 9.5, c.dim);
            });
            f.step(2.0);
            f.text(text, 10.5, 600, if v > 0.8 { load_color(&c, v) } else { c.text });
        };
        system_seg(f, 0, tr("Processor"), cpu_detail, form, |f| ring_row(f, cpu_v, g::CPU, &cpu_text));
        f.add(1.0, |ui, r| ui.p.fill(rect(r.x + 10.0, r.y, r.w - 20.0, 1.0), 0.5, c.line));
        system_seg(f, 1, tr("Memory"), mem_detail, form, |f| ring_row(f, mem_v, g::MEMORY, &mem_text));
        f.add(1.0, |ui, r| ui.p.fill(rect(r.x + 10.0, r.y, r.w - 20.0, 1.0), 0.5, c.line));
        system_seg(f, 2, tr("Disks"), disk_detail, form, |f| ring_row(f, disk_v, g::DISK, &disk_top));
        return;
    }

    let hairline = |f: &mut Flow| {
        f.add(1.0, |ui, r| ui.p.fill(rect(r.x, r.cy() - 8.0, 1.0, 16.0), 0.5, c.line));
    };

    if form == Meters::Number {
        let val = |f: &mut Flow, v: f32, text: &str, like: &str| {
            let w = f.wide(text, 12.5, 650).max(f.wide(like, 12.5, 650)).ceil() + 1.0;
            f.add(w, |ui, r| ui.center(text, r, 12.5, 650, if v > 0.8 { load_color(&c, v) } else { c.text }));
        };
        system_seg(f, 0, tr("Processor"), cpu_detail, form, |f| val(f, cpu_v, &cpu_text, &percent(1.0)));
        f.add(4.0, |ui, r| ui.p.circle(r.cx(), r.cy(), 1.5, c.faint));
        system_seg(f, 1, tr("Memory"), mem_detail, form, |f| val(f, mem_v, &mem_text, &percent(1.0)));
        f.add(4.0, |ui, r| ui.p.circle(r.cx(), r.cy(), 1.5, c.faint));
        system_seg(f, 2, tr("Disks"), disk_detail, form, |f| val(f, disk_v, &disk_top, &disk_top));
        return;
    }

    let mini_ring = |f: &mut Flow, v: f32, glyph: char| {
        f.add(22.0, |ui, r| {
            let col = load_color(&c, v);
            ui.p.ring(r.cx(), r.cy(), 10.0, 2.2, v, col, load_track(&c, v));
            sign(ui, glyph, r, 9.5, if v > 0.8 { col } else { c.dim });
        });
    };

    if form == Meters::Compact {
        let compact_seg = |f: &mut Flow, v: f32, glyph: char, text: &str, like: &str| {
            mini_ring(f, v, glyph);
            f.step(4.5);
            f.sized(text, like, 12.5, 600, if v > 0.8 { load_color(&c, v) } else { c.text });
        };
        system_seg(f, 0, tr("Processor"), cpu_detail, form, |f| compact_seg(f, cpu_v, g::CPU, &cpu_text, &percent(1.0)));
        hairline(f);
        system_seg(f, 1, tr("Memory"), mem_detail, form, |f| compact_seg(f, mem_v, g::MEMORY, &mem_text, &percent(1.0)));
        hairline(f);
        system_seg(f, 2, tr("Disks"), disk_detail, form, |f| compact_seg(f, disk_v, g::DISK, &disk_top, &disk_top));
        return;
    }

    system_seg(f, 0, tr("Processor"), cpu_detail, form, |f| {
        mini_ring(f, cpu_v, g::CPU);
        f.step(5.0);
        let w = f.wide(tr("CPU"), 9.5, 550).max(f.wide(&percent(1.0), 12.5, 650)).ceil() + 1.0;
        let col = if cpu_v > 0.8 { load_color(&c, cpu_v) } else { c.text };
        f.add(w, |ui, r| {
            ui.text(tr("CPU"), rect(r.x, r.cy() - 12.5, r.w, 11.0), 9.5, 550, c.dim);
            ui.text(&cpu_text, rect(r.x, r.cy() - 1.5, r.w, 15.0), 12.5, 650, col);
        });
        if st.cfg.bar.system_curve {
            f.step(5.0);
            f.add(26.0, |ui, r| curve(ui, rect(r.x, r.cy() - 7.5, r.w, 15.0), &st.cpu, 24, 1.45));
        }
    });
    hairline(f);
    system_seg(f, 1, tr("Memory"), mem_detail, form, |f| {
        mini_ring(f, mem_v, g::MEMORY);
        f.step(5.0);
        let w = f.wide(&percent(1.0), 12.5, 650).max(f.wide(&mem_used_text, 10.0, 500)).max(f.wide(&mem_like, 10.0, 500)).ceil() + 1.0;
        let col = if mem_v > 0.8 { load_color(&c, mem_v) } else { c.text };
        f.add(w, |ui, r| {
            ui.text(&mem_text, rect(r.x, r.cy() - 12.5, r.w, 15.0), 12.5, 650, col);
            ui.text(&mem_used_text, rect(r.x, r.cy() + 1.5, r.w, 11.5), 10.0, 500, c.dim);
        });
    });
    hairline(f);
    system_seg(f, 2, tr("Disks"), disk_detail, form, |f| {
        mini_ring(f, disk_v, g::DISK);
        f.step(5.0);
        let w = f.wide(&disk_top, 12.5, 650).max(f.wide(disk_sub, 10.0, 500)).ceil() + 1.0;
        let col = if disk_v > 0.88 { load_color(&c, disk_v) } else { c.text };
        f.add(w, |ui, r| {
            ui.text(&disk_top, rect(r.x, r.cy() - 12.5, r.w, 15.0), 12.5, 650, col);
            ui.text(disk_sub, rect(r.x, r.cy() + 1.5, r.w, 11.5), 10.0, 500, c.dim);
        });
    });
}

fn island(f: &mut Flow, st: &State, ctx: Ctx, i: Island) {
    let c = f.c;
    let day = Date::of(st.now);
    match i {
        Island::Pill if f.down => return brief(f, st, st.pill(ctx.monitor)),
        Island::Pill => return pill(f, st, ctx, st.pill(ctx.monitor) == Pill::Media && st.only_cover(ctx.monitor)),
        Island::Apps => return apps(f, st, ctx),
        Island::Tray => return tray(f, st, ctx),
        Island::Desktops => return desks(f, st, ctx),
        Island::TaskView => return f.add(high(st), |ui, r| task_view(ui, r)),
        Island::StickyNotes => return f.add(high(st), |ui, r| ui.p.icon(g::STICKY, r, 17.0, c.text)),
        Island::Switcher => return f.add(high(st), |ui, r| ui.p.icon(g::TASK_VIEW, r, 18.0, c.text)),
        Island::ShowDesktop => return f.add(high(st), |ui, r| ui.p.icon(g::SCREEN, r, 18.0, c.text)),
        Island::Status => {
            f.gap(6.0);
            let chunk = |f: &mut Flow, label: &str, detail: String, tip: Option<String>, act: Act, draw: &mut dyn FnMut(&mut Flow)| {
                let from = f.x;
                // The clickable area goes under what is drawn, so reserve it first.
                let side = if f.down { 7.0 } else { 9.0 };
                f.gap(side);
                draw(f);
                f.gap(side);
                let r = f.since(from, 4.0);
                if let Some(ui) = &mut f.ui {
                    let s = ui.spot(r, label, 16.0, act);
                    s.alt = Act::Open(What::Menu(Menu::Bar));
                    s.detail = detail;
                    s.tip = tip;
                }
            };
            if let Some(w) = st.weather.as_ref().filter(|_| st.cfg.status.shows(Symbol::Weather)) {
                chunk(f, tr("Weather"), degrees(st, w.temp), None, Act::Toggle(What::Weather), &mut |f| {
                    f.text(sky_glyph(w.sky, w.day), 14.0, 400, c.text);
                    f.step(5.0);
                    f.text(&degrees(st, w.temp), 13.0, 600, c.text);
                });
            }
            if let Some(l) = st.keyboard.layout() {
                let act = if st.keyboard.sign.is_some() { Act::KeyboardMode } else { Act::Open(What::Menu(Menu::Keyboard)) };
                chunk(f, tr("Keyboard language"), l.name.clone(), Some(l.name.clone()), act, &mut |f| {
                    // As wide as the widest of them, so that the clock stays where it is.
                    let sign = st.keyboard.sign.unwrap_or(&l.short);
                    let widest = st.keyboard.layouts.iter().map(|l| l.short.as_str()).max_by(|a, b| f.wide(a, 12.5, 600).total_cmp(&f.wide(b, 12.5, 600))).unwrap_or("");
                    let w = f.wide(sign, 12.5, 600).max(f.wide(widest, 12.5, 600)).ceil() + 1.0;
                    f.add(w, |ui, r| ui.center(sign, r, 12.5, 600, c.dim));
                });
                if let Some(spot) = f.ui.as_mut().and_then(|ui| ui.out.spots.last_mut()) {
                    spot.alt = Act::Open(What::Menu(Menu::Keyboard));
                }
            }
            let rings = if st.cfg.status.devices { rings(st.net.battery_devices()) } else { vec![] };
            if !rings.is_empty() {
                let words: Vec<_> = rings.iter().map(|(d, v)| format!("{} {}", d.name, ardor_core::i18n::percent(*v))).collect();
                chunk(f, tr("Batteries of devices"), words.join(comma()), Some(words.join(" · ")), Act::Toggle(What::Quick(Quick::Bluetooth)), &mut |f| {
                    for (n, (d, v)) in rings.iter().enumerate() {
                        f.gap(if n > 0 { 7.0 } else { 0.0 });
                        f.add(20.0, |ui, r| {
                            ui.p.ring(r.cx(), r.cy(), 9.0, 2.0, *v as f32 / 100.0, device_ring(*v, &c), c.track);
                            ui.p.icon(device_glyph(d.kind), r, 9.0, c.text);
                        });
                    }
                });
            }
            let shown = symbols(st);
            let has_sound = shown.contains(&Symbol::Sound);
            let others: Vec<Symbol> = shown.iter().copied().filter(|s| *s != Symbol::Sound).collect();
            if !others.is_empty() || st.cfg.alerts.do_not_disturb {
                // Every symbol says what it is about on its own; a click on any of them still opens the quick settings.
                // Each spot takes a share of the gap that used to sit between the icons, so the island keeps its size.
                let side = 4.0;
                let spot = |f: &mut Flow, label: &str, text: Option<String>, draw: &mut dyn FnMut(&mut Flow)| {
                    let from = f.x;
                    f.gap(side);
                    draw(f);
                    f.gap(side);
                    let r = f.since(from, 4.0);
                    if let Some(ui) = &mut f.ui {
                        let s = ui.spot(r, label, 14.0, Act::Toggle(What::Quick(Quick::Main)));
                        s.alt = Act::Open(What::Menu(Menu::Bar));
                        s.detail = text.clone().unwrap_or_default();
                        s.tip = text.filter(|t| !t.is_empty());
                    }
                };
                f.gap(if f.down { 3.0 } else { 5.0 });
                if st.cfg.alerts.do_not_disturb {
                    // New notices wait quietly; the bell is the only sign of it on the bar.
                    spot(f, tr("Do not disturb"), Some(tr("Quiet").to_string()), &mut |f| f.icon(g::BELL, 13.0, c.dim));
                }
                for s in others.iter() {
                    let label = match s {
                        Symbol::Microphone => tr("Microphone"),
                        Symbol::Camera => tr("Camera in use"),
                        Symbol::Network => tr("Network"),
                        Symbol::Battery => tr("Battery"),
                        _ => tr("Quick settings"),
                    };
                    let text = symbol_text(st, *s);
                    spot(f, label, text, &mut |f| match (s, &st.battery) {
                        (Symbol::Microphone, _) => f.icon(g::MIC, 13.0, c.warn),
                        (Symbol::Camera, _) => f.icon(g::CAMERA, 13.0, c.good),
                        // Wi-Fi can stay on in airplane mode, and then nothing else would tell.
                        (Symbol::Network, _) if st.net.flight => f.icon(g::AIRPLANE, 15.0, c.text),
                        (Symbol::Network, _) => f.icon(net_glyph(st), 15.0, if st.net.online { c.text } else { c.dim }),
                        (Symbol::Battery, Some(b)) => {
                            let style = st.cfg.status.battery_style;
                            let ink = battery_color(b, &c, c.text);
                            f.add(19.0, |ui, r| draw_battery(ui.p, r, b, style, ink, &c));
                            let low = b.percent <= Status::LOW && !b.plugged;
                            let number = match st.cfg.status.battery_percent {
                                Percentage::Always => true,
                                Percentage::Low => low,
                                Percentage::Never => false,
                            };
                            if number {
                                f.step(3.0);
                                f.sized(&ardor_core::i18n::percent(b.percent), &percent(1.0), if f.down { 11.0 } else { 12.5 }, 400, c.dim);
                            }
                        }
                        _ => {}
                    });
                }
                f.gap(if f.down { 3.0 } else { 5.0 });
            }
            if has_sound {
                let words = volume_words(st);
                chunk(f, tr("Sound"), words.clone(), Some(words), Act::Toggle(What::Quick(Quick::Sound)), &mut |f| {
                    f.icon(volume_glyph(st), 15.0, if st.sound.muted { c.dim } else { c.text });
                });
                if let Some(spot) = f.ui.as_mut().and_then(|ui| ui.out.spots.last_mut()) {
                    spot.alt = Act::Open(What::Quick(Quick::Sound));
                }
            }
            // All of a date in numbers is too long for an upright bar.
            let date = st.bar_date(if f.down && st.cfg.status.date != DateShows::Off { DateShows::Day } else { st.cfg.status.date });
            // With everything hidden there would be no island left to click on.
            let clock = st.cfg.status.shows(Symbol::Clock) || date.is_empty() && f.x == 6.0;
            if !clock && date.is_empty() {
                f.gap(6.0);
                return;
            }
            let long = st.long_date(day) + &st.second(day).map_or(String::new(), |d| format!(" · {}", d.full));
            let (name, opens) = if st.cfg.status.calendar { ("Calendar", What::Calendar) } else { ("Home", What::Home) };
            let others = st.other_clocks();
            let detail = [vec![long.clone(), st.clock(minutes(st.now))], others.clone()].concat().join(comma());
            let tip = [vec![ardor_core::i18n::capital(&long)], others].concat().join("\n");
            chunk(f, tr(name), detail, Some(tip), Act::Toggle(opens), &mut |f| {
                let (time, like) = (st.bar_clock(st.now), st.bar_clock(20 * 3600));
                if f.down {
                    return lines(f, if clock { &time } else { "" }, &date);
                }
                if !clock {
                    return f.text(&date, 13.0, 400, c.dim);
                }
                if st.cfg.status.two_lines && !date.is_empty() {
                    let w = f.wide(&date, 11.0, 400).max(f.wide(&time, 12.5, 600)).max(f.wide(&like, 12.5, 600)).ceil() + 1.0;
                    return f.add(w, |ui, r| {
                        ui.center(&time, rect(r.x, r.cy() - 16.0, r.w, 17.0), 12.5, 600, c.text);
                        ui.center(&date, rect(r.x, r.cy() + 1.0, r.w, 14.0), 11.0, 400, c.dim);
                    });
                }
                if !date.is_empty() {
                    f.text(&date, 13.0, 400, c.dim);
                    f.gap(7.0);
                }
                f.sized(&time, &like, 13.5, 600, c.text);
            });
            f.gap(6.0);
            return;
        }
        _ => {}
    }
    let form = match i.meter() {
        true if f.down => Meters::Compact,
        true => st.cfg.bar.meters,
        false => Meters::Full,
    };
    // A ring is as far from the round end as from the edges.
    let (before, after) = match form {
        _ if f.down => (8.0, 9.0),
        Meters::Full => (10.0, 14.0),
        Meters::Compact if i != Island::Network => (8.0, 11.0),
        _ => (12.0, 12.0),
    };
    f.gap(before);
    match i {
        Island::System => system_capsule(f, st, form),
        Island::Memory => filled(f, form, g::MEMORY, st.stats.mem_used, st.stats.mem_total),
        Island::Cpu => busy(f, form, g::CPU, Some(st.stats.cpu), &st.cpu),
        Island::Gpu => match gpu(st, ctx.monitor) {
            (Some(g), GpuShows::Memory) => filled(f, form, CARD, g.used, g.total),
            (Some(Gpu { celsius: Some(t), .. }), GpuShows::Temperature) => {
                if form != Meters::Number {
                    f.gap(12.0 - before);
                    f.add(17.0, |ui, r| sign(ui, CARD, r, 15.0, c.dim));
                    f.step(7.0);
                }
                f.sized(&temperature(st, *t), &temperature(st, 88.0), 13.0, 600, c.text);
            }
            (g, _) => busy(f, form, CARD, g.map(|g| g.load), st.gpu.of(g.map_or(0, |g| g.id))),
        },
        Island::Disk => {
            let d = disk(st).unwrap_or_default();
            let v = if d.total > 0 { 1.0 - part(d.free, d.total) } else { 0.0 };
            match st.cfg.bar.disk {
                DiskShows::Free if form != Meters::Full => short(f, form, g::DISK, v, &bytes(d.free), ""),
                DiskShows::Activity if form != Meters::Full => short(f, form, g::DISK, d.busy, &percent(d.busy), &percent(1.0)),
                DiskShows::Speed if form != Meters::Full || f.down => {
                    let read: f64 = st.stats.disks.iter().map(|d| d.read).sum();
                    let write: f64 = st.stats.disks.iter().map(|d| d.write).sum();
                    if f.down {
                        let says = format!("↓ {}", speed(&st.cfg.bar, read));
                        let like = format!("↓ {}", wide_speed(&st.cfg.bar));
                        short(f, Meters::Compact, g::DISK, 0.0, &says, &like);
                    } else {
                        f.add(24.0, |ui, r| ui.p.icon(g::DISK, r, 15.0, c.dim));
                        f.gap(7.0);
                        speed_pair(f, write, read, &st.cfg.bar);
                    }
                }
                DiskShows::Free => {
                    gauge(f, v, g::DISK);
                    f.gap(8.0);
                    f.text(&bytes(d.free), 13.0, 600, c.text);
                    f.gap(5.0);
                    f.text(tr("free"), 12.5, 400, c.dim);
                }
                DiskShows::Activity => {
                    gauge(f, d.busy, g::DISK);
                    f.gap(8.0);
                    f.sized(&percent(d.busy), &percent(1.0), 13.0, 600, c.text);
                }
                DiskShows::Speed => {
                    let read: f64 = st.stats.disks.iter().map(|d| d.read).sum();
                    let write: f64 = st.stats.disks.iter().map(|d| d.write).sum();
                    gauge(f, d.busy, g::DISK);
                    f.gap(8.0);
                    speed_pair(f, write, read, &st.cfg.bar);
                }
            }
        }
        // The unit has a line of its own.
        Island::Network if f.down => {
            for (way, v) in [('↑', st.stats.up), ('↓', st.stats.down)] {
                let says = speed(&st.cfg.bar, v);
                let (n, unit) = says.rsplit_once(' ').unwrap_or((&says, ""));
                let w = f.wide(n, 12.0, 600).ceil() + 1.0;
                f.gap(if way == '↓' { 4.0 } else { 1.0 });
                f.add(14.0, |ui, r| {
                    let mut l = r.center(w + 9.0, r.h);
                    ui.text(&way.to_string(), l.cut_left(9.0), 11.0, 600, c.accent);
                    ui.text(n, l, 12.0, 600, c.text);
                });
                f.text(unit, 10.0, 400, c.dim);
            }
        }
        // One above the other, and the one that comes in at the bottom.
        Island::Network if form != Meters::Full => {
            let lines = [('↑', st.stats.up, -14.5), ('↓', st.stats.down, 0.5)].map(|(way, v, y)| (way.to_string(), speed(&st.cfg.bar, v), y));
            let w = lines.iter().map(|l| f.wide(&l.1, 11.5, 400)).fold(f.wide(&wide_speed(&st.cfg.bar), 11.5, 400), f32::max).ceil() + 1.0;
            f.add(13.0 + w, |ui, r| {
                for (way, v, y) in &lines {
                    let l = rect(r.x, r.cy() + y, r.w, 14.0);
                    ui.text(way, l, 11.5, 600, c.accent);
                    ui.text(v, rect(l.x + 13.0, l.y, w, l.h), 11.5, 400, c.text);
                }
            });
        }
        Island::Network => {
            network_activity(f, st);
            f.gap(7.0);
            net_speed_pair(f, st.stats.up, st.stats.down, &st.cfg.bar);
        }
        Island::Ai => {
            let cfg = &st.cfg.ai;
            // Small things, quiet until a limit is nearly used up. The rest is a click away.
            let quiet = matches!(cfg.detail, Detail::Rings | Detail::Apart);
            let marks = matches!(cfg.detail, Detail::Apart | Detail::Marks);
            // The rings, their lines, and the mark in them.
            let (size, width, mark) = match (marks, cfg.both) {
                (true, true) => (29.0, 2.2, 11.0),
                (true, false) => (26.0, 2.3, 13.0),
                (false, both) if quiet || both => (23.5, 2.3, 0.0),
                _ => (20.0, 3.0, 0.0),
            };
            let mut all: Vec<_> = on_bar(st).filter(|(p, w)| !w.is_empty() || p.balance.is_some()).map(|(p, w)| (Some(p), w)).collect();
            if cfg.detail == Detail::Rings && !cfg.both {
                let first: Vec<_> = all.iter().filter_map(|x| x.1.first().cloned()).take(3).collect();
                all.retain(|x| x.1.is_empty());
                if !first.is_empty() {
                    all.insert(0, (None, first));
                }
            }
            if all.is_empty() {
                if f.down {
                    f.add(24.0, |ui, r| ui.p.icon(g::BOLT, r, 15.0, c.dim));
                } else {
                    f.icon(g::BOLT, 14.0, c.dim);
                    f.gap(7.0);
                    f.text(tr("AI limits"), 12.5, 400, c.dim);
                }
            }
            let edge = (f.h - size) / 2.0;
            for (i, (p, windows)) in all.iter().enumerate() {
                let ringed = !windows.is_empty();
                match i {
                    0 if quiet && ringed => f.x = edge,
                    0 if !f.down && !ringed => f.x = 12.0,
                    0 => f.gap(if f.down { 3.0 } else { 0.0 }),
                    _ => f.gap(if quiet && ringed { 8.0 } else { 12.0 }),
                }
                let mark = if ringed { mark } else { 16.0 };
                if ringed || marks {
                    f.add(if ringed { size } else { mark }, |ui, r| {
                        limit_rings(ui, r, windows, (size - width) / 2.0, width, if quiet { c.dim } else { c.accent });
                        if let Some(p) = p.filter(|_| marks) {
                            super::marks::draw(ui.p, &p.maker, r.center(mark, mark), c.text);
                        }
                    });
                }
                let Some(p) = p.filter(|_| !(quiet && ringed)) else { continue };
                f.step(if ringed || marks { 7.0 } else { 0.0 });
                if cfg.detail == Detail::Names && !f.down {
                    f.text(&p.name, 12.5, 400, c.dim);
                    f.gap(5.0);
                }
                for (i, w) in windows.iter().enumerate() {
                    f.step(if i > 0 { 6.0 } else { 0.0 });
                    // A limit changes every few minutes, not all the time like a load, so no room is kept for more digits.
                    f.sized(&fine(cfg.shown(w.used / 100.0)), "", 13.0, 600, if i > 0 { c.dim } else { c.text });
                }
                if let Some(b) = p.balance.as_ref().filter(|_| !ringed) {
                    f.text(&b.text(), 13.0, 600, if b.amount > 0.0 { c.text } else { c.bad });
                }
            }
            if quiet && all.last().is_some_and(|x| !x.1.is_empty()) {
                f.x += edge;
                return;
            }
            if !f.down && !all.is_empty() && all.iter().all(|x| x.1.is_empty()) {
                f.gap(12.0);
                return;
            }
        }
        // The week is a line below the number.
        Island::Github if f.down => {
            let (today, week) = week(st, day);
            f.gap(3.0);
            f.icon(g::CODE, 14.0, c.dim);
            f.gap(2.0);
            f.text(&today.to_string(), 13.0, 600, c.text);
            f.gap(4.0);
            f.add(10.0, |ui, r| {
                for (i, level) in week.into_iter().enumerate() {
                    ui.p.fill(rect(r.cx() - 16.5 + 5.0 * i as f32, r.y, 3.0, r.h), 1.5, level_color(&c, level));
                }
            });
            f.gap(4.0);
        }
        Island::Github => {
            let (today, week) = week(st, day);
            f.icon(g::CODE, 14.0, c.dim);
            f.gap(8.0);
            f.text(&today.to_string(), 13.0, 600, c.text);
            f.gap(5.0);
            f.text(tr("today"), 12.5, 400, c.dim);
            f.gap(9.0);
            for (i, level) in week.into_iter().enumerate() {
                f.add(10.0, |ui, r| ui.p.fill(r.center(10.0, 10.0), 3.0, level_color(&c, level)));
                f.gap(if i < 6 { 3.0 } else { 0.0 });
            }
        }
        // Only the app used most, and the hours above the minutes.
        Island::ScreenTime if f.down => {
            for (id, _) in st.screen.top(day, 1) {
                f.add(24.0, |ui, r| ui.picture(&IconRef::App(id), r.center(20.0, 20.0)));
                f.gap(2.0);
            }
            for part in span(st.screen.total(day)).split(' ') {
                f.text(part, 12.5, 600, c.text);
            }
        }
        Island::ScreenTime => {
            for (id, _) in st.screen.top(day, 3) {
                f.add(20.0, |ui, r| ui.picture(&IconRef::App(id), r.center(20.0, 20.0)));
                f.gap(3.0);
            }
            f.gap(5.0);
            f.text(&span(st.screen.total(day)), 13.0, 600, c.text);
        }
        Island::Wallpaper => {
            f.x = 5.0;
            let down = f.down;
            f.add(if down { 30.0 } else { 74.0 }, |ui, r| {
                let r = if down { r.inset(5.0, 0.0) } else { r.inset(0.0, 5.0) };
                match st.desktops.get(&ctx.monitor) {
                    Some(b) => ui.p.image(b, r, r.h / 2.0, 1.0),
                    None => ui.p.fill(r, r.h / 2.0, c.track),
                }
            });
            f.gap(5.0);
            return;
        }
        Island::Notifications if f.down => {
            let n = st.unread();
            f.icon(g::BELL, 15.0, if n > 0 { c.accent } else { c.dim });
            f.gap(2.0);
            f.text(&n.to_string(), 12.5, 600, if n > 0 { c.text } else { c.dim });
        }
        Island::Notifications => {
            let n = st.unread();
            f.gap(2.0);
            f.icon(g::BELL, 15.0, if n > 0 { c.accent } else { c.dim });
            f.gap(6.0);
            f.text(&n.to_string(), 13.0, 600, if n > 0 { c.text } else { c.dim });
        }
        _ => {}
    }
    f.gap(after);
}

/// What was done on GitHub today, and how much on each of the last seven days.
fn week(st: &State, day: Date) -> (u32, [u8; 7]) {
    let on = |d: Date| st.github.iter().find(|x| x.0 == d);
    (on(day).map_or(0, |d| d.2), std::array::from_fn(|i| on(day.add(i as i64 - 6)).map_or(0, |d| d.1)))
}

/// Seconds since 1970 in UTC; the state keeps local time.
pub fn utc(_: &State) -> i64 {
    ardor_platform::util::now()
}
pub fn level_color(c: &Palette, level: u8) -> Color {
    match level {
        0 => c.track,
        n => c.accent.alpha([0.35, 0.55, 0.78, 1.0][(n as usize - 1).min(3)]),
    }
}

/// Where the icon of an app goes.
fn place(r: Rect, icon: f32, edge: Edge) -> Rect {
    let (x, y) = edge.inward(1.0);
    rect(r.cx() - icon / 2.0 + x, r.cy() - icon / 2.0 + y, icon, icon)
}
/// How long a dot is, and the gap between dots, in the Dots marks.
const DOT: f32 = 4.0;
const DOT_GAP: f32 = 3.0;

/// The spans of the marks under an icon, from the middle out: where each begins, relative to the
/// middle of the icon, and how long it is. Neither kind counts past three windows. Dots are dots —
/// one per window, never joined — while Lines keeps one line that grows with the windows.
fn mark_spans(marks: Marks, windows: usize, icon_w: f32) -> Vec<(f32, f32)> {
    let n = windows.min(3);
    match marks {
        Marks::Lines => {
            let w = icon_w * (0.5 + 0.25 * (n.saturating_sub(1) as f32));
            vec![(-w / 2.0, w)]
        }
        Marks::Dots => {
            let total = n as f32 * DOT + (n.saturating_sub(1) as f32) * DOT_GAP;
            (0..n).map(|i| (-total / 2.0 + i as f32 * (DOT + DOT_GAP), DOT)).collect()
        }
        // Off shows a mark only for attention, and that one is the full line.
        Marks::None => vec![(-icon_w / 2.0, icon_w)],
    }
}

/// The place of a mark that begins there along the bar. Icons grow away from the edge of the screen, so it is on the side
/// of the edge.
fn mark(r: Rect, edge: Edge, from: f32, len: f32) -> Rect {
    match edge {
        Edge::Bottom => rect(from, r.bottom() - 6.0, len, 3.4),
        Edge::Top => rect(from, r.y + 2.6, len, 3.4),
        Edge::Left => rect(r.x + 2.6, from, 3.4, len),
        Edge::Right => rect(r.right() - 6.0, from, 3.4, len),
    }
}

/// What the icon of a task is about: its app, or one window when each has its own.
pub struct AppButton {
    pub name: String,
    pub act: Act,
    pub menu: Act,
    key: String,
}
pub fn button(st: &State, t: &ardor_core::tasks::Task) -> AppButton {
    let id = t.id.clone();
    if let Some(f) = folders::of_key(&id).and_then(|f| st.bar_folder(f)) {
        return AppButton { name: f.name.clone(), act: Act::Toggle(What::BarFolder(f.id)), key: id, menu: Act::Open(What::Menu(Menu::BarFolder(f.id))) };
    }
    match st.one(t) {
        Some(w) => AppButton { name: w.title.clone(), act: Act::One(id.clone(), w.hwnd), key: st.icon_of(&id, w.hwnd), menu: Act::Open(What::Menu(Menu::One(id, w.hwnd))) },
        None => AppButton { name: st.app_name(&id), act: Act::App(id.clone()), key: id.clone(), menu: Act::Open(What::Menu(Menu::App(id))) },
    }
}

/// The picture of a button: of its app, or of the first ones in a folder.
pub fn picture(st: &State, t: &ardor_core::tasks::Task, name: &str) -> Drawn {
    let one = |id: &str, name: &str| st.app_icon(id).map_or_else(|| Drawn::Letter(name.into()), |b| Drawn::Icon(b, 1.0));
    match folders::of_key(&t.id).and_then(|f| st.bar_folder(f)) {
        Some(f) => Drawn::Folder(f.apps.iter().take(4).map(|a| one(a, &st.app_name(a))).collect()),
        // A pin that stands for more than a program, as one of the consoles, shows the icon of its shortcut.
        None => match (st.app_icon(st.task_icon(t)), t.windows.len() > 1) {
            (Some(b), true) => Drawn::Stack(b),
            (Some(b), false) => Drawn::Icon(b, 1.0),
            (None, _) => Drawn::Letter(name.into()),
        },
    }
}

/// How wide the title next to an icon is, and all of them together. They share what the icons leave of a good part of the
/// screen, and go when that is too little to read.
pub fn titles(st: &State, ctx: Ctx) -> (f32, f32) {
    if !st.cfg.bar.titles || st.cfg.bar.several != Several::Apart || st.edge_on(ctx.monitor).upright() {
        return (0.0, 0.0);
    }
    let all = st.tasks_on(ctx.monitor);
    let n = all.iter().filter(|t| titled(t)).count() as f32;
    let each = ((ctx.w * 0.42 - all.len() as f32 * slot(st)) / n.max(1.0)).min(130.0).floor();
    if each < 44.0 {
        (0.0, 0.0)
    } else {
        (each, each * n)
    }
}

/// A folder is no window, whatever is open in it.
fn titled(t: &ardor_core::tasks::Task) -> bool {
    !t.windows.is_empty() && folders::of_key(&t.id).is_none()
}

/// Cut off the parts of a button at either end that are not in sight, so they take no clicks meant for Start or "More apps".
fn app_hit(mut hit: Rect, clip: Option<(Rect, usize)>) -> Option<Rect> {
    if let Some((r, _)) = clip {
        let (right, bottom) = (hit.right().min(r.right()), hit.bottom().min(r.bottom()));
        (hit.x, hit.y) = (hit.x.max(r.x), hit.y.max(r.y));
        (hit.w, hit.h) = (right - hit.x, bottom - hit.y);
    }
    (hit.w > 0.0 && hit.h > 0.0).then_some(hit)
}

fn apps(f: &mut Flow, st: &State, ctx: Ctx) {
    let (c, edge) = (f.c, edge(st, ctx.monitor));
    let (icon, slot) = (st.cfg.bar.icon(), slot(st));
    // What lights up under the pointer goes with the icon, and leaves a little of the bar.
    let lit = |h: f32| h.max(icon + 4.0).min(f.h - 2.0);
    // Start rises a little when it is pressed, and its highlight with it, so its highlight keeps that room inside the bar.
    let (lit, low) = (lit(34.0), lit(32.0).min(f.h - 8.0));
    f.gap(5.0);
    let tasks = st.tasks_on(ctx.monitor);
    // Without the button there has to be another way to Start, and something else on the island.
    let start = st.cfg.bar.start_button;
    if start != StartButton::Hidden || !st.cfg.general.win_key || tasks.is_empty() {
        f.add(slot, |ui, r| {
            let a = cell(r, edge, slot - 6.0, low);
            let draw = match start {
                StartButton::Squares => Drawn::Squares,
                StartButton::Picture => st.cfg.bar.icons.get(START).and_then(|p| st.icon(p)).map_or(Drawn::Mark, |b| Drawn::Icon(b, 1.0)),
                _ => Drawn::Mark,
            };
            ui.out.sprites.push(Sprite { key: START.into(), r: a.center(icon, icon), draw, badge: None, magnify: true });
            let s = ui.spot(a, tr("Start"), 11.0, Act::Toggle(What::Start));
            s.alt = Act::Open(What::Menu(Menu::System));
            s.pic = Some(START.into());
        });
    }
    let n = tasks.len().min(ctx.apps);
    let overflow = n < tasks.len();
    // With overflow each app has a slot of the same width, so neither the island nor the buttons at its ends move while scrolling.
    let title = if overflow { 0.0 } else { titles(st, ctx).0 };
    let start = st.app_start(ctx, tasks.len());
    let (left, right) = (f.x, f.x + n as f32 * slot);
    // Keep a screen of icons ready at either side, for the compositor to move into the clip while scrolling fast.
    let first = (start.floor() as usize).saturating_sub(n);
    let end = tasks.len().min(start.ceil() as usize + 2 * n);
    if overflow {
        f.x = right;
        let clip = f.since(left, 0.0);
        if let Some(ui) = &mut f.ui {
            ui.out.app_strip = Some((clip, tasks.len()));
            ui.p.clip(clip);
        }
        f.x = left + (first as f32 - start) * slot;
    }
    let fh = f.h;
    for (i, t) in tasks.iter().enumerate().take(end).skip(first) {
        let title = if titled(t) { title } else { 0.0 };
        f.add(slot + title, |ui, all| {
            let r = rect(all.x, all.y, all.w - title, all.h);
            let AppButton { name, act, menu, key } = button(st, t);
            let on = t.windows.contains(&st.active);
            let recent = |t: &ardor_core::tasks::Task| t.windows.is_empty() && !t.pinned;
            if recent(t) && (i == 0 || !recent(&tasks[i - 1])) {
                let line = if edge.upright() { rect(all.cx() - 9.0, all.y - 0.5, 18.0, 1.0) } else { rect(all.x - 0.5, all.cy() - 9.0, 1.0, 18.0) };
                ui.p.fill(line, 0.5, c.track);
            }
            if title > 0.0 {
                ui.out.sprites.push(Sprite {
                    key: format!("title:{key}"),
                    r: rect(r.right() - 2.0, r.y, title - 6.0, r.h),
                    draw: Drawn::Label(name.clone(), if on { 600 } else { 400 }, if on { c.text } else { c.dim }),
                    badge: None,
                    magnify: false,
                });
            }
            let alert = st.alert(t);
            let progress = st.progress(t);
            let badge = st.badge(t);
            if let Some(hit) = app_hit(cell(all, edge, slot + title - 4.0, lit), ui.out.app_strip) {
                let open = if t.windows.is_empty() || key != t.id { String::new() } else { comma().to_string() + &plural(t.windows.len() as u64, "window", "windows") };
                let s = ui.spot(hit, &format!("{name}{open}"), 11.0, act);
                s.alt = menu;
                let far = progress.map(|p| ardor_core::i18n::percent(p.percent));
                s.tip = st.cfg.bar.labels.then(|| far.as_ref().map_or(name.clone(), |p| format!("{name} · {p}")));
                s.drag = Some(key.clone());
                s.pic = s.drag.clone();
                s.detail = match (far, &badge) {
                    (Some(p), _) => p,
                    (_, Some(Badge::Number(n))) => n.clone(),
                    _ if alert => tr("Wants your attention").into(),
                    _ if folders::of_key(&t.id).is_some() => tr("Folder").into(),
                    _ => String::new(),
                };
            }
            let icon = place(r, icon, edge);
            let mut draw = picture(st, t, &name);
            // Letting go now would make the two a folder, or put the held one into this.
            let grouping = st.group_onto.as_ref().is_some_and(|(onto, sure)| *sure && *onto == t.id);
            if grouping {
                if !matches!(draw, Drawn::Folder(_)) {
                    draw = Drawn::Folder(vec![draw]);
                }
                ui.p.fill(cell(r, edge, slot - 4.0, (lit + 2.0).min(fh - 2.0)), 12.0, c.accent.alpha(0.34));
            }
            ui.out.sprites.push(Sprite { key: key.clone(), r: icon, draw, badge, magnify: true });
            if alert {
                ui.p.fill(cell(r, edge, slot - 6.0, lit), 11.0 * st.cfg.look.corners / 100.0, c.warn.alpha(0.22));
            }
            if let Some(p) = progress {
                // The dot grows along a line below it, or next to it from the bottom up. It comes first, since each goes
                // beneath the ones before.
                let col = match p.pace {
                    Pace::Going => c.accent,
                    Pace::Paused => c.warn,
                    Pace::Failed => c.bad,
                };
                let mut line = |key: String, w, col| {
                    let from = if edge.upright() { icon.bottom() - w } else { icon.x };
                    ui.out.sprites.push(Sprite { key, r: mark(r, edge, from, w), draw: Drawn::Dot(col), badge: None, magnify: false })
                };
                line(format!("dot:{key}"), (icon.w * p.percent as f32 / 100.0).max(4.0), col);
                line(format!("line:{key}"), icon.w, c.faint.alpha(c.faint.a * 0.6));
            } else if !t.windows.is_empty() && (alert || st.cfg.bar.marks != Marks::None) {
                let col = if alert {
                    c.warn
                } else if on {
                    c.accent
                } else {
                    c.faint
                };
                let middle = edge.turn(r.center_point()).0;
                for (i, (from, len)) in mark_spans(st.cfg.bar.marks, t.windows.len(), icon.w).into_iter().enumerate() {
                    let key = if i == 0 { format!("dot:{key}") } else { format!("dot:{key}#{i}") };
                    ui.out.sprites.push(Sprite { key, r: mark(r, edge, middle + from, len), draw: Drawn::Dot(col), badge: None, magnify: false });
                }
            }
        });
    }
    if overflow {
        f.x = right;
        if let Some(ui) = &mut f.ui {
            ui.p.unclip();
        }
        f.add(slot, |ui, r| {
            let first = start.round() as usize;
            let alert = tasks[..first].iter().chain(&tasks[first + n..]).any(|t| st.alert(t));
            ui.p.icon(g::MORE, r, 16.0, if alert { c.warn } else { c.dim });
            ui.spot(cell(r, edge, slot - 6.0, low), tr("More apps"), 11.0, Act::Toggle(What::Widget(Island::Apps)));
        });
    }
    if st.cfg.bar.recycle_bin {
        f.add(slot, |ui, r| {
            ui.p.icon(g::DELETE, r, 18.0, c.dim);
            let s = ui.spot(cell(r, edge, slot - 4.0, lit), tr("Recycle Bin"), 11.0, Act::Url(BIN.into()));
            s.alt = Act::Open(What::Menu(Menu::RecycleBin));
            s.tip = st.cfg.bar.labels.then(|| tr("Recycle Bin").into());
        });
    }
    f.gap(5.0);
}

/// What an agent is up to.
pub fn doing(p: Phase) -> &'static str {
    match p {
        Phase::Question => tr("Waiting for your answer"),
        Phase::Approval => tr("Waiting for your permission"),
        Phase::Failed => tr("Stopped by an error"),
        Phase::Done => tr("Finished"),
        Phase::Working | Phase::Idle => tr("At work"),
    }
}
pub fn greeting(st: &State) -> String {
    let hello = match minutes(st.now) / 60 {
        5..=11 => tr("Good morning"),
        12..=17 => tr("Good afternoon"),
        18..=22 => tr("Good evening"),
        _ => tr("Good night"),
    };
    let name = if st.cfg.general.name.is_empty() { st.user.split(' ').next().unwrap_or("") } else { &st.cfg.general.name };
    if name.is_empty() {
        hello.into()
    } else {
        format!("{hello}{}{name}", comma())
    }
}
/// What the pill says while nothing is going on.
fn resting(st: &State) -> String {
    match st.cfg.pill.at_rest {
        AtRest::Date | AtRest::Weather => ardor_core::i18n::capital(&st.long_date(Date::of(st.now))),
        AtRest::Words if !st.cfg.pill.words.trim().is_empty() => st.cfg.pill.words.trim().into(),
        _ => greeting(st),
    }
}
/// The colour of the album cover, when it is wanted, there is one, and the palette lets it show.
fn cover_tint(st: &State) -> Option<Color> {
    st.cover.as_ref().and_then(|c| c.2).filter(|_| st.cfg.look.album_colour && st.pal.edge.is_none())
}
/// The colour of the album cover, if that is wanted and there is one.
pub fn music_color(st: &State) -> Color {
    cover_tint(st).unwrap_or(st.pal.accent)
}

/// A translucent tint behind the cover and words, clipped to the played part but drawn in the
/// pill's full shape so only the outer corners are rounded.
fn music_background(ui: &mut Ui, st: &State, t: &ardor_platform::media::Track, upright: bool) {
    let area = ui.p.area();
    let Some(played) = ardor_core::layout::played_area(area, t.now(), t.duration, upright) else { return };
    let radius = super::radius(st, &What::Island(Island::Pill), (area.w, area.h));
    ui.p.clip(ui.fixed(played, area));
    ui.p.fill(area, radius, music_color(st).alpha(0.18));
    ui.p.unclip();
}

/// What is around the picture of a screenshot in the pill.
fn shot_gap(st: &State) -> f32 {
    SHOT_GAP - if st.cfg.pill.level { 1.0 } else { 0.0 }
}
/// Where the picture of a screenshot sits in the pill.
pub fn shot_place(st: &State) -> Option<Rect> {
    let p = st.stash.get(st.shot?.id)?.picture?;
    let gap = shot_gap(st);
    let h = pill_h(st) - 2.0 * gap;
    let w = (h * p.w as f32 / p.h.max(1) as f32).clamp(h, 64.0).round();
    Some(rect(gap, gap, w, h))
}

/// How wide a key of the music is, what is before the title, and the least of a title beside the keys.
const KEY: f32 = 30.0;
const COVER: f32 = 48.0;
const TITLE: f32 = 40.0;
/// The keys with what is around them, and the wave with what is around it.
const KEYS: f32 = 3.0 * KEY + 14.0;
const WAVE: f32 = 56.0;

fn keys_room(t: &ardor_platform::media::Track) -> f32 {
    if t.can_prev || t.can_next {
        KEYS
    } else {
        KEY + 14.0
    }
}
fn title_width(sh: &Shared, t: &ardor_platform::media::Track) -> f32 {
    let w = sh.measure(&t.title, 13.0, 600, None).0.max(sh.measure(&t.artist, 11.5, 400, None).0).ceil() + 2.0;
    w.clamp(60.0, 210.0)
}
/// The cover of what plays, or the player that has none.
fn cover(ui: &mut Ui, r: Rect) {
    let r = r.center(30.0, 30.0);
    match (&ui.st.cover, &ui.st.track) {
        (Some(k), _) => ui.p.image(&k.1, r, 9.0, 1.0),
        (None, Some(t)) => ui.picture(&IconRef::App(t.app.clone()), r),
        _ => {}
    }
}

/// A title and a smaller line below it, together in the middle of the pill.
fn two_lines(r: Rect) -> (Rect, Rect) {
    (rect(r.x, r.cy() - 17.0, r.w, 18.0), rect(r.x, r.cy(), r.w, 16.0))
}

fn song(ui: &mut Ui, st: &State, t: &ardor_platform::media::Track, r: Rect) {
    let c = ui.c;
    let full = ui.p.measure(&t.title, 13.0, 600);
    let (above, below) = two_lines(r);
    let (title, artist) = if t.artist.is_empty() { (r, None) } else { (above, Some(below)) };
    // Title and artist lean towards the cover colour, lightly enough to stay crisp on dark and light glass.
    let (title_col, artist_col) = match cover_tint(st) {
        Some(album) => (c.text.mix(album, 0.30).alpha(c.text.a), c.dim.mix(album, 0.22).alpha(c.dim.a)),
        None => (c.text, c.dim),
    };
    let style = Ui::style(13.0, 600, title_col, Align::Left);
    if full > r.w && st.cfg.look.marquee && st.moves() && !st.saving() {
        ui.out.marquee = Some((title, t.title.clone(), style));
    } else {
        ui.p.text(&t.title, title, style);
    }
    if let Some(a) = artist {
        ui.text(&t.artist, a, 11.5, 400, artist_col);
    }
}

/// How wide the words of a song may be. One width for all of them, or the neighbours would move with every line.
const LYRIC: f32 = 300.0;
/// The most room for them beside the keys, or a cover alone would become wider than the pill that always shows them, and the least.
const BESIDE: f32 = 230.0;
const LINE: f32 = 160.0;
fn lyric_width(ctx: Ctx) -> f32 {
    LYRIC.min(ctx.w * 0.16)
}
/// Whether the pill of that screen shows the words of the song. Where there is only the cover they come with the pointer, and a pause
/// does not take them away from it.
pub fn singing(st: &State, monitor: isize) -> bool {
    let Some(t) = st.music() else { return false };
    if !st.lyrics.as_ref().is_some_and(|l| !l.is_empty()) {
        return false;
    }
    if !st.cfg.pill.cover {
        return t.playing;
    }
    let there = |k: &Keys| k.monitor == monitor && (!st.cfg.pill.keys || k.width - COVER - keys_room(t) >= LINE);
    st.keys.as_ref().is_some_and(there)
}
/// Whether the pill keeps room for the words: while they play, and while they are still being fetched. A song without
/// lyrics goes back to its title. With only the cover they come only while it is open.
pub fn lyric_room(st: &State, monitor: isize) -> bool {
    let waiting =
        st.cfg.pill.lyrics && st.music().is_some_and(|t| t.duration > 0.0 && if st.cfg.pill.cover { st.keys.as_ref().is_some_and(|k| k.monitor == monitor) } else { t.playing }) && st.lyrics.is_none();
    singing(st, monitor) || waiting
}
fn sung(ui: &mut Ui, st: &State, t: &ardor_platform::media::Track, r: Rect) {
    let line = st.line().and_then(|i| Some(st.lyrics.as_ref()?.get(i)?.text.as_str())).filter(|l| !l.is_empty());
    let (line, below) = match line {
        Some(l) => (l, String::new()),
        None => (t.title.as_str(), t.artist.clone()),
    };
    // A long line is written smaller before it is cut short.
    let size = [13.5, 12.5, 11.5].into_iter().find(|s| ui.p.measure(line, *s, 600) <= r.w).unwrap_or(11.5);
    let high = if below.is_empty() { r.center(r.w, 22.0) } else { rect(r.x, r.cy() - 18.0, r.w, 20.0) };
    let below_col = match cover_tint(st) {
        Some(album) => ui.c.dim.mix(album, 0.22).alpha(ui.c.dim.a),
        None => ui.c.dim,
    };
    ui.out.verse = Some((high, line.into(), Ui::style(size, 600, ui.c.text, Align::Center)));
    if !below.is_empty() {
        ui.center(&below, rect(r.x, r.cy() + 1.0, r.w, 15.0), 11.0, 400, below_col);
    }
}
/// `short`: of the music only its cover.
fn pill(f: &mut Flow, st: &State, ctx: Ctx, short: bool) {
    let now = st.pill(ctx.monitor);
    let wide = if matches!(now, Pill::Volume | Pill::Light | Pill::Hint) {
        let mut below = Flow::plain(f.sh, f.c, f.h, false);
        below.mode = f.mode;
        pill_says(&mut below, st, ctx, st.pill_below(ctx.monitor), 0.0, short);
        below.x.ceil()
    } else {
        0.0
    };
    pill_says(f, st, ctx, now, wide, short);
}
fn pill_says(f: &mut Flow, st: &State, ctx: Ctx, what: Pill, wide: f32, short: bool) {
    match what {
        Pill::Media if short => f.add(f.h, cover),
        _ => says(f, st, ctx, what, wide),
    }
}
/// What comes up only for a moment stays as `wide` as what was there, as far as it can, so that the neighbours keep their places.
/// Only the language of the keyboard is as wide as its name.
fn says(f: &mut Flow, st: &State, ctx: Ctx, what: Pill, wide: f32) {
    let c = f.c;
    match what {
        Pill::Idle => match (st.cfg.pill.at_rest, &st.weather) {
            // As round as it gets, and the same height as the islands beside it.
            (AtRest::Dot, _) => f.add(high(st), |ui, r| ui.p.circle(r.cx(), r.cy(), 3.5, c.accent)),
            (AtRest::Weather, Some(w)) => {
                f.gap(16.0);
                f.text(sky_glyph(w.sky, w.day), 16.0, 400, c.text);
                f.gap(8.0);
                f.text(&degrees(st, w.temp), 13.5, 600, c.text);
                f.gap(8.0);
                f.text(super::widgets::sky_name(w.sky), 12.5, 400, c.dim);
                f.gap(18.0);
            }
            _ => {
                let words = resting(st);
                let w = f.sh.measure(&words, 13.5, 600, None).0.ceil() + 1.0;
                f.gap(18.0);
                f.add(8.0, |ui, r| ui.p.circle(r.cx(), r.cy(), 3.5, c.accent));
                f.gap(9.0);
                f.add(w.min(WORDS_W), |ui, r| ui.text(&words, r, 13.5, 600, c.text));
                if st.cfg.alerts.do_not_disturb {
                    f.gap(10.0);
                    f.icon(g::BELL, 13.0, c.dim);
                    f.gap(6.0);
                    f.text(tr("Quiet"), 12.5, 400, c.dim);
                }
                f.gap(20.0);
            }
        },
        Pill::Agents => {
            let list = st.busy_agents();
            let Some(a) = list.first() else { return };
            let waits = a.phase.waits();
            f.gap(11.0);
            f.add(26.0, |ui, r| match st.app_by(a.by) {
                Some(a) => ui.picture(&IconRef::App(a.id.clone()), r.center(26.0, 26.0)),
                None if a.by != Maker::T3 => super::marks::draw(ui.p, a.by.name(), r.center(20.0, 20.0), c.text),
                None => ui.p.icon(g::CODE, r, 16.0, c.dim),
            });
            f.gap(10.0);
            let n = list.len() as u64;
            let title = match n {
                1 => a.title.clone(),
                _ if waits => plural(n, "agent waits for you", "agents wait for you"),
                _ => plural(n, "agent at work", "agents at work"),
            };
            let w = f.sh.measure(&title, 13.0, 600, None).0.ceil() + 2.0;
            f.add(w.clamp(60.0, 230.0), |ui, r| {
                if n > 1 {
                    return ui.text(&title, r, 13.0, 600, if waits { c.warn } else { c.text });
                }
                let (above, below) = two_lines(r);
                ui.text(&title, above, 13.0, 600, c.text);
                ui.text(doing(a.phase), below, 11.5, 400, if waits { c.warn } else { c.dim });
            });
            f.gap(18.0);
        }
        Pill::Media => {
            let Some(t) = &st.track else { return };
            if st.cfg.pill.fills_progress(c.edge.is_some()) {
                f.add(0.0, |ui, _| music_background(ui, st, t, false));
            } else if st.cfg.pill.progress && t.duration > 0.0 {
                f.add(0.0, |ui, _| {
                    // Along the straight part of the edge.
                    let a = ui.p.area();
                    let line = rect(a.h / 2.0, a.h - if st.cfg.pill.level { 3.0 } else { 4.5 }, a.w - a.h, 2.0);
                    ui.p.fill(line, 1.0, c.track);
                    ui.p.fill(ui.fixed(rect(line.x, line.y, (line.w * (t.now() / t.duration) as f32).max(2.0), line.h), line), 1.0, music_color(st));
                });
            }
            f.gap(8.0);
            f.add(30.0, cover);
            f.gap(10.0);
            let target = pill_target(st, ctx).unwrap_or(0.0);
            // What is left of a chosen width goes to the title, so that the wave stays at the end.
            let shown = title_width(f.sh, t).max(target - (COVER + WAVE));
            let Some(keys) = st.keys.filter(|k| k.monitor == ctx.monitor && st.cfg.pill.keys) else {
                if lyric_room(st, ctx.monitor) {
                    f.add(lyric_width(ctx).max(target - (COVER + WAVE)), |ui, r| sung(ui, st, t, r));
                } else {
                    f.add(shown, |ui, r| song(ui, st, t, r));
                }
                f.gap(14.0);
                f.add(26.0, |ui, r| ui.out.wave = Some((r.center(26.0, 20.0), music_color(st))));
                f.gap(16.0);
                return;
            };
            // The keys take the place of the wave, and what else they need from the title. They end at the same place with every
            // song, so that nobody has to look for them. A title with too little room for it is left out.
            // A video on its own leads nowhere, so there is only one key.
            let count = if t.can_prev || t.can_next { 3.0 } else { 1.0 };
            let left = (keys.width - COVER - count * KEY - 14.0).max(0.0);
            let words = st.cfg.pill.cover && singing(st, ctx.monitor);
            f.add(left, |ui, r| {
                if left >= TITLE {
                    if words {
                        sung(ui, st, t, r);
                    } else {
                        song(ui, st, t, r);
                    }
                }
            });
            f.gap(6.0);
            let play = if t.playing { (g::PAUSE, tr("Pause")) } else { (g::PLAY, tr("Play")) };
            let mut all = [(t.can_prev, g::PREV, tr("Previous"), Cmd::Prev), (true, play.0, play.1, Cmd::Toggle), (t.can_next, g::NEXT, tr("Next"), Cmd::Next)];
            if st.rtl {
                // A song runs from left to right in every language.
                all.reverse();
            }
            for (can, glyph, label, cmd) in all.into_iter().filter(|k| count > 1.0 || k.0) {
                f.add(KEY, |ui, r| {
                    let r = r.center(30.0, 30.0);
                    if can {
                        ui.icon_button(r, glyph, label, Act::Media(cmd));
                    } else {
                        // Not there, but its place is, so that the others keep theirs.
                        ui.spot(r, label, 0.0, Act::None).glow = None;
                    }
                });
            }
            f.x = keys.width;
        }
        Pill::Timer => {
            let Some(t) = st.timers.first() else { return };
            let (time, full) = t.shown();
            f.gap(10.0);
            f.add(28.0, |ui, r| {
                ui.p.ring(r.cx(), r.cy(), 12.0, 3.0, full, c.accent, c.track);
                ui.p.icon(if t.focus { g::FOCUS } else { g::TIMER }, r, 11.0, c.dim);
            });
            f.gap(10.0);
            let like = if t.counts_up() { time.replace(|c: char| c.is_ascii_digit(), "0") } else { countdown(t.total) };
            f.sized(&time, &like, 15.0, 600, c.text);
            f.gap(8.0);
            let name = if t.paused.is_some() { tr("Paused") } else { t.name() };
            let others = st.timers.len() - 1;
            f.text(&if others > 0 { format!("{name} +{others}") } else { name.into() }, 12.5, 400, c.dim);
            f.gap(10.0);
            f.add(30.0, |ui, r| {
                let r = r.center(30.0, 30.0);
                let (gl, l) = if t.paused.is_some() { (g::PLAY, tr("Resume")) } else { (g::PAUSE, tr("Pause")) };
                ui.icon_button(r, gl, l, Act::TimerPause(t.id));
            });
            f.gap(8.0);
        }
        Pill::Toast => {
            let Some(t @ Toast { note: n, to, .. }) = &st.toast else { return };
            let file = if let To::File(p) = to { Some(p) } else { None };
            f.gap(16.0);
            f.add(32.0, |ui, r| super::note::face(ui, t, r, 34.0));
            f.gap(13.0);
            let body = n.body.replace('\n', " · ");
            let site = n.source.as_ref().map_or(0.0, |s| (f.sh.measure(s, 11.5, 400, None).0 + 10.0).min(165.0));
            let w = (f.sh.measure(&n.title, 13.5, 600, None).0 + site).max(f.sh.measure(&body, 12.5, 400, None).0).clamp(150.0, 330.0).ceil() + 2.0;
            f.add(w, |ui, r| {
                ui.headline(if n.title.is_empty() { &n.app } else { &n.title }, n.source.as_deref(), rect(r.x, r.cy() - 20.0, r.w, 20.0), 13.5);
                ui.text(if body.is_empty() { &n.app } else { &body }, rect(r.x, r.cy(), r.w, 18.0), 12.5, 400, c.dim);
            });
            f.gap(8.0);
            if let Some(p) = file {
                f.add(30.0, |ui, r| {
                    ui.icon_button(r.center(28.0, 28.0), g::FOLDER, tr("Show in folder"), Act::Reveal(p.clone()));
                });
            }
            if let Some((label, name, act, w)) = super::note::extra(f.sh, t) {
                f.add(w, |ui, r| ui.button(r.center(w, 28.0), None, &label, Kind::Normal, act).label = name.into());
                f.gap(6.0);
            }
            f.add(30.0, |ui, r| {
                ui.icon_button(r.center(28.0, 28.0), g::CLOSE, tr("Dismiss"), Act::NoteDismiss(n.id));
            });
            f.gap(12.0);
        }
        Pill::Shot => {
            let Some((shot, item, place)) = st.shot.and_then(|s| Some((s, st.stash.get(s.id)?, shot_place(st)?))) else { return };
            f.gap(shot_gap(st));
            f.add(place.w, |ui, r| {
                let r = r.center(place.w, place.h);
                match item.face().and_then(|p| st.icon(&format!("{}{p}", crate::icons::BIG))) {
                    Some(b) if !shot.away => {
                        ui.p.image(&b, r, SHOT_ROUND, 1.0);
                        ui.p.stroke(r, SHOT_ROUND, 1.0, c.line);
                    }
                    // Its place, until it is there.
                    _ => ui.p.fill(r, SHOT_ROUND, c.track),
                }
            });
            f.gap(11.0);
            let (title, sub) = (tr("Screenshot"), tr("Drag it anywhere"));
            let w = f.sh.measure(title, 13.0, 600, None).0.max(f.sh.measure(sub, 11.5, 400, None).0).ceil() + 2.0;
            f.add(w, |ui, r| {
                let (above, below) = two_lines(r);
                ui.text(title, above, 13.0, 600, c.text);
                ui.text(sub, below, 11.5, 400, c.dim);
            });
            f.gap(20.0);
        }
        Pill::Code => {
            let Some(k) = &st.code else { return };
            f.gap(18.0);
            f.icon(g::KEY, 14.0, c.dim);
            f.gap(9.0);
            // With the digits that have to be typed.
            let digits = spaced(&k.digits);
            f.add(f.sh.typed(&digits, 16.0, 600, false).ceil() + 1.0, |ui, r| ui.p.typed(&digits, r, 16.0, 600, c.text, false));
            f.gap(10.0);
            f.icon(if k.copied { g::CHECK } else { g::COPY }, 14.0, if k.copied { c.good } else { c.dim });
            f.gap(18.0);
        }
        Pill::Volume => {
            f.gap(16.0);
            let (v, label, slide) = match &st.louder {
                Some(l) => {
                    let v = if l.muted { 0.0 } else { l.volume };
                    let name = st.app_name(&l.app);
                    let mute = format!("{} {name}", if l.muted { tr("Unmute") } else { tr("Mute") });
                    let (app, exe, muted) = (l.app.clone(), l.exe.clone(), l.muted);
                    f.add(18.0, |ui, r| {
                        ui.picture(&IconRef::App(app), r.center(18.0, 18.0));
                        let s = ui.spot(r.center(30.0, 30.0), &mute, 15.0, Act::MuteApp(exe.clone(), !muted));
                        s.role = Role::Toggle(muted);
                        s.tip = Some(mute);
                    });
                    (v, pair(tr("Volume"), &name), Slide::App(exe))
                }
                None => {
                    let (glyph, muted) = (volume_glyph(st), st.sound.muted);
                    let mute = if muted { tr("Unmute") } else { tr("Mute") };
                    f.add(18.0, |ui, r| {
                        ui.p.icon(glyph, r, 16.0, c.text);
                        let s = ui.spot(r.center(30.0, 30.0), mute, 15.0, Act::Mute);
                        s.role = Role::Toggle(muted);
                        s.tip = Some(mute.into());
                    });
                    (if muted { 0.0 } else { st.sound.volume }, tr("Volume").into(), Slide::Volume)
                }
            };
            f.gap(12.0);
            level(f, v, wide, &label, slide);
        }
        Pill::Light => {
            let Some(l) = st.light else { return };
            f.gap(16.0);
            f.icon(g::SUN, 16.0, c.text);
            f.gap(12.0);
            level(f, l.level, wide, tr("Brightness"), Slide::Light);
        }
        Pill::Keyboard => {
            let Some(l) = st.keyboard.layout() else { return };
            let w = f.wide(&l.name, 13.5, 600).min(KEYBOARD_NAME).ceil() + 1.0;
            f.gap(KEYBOARD_PAD);
            f.icon(g::KEYBOARD, 16.0, c.dim);
            f.gap(10.0);
            f.add(w, |ui, r| ui.text(&l.name, r, 13.5, 600, c.text));
            f.gap(KEYBOARD_PAD);
        }
        Pill::Hint => {
            let Some(Hint { glyph, what, how, .. }) = &st.hint else { return };
            hint(f, *glyph, what, how, wide);
        }
        Pill::Next(start, title) => {
            let min = (start - st.now + 59) / 60;
            f.gap(16.0);
            f.icon(g::CALENDAR, 15.0, c.accent);
            f.gap(10.0);
            let w = f.sh.measure(&title, 13.0, 600, None).0.min(210.0).ceil() + 1.0;
            f.add(w, |ui, r| ui.text(&title, r, 13.0, 600, c.text));
            f.gap(8.0);
            f.text(&if min > 0 { tr("in {}").replace("{}", &format!("{min} {}", tr("min"))) } else { tr("now").to_string() }, 12.5, 400, c.dim);
            if let Some(link) = st.call(start) {
                let w = f.sh.measure(tr("Join"), 13.0, 600, None).0.ceil() + 24.0;
                f.gap(10.0);
                f.add(w, |ui, r| {
                    ui.button(r.center(w, 28.0), None, tr("Join"), Kind::Primary, Act::Join(link.clone()));
                });
                f.gap(8.0);
            } else {
                f.gap(18.0);
            }
        }
    }
}

/// The same on an upright bar, where there is room for a sign and a number below it. What only comes for a moment is as
/// round as it gets: the pill lies down for it, unless something is open there.
fn brief(f: &mut Flow, st: &State, what: Pill) {
    let (c, high) = (f.c, pill_h(st));
    let level = |f: &mut Flow, glyph: char, v: f32| {
        f.add(high, |ui, r| {
            ui.p.ring(r.cx(), r.cy(), 16.0, 2.6, v, c.accent, c.track);
            ui.p.icon(glyph, r, 15.0, c.text);
        })
    };
    let sign = |f: &mut Flow, glyph: char| f.add(high, |ui, r| ui.p.icon(glyph, r, 17.0, c.dim));
    match what {
        Pill::Idle => match (st.cfg.pill.at_rest, &st.weather) {
            (AtRest::Weather, Some(w)) => {
                f.gap(8.0);
                f.text(sky_glyph(w.sky, w.day), 16.0, 400, c.text);
                f.gap(1.0);
                f.text(&degrees(st, w.temp), 13.5, 600, c.text);
                f.gap(9.0);
            }
            (AtRest::Weather | AtRest::Date, _) => {
                let day = Date::of(st.now);
                f.gap(8.0);
                f.text(ardor_core::i18n::weekday_alone(day.weekday()), 11.0, 400, c.dim);
                f.text(&st.day_number(day), 17.0, 600, c.text);
                f.gap(9.0);
            }
            _ => f.add(f.h, |ui, r| ui.p.circle(r.cx(), r.cy(), 3.5, c.accent)),
        },
        Pill::Agents => {
            let list = st.busy_agents();
            let waits = list.first().is_some_and(|a| a.phase.waits());
            f.gap(10.0);
            f.add(26.0, |ui, r| match st.t3() {
                Some(a) => ui.picture(&IconRef::App(a.id.clone()), r.center(26.0, 26.0)),
                None => ui.p.icon(g::CODE, r, 16.0, c.dim),
            });
            f.gap(3.0);
            f.text(&list.len().to_string(), 13.0, 600, if waits { c.warn } else { c.text });
            f.gap(8.0);
        }
        Pill::Media if st.cfg.pill.cover => f.add(f.h, cover),
        Pill::Media => {
            let Some(t) = &st.track else { return };
            let background = st.cfg.pill.fills_progress(c.edge.is_some());
            if background {
                f.add(0.0, |ui, _| music_background(ui, st, t, true));
            }
            f.gap(8.0);
            f.add(30.0, cover);
            if !background && st.cfg.pill.progress && t.duration > 0.0 {
                f.gap(5.0);
                f.add(2.0, |ui, r| {
                    let r = r.center(26.0, 2.0);
                    ui.p.fill(r, 1.0, c.track);
                    ui.p.fill(ui.fixed(rect(r.x, r.y, (r.w * (t.now() / t.duration) as f32).max(2.0), r.h), r), 1.0, music_color(st));
                });
            }
            f.gap(6.0);
            f.add(18.0, |ui, r| ui.out.wave = Some((r.center(26.0, 18.0), music_color(st))));
            f.gap(9.0);
        }
        Pill::Timer => {
            let Some(t) = st.timers.first() else { return };
            let (time, full) = t.shown();
            f.gap(9.0);
            f.add(28.0, |ui, r| {
                ui.p.ring(r.cx(), r.cy(), 12.0, 3.0, full, c.accent, c.track);
                ui.p.icon(
                    if t.paused.is_some() {
                        g::PAUSE
                    } else if t.focus {
                        g::FOCUS
                    } else {
                        g::TIMER
                    },
                    r,
                    11.0,
                    c.dim,
                );
            });
            f.gap(2.0);
            f.sized(&time, &time.replace(|c: char| c.is_ascii_digit(), "0"), 12.5, 600, c.text);
            f.gap(9.0);
        }
        Pill::Next(start, _) => {
            let min = (start - st.now + 59) / 60;
            f.gap(10.0);
            f.icon(g::CALENDAR, 15.0, c.accent);
            f.gap(2.0);
            f.text(&if min > 0 { min.to_string() } else { tr("now").to_string() }, 13.0, 600, c.text);
            f.text(if min > 0 { tr("min") } else { "" }, 10.5, 400, c.dim);
            f.gap(8.0);
        }
        Pill::Toast => {
            let Some(t) = &st.toast else { return };
            f.add(high, |ui, r| super::note::face(ui, t, r, high - 12.0));
        }
        Pill::Volume => level(f, volume_glyph(st), st.louder.as_ref().map_or(if st.sound.muted { 0.0 } else { st.sound.volume }, |l| if l.muted { 0.0 } else { l.volume })),
        Pill::Light => level(f, g::SUN, st.light.map_or(0.0, |l| l.level)),
        Pill::Keyboard => {
            let l = st.keyboard.layout().map_or("", |l| &l.short);
            f.add(high, |ui, r| ui.center(l, r, 14.0, 600, c.text));
        }
        Pill::Hint => sign(f, st.hint.as_ref().map_or(g::BELL, |h| h.glyph)),
        Pill::Shot => sign(f, g::CAMERA),
        Pill::Code => sign(f, g::KEY),
    }
}
/// The clock of an upright bar: a line for the hours, the minutes and whatever else belongs to the time, and one for the date.
fn lines(f: &mut Flow, time: &str, date: &str) {
    let c = f.c;
    let numbers = time.split(|c: char| !c.is_ascii_digit()).filter(|n| !n.is_empty());
    for (i, n) in numbers.enumerate() {
        // The seconds are not as important.
        if i < 2 {
            f.text(n, 17.0, 600, c.text);
        } else {
            f.text(n, 12.0, 400, c.dim);
        }
    }
    let half: String = time.chars().filter(|c| c.is_alphabetic() || *c == '.').collect();
    for part in [half.as_str(), date].into_iter().filter(|p| !p.is_empty()) {
        f.text(part, 11.0, 400, c.dim);
    }
}

/// What has changed, in the middle of the pill.
fn hint(f: &mut Flow, glyph: char, what: &str, how: &str, wide: f32) {
    let c = f.c;
    let w = f.wide(what, 13.5, 600).min(230.0).ceil() + 1.0;
    let more = if how.is_empty() { 0.0 } else { 9.0 + f.wide(how, 12.5, 400).ceil() };
    let side = ((wide - 63.0 - w - more) / 2.0).max(0.0);
    f.gap(16.0 + side);
    f.icon(glyph, 16.0, c.dim);
    f.gap(11.0);
    f.add(w, |ui, r| ui.text(what, r, 13.5, 600, c.text));
    if more > 0.0 {
        f.gap(8.0);
        f.text(how, 12.5, 400, c.dim);
    }
    f.gap(18.0 + side);
}
/// A line that shows how much, and the number.
fn level(f: &mut Flow, v: f32, wide: f32, label: &str, slide: Slide) {
    let v = v.clamp(0.0, 1.0);
    let c = f.c;
    let room = wide - f.x - 29.0 - f.wide("100%", 13.0, 600).ceil();
    f.add(if room < 80.0 { 130.0 } else { room }, |ui, r| {
        let b = rect(r.x, r.cy() - 3.0, r.w, 6.0);
        ui.p.fill(b, 3.0, c.track);
        ui.p.fill(rect(b.x, b.y, (b.w * v).max(if v > 0.0 { 6.0 } else { 0.0 }), b.h), 3.0, c.accent);
        let knob = 6.0;
        ui.p.circle(b.x + knob + (b.w - 2.0 * knob) * v, b.cy(), knob, c.accent.mix(c.text, 0.35));
        // Keep height <= 26.0 so input.rs uses linear slider math rather than thick-capsule math.
        let hit = rect(r.x, r.cy() - 13.0, r.w, 26.0);
        let s = ui.spot(hit, label, 0.0, Act::Slide(slide));
        s.role = Role::Slider;
        s.glow = None;
        s.value = v;
    });
    f.gap(12.0);
    f.sized(&percent(v), "100%", 13.0, 600, c.text);
    f.gap(16.0);
}

/// Size of the floating volume/brightness HUD.
pub fn osd_size(st: &State) -> (f32, f32) {
    if st.cfg.pill.levels.upright() {
        (pill_h(st), 210.0)
    } else {
        (246.0, pill_h(st))
    }
}

/// Floating volume/brightness HUD when shown at an edge of the screen.
pub fn draw_osd(ui: &mut Ui) {
    let (st, c, a) = (ui.st, ui.c, ui.p.area());
    let Some(kind) = st.level() else { return };
    let (app_icon, glyph, v) = match kind {
        Pill::Volume => match &st.louder {
            Some(l) => (Some(l.app.clone()), g::BELL, if l.muted { 0.0 } else { l.volume }),
            None => (None, volume_glyph(st), if st.sound.muted { 0.0 } else { st.sound.volume }),
        },
        Pill::Light => (None, g::SUN, st.light.map_or(0.0, |l| l.level)),
        _ => return,
    };
    let v = v.clamp(0.0, 1.0);
    if st.cfg.pill.levels.upright() {
        ui.center(&percent(v), rect(0.0, 12.0, a.w, 18.0), 12.0, 600, c.text);
        let track_h = (a.h - 82.0).max(60.0);
        let track = rect((a.w - 6.0) / 2.0, 38.0, 6.0, track_h);
        ui.p.fill(track, 3.0, c.track);
        let fill_h = (track.h * v).max(if v > 0.0 { 6.0 } else { 0.0 });
        ui.p.fill(rect(track.x, track.bottom() - fill_h, track.w, fill_h), 3.0, c.accent);
        let icon_r = rect(0.0, a.h - 36.0, a.w, 24.0);
        match app_icon {
            Some(id) => ui.picture(&IconRef::App(id), icon_r.center(18.0, 18.0)),
            None => ui.p.icon(glyph, icon_r, 16.0, c.text),
        }
    } else {
        let icon_r = rect(16.0, 0.0, 18.0, a.h);
        match app_icon {
            Some(id) => ui.picture(&IconRef::App(id), icon_r.center(18.0, 18.0)),
            None => ui.p.icon(glyph, icon_r, 16.0, c.text),
        }
        let pct_w = 40.0;
        let track = rect(46.0, a.cy() - 3.0, (a.w - 46.0 - 12.0 - pct_w - 14.0).max(80.0), 6.0);
        ui.p.fill(track, 3.0, c.track);
        ui.p.fill(rect(track.x, track.y, (track.w * v).max(if v > 0.0 { 6.0 } else { 0.0 }), track.h), 3.0, c.accent);
        ui.text(&percent(v), rect(track.right() + 12.0, 0.0, pct_w, a.h), 13.0, 600, c.text);
    }
}

/// `482913` → `482 913`.
pub fn spaced(d: &str) -> String {
    let n = d.chars().count();
    if n < 5 || d.contains(['-', ' ']) {
        return d.into();
    }
    d.chars().take(n / 2).chain([' ']).chain(d.chars().skip(n / 2)).collect()
}

/// A one-time code from a notification.
pub fn code(ui: &mut Ui) {
    let Some(k) = &ui.st.code else { return };
    let c = ui.c;
    let mut a = ui.p.area().inset(22.0, 20.0);
    let mut head = a.cut_top(22.0);
    ui.icon_button(head.cut_right(24.0), g::CLOSE, tr("Close"), Act::Close);
    ui.p.icon(g::KEY, head.cut_left(18.0), 14.0, c.dim);
    head.cut_left(8.0);
    ui.text(&tr("Code from {}").replace("{}", &k.from), head, 13.0, 400, c.dim);
    a.cut_top(16.0);
    let row = a.cut_top(60.0);
    let n = k.digits.chars().count();
    let half = if n >= 5 { n / 2 } else { n };
    let (w, gap, mid) = (((row.w - 16.0) / n as f32 - 6.0).min(48.0), 6.0, 14.0);
    let total = n as f32 * w + (n as f32 - 1.0) * gap + if half < n { mid - gap } else { 0.0 };
    let mut x = row.cx() - total / 2.0;
    for (i, ch) in k.digits.chars().enumerate() {
        let r = ui.fixed(rect(x, row.y, w, row.h), row);
        ui.plate(r, 13.0, if k.copied { c.good.alpha(0.22) } else { c.card });
        let ch = ch.to_string();
        ui.p.typed(&ch, r.center(ui.p.shared().typed(&ch, 28.0, 600, false), r.h), 28.0, 600, if k.copied { c.good } else { c.text }, false);
        x += w + if i + 1 == half { mid } else { gap };
    }
    let b = a.cut_bottom(38.0);
    let (gl, l) = if k.copied { (g::CHECK, tr("Copied")) } else { (g::COPY, tr("Copy")) };
    ui.button(b, Some(gl), l, if k.copied { Kind::Normal } else { Kind::Primary }, Act::CopyCode);
}

#[cfg(test)]
mod tests {
    fn plain() -> ardor_platform::util::SystemLook {
        ardor_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None }
    }
    #[test]
    fn show_desktop_and_switcher_are_buttons_without_a_panel() {
        use super::*;
        let st = State::new(Default::default(), plain());
        assert!(matches!(whole(&st, Island::ShowDesktop, 0), Some((_, Act::ShowDesktop))));
        assert!(matches!(whole(&st, Island::Switcher, 0), Some((_, Act::Toggle(What::Switcher)))));
        assert!(matches!(whole(&st, Island::TaskView, 0), Some((_, Act::TaskView))));
    }

    #[test]
    fn task_view_is_a_button_with_two_overlapping_windows() {
        use super::*;
        use crate::ui::tests::{screen, Easel};
        let st = State::new(Default::default(), plain());
        assert!(matches!(whole(&st, Island::TaskView, 0), Some((_, Act::TaskView))));
        let sh = ardor_compose::Gfx::fonts().unwrap();
        let ctx = Ctx { apps: 0, monitor: 0, w: 1920.0, h: 1080.0 };
        let h = high(&st);
        assert_eq!(size(&st, &sh, ctx, Island::TaskView), (h, h));
        let (back, front) = task_view_boxes(rect(0.0, 0.0, h, h));
        assert_eq!((back.w, back.h, front.w, front.h), (12.0, 10.0, 12.0, 10.0));
        assert!(back.x >= 0.0 && back.y > front.y && front.right() <= h && back.bottom() <= h, "{back:?} {front:?}");
        assert!(front.x < back.right() && back.y < front.bottom(), "the windows overlap: {back:?} {front:?}");
        let easel = Easel::new();
        let out = easel.draw(&st, screen(1080.0), (h, h), |ui| draw(ui, Island::TaskView));
        assert!(out.spots.iter().any(|s| matches!(s.alt, Act::Open(What::Menu(Menu::Desktops)))), "right click opens the desktops menu");
    }

    #[test]
    fn highlights_are_as_round_as_the_island() {
        use super::*;
        let easel = crate::ui::tests::Easel::new();
        let mut st = State::new(Default::default(), plain());
        st.cfg.bar.recycle_bin = true;
        let ctx = crate::ui::tests::screen(1080.0);
        let mut glows = |i, corners| {
            st.cfg.look.corners = corners;
            let out = easel.draw(&st, ctx, (400.0, high(&st)), |ui| draw(ui, i));
            out.spots.iter().filter_map(|s| s.glow).collect::<Vec<_>>()
        };
        // The pill is one button, the others hold several.
        for i in [Island::Pill, Island::Apps, Island::Status] {
            let full = glows(i, 100.0);
            assert!(!full.is_empty() && full.iter().all(|r| *r > 0.0), "{i:?} {full:?}");
            assert_eq!(glows(i, 50.0), full.iter().map(|r| r * 0.5).collect::<Vec<_>>(), "{i:?}");
            assert!(glows(i, 0.0).iter().all(|r| *r == 0.0), "{i:?}");
        }
    }

    #[test]
    fn the_music_pill_keeps_the_lyric_width_while_the_words_are_fetched() {
        use super::*;
        use ardor_core::lyrics::Line;
        use ardor_platform::media::Track;
        let mut st = State::new(Default::default(), plain());
        st.cfg.pill.lyrics = true;
        st.track = Some(Track {
            app: "player".into(),
            title: "Song".into(),
            artist: "Artist".into(),
            cover: None,
            playing: true,
            position: 0.0,
            duration: 180.0,
            at: std::time::Instant::now(),
            can_next: true,
            can_prev: true,
            can_seek: true,
            repeat: ardor_platform::media::Repeat::Off,
            can_repeat: false,
            shuffle: false,
            can_shuffle: false,
            source: None,
            sources: 1,
        });
        assert!(!singing(&st, 0) && lyric_room(&st, 0), "waiting for the lyrics keeps the lyric width");
        st.lyrics = Some(vec![Line { at: 1.0, text: "la".into() }].into());
        assert!(singing(&st, 0) && lyric_room(&st, 0));
        st.lyrics = Some(Vec::new().into());
        assert!(!singing(&st, 0) && !lyric_room(&st, 0), "a song without lyrics goes back to its title");
        st.lyrics = None;
        st.track.as_mut().unwrap().playing = false;
        assert!(!singing(&st, 0) && !lyric_room(&st, 0), "a paused song goes back to its title");
    }
    #[test]
    fn the_pill_keeps_its_width_while_the_volume_is_turned() {
        use super::*;
        let gfx = ardor_compose::Gfx::fonts().unwrap();
        let mut st = State::new(Default::default(), plain());
        let wide = |st: &State| size(st, &gfx, crate::ui::tests::screen(1080.0), Island::Pill).0;
        for name in ["Ada", "A name that takes a good deal more room"] {
            st.cfg.pill.words = name.into();
            st.cfg.pill.at_rest = AtRest::Words;
            let rest = wide(&st);
            st.volume_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(60));
            assert!(wide(&st) >= rest - 0.5, "{name}");
            if rest > 200.0 {
                assert!((wide(&st) - rest).abs() <= 1.0, "{} is not {rest}", wide(&st));
            }
            st.volume_until = None;
        }
    }
    #[test]
    fn the_pill_is_as_wide_as_the_name_of_the_language() {
        use super::*;
        use ardor_core::keyboard::Layout;
        let sh = ardor_compose::Gfx::fonts().unwrap();
        let mut st = State::new(Default::default(), plain());
        // However much room there was before.
        st.cfg.pill.words = "A name that takes a good deal more room".into();
        st.cfg.pill.at_rest = AtRest::Words;
        st.keyboard.layouts = ["Polish", "Chinese (Traditional)"].iter().enumerate().map(|(n, name)| Layout { id: n as isize + 1, name: name.to_string(), ..Default::default() }).collect();
        st.keyboard_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(60));
        let mut at = |id| {
            st.keyboard.id = id;
            let text = sh.measure(&st.keyboard.layout().unwrap().name, 13.5, 600, None).0;
            let wide = size(&st, &sh, crate::ui::tests::screen(1080.0), Island::Pill).0;
            (wide, wide - text, crate::views::key(&st, &What::Island(Island::Pill), 0))
        };
        let (short, long) = (at(1), at(2));
        assert!(long.0 > short.0 + 40.0, "{} {}", short.0, long.0);
        assert!((long.1 - short.1).abs() <= 1.0, "the same space around both");
        assert!(crate::views::change(&short.2, &long.2) == crate::views::Change::Page, "one name fades into the other");
    }
    #[test]
    fn the_island_of_the_desktops_stays_as_wide_whichever_is_shown() {
        use super::*;
        use ardor_platform::desks;
        let sh = ardor_compose::Gfx::fonts().unwrap();
        let mut st = State::new(Default::default(), plain());
        st.desks.all = ["", "Work", ""].iter().enumerate().map(|(n, name)| desks::Desk { id: n.to_string(), name: name.to_string() }).collect();
        for look in [Desks::Dots, Desks::Numbers] {
            st.cfg.bar.desktops = look;
            let w = [0, 1, 2].map(|n| {
                st.desks.shown = n;
                size(&st, &sh, Ctx { apps: 4, monitor: 0, w: 1920.0, h: 1080.0 }, Island::Desktops).0
            });
            assert!(w[0] == w[1] && w[1] == w[2], "{w:?}");
        }
        assert_eq!((desk_name(&st, 0), desk_name(&st, 1)), ("Desktop 1".into(), "2 · Work".into()));
    }

    #[test]
    fn temperatures_follow_the_chosen_units() {
        use super::*;
        let mut st = State::new(Default::default(), plain());
        assert_eq!((degrees(&st, 20.4), temperature(&st, 51.6)), ("20°".into(), "52 °C".into()));
        st.cfg.weather.units = ardor_core::config::Units::Fahrenheit;
        assert_eq!((degrees(&st, 20.0), temperature(&st, 52.0)), ("68°".into(), "126 °F".into()));
    }
    #[test]
    fn a_limit_says_whether_it_is_used_or_left() {
        use super::*;
        let says = |count| limit(&Ai { count, ..Default::default() }, 62.0);
        assert_eq!((says(Count::Used), says(Count::Left)), ("62% used".into(), "38% left".into()));
    }

    #[test]
    fn a_meter_is_painted_again_only_when_it_says_something_else() {
        use super::*;
        let look = ardor_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        (st.stats.mem_total, st.stats.mem_used) = (32 << 30, 8 << 30);
        let was = meters(&st);
        st.stats.mem_used += 1000;
        assert_eq!(meters(&st), was);
        st.stats.mem_used += 1 << 30;
        let now = meters(&st);
        assert_ne!(now[0], was[0]);
        assert_ne!(now[5], was[5]);
        assert_eq!(now[1..5], was[1..5]);
    }

    #[test]
    fn the_disk_island_is_about_the_drive_that_was_chosen() {
        use super::*;
        let mut st = State::new(Default::default(), plain());
        let one = |letter, free: u64, busy| Disk { letter, free: free << 30, total: 500 << 30, busy, read: 1e6, write: 2e6, ..Default::default() };
        st.stats.disks = vec![one('A', 4, 0.5), one('D', 60, 0.25)];
        let mut says = |drive: &str| {
            st.cfg.bar.drive = drive.into();
            DiskShows::ALL.iter().map(|shows| (st.cfg.bar.disk = *shows, detail(&st, Island::Disk, 0)).1).collect::<Vec<_>>()
        };
        assert_eq!(says(""), ["A: 4 GB free", "A: 50% active", "↓ 1.9 MB/s  ↑ 3.8 MB/s"]);
        assert_eq!(says("D"), ["D: 60 GB free", "D: 25% active", "↓ 1.9 MB/s  ↑ 3.8 MB/s"]);
        assert_eq!(says("all"), ["64 GB free", "50% active", "↓ 1.9 MB/s  ↑ 3.8 MB/s"]);
    }

    #[test]
    fn a_connection_in_bits_is_what_it_was_sold_as() {
        use ardor_core::config::Bar;
        let says = |bits| {
            let bar = Bar { bits, ..Default::default() };
            [0.0, 9e4, 1.4e6, 125e6 / 8.0, 312.5e6].map(|v| super::speed(&bar, v))
        };
        assert_eq!(says(false), ["0 KB/s", "88 KB/s", "1.3 MB/s", "14.9 MB/s", "298 MB/s"]);
        assert_eq!(says(true), ["0 Kbps", "720 Kbps", "11.2 Mbps", "125 Mbps", "2.5 Gbps"]);
        assert_eq!([false, true].map(|bits| super::wide_speed(&Bar { bits, ..Default::default() })), ["88.8 MB/s", "88.8 Mbps"]);
    }

    #[test]
    fn scrolling_moves_the_buttons_and_keeps_both_ends_in_more_apps() {
        use super::*;
        let easel = crate::ui::tests::Easel::new();
        let mut st = crate::ui::tests::state();
        st.cfg.bar.recycle_bin = true;
        st.tasks = (0..8).map(|index| ardor_core::tasks::Task { id: index.to_string(), pinned: true, ..Default::default() }).collect();
        let ctx = Ctx { apps: 3, monitor: 1, w: 900.0, h: 600.0 };
        let names = |out: &Out| out.spots.iter().filter_map(|spot| spot.act.app().cloned()).collect::<Vec<_>>();
        let fixed = |out: &Out| out.spots.iter().filter(|spot| spot.act.app().is_none()).map(|spot| spot.r).collect::<Vec<_>>();
        for (edge, rtl) in [(Edge::Bottom, false), (Edge::Bottom, true), (Edge::Right, false)] {
            (st.cfg.bar.edge, st.rtl) = (edge, rtl);
            st.app_views.clear();
            let (width, height) = (10.0 + 6.0 * slot(&st), high(&st));
            let draw_bar = |state: &State| easel.draw(state, ctx, edge.turn((width, height)), |ui| draw(ui, Island::Apps));
            let before = draw_bar(&st);
            assert_eq!(names(&before), ["0", "1", "2"]);
            let view = st.app_views.entry(ctx.monitor).or_default();
            view.resize(8, 3);
            view.wheel(-120, false, std::time::Instant::now(), true);
            let after = draw_bar(&st);
            assert_eq!(names(&after), ["1", "2", "3"]);
            assert_eq!(fixed(&before), fixed(&after));
            let more = easel.draw(&st, ctx, (420.0, 86.0), |ui| crate::views::widgets::body(ui, &What::Widget(Island::Apps)));
            assert_eq!(names(&more), ["0", "4", "5", "6", "7"]);
            st.app_views.get_mut(&ctx.monitor).unwrap().wheel(-60, true, std::time::Instant::now(), false);
            let half = draw_bar(&st);
            assert_eq!(names(&half), ["1", "2", "3", "4"]);
            let (clip, _) = half.app_strip.unwrap();
            for spot in half.spots.iter().filter(|spot| spot.act.app().is_some()) {
                assert!(spot.r.x >= clip.x && spot.r.y >= clip.y && spot.r.right() <= clip.right() && spot.r.bottom() <= clip.bottom());
            }
            assert!(st.reveal_app(ctx, &st.apps_on(ctx.monitor)[7]));
            assert_eq!(names(&draw_bar(&st)), ["5", "6", "7"]);
            assert_eq!(st.app_start(Ctx { monitor: 2, ..ctx }, 8), 0.0);
        }
    }

    #[test]
    fn a_number_key_counts_apps_even_when_each_window_has_its_own_button() {
        use super::*;
        let mut st = crate::ui::tests::state();
        st.cfg.bar.several = Several::Apart;
        st.tasks = vec![ardor_core::tasks::Task { id: "Mail".into(), windows: vec![1, 2, 3], pinned: true }, ardor_core::tasks::Task { id: "Notes".into(), windows: vec![4], pinned: false }];
        let ctx = Ctx { apps: 2, monitor: 1, w: 900.0, h: 600.0 };
        let apps = st.apps_on(ctx.monitor);
        assert!(st.reveal_app(ctx, &apps[1]));
        assert_eq!(st.app_start(ctx, 4), 2.0);
        assert_eq!(st.app_start(ctx, 2), 0.0);
        st.opened = vec![2, 1, 3, 4];
        assert!(st.reveal_app(ctx, &apps[0]));
        assert_eq!(st.app_start(ctx, 4), 1.0);
    }

    #[test]
    fn the_recycle_bin_stays_when_the_apps_are_many() {
        use super::*;
        let sh = ardor_compose::Gfx::fonts().unwrap();
        let mut st = State::new(Default::default(), plain());
        st.cfg.bar.recycle_bin = true;
        st.tasks = (0..40).map(|i| ardor_core::tasks::Task { id: i.to_string(), ..Default::default() }).collect();
        let mut ctx = Ctx { apps: 0, monitor: 1, w: 900.0, h: 600.0 };
        let all = crate::layout::islands(&st, &sh, &mut ctx, None);
        assert!((4..40).contains(&ctx.apps) && all.iter().all(|(_, r)| r.x >= 0.0 && r.right() <= ctx.w), "{} in {all:?}", ctx.apps);
        let wide = size(&st, &sh, ctx, Island::Apps).0;
        st.cfg.bar.recycle_bin = false;
        assert_eq!(wide - size(&st, &sh, ctx, Island::Apps).0, slot(&st));
    }

    #[test]
    fn less_to_say_takes_less_room() {
        use super::*;
        use ardor_core::config::GpuShows;
        let sh = ardor_compose::Gfx::fonts().unwrap();
        let ctx = Ctx { apps: 0, monitor: 1, w: 1920.0, h: 1080.0 };
        let mut st = State::new(Default::default(), plain());
        st.stats.gpus = vec![Gpu { celsius: Some(50.0), total: 8 << 30, ..Default::default() }];
        for shows in GpuShows::ALL {
            st.cfg.bar.gpu = *shows;
            for i in Island::ALL.iter().copied().filter(|i| i.meter()) {
                let mut width = |form| {
                    st.cfg.bar.meters = form;
                    size(&st, &sh, ctx, i).0
                };
                let [full, compact, number] = [Meters::Full, Meters::Compact, Meters::Number].map(&mut width);
                assert!(compact < full || *shows == GpuShows::Temperature && i == Island::Gpu, "{i:?} {compact} {full}");
                assert!(number < compact || i == Island::Network, "{i:?} {number} {compact}");
            }
        }
    }

    #[test]
    fn nothing_on_an_upright_bar_is_wider_than_the_bar() {
        use super::*;
        let sh = ardor_compose::Gfx::fonts().unwrap();
        let ctx = Ctx { apps: 4, monitor: 0, w: 1920.0, h: 1080.0 };
        let mut st = State::new(Default::default(), plain());
        st.cfg.status.seconds = true;
        st.battery = Some(ardor_platform::power::Battery { percent: 100, charging: false, plugged: true, saver: false, minutes: None });
        st.track = Some(crate::state::tests::track("player", true));
        for (edge, level) in [(Edge::Left, false), (Edge::Right, false), (Edge::Left, true), (Edge::Right, true)] {
            (st.cfg.bar.edge, st.cfg.pill.level) = (edge, level);
            st.keys = None;
            for i in Island::ALL.iter().copied() {
                let (w, h) = size(&st, &sh, ctx, i);
                assert_eq!(w, if i == Island::Pill { pill_h(&st) } else { high(&st) }, "{i:?}");
                assert!(h > 0.0 || i == Island::Tray, "{i:?}");
            }
            assert_eq!(size(&st, &sh, ctx, Island::Pill).1, pill_slot(&st, &sh));
            // Pointed at it says all, and is as wide as on a bar that lies.
            st.keys = Some(Keys { monitor: 0, width: pill_width(&st, &sh, ctx), hold: false });
            let told = size(&st, &sh, ctx, Island::Pill);
            st.cfg.bar.edge = Edge::Bottom;
            assert_eq!(told, size(&st, &sh, ctx, Island::Pill));
        }
    }

    #[test]
    fn the_keys_of_the_music_end_at_the_same_place_with_every_song() {
        use super::*;
        use crate::ui::tests::{screen, state, Easel};
        let (easel, ctx) = (Easel::new(), screen(1080.0));
        let sh = ardor_compose::Gfx::fonts().unwrap();
        let mut st = state();
        for title in ["Lights", "Northern Lights", "Lights over the Harbour", "Northern Lights over the Old Harbour"] {
            st.track = Some(ardor_platform::media::Track { title: title.into(), ..crate::state::tests::track("player", true) });
            st.keys = None;
            let width = pill_width(&st, &sh, ctx);
            st.keys = Some(Keys { monitor: 0, width, hold: false });
            assert_eq!(pill_width(&st, &sh, ctx), width, "{title}");
            let out = easel.draw(&st, ctx, (width, pill_h(&st)), |ui| draw(ui, Island::Pill));
            let keys: Vec<f32> = out.spots.iter().filter(|s| matches!(s.act, Act::Media(_))).map(|s| width - s.r.right()).collect();
            assert_eq!(keys, [68.0, 38.0, 8.0], "{title}");
        }
    }

    #[test]
    fn a_cover_alone_tells_the_rest_when_it_is_pointed_at() {
        use super::*;
        use ardor_core::config::Edge;
        let sh = ardor_compose::Gfx::fonts().unwrap();
        let ctx = Ctx { apps: 4, monitor: 0, w: 1920.0, h: 1080.0 };
        let mut st = State::new(Default::default(), plain());
        st.track = Some(crate::state::tests::track("player", true));
        st.cfg.pill.progress = true;
        st.lyrics = Some([ardor_core::lyrics::Line { at: 0.0, text: "La".into() }].into());
        assert!(singing(&st, 0));
        st.lyrics = None;
        let whole = size(&st, &sh, ctx, Island::Pill);
        st.cfg.pill.cover = true;
        for edge in Edge::ALL.iter().copied() {
            (st.cfg.bar.edge, st.keys) = (edge, None);
            assert_eq!(size(&st, &sh, ctx, Island::Pill), (pill_h(&st), pill_h(&st)), "{edge:?}");
            // The keys do not take the place of a title that nobody has seen yet, however short it is.
            for (keys, title) in [(false, "Northern Lights"), (true, "Northern Lights"), (true, "Up"), (true, "Northern Lights over the Old Harbour")] {
                st.cfg.pill.keys = keys;
                st.track.as_mut().unwrap().title = title.into();
                let width = pill_width(&st, &sh, ctx);
                st.keys = Some(Keys { monitor: 0, width, hold: false });
                assert_eq!(size(&st, &sh, ctx, Island::Pill), (width, pill_h(&st)), "{edge:?} {title}");
                if keys {
                    assert!(width - COVER - KEYS >= title_width(&sh, st.track.as_ref().unwrap()).max(TITLE), "{edge:?} {title}");
                } else {
                    assert_eq!(width, whole.0, "{edge:?}");
                }
            }
        }
        // What else there is to say is as wide as ever.
        st.keys = None;
        st.cfg.bar.edge = Edge::Bottom;
        st.volume_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(60));
        assert!(size(&st, &sh, ctx, Island::Pill).0 > pill_h(&st));
        st.lyrics = Some([ardor_core::lyrics::Line { at: 0.0, text: "La".into() }].into());
        assert!(!singing(&st, 0), "nobody would see the words");
    }

    #[test]
    fn a_cover_alone_has_the_words_for_the_pointer() {
        use super::*;
        use ardor_core::config::Edge;
        let sh = ardor_compose::Gfx::fonts().unwrap();
        let ctx = Ctx { apps: 4, monitor: 0, w: 1920.0, h: 1080.0 };
        let mut st = State::new(Default::default(), plain());
        st.track = Some(crate::state::tests::track("player", true));
        st.track.as_mut().unwrap().duration = 200.0;
        (st.cfg.pill.cover, st.cfg.pill.lyrics) = (true, true);
        let line = ardor_core::lyrics::Line { at: 0.0, text: "La".into() };
        for edge in Edge::ALL.iter().copied() {
            for keys in [true, false] {
                (st.cfg.bar.edge, st.cfg.pill.keys, st.keys) = (edge, keys, None);
                st.lyrics = Some(Vec::new().into());
                let without = pill_width(&st, &sh, ctx);
                st.lyrics = None;
                let asked = pill_width(&st, &sh, ctx);
                st.lyrics = Some(vec![line.clone()].into());
                let width = pill_width(&st, &sh, ctx);
                assert!(asked == width && without < width, "{edge:?}: they come into a place that is there already");
                assert!(!singing(&st, 0));
                assert_eq!(size(&st, &sh, ctx, Island::Pill), (pill_h(&st), pill_h(&st)), "{edge:?}");
                st.keys = Some(Keys { monitor: 0, width, hold: false });
                assert_eq!((singing(&st, 0), singing(&st, 1)), (true, false), "where it is pointed at");
                assert_eq!(size(&st, &sh, ctx, Island::Pill), (width, pill_h(&st)), "{edge:?} {keys}");
                st.track.as_mut().unwrap().playing = false;
                assert!(singing(&st, 0), "a pause leaves them there");
                st.track.as_mut().unwrap().playing = true;
                // The song before had none, and the pill keeps its width.
                st.keys = Some(Keys { monitor: 0, width: COVER + TITLE + KEYS, hold: false });
                assert_eq!(singing(&st, 0), !keys);
            }
        }
        // A new song only says its name.
        st.keys = None;
        st.song_until = Some(std::time::Instant::now() + std::time::Duration::from_secs(60));
        assert!(!singing(&st, 0));
    }

    #[test]
    fn a_magnified_icon_leaves_its_dot_free() {
        use super::*;
        use ardor_core::config::Bar;
        for (size, high) in [(Bar::ICON_SIZE_MIN, Bar::HEIGHT), (26.0, Bar::HEIGHT), (24.0, Bar::HEIGHT_MIN), (32.0, Bar::HEIGHT), (Bar::ICON_SIZE_MAX, Bar::HEIGHT_MAX)] {
            let big = size * Bar::GROWTH_MAX;
            for edge in Edge::ALL.iter().copied() {
                let on = edge.turn((size + 10.0, high + 6.0));
                let slot = rect(0.0, 0.0, on.0, on.1);
                let (icon, dot) = (place(slot, size, edge), mark(slot, edge, 10.0, 16.0));
                let (icon, dot) = (edge.seat(on, icon), edge.seat(on, dot));
                assert!(dot.off > 0.0 && dot.far() <= icon.off + 0.01, "{edge:?} {size}: {dot:?} {icon:?}");
                assert!(icon.off + big > icon.far(), "it grows away from the edge");
            }
        }
    }

    #[test]
    fn the_island_says_only_what_it_shows() {
        use super::*;
        let mut st = State::new(Default::default(), plain());
        st.sound.volume = 0.4;
        let says = |st: &State| status(st).join(" · ");
        assert_eq!(says(&st), "Not connected · Volume 40%");
        st.battery = Some(ardor_platform::power::Battery { percent: 78, charging: false, plugged: false, saver: false, minutes: Some(125) });
        assert_eq!(says(&st), "Not connected · Volume 40% · 78%, 2h 5m left");
        (st.battery, st.sound.muted) = (None, true);
        assert_eq!(says(&st), "Not connected · Muted");
        (st.net.name, st.net.online) = ("Lighthouse".into(), true);
        st.cfg.status.show(Symbol::Sound, false);
        assert_eq!((says(&st), opens_quick(&st)), ("Lighthouse".into(), true));
        st.net.flight = true;
        assert_eq!(says(&st), "Airplane mode Lighthouse");
        st.cfg.status.show(Symbol::Network, false);
        st.in_use.microphone = vec!["C:\\Recorder.exe".into()];
        assert_eq!((symbols(&st), opens_quick(&st)), (vec![Symbol::Microphone], false), "a program that listens does not do so for ever");
        assert_eq!(says(&st), "Recorder is listening");
        st.cfg.alerts.do_not_disturb = true;
        assert_eq!(says(&st), "Quiet · Recorder is listening", "do not disturb says so");
        st.cfg.alerts.do_not_disturb = false;
        // With nothing left the time stays, or there would be nothing to point at.
        let sh = ardor_compose::Gfx::fonts().unwrap();
        let ctx = Ctx { apps: 0, monitor: 1, w: 1920.0, h: 1080.0 };
        st.cfg.status.date = ardor_core::config::DateShows::Off;
        st.cfg.status.hidden = vec![Symbol::Clock];
        let whole = size(&st, &sh, ctx, Island::Status).0;
        st.cfg.status.hidden = Symbol::ALL.to_vec();
        let time = size(&st, &sh, ctx, Island::Status).0;
        assert!(time > 40.0 && time < whole, "{time} {whole}");
    }
    #[test]
    fn a_network_says_when_it_does_not_lead_to_the_internet() {
        use super::*;
        let mut st = State::new(Default::default(), plain());
        let mut says = |online, portal| {
            (st.net.name, st.net.online, st.net.portal) = ("Lighthouse".into(), online, portal);
            status(&st).into_iter().find(|s| s.starts_with("Lighthouse")).unwrap()
        };
        assert_eq!([says(true, false), says(false, false), says(false, true)], ["Lighthouse", "Lighthouse, No internet", "Lighthouse, Sign-in needed"]);
        // As on a plane.
        st.net.flight = true;
        assert!(status(&st).contains(&"Airplane mode Lighthouse, Sign-in needed".into()));
        st.net.name.clear();
        assert_eq!(cut_off(&st), None, "without a connection nothing keeps it from the internet");
    }
    #[test]
    fn each_island_takes_the_size_it_was_given() {
        use super::*;
        use ardor_core::config::ItemSize;
        let sh = ardor_compose::Gfx::fonts().unwrap();
        let mut st = State::new(Default::default(), plain());
        st.cfg.bar.order = vec![Island::Status, Island::Pill, Island::Apps, Island::Memory, Island::Cpu, Island::Disk, Island::Network];
        st.tasks = vec![ardor_core::tasks::Task { id: "a".into(), pinned: true, ..Default::default() }];
        let ctx = Ctx { apps: 1, monitor: 0, w: 1920.0, h: 1080.0 };
        for i in [Island::Status, Island::Pill, Island::Apps, Island::Memory, Island::Cpu, Island::Disk, Island::Network] {
            let width = |mode: ItemSize, st: &mut State| {
                st.cfg.bar.set_item_size(i, mode);
                size(st, &sh, ctx, i).0
            };
            let (compact, normal, wide) = (width(ItemSize::Compact, &mut st), width(ItemSize::Normal, &mut st), width(ItemSize::Wide, &mut st));
            assert!(compact <= normal && normal <= wide, "{i:?}: {compact} {normal} {wide}");
            assert!(wide > normal || i == Island::Apps, "{i:?}: wide adds room: {normal} {wide}");
            st.cfg.bar.set_item_size(i, ItemSize::Normal);
        }
    }
    #[test]
    fn a_battery_stands_out_when_something_is_up() {
        use super::*;
        let c = State::new(Default::default(), plain()).pal;
        let look = |percent, charging, plugged, saver| {
            let b = ardor_platform::power::Battery { percent, charging, plugged, saver, minutes: None };
            (battery_glyph(&b), battery_color(&b, &c, c.text))
        };
        assert_eq!(look(48, false, false, false), (g::BATTERY[5], c.text));
        assert_eq!(look(62, true, true, false), (g::CHARGING[6], c.good));
        assert_eq!(look(100, false, true, false), (g::CHARGING[10], c.text), "full and plugged in all day is no news");
        assert_eq!(look(18, false, false, true), (g::SAVER[2], c.warn));
        assert_eq!(look(8, false, false, true), (g::SAVER[1], c.bad), "nearly empty counts for more");
    }
    #[test]
    fn app_titles_move_as_keyed_label_sprites() {
        use super::*;
        let easel = crate::ui::tests::Easel::new();
        let mut st = State::new(Default::default(), plain());
        st.cfg.bar.titles = true;
        st.cfg.bar.several = Several::Apart;
        st.active = 1;
        st.wins = vec![
            ardor_platform::wins::Win { hwnd: 1, title: "Alpha".into(), aumid: String::new(), exe: String::new(), pid: 1, minimized: false, monitor: 0, topmost: false },
            ardor_platform::wins::Win { hwnd: 2, title: "Beta".into(), aumid: String::new(), exe: String::new(), pid: 2, minimized: false, monitor: 0, topmost: false },
        ];
        st.tasks = vec![ardor_core::tasks::Task { id: "a".into(), windows: vec![1], ..Default::default() }, ardor_core::tasks::Task { id: "b".into(), windows: vec![2], ..Default::default() }];
        let ctx = Ctx { apps: 2, monitor: 0, w: 1920.0, h: 1080.0 };
        let sh = ardor_compose::Gfx::fonts().unwrap();
        let (w, h) = size(&st, &sh, ctx, Island::Apps);
        let out = easel.draw(&st, ctx, (w, h), |ui| draw(ui, Island::Apps));
        for (id, hwnd, title) in [("a", 1, "Alpha"), ("b", 2, "Beta")] {
            let key = st.icon_of(id, hwnd);
            assert!(out.sprites.iter().any(|s| s.key == key), "missing icon sprite for {title}");
            assert!(out.sprites.iter().any(|s| s.key == format!("title:{key}") && !s.magnify && matches!(&s.draw, Drawn::Label(t, _, _) if t == title)), "missing label sprite for {title}");
        }
    }
    #[test]
    fn codes_are_split_in_half() {
        assert_eq!(super::spaced("482913"), "482 913");
        assert_eq!(super::spaced("1234"), "1234");
        assert_eq!(super::spaced("AB-12-CD"), "AB-12-CD");
    }

    #[test]
    fn marks_count_the_windows_up_to_three() {
        use super::*;
        let icon = 26.0;
        // Dots: one separate dot per window, centred under the icon, never past three.
        assert_eq!(mark_spans(Marks::Dots, 1, icon), [(-2.0, DOT)]);
        assert_eq!(mark_spans(Marks::Dots, 2, icon), [(-5.5, DOT), (1.5, DOT)]);
        assert_eq!(mark_spans(Marks::Dots, 7, icon), [(-9.0, DOT), (-2.0, DOT), (5.0, DOT)]);
        for n in 0..=9 {
            let spans = mark_spans(Marks::Dots, n, icon);
            assert_eq!(spans.len(), n.min(3), "{n} windows");
            let (first, last) = (spans.first().map(|s| s.0), spans.last().map(|s| s.0 + s.1));
            if let (Some(a), Some(b)) = (first, last) {
                assert!((a + b).abs() < 0.01, "{n} windows are centred: {spans:?}");
                assert!(b - a <= icon, "{n} windows fit under the icon: {spans:?}");
            }
            assert!(spans.windows(2).all(|w| w[0].0 + w[0].1 <= w[1].0), "{n} windows do not run together: {spans:?}");
        }
        // Lines: one line that grows with the windows, to the icon's width at three.
        assert_eq!(mark_spans(Marks::Lines, 1, icon), [(-6.5, 13.0)]);
        assert_eq!(mark_spans(Marks::Lines, 2, icon), [(-9.75, 19.5)]);
        assert_eq!(mark_spans(Marks::Lines, 3, icon), [(-13.0, 26.0)]);
        assert_eq!(mark_spans(Marks::Lines, 9, icon), mark_spans(Marks::Lines, 3, icon));
        // Off: the mark a call for attention gets is still the full line, whatever the count.
        assert_eq!(mark_spans(Marks::None, 1, icon), [(-13.0, 26.0)]);
        assert_eq!(mark_spans(Marks::None, 5, icon), [(-13.0, 26.0)]);
    }
    #[test]
    fn a_balance_only_ai_pill_is_padded_evenly() {
        use super::*;
        let sh = ardor_compose::Gfx::fonts().unwrap();
        let ctx = Ctx { apps: 0, monitor: 0, w: 1920.0, h: 1080.0 };
        let mut st = State::new(Default::default(), plain());
        let pad = |st: &State| {
            let mut f = Flow::new(None, &sh, st, ctx, Island::Ai);
            island(&mut f, st, ctx, Island::Ai);
            let w = f.size().0;
            let x_min = f.drawn.iter().map(|r| r.x).fold(f32::INFINITY, f32::min);
            let x_max = f.drawn.iter().map(|r| r.right()).fold(0.0_f32, f32::max);
            (x_min, w - x_max)
        };
        st.accounts = vec![Plan { id: "openrouter".into(), name: "OpenRouter".into(), maker: "OpenRouter".into(), balance: ardor_core::usage::Money::new(12.4, "USD"), ..Default::default() }];
        for detail in Detail::ALL {
            st.cfg.ai.detail = *detail;
            assert_eq!(pad(&st), (12.0, 12.0), "{detail:?}");
        }
        st.accounts =
            vec![Plan { id: "claude".into(), name: "Claude".into(), maker: "Claude".into(), windows: vec![Window { used: 42.0, length: 5 * 3600, ..Default::default() }], ..Default::default() }];
        st.cfg.ai.detail = Detail::Rings;
        let edge = (high(&st) - 23.5) / 2.0;
        assert_eq!(pad(&st), (edge, edge));
        st.cfg.ai.detail = Detail::Numbers;
        assert_eq!(pad(&st), (10.0, 14.0));
    }

    #[test]
    fn volume_and_light_pills_offer_sliders_instead_of_home() {
        use super::*;
        use crate::ui::tests::{screen, Easel};
        use std::time::{Duration, Instant};

        let easel = Easel::new();
        let sh = ardor_compose::Gfx::fonts().unwrap();
        let soon = Instant::now() + Duration::from_secs(60);
        let ctx = screen(1080.0);

        let mut st = State::new(Default::default(), plain());
        st.sound.volume = 0.65;
        st.volume_until = Some(soon);
        let sz = size(&st, &sh, ctx, Island::Pill);
        let out = easel.draw(&st, ctx, sz, |ui| draw(ui, Island::Pill));
        assert!(out.spots.iter().all(|s| !matches!(s.act, Act::Toggle(What::Home))));
        let mute = out.spots.iter().find(|s| matches!(s.act, Act::Mute)).unwrap();
        let slider = out.spots.iter().find(|s| matches!(s.act, Act::Slide(Slide::Volume))).unwrap();
        assert_eq!(mute.role, Role::Toggle(false));
        assert_eq!(slider.role, Role::Slider);
        assert!(slider.r.h <= 26.0, "pill slider must stay linear: {}", slider.r.h);
        assert!(mute.r.right() < slider.r.x, "mute and slider must not overlap");

        st.louder = Some(Louder { app: "app".into(), exe: "app.exe".into(), volume: 0.4, muted: true, until: soon });
        let sz = size(&st, &sh, ctx, Island::Pill);
        let out = easel.draw(&st, ctx, sz, |ui| draw(ui, Island::Pill));
        assert!(out.spots.iter().any(|s| matches!(&s.act, Act::MuteApp(exe, false) if exe == "app.exe")));
        assert!(out.spots.iter().any(|s| matches!(&s.act, Act::Slide(Slide::App(exe)) if exe == "app.exe")));

        st.volume_until = None;
        st.louder = None;
        st.light = Some(Light { level: 0.7, monitor: None, until: soon });
        let sz = size(&st, &sh, ctx, Island::Pill);
        let out = easel.draw(&st, ctx, sz, |ui| draw(ui, Island::Pill));
        assert!(out.spots.iter().all(|s| !matches!(s.act, Act::Toggle(What::Home))));
        let slider = out.spots.iter().find(|s| matches!(s.act, Act::Slide(Slide::Light))).unwrap();
        assert_eq!(slider.role, Role::Slider);
        assert!(slider.r.h <= 26.0);

        st.light = None;
        st.volume_until = Some(soon);
        st.cfg.bar.edge = Edge::Left;
        st.no_place.set(Some(ctx.monitor));
        assert!(matches!(whole(&st, Island::Pill, ctx.monitor), Some((_, Act::Mute))));
    }
    #[test]
    fn the_cover_tint_follows_album_colour_and_the_palette() {
        use super::*;
        use ardor_compose::painter::Bitmap;
        use ardor_platform::image::Pixels;
        use std::sync::Arc;
        let mut st = State::new(Default::default(), plain());
        st.cfg.look.album_colour = true;
        let tint = ardor_core::color::rgb(0xff0000);
        st.cover = Some((Arc::new(Pixels { w: 1, h: 1, bgra: vec![255, 0, 0, 255] }), Bitmap::new(1, 1, vec![255, 0, 0, 255]), Some(tint)));
        assert_eq!(cover_tint(&st), Some(tint));
        assert_eq!(music_color(&st), tint);
        st.cfg.look.album_colour = false;
        assert_eq!(cover_tint(&st), None);
        assert_eq!(music_color(&st), st.pal.accent);
        st.cfg.look.album_colour = true;
        st.pal.edge = Some(Color::WHITE);
        assert_eq!(cover_tint(&st), None, "a contrast theme keeps its own colours");
        assert_eq!(music_color(&st), st.pal.accent);
    }
    fn with_shot(st: &mut crate::state::State) {
        use super::*;
        st.stash.push(StashKind::Image("shot".into()), 0, Some(ardor_core::stash::Picture { w: 100, h: 100, bytes: 1, shot: true }));
        st.shot = Some(Shot { id: st.stash.items[0].id, until: std::time::Instant::now() + std::time::Duration::from_secs(60), away: false });
    }
    fn with_toast(st: &mut crate::state::State) {
        use super::*;
        let note = ardor_platform::notify::Note {
            id: 1,
            app: "App".into(),
            aumid: String::new(),
            title: "Title".into(),
            body: "Body".into(),
            at: 0,
            face: None,
            click: None,
            source: None,
            tray: None,
            asks: false,
        };
        st.toast = Some(Toast { note, until: std::time::Instant::now() + std::time::Duration::from_secs(60), to: To::Sender });
    }

    #[test]
    fn the_default_bar_and_pill_keep_their_old_geometry() {
        use super::*;
        let sh = ardor_compose::Gfx::fonts().unwrap();
        let ctx = Ctx { apps: 4, monitor: 0, w: 1920.0, h: 1080.0 };
        let mut st = State::new(Default::default(), plain());
        // Nothing chosen: 40 high, the pill 46, an app 42 wide.
        assert_eq!((high(&st), pill_high(&st), pill_h(&st), slot(&st)), (40.0, 46.0, 46.0, 42.0));
        st.cfg.bar.icon_size = 16.0;
        st.cfg.bar.icon_gap = 12.0;
        assert_eq!(slot(&st), 28.0);
        st.cfg.bar.icon_size = 28.0;
        st.cfg.bar.icon_gap = 20.0;
        assert_eq!(slot(&st), 48.0);
        st.cfg.bar.icon_gap = 0.0;
        assert_eq!(slot(&st), 42.0, "without a chosen gap the old slot stays");
        assert_eq!(pill_target(&st, ctx), None, "as wide as what it says");
        assert_eq!(size(&st, &sh, ctx, Island::TaskView), (40.0, 40.0));
        assert_eq!(size(&st, &sh, ctx, Island::Pill), (pill_width(&st, &sh, ctx), 46.0));
        assert_eq!(pill_height(&st, 0), 46.0);
        // A dot is as high and as wide as the islands beside it.
        st.cfg.pill.at_rest = AtRest::Dot;
        assert_eq!(pill_height(&st, 0), 40.0);
        assert_eq!(size(&st, &sh, ctx, Island::Pill), (40.0, 40.0));
        // A notification stands higher, with its picture 34 high and 6 around it.
        st.cfg.pill.at_rest = AtRest::Greeting;
        with_toast(&mut st);
        assert_eq!(pill_height(&st, 0), 62.0);
        st.toast = None;
        // The picture of a screenshot keeps its place in the pill.
        with_shot(&mut st);
        assert_eq!(shot_place(&st), Some(rect(6.0, 6.0, 34.0, 34.0)));
        st.shot = None;
    }

    #[test]
    fn the_bar_height_sets_the_islands_and_the_pill() {
        use super::*;
        let sh = ardor_compose::Gfx::fonts().unwrap();
        let ctx = Ctx { apps: 4, monitor: 0, w: 1920.0, h: 1080.0 };
        let mut st = State::new(Default::default(), plain());
        for height in [Bar::HEIGHT_MIN, Bar::HEIGHT, 52.0, Bar::HEIGHT_MAX] {
            st.cfg.bar.height = height;
            assert_eq!(high(&st), height);
            assert_eq!(pill_high(&st), height + 6.0);
            assert_eq!(pill_h(&st), height + 6.0);
            assert_eq!(size(&st, &sh, ctx, Island::TaskView), (height, height));
            assert_eq!(size(&st, &sh, ctx, Island::ShowDesktop), (height, height));
            assert_eq!(size(&st, &sh, ctx, Island::Pill).1, height + 6.0);
            assert_eq!(pill_height(&st, 0), height + 6.0);
            assert_eq!(osd_size(&st), (246.0, height + 6.0));
            // On an upright bar the islands and the pill are just as thick.
            st.cfg.bar.edge = Edge::Left;
            assert_eq!(size(&st, &sh, ctx, Island::TaskView), (height, height));
            assert_eq!(size(&st, &sh, ctx, Island::Pill).0, height + 6.0);
            st.cfg.bar.edge = Edge::Bottom;
            // Where volume and brightness show is chosen on its own.
            st.cfg.pill.levels = Edge::Left;
            assert_eq!(osd_size(&st), (height + 6.0, 210.0));
            st.cfg.pill.levels = Edge::Bottom;
            // The picture of a screenshot follows the pill.
            with_shot(&mut st);
            let h = height + 6.0 - 12.0;
            assert_eq!(shot_place(&st), Some(rect(6.0, 6.0, h, h)));
            st.shot = None;
        }
    }

    #[test]
    fn the_pill_can_be_as_high_as_the_others() {
        use super::*;
        let sh = ardor_compose::Gfx::fonts().unwrap();
        let ctx = Ctx { apps: 4, monitor: 0, w: 1920.0, h: 1080.0 };
        let mut st = State::new(Default::default(), plain());
        st.cfg.pill.level = true;
        assert_eq!((pill_h(&st), pill_height(&st, 0)), (40.0, 40.0));
        assert_eq!(size(&st, &sh, ctx, Island::Pill).1, 40.0);
        // A dot and the pill are one and the same.
        st.cfg.pill.at_rest = AtRest::Dot;
        assert_eq!(pill_height(&st, 0), 40.0);
        st.cfg.pill.at_rest = AtRest::Greeting;
        // A notification still needs its room, and gets it.
        with_toast(&mut st);
        assert_eq!(pill_height(&st, 0), 62.0);
        st.toast = None;
        // A screenshot leaves 5 around it, so it is 30 high.
        with_shot(&mut st);
        assert_eq!(shot_place(&st), Some(rect(5.0, 5.0, 30.0, 30.0)));
        st.shot = None;
        // On an upright bar the pill is as thick as the bar.
        st.cfg.bar.edge = Edge::Left;
        assert_eq!(size(&st, &sh, ctx, Island::Pill).0, 40.0);
        st.cfg.bar.edge = Edge::Bottom;
        // A higher bar keeps the notification as it is, until the pill itself is higher.
        st.cfg.bar.height = 64.0;
        with_toast(&mut st);
        assert_eq!((pill_h(&st), pill_height(&st, 0)), (64.0, 64.0));
        st.cfg.pill.level = false;
        assert_eq!((pill_h(&st), pill_height(&st, 0)), (70.0, 70.0));
        st.toast = None;
    }

    #[test]
    fn a_chosen_width_holds_for_the_pill() {
        use super::*;
        let gfx = ardor_compose::Gfx::fonts().unwrap();
        let mut st = State::new(Default::default(), plain());
        let ctx = Ctx { apps: 4, monitor: 1, w: 1920.0, h: 1080.0 };
        let wide = |st: &State, ctx| size(st, &gfx, ctx, Island::Pill).0;
        let greeting = wide(&st, ctx);
        for (chosen, grown, expected) in [
            (PillWidth::Home, None, super::super::home::W),
            (PillWidth::Medium, None, MEDIUM),
            (PillWidth::Grows, None, MEDIUM),
            (PillWidth::Grows, Some((1, 0.5)), (MEDIUM + super::super::home::W) / 2.0),
            (PillWidth::Grows, Some((1, 1.0)), super::super::home::W),
            (PillWidth::Grows, Some((2, 1.0)), MEDIUM),
        ] {
            (st.cfg.pill.width, st.pill_grown) = (chosen, grown);
            assert_eq!(wide(&st, ctx), expected, "{chosen:?} {grown:?}");
            st.track = Some(crate::state::tests::track("player", true));
            assert_eq!(wide(&st, ctx), expected, "music, {chosen:?} {grown:?}");
            st.track = None;
        }
        (st.cfg.pill.width, st.pill_grown) = (PillWidth::Home, None);
        // Never more than the screen has room for.
        assert_eq!(wide(&st, Ctx { w: 400.0, ..ctx }), 360.0);
        // A dot stays as high and as wide as the islands beside it, and nothing stays small too.
        st.cfg.pill.at_rest = AtRest::Dot;
        assert_eq!(wide(&st, ctx), high(&st));
        // What needs more keeps its own width.
        st.cfg.pill.at_rest = AtRest::Words;
        st.cfg.pill.words = "w".repeat(80);
        st.cfg.pill.width = PillWidth::Medium;
        assert!(wide(&st, ctx) > MEDIUM);
        // An upright pill is left as it is.
        (st.cfg.pill.at_rest, st.cfg.bar.edge) = (AtRest::Greeting, Edge::Left);
        assert_eq!(wide(&st, ctx), pill_h(&st));
        (st.cfg.bar.edge, st.cfg.pill.width) = (Edge::Bottom, PillWidth::AsIs);
        assert_eq!(wide(&st, ctx), greeting);
    }
    #[test]
    fn silence_is_shown_crossed_out_at_zero_percent() {
        use super::*;
        use crate::ui::g;
        assert_eq!(loud(0.0), g::MUTE);
        assert_eq!(loud(0.004), g::MUTE);
        assert_eq!(loud(0.01), g::VOLUME[1]);
        assert_eq!(loud(0.33), g::VOLUME[1]);
        assert_eq!(loud(0.34), g::VOLUME[2]);
        assert_eq!(loud(1.0), g::VOLUME[3]);
    }
}
