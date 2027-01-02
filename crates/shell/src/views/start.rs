//! Start and search are one panel: typing turns the first into the second.
use crate::state::*;
use crate::ui::*;
use ardor_core::applist::{self, Cell, Row};
use ardor_core::config::{AppsAs, StartAt, StartSize};
use ardor_core::i18n::tr;
use ardor_core::start::Tile;
use ardor_core::{rect, Rect};

const PAD: f32 = 18.0;
const SEARCH: f32 = 48.0;
const SEARCH_GAP: f32 = 12.0;
const TILE: f32 = 92.0;
const COLUMN: f32 = 604.0 / 6.0;
const QUICK_COLUMN: f32 = 72.0;
pub const ICON_SIZE: f32 = 40.0;
pub const FOLDER_RADIUS: f32 = 11.5;
const HEADER: f32 = 30.0;
const FOLDER_COLS: usize = 4;
/// How many results are in sight at least. The others are a scroll away.
const ROWS: usize = 7;
const ROW: f32 = 50.0;
/// The card next to the results: its picture, names and button, and a line for everything else that can be done.
const CARD: f32 = 198.0;
const LINE: f32 = 34.0;
/// What stands above the recent files and all apps.
const HEADING: f32 = 34.0;
const FILE: f32 = 48.0;
/// The header of a folder of all apps in the grid, and the gap under it.
const APPS_FOLDER_HEAD: f32 = 44.0;
/// All apps as a list: a letter, and an app or a folder.
const LETTER: f32 = 30.0;
const APP: f32 = 42.0;
const AZ: &str = "A–Z";

/// How many apps are next to each other, how many rows of pins there are before one has to scroll, and how many of all apps.
fn shape(st: &State) -> (usize, usize, f32) {
    match st.cfg.search.start_size {
        StartSize::Small => (5, 2, 1.4),
        StartSize::Normal => (6, 3, 2.4),
        StartSize::Large => (8, 4, 3.4),
    }
}
/// How many pins are next to each other, in Start itself and in a folder.
pub fn cols(st: &State, folder: bool) -> usize {
    if folder {
        FOLDER_COLS
    } else {
        shape(st).0
    }
}
/// The apps listed below the pins. What only uninstalls one is left to the search.
fn listed(st: &State) -> Vec<&ardor_platform::apps::App> {
    let s = &st.cfg.search;
    st.apps.iter().filter(|a| s.all_apps && !a.uninstalls && !s.hidden.contains(&a.id)).collect()
}
/// The apps with the most screen time that are not among the pins above them anyway: one row.
fn used(st: &State) -> Vec<&ardor_platform::apps::App> {
    let s = &st.cfg.search;
    if !s.most_used {
        return vec![];
    }
    let pins = st.start_pins();
    let apps = st.screen.most_used(st.today()).into_iter().filter(|id| !(s.pinned && pins.contains(id) || s.hidden.iter().any(|h| h == id)));
    apps.filter_map(|id| st.apps.iter().find(|a| a.id == id && !a.uninstalls)).take(cols(st, false)).collect()
}
/// The apps used last, in that order: one row. Apps with a window are already on the bar, and those pinned right above
/// stay above; hidden apps stay hidden.
fn recent_apps(st: &State) -> Vec<&ardor_platform::apps::App> {
    let s = &st.cfg.search;
    if !s.recent_apps {
        return vec![];
    }
    let pins = st.start_pins();
    let open = |id: &str| st.tasks.iter().any(|t| t.id == id && !t.windows.is_empty());
    st.screen
        .recent
        .iter()
        .filter(|id| !(s.pinned && pins.contains(id) || s.hidden.contains(id) || open(id)))
        .filter_map(|id| st.apps.iter().find(|a| a.id == *id && !a.uninstalls))
        .take(cols(st, false))
        .collect()
}
/// The same as a list.
/// The tiles of the grid: in folders mode the same grouping as the list, else every app on its own.
fn cells_of(st: &State, all: &[&ardor_platform::apps::App]) -> Vec<Cell> {
    if st.cfg.search.apps_as == AppsAs::Grid && st.cfg.search.folders {
        let apps: Vec<(&str, &str)> = all.iter().map(|a| (a.name.as_str(), a.folder.as_str())).collect();
        applist::grid(&apps)
    } else {
        (0..all.len()).map(Cell::App).collect()
    }
}
/// The places in `listed` of the apps in the folder with this name, grouped as in the list.
/// This is also what a pinned folder of the Windows menu opens, in the list view too.
fn folder_members(st: &State, name: &str) -> Option<Vec<usize>> {
    if !st.cfg.search.folders {
        return None;
    }
    let all = listed(st);
    let apps: Vec<(&str, &str)> = all.iter().map(|a| (a.name.as_str(), a.folder.as_str())).collect();
    applist::grid(&apps).into_iter().find_map(|c| match c {
        Cell::Folder { name: n, apps } if n == name => Some(apps),
        _ => None,
    })
}
/// The ids of the apps in the folder with this name, for pinning it as it is now.
pub fn folder_app_ids(st: &State, name: &str) -> Vec<String> {
    let all = listed(st);
    folder_members(st, name).map_or_else(Vec::new, |apps| apps.iter().map(|&i| all[i].id.clone()).collect())
}
/// The folder of all apps the grid is inside, with the places of its apps in `listed`.
fn open_folder(st: &State) -> Option<(String, Vec<usize>)> {
    let name = st.apps_folder.as_ref()?;
    folder_members(st, name).map(|apps| (name.clone(), apps))
}
fn rows(st: &State) -> Vec<Row> {
    let apps: Vec<(&str, &str)> = listed(st).iter().map(|a| (a.name.as_str(), if st.cfg.search.folders { a.folder.as_str() } else { "" })).collect();
    applist::rows(&apps, &st.open_folders)
}
fn row_height(r: &Row) -> f32 {
    if matches!(r, Row::Letter(_)) {
        LETTER
    } else {
        APP
    }
}
/// The letters all apps begin with, and how far down each of them is.
pub fn letters(st: &State) -> Vec<(char, f32)> {
    if let Some((_, apps)) = open_folder(st) {
        let all = listed(st);
        return applist::letters(apps.iter().map(|&i| all[i].name.as_str())).into_iter().map(|(l, i)| (l, APPS_FOLDER_HEAD + (i / cols(st, false)) as f32 * TILE)).collect();
    }
    if st.cfg.search.apps_as == AppsAs::Grid && st.cfg.search.recent_first {
        return vec![];
    }
    let mut y = pins_height(st, usize::MAX) + recent_apps_height(st) + used_height(st) + files_height(st) + HEADING;
    match st.cfg.search.apps_as {
        AppsAs::Grid => {
            let all = listed(st);
            let cells = cells_of(st, &all);
            let names = cells.iter().map(|c| match c {
                Cell::Folder { name, .. } => name.as_str(),
                Cell::App(at) => all[*at].name.as_str(),
            });
            applist::letters(names).into_iter().map(|(l, i)| (l, y + (i / cols(st, false)) as f32 * TILE)).collect()
        }
        AppsAs::List => {
            let mut out = vec![];
            for r in rows(st) {
                if let Row::Letter(l) = r {
                    out.push((l, y));
                }
                y += row_height(&r);
            }
            out
        }
    }
}
fn searching(st: &State) -> bool {
    !st.query(Field::Search).trim().is_empty()
}

/// Of the pins with their heading, up to that many rows of them.
fn pins_height(st: &State, most: usize) -> f32 {
    if !st.cfg.search.pinned {
        return 0.0;
    }
    let count = st.cfg.bar.start_pins.as_ref().map_or_else(|| st.pins().len(), |p| p.0.len());
    HEADER + count.div_ceil(cols(st, false)).clamp(1, most) as f32 * TILE
}
fn recent_apps_height(st: &State) -> f32 {
    if recent_apps(st).is_empty() {
        0.0
    } else {
        HEADING + TILE
    }
}
fn used_height(st: &State) -> f32 {
    if used(st).is_empty() {
        0.0
    } else {
        HEADING + TILE
    }
}
fn files_height(st: &State) -> f32 {
    match recent(st) {
        0 => 0.0,
        n => HEADING + n.div_ceil(2) as f32 * FILE,
    }
}
fn list_height(st: &State) -> f32 {
    if let Some((_, apps)) = open_folder(st) {
        return APPS_FOLDER_HEAD + apps.len().div_ceil(cols(st, false)).max(1) as f32 * TILE;
    }
    let apps = match st.cfg.search.apps_as {
        _ if listed(st).is_empty() => 0.0,
        AppsAs::Grid => HEADING + cells_of(st, &listed(st)).len().div_ceil(cols(st, false)) as f32 * TILE,
        AppsAs::List => HEADING + rows(st).iter().map(row_height).sum::<f32>(),
    };
    pins_height(st, usize::MAX) + recent_apps_height(st) + used_height(st) + files_height(st) + apps
}
/// The first rows of pins, the recent files, and enough of all apps to see that there is more below.
fn shown_height(st: &State) -> f32 {
    let (_, pins, apps) = shape(st);
    pins_height(st, pins) + recent_apps_height(st) + used_height(st) + files_height(st) + if listed(st).is_empty() { 0.0 } else { HEADING + apps * TILE }
}

pub fn size(st: &State, ctx: Ctx) -> (f32, f32) {
    if searching(st) {
        let list = (st.results.len().min(ROWS) as f32 * ROW).max(CARD + 3.0 * LINE);
        // Enough for any of them, so that it stays as it is while going through the list.
        let list = st.results.iter().map(|h| CARD + h.more.len() as f32 * LINE).fold(list, f32::max);
        return (800.0f32.min(ctx.w - 24.0), PAD + SEARCH + SEARCH_GAP + list + 12.0 + 20.0 + PAD);
    }
    rest(st, ctx)
}
/// While nothing is looked for.
fn rest(st: &State, ctx: Ctx) -> (f32, f32) {
    // A small panel with all 12 apps still leaves room between their icons and names, within the screen.
    let quick_width = st.cfg.bar.quick_launch.ids().len() as f32 * QUICK_COLUMN;
    let w = 2.0 * PAD + (shape(st).0 as f32 * COLUMN).max(quick_width);
    // In the middle of the screen it leaves the bar alone.
    let room = ctx.h - if st.cfg.search.start_at == StartAt::Middle { (2.0 * crate::layout::strip(st)).max(120.0) } else { 24.0 };
    (w.min(ctx.w - 24.0), (PAD + SEARCH + SEARCH_GAP + quick_height(st) + shown_height(st) + 10.0 + 40.0 + PAD).min(room))
}
/// Where it is in the middle of the screen. The field stays where it is when typing turns Start into search.
pub fn middle(st: &State, ctx: Ctx, s: (f32, f32)) -> Rect {
    let (m, top) = (crate::layout::middle(ctx, s), crate::layout::middle(ctx, rest(st, ctx)).y);
    rect(m.x, top.min(ctx.h - s.1 - 12.0).max(12.0), s.0, s.1)
}

fn quick_height(st: &State) -> f32 {
    if st.cfg.bar.quick_launch.ids().is_empty() {
        0.0
    } else {
        HEADER + TILE
    }
}

/// The search field and the Quick Launch row stay out of the scrolling part, and a drop is placed by the same
/// coordinates.
fn header(st: &State, panel: Rect) -> (Rect, Rect, Rect) {
    let mut a = panel.inset(PAD, PAD);
    let field = a.cut_top(SEARCH);
    a.cut_top(SEARCH_GAP);
    let shelf = a.cut_top(if searching(st) { 0.0 } else { quick_height(st) });
    (field, shelf, a)
}

fn quick_columns(st: &State) -> usize {
    cols(st, false).max(st.cfg.bar.quick_launch.ids().len())
}

/// Where an app held for Quick Launch would land on the page `panel`, at the desktop point `(x, y)`.
pub fn quick_target(st: &State, panel: Rect, x: f32, y: f32) -> Option<usize> {
    let drag = st.quick_drag.as_ref()?;
    if searching(st) {
        return None;
    }
    let (field, shelf, _) = header(st, panel);
    let count = st.cfg.bar.quick_launch.ids().len();
    if count == 0 {
        return (drag.source == QuickSource::AllApps && field.contains(x, y)).then_some(0);
    }
    if !shelf.contains(x, y) {
        return None;
    }
    let offset = if st.rtl { shelf.right() - x } else { x - shelf.x };
    let pos = offset * quick_columns(st) as f32 / shelf.w;
    Some(match drag.source {
        QuickSource::Shelf => (pos as usize).min(count - 1),
        QuickSource::AllApps => (pos.round() as usize).min(count),
    })
}

fn quick_launch(ui: &mut Ui, mut shelf: Rect) {
    let st = ui.st;
    let original = &st.cfg.bar.quick_launch;
    let drag = st.quick_drag.as_ref();
    let mut rearranged: Option<ardor_core::start::QuickLaunch> = None;
    ui.text(tr("Quick Launch"), shelf.cut_top(HEADER).inset(6.0, 0.0), 13.0, 600, ui.c.dim);
    let cells = shelf.columns(quick_columns(st), 0.0);
    if let Some(drag) = drag {
        ui.chosen(shelf, 16.0, 0.07);
        if let Some(at) = drag.target {
            match drag.source {
                QuickSource::Shelf => {
                    let mut r = original.clone();
                    r.move_to(&drag.id, at);
                    rearranged = Some(r);
                }
                QuickSource::AllApps if !original.contains(&drag.id) => {
                    let x = cells.get(at).map_or(shelf.right(), |r| r.x);
                    ui.p.fill(rect(x - 1.5, shelf.y + 8.0, 3.0, shelf.h - 16.0), 1.5, ui.c.accent);
                }
                _ => {}
            }
        }
    }
    let row = rearranged.as_ref().unwrap_or(original);
    for (id, r) in row.ids().iter().zip(cells) {
        let q = r.inset(((r.w - ICON_SIZE) / 2.0).clamp(0.0, 4.0), 3.0);
        if let Some(drag) = st.quick_drag.as_ref().filter(|d| d.id == *id && d.target.is_some()) {
            ui.chosen(q, 16.0, 0.15);
            if drag.source == QuickSource::Shelf {
                continue;
            }
        }
        let name = st.app_name(id);
        let spot = ui.spot(q, &name, 16.0, Act::Launch(id.clone()));
        spot.alt = Act::Open(What::Menu(Menu::StartApp(id.clone())));
        spot.tip = Some(name.clone());
        spot.detail = tr("Quick Launch").into();
        app_icon(ui, tile_icon(q), id);
        tile_name(ui, r, &name);
    }
}

pub fn draw(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let (field, shelf, mut a) = header(st, ui.p.area());
    // An empty row borrows the search field for the drop hint, so the list does not move during a drag.
    if let Some(d) = st.quick_drag.as_ref().filter(|d| d.source == QuickSource::AllApps && shelf.h == 0.0 && !searching(st)) {
        ui.chosen(field, 16.0, if d.target.is_some() { 0.22 } else { 0.1 });
        ui.center(tr("Add to Quick Launch"), field, 15.0, 600, c.text);
    } else {
        ui.field(field, Field::Search, tr("Search apps, files and the web"), Some(g::SEARCH), 15.0);
    }
    if searching(st) {
        return results(ui, a);
    }
    if shelf.h > 0.0 {
        quick_launch(ui, shelf);
    }
    let mut foot = a.cut_bottom(40.0);
    a.cut_bottom(10.0);
    ui.out.body = Some((a, list_height(st)));

    // From the right. The first one behind a menu, so that no single click turns the computer off.
    let mut buttons =
        vec![(g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power))), (g::LOCK, tr("Lock"), Act::Session(Session::Lock)), (g::SETTINGS, tr("Windows settings"), Act::Url("ms-settings:".into()))];
    if st.cfg.search.places {
        // By the names Windows has for them, wherever they are.
        buttons.extend(
            [(g::PICTURE, tr("Pictures"), "shell:My Pictures"), (g::DOWNLOAD, tr("Downloads"), "shell:Downloads"), (g::FILE, tr("Documents"), "shell:Personal")]
                .map(|(gl, l, at)| (gl, l, Act::Url(at.into()))),
        );
    }
    let me = foot.cut_left((foot.w - 40.0 * buttons.len() as f32).min(260.0));
    let pic = rect(me.x, me.cy() - 15.0, 30.0, 30.0);
    let name = Some(st.cfg.general.name.trim()).filter(|n| !n.is_empty()).unwrap_or(&st.user);
    match st.user_picture.as_ref().and_then(|p| st.icon(p)) {
        Some(b) => ui.p.image(&b, pic, 15.0, 1.0),
        None => {
            ui.p.fill(pic, 15.0, c.accent);
            let initial: String = name.chars().next().unwrap_or('S').to_uppercase().collect();
            ui.center(&initial, pic, 13.5, 600, c.on_accent);
        }
    }
    ui.text(name, rect(pic.right() + 10.0, me.y, me.w - 40.0, me.h), 13.0, 600, c.text);
    ui.spot(me.inset(-4.0, 1.0), tr("Account settings"), 16.0, Act::Url("ms-settings:yourinfo".into()));
    for (gl, l, act) in buttons {
        let b = foot.cut_right(40.0);
        ui.icon_button(b.center(36.0, 36.0), gl, l, act).tip = Some(l.into());
    }
}
fn recent(st: &State) -> usize {
    if st.cfg.search.recent {
        st.recent.len().min(6)
    } else {
        0
    }
}

fn app_icon(ui: &Ui, r: Rect, id: &str) {
    ui.picture(&IconRef::App(id.into()), r);
}

fn folder_icon<'a>(ui: &Ui, r: Rect, apps: impl Iterator<Item = &'a str> + Clone) {
    if !ui.p.sees(r.inset(-4.0, -4.0)) {
        return;
    }
    folder_plate(ui.p, &ui.c, r, FOLDER_RADIUS);
    let preview = apps.take(4);
    let count = preview.clone().count();
    for (i, id) in preview.enumerate() {
        app_icon(ui, miniature(r, 1.0, count, i), id);
    }
}

pub fn drag_icon(ui: &Ui, tile: &Tile) {
    let r = ui.p.area().center(ICON_SIZE, ICON_SIZE);
    match tile {
        Tile::App(id) => app_icon(ui, r, id),
        Tile::Folder(id) => {
            if let Some(f) = ui.st.cfg.bar.start_pins.as_ref().and_then(|p| p.folder(*id)) {
                folder_icon(ui, r, f.apps.iter().map(String::as_str));
            }
        }
    }
}

pub fn folder_size(st: &State, ctx: Ctx) -> (f32, f32) {
    let count = st.start_folder().map_or(0, |f| f.apps.len());
    let rows = count.div_ceil(FOLDER_COLS).clamp(1, 3);
    let height = 80.0 + TILE * rows as f32;
    (436.0, height.min(size(st, ctx).1 - 32.0))
}

pub fn folder(ui: &mut Ui) {
    let Some(f) = ui.st.start_folder() else { return };
    let mut a = ui.p.area().inset(PAD, PAD);
    let header = a.cut_top(38.0);
    if ui.st.field == Some(Field::FolderName) {
        ui.field(header.inset(24.0, 0.0), Field::FolderName, tr("Folder name"), None, 16.0);
    } else {
        let width = (ui.p.measure(&f.name, 16.0, 600) + 32.0).clamp(72.0, header.w);
        let title = header.center(width, header.h);
        let s = ui.spot(title, &f.name, 12.0, Act::EditFolder(f.id));
        s.tip = Some(tr("Rename").into());
        ui.center(&f.name, title.inset(8.0, 0.0), 16.0, 600, ui.c.text);
    }
    a.cut_top(6.0);
    ui.out.body = Some((a, TILE * f.apps.len().div_ceil(FOLDER_COLS).max(1) as f32));
}

pub fn folder_body(ui: &mut Ui) {
    let Some(f) = ui.st.start_folder() else { return };
    let mut a = ui.p.area();
    grid(ui, &mut a, Some(f.id));
}

/// The icon inside the shortcut's clickable area, also the origin of a folder opening.
pub fn tile_icon(spot: Rect) -> Rect {
    rect(spot.cx() - ICON_SIZE / 2.0, spot.y + 12.0, ICON_SIZE, ICON_SIZE)
}

fn tile_name(ui: &Ui, r: Rect, name: &str) {
    ui.center(name, rect(r.x + 5.0, r.bottom() - 31.0, r.w - 10.0, 20.0), 12.0, 400, ui.c.text);
}

/// Draw both the static tiles and their individual layers during a drag.
pub fn paint_tile(ui: &Ui, r: Rect, tile: &Tile, group: Option<&str>) {
    let q = r.inset(4.0, 3.0);
    let icon = tile_icon(q);
    let pins = ui.st.cfg.bar.start_pins.as_ref();
    match (tile, group) {
        (Tile::App(id), None) => {
            app_icon(ui, icon, id);
            tile_name(ui, r, &ui.st.app_name(id));
        }
        (Tile::App(id), Some(held)) => {
            folder_icon(ui, icon, [id.as_str(), held].into_iter());
            let base = tr("New folder");
            let name = pins.map_or_else(|| base.to_owned(), |p| p.folder_name(base));
            tile_name(ui, r, &name);
        }
        (Tile::Folder(id), _) => {
            let Some(f) = pins.and_then(|p| p.folder(*id)) else { return };
            folder_icon(ui, icon, f.apps.iter().map(String::as_str).chain(group));
            tile_name(ui, r, &f.name);
        }
    }
    if group.is_some() {
        ui.p.stroke(q.inset(1.0, 1.0), 15.0, 2.0, ui.c.accent);
    }
}

fn grid(ui: &mut Ui, a: &mut Rect, folder: Option<u32>) {
    let st = ui.st;
    let cols = cols(st, folder.is_some());
    let drag = st.pin_drag.as_ref().filter(|d| d.folder == folder);
    let tiles = st.start_pins().tiles(folder).unwrap_or_default();
    if tiles.is_empty() && folder.is_none() {
        ui.text(tr("Right-click an app to pin it here"), a.cut_top(TILE).inset(6.0, 0.0), 13.0, 400, ui.c.faint);
    }
    for row in tiles.chunks(cols) {
        for (i, r) in a.cut_top(TILE).columns(cols, 0.0).into_iter().enumerate() {
            ui.out.pin_cells.push(r);
            let Some(tile) = row.get(i) else { continue };
            if drag.is_some() {
                continue;
            }
            let q = r.inset(4.0, 3.0);
            let act = Act::StartTile(tile.clone());
            match tile {
                Tile::App(id) => {
                    let name = st.app_name(id);
                    let s = ui.spot(q, &name, 16.0, act);
                    s.alt = Act::Open(What::Menu(Menu::StartApp(id.clone())));
                    s.tip = Some(name);
                }
                Tile::Folder(id) => {
                    let Some(f) = st.cfg.bar.start_pins.as_ref().and_then(|p| p.folder(*id)) else { continue };
                    let s = ui.spot(q, &f.name, 16.0, act);
                    s.alt = Act::Open(What::Menu(if f.windows { Menu::AppsFolder(f.name.clone()) } else { Menu::StartFolder(*id) }));
                    s.detail = tr("Folder").into();
                    s.tip = Some(f.name.clone());
                }
            }
            paint_tile(ui, r, tile, None);
        }
    }
    if let Some(d) = drag {
        if let Some(r) = ui.out.pin_cells.get(d.gap).filter(|_| d.target == ardor_core::start::Target::Insert) {
            ui.chosen(r.inset(5.0, 4.0), 16.0, 0.13);
        }
    }
}

/// Inside a folder of all apps: back and its name over the same tiles as outside.
fn apps_folder_body(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some((name, apps)) = open_folder(st) else { return };
    let all = listed(st);
    let mut head = a.cut_top(36.0);
    ui.icon_button(head.cut_left(34.0).center(32.0, 32.0), g::BACK, tr("Back"), Act::AppFolderBack);
    head.cut_left(8.0);
    ui.text(&name, head, 15.0, 600, c.text);
    a.cut_top(APPS_FOLDER_HEAD - 36.0);
    let cols = cols(st, false);
    for row in apps.chunks(cols) {
        for (&at, r) in row.iter().zip(a.cut_top(TILE).columns(cols, 0.0)) {
            let app = all[at];
            let q = r.inset(4.0, 3.0);
            ui.spot(q, &app.name, 16.0, Act::Launch(app.id.clone())).alt = Act::Open(What::Menu(Menu::StartApp(app.id.clone())));
            app_icon(ui, tile_icon(q), &app.id);
            tile_name(ui, r, &app.name);
        }
    }
}

pub fn body(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    if st.apps_folder.is_some() && open_folder(st).is_some() {
        return apps_folder_body(ui, a);
    }
    if searching(st) {
        return result_rows(ui, a);
    }
    if st.cfg.search.pinned {
        ui.text(tr("Pinned"), a.cut_top(HEADER).inset(6.0, 0.0), 13.0, 600, c.dim);
        grid(ui, &mut a, None);
    }
    let recent_row = recent_apps(st);
    if !recent_row.is_empty() {
        ui.text(tr("Recently used apps"), a.cut_top(HEADING).inset(6.0, 0.0), 13.0, 600, c.dim);
        app_grid(ui, &mut a, &recent_row);
    }
    let used = used(st);
    if !used.is_empty() {
        ui.text(tr("Most used"), a.cut_top(HEADING).inset(6.0, 0.0), 13.0, 600, c.dim);
        app_grid(ui, &mut a, &used);
    }
    if recent(st) > 0 {
        ui.text(tr("Recent"), a.cut_top(HEADING).inset(6.0, 0.0), 13.0, 600, c.dim);
        for row in st.recent[..recent(st)].chunks(2) {
            for ((name, path), mut r) in row.iter().zip(a.cut_top(FILE).columns(2, 6.0)) {
                r = r.inset(2.0, 2.0);
                ui.spot(r, name, 12.0, Act::Url(path.clone())).alt = Act::Open(What::Menu(Menu::File(path.clone())));
                r.cut_left(8.0);
                ui.picture(&IconRef::File(path.clone()), r.cut_left(28.0).center(26.0, 26.0));
                r.cut_left(10.0);
                ui.text(name, r, 12.5, 400, c.text);
            }
        }
    }
    // The list takes a moment after the start.
    let mut apps = listed(st);
    if apps.is_empty() {
        return;
    }
    let mut top = a.cut_top(HEADING).inset(6.0, 0.0);
    let grid = st.cfg.search.apps_as == AppsAs::Grid;
    let recent = grid && st.cfg.search.recent_first;
    if grid {
        let order = |on| Act::Set(std::rc::Rc::new(move |c| c.search.recent_first = on));
        let choices = [(tr("By name").into(), !recent, order(false)), (tr("Recent").into(), recent, order(true))];
        let width = [tr("By name"), tr("Recent")].iter().map(|s| ui.p.measure(s, 12.5, 600) + 26.0).sum::<f32>();
        ui.segments(top.cut_right(width.min(top.w * 0.65)).inset(0.0, 2.0), &choices);
        if recent {
            st.screen.by_last_use(&mut apps, |a| &a.id);
        }
    }
    if !recent {
        let w = ui.p.measure(AZ, 12.0, 600) + 20.0;
        let az = top.cut_right(w).center(w, 24.0);
        ui.spot(az, tr("Go to a letter"), 9.0, Act::Open(What::Menu(Menu::Letters))).tip = Some(tr("Go to a letter").into());
        ui.center(AZ, az, 12.0, 600, c.dim);
    }
    ui.text(tr("All apps"), top, 13.0, 600, c.dim);
    if st.cfg.search.apps_as == AppsAs::List {
        return list(ui, a);
    }
    let all = apps;
    let cols = cols(st, false);
    for row in cells_of(st, &all).chunks(cols) {
        for (cell, r) in row.iter().zip(a.cut_top(TILE).columns(cols, 0.0)) {
            let q = r.inset(4.0, 3.0);
            match cell {
                Cell::App(at) => {
                    let app = all[*at];
                    let s = ui.spot(q, &app.name, 16.0, Act::Launch(app.id.clone()));
                    s.alt = Act::Open(What::Menu(Menu::StartApp(app.id.clone())));
                    s.tip = Some(app.name.clone());
                    app_icon(ui, tile_icon(q), &app.id);
                    tile_name(ui, r, &app.name);
                }
                Cell::Folder { name, apps } => {
                    let s = ui.spot(q, name, 16.0, Act::AppFolder(name.clone()));
                    s.alt = Act::Open(What::Menu(Menu::AppsFolder(name.clone())));
                    s.detail = tr("Folder").into();
                    s.tip = Some(name.clone());
                    folder_icon(ui, tile_icon(q), apps.iter().map(|&i| all[i].id.as_str()));
                    tile_name(ui, r, name);
                }
            }
        }
    }
}

/// Apps next to each other, in as many rows as it takes.
fn app_grid(ui: &mut Ui, a: &mut Rect, all: &[&ardor_platform::apps::App]) {
    let cols = cols(ui.st, false);
    for row in all.chunks(cols) {
        for (app, r) in row.iter().zip(a.cut_top(TILE).columns(cols, 0.0)) {
            let q = r.inset(4.0, 3.0);
            let s = ui.spot(q, &app.name, 16.0, Act::Launch(app.id.clone()));
            s.alt = Act::Open(What::Menu(Menu::StartApp(app.id.clone())));
            s.tip = Some(app.name.clone());
            app_icon(ui, tile_icon(q), &app.id);
            tile_name(ui, r, &app.name);
        }
    }
}

fn list(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let all = listed(st);
    for row in rows(st) {
        let r = a.cut_top(row_height(&row)).inset(2.0, 1.0);
        let (pic, text) = (rect(r.x + 10.0, r.cy() - 13.0, 26.0, 26.0), rect(r.x + 48.0, r.y, r.w - 60.0, r.h));
        match row {
            Row::Letter(l) => {
                ui.spot(rect(r.x + 6.0, r.y, 36.0, r.h), &l.to_string(), 9.0, Act::Open(What::Menu(Menu::Letters))).detail = tr("Go to a letter").into();
                ui.text(&l.to_string(), r.inset(18.0, 0.0), 12.5, 600, c.dim);
            }
            Row::Folder { name, count, open } => {
                let s = ui.spot(r, &name, 12.0, Act::AppFolder(name.clone()));
                s.role = Role::Toggle(open);
                if let Some(f) = st.start_pins().folders().find(|f| f.name == name) {
                    s.alt = Act::Open(What::Menu(if f.windows { Menu::AppsFolder(f.name.clone()) } else { Menu::StartFolder(f.id) }));
                }
                ui.p.icon(g::FOLDER, pic, 20.0, c.accent);
                ui.p.icon(if open { g::UP } else { g::DOWN }, rect(r.right() - 34.0, r.y, 24.0, r.h), 11.0, c.dim);
                ui.right(&count.to_string(), rect(r.right() - 84.0, r.y, 46.0, r.h), 12.0, 400, c.faint);
                ui.text(&name, rect(text.x, r.y, text.w - 80.0, r.h), 13.0, 400, c.text);
            }
            Row::App { at, inside } => {
                let app = all[at];
                let by = if inside { 32.0 } else { 0.0 };
                let r = rect(r.x + by, r.y, r.w - by, r.h);
                let label_w = text.w - by;
                let cut = ui.p.measure(&app.name, 13.0, 400) > label_w;
                let s = ui.spot(r, &app.name, 12.0, Act::Launch(app.id.clone()));
                s.alt = Act::Open(What::Menu(Menu::StartApp(app.id.clone())));
                if cut {
                    s.tip = Some(app.name.clone());
                }
                app_icon(ui, pic.offset(by, 0.0), &app.id);
                ui.text(&app.name, rect(text.x + by, r.y, label_w, r.h), 13.0, 400, c.text);
            }
        }
    }
}

fn results(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let mut foot = a.cut_bottom(20.0);
    for (key, what) in [("Enter", tr("Open")), ("Ctrl + Enter", tr("As administrator")), ("↑ ↓", tr("Choose")), ("Esc", tr("Close"))] {
        let w = ui.p.measure(key, 11.0, 600) + 12.0;
        let k = foot.cut_left(w);
        ui.plate(k, 6.0, c.track);
        ui.center(key, k, 11.0, 600, c.dim);
        foot.cut_left(7.0);
        let w = ui.p.measure(what, 11.5, 400) + 18.0;
        ui.text(what, foot.cut_left(w), 11.5, 400, c.faint);
    }
    a.cut_bottom(12.0);
    let mut side = a.cut_right(a.w * 0.4);
    a.cut_right(14.0);
    if st.results.is_empty() {
        let q = st.query(Field::Search);
        ui.empty(a, g::SEARCH, tr("Nothing found"), &q);
        return;
    }
    ui.out.body = Some((a, st.results.len() as f32 * ROW));
    let Some(h) = st.results.get(st.selected) else { return };
    ui.card(side);
    side = side.inset(14.0, 16.0);
    let file = matches!(h.icon, IconRef::File(_));
    let pic = side.cut_top(if file { 76.0 } else { 62.0 });
    match &h.icon {
        IconRef::File(p) => ui.picture(&IconRef::File(format!("preview:{p}")), pic.center(110.0, 72.0)),
        i => ui.picture(i, pic.center(58.0, 58.0)),
    }
    side.cut_top(10.0);
    ui.center(&h.title, side.cut_top(24.0), 16.0, 600, c.text);
    ui.center(if h.sub.is_empty() { h.kind } else { &h.sub }, side.cut_top(20.0), 12.0, 400, c.dim);
    side.cut_top(12.0);
    ui.button(side.cut_top(36.0), None, tr("Open"), Kind::Primary, Act::Result(st.selected));
    for (gl, l, act) in &h.more {
        if side.h < LINE {
            break;
        }
        side.cut_top(2.0);
        let mut r = side.cut_top(32.0);
        let bad = *gl == g::DELETE;
        ui.spot(r, l, 10.0, act.clone());
        r.cut_left(10.0);
        ui.p.icon(*gl, r.cut_left(18.0), 14.0, if bad { c.bad } else { c.dim });
        r.cut_left(10.0);
        ui.text(l, r, 13.0, 400, if bad { c.bad } else { c.text });
    }
}

fn result_rows(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    for (i, h) in st.results.iter().enumerate() {
        let r = a.cut_top(ROW);
        let q = r.inset(0.0, 1.5);
        if i == st.selected {
            ui.out.ring = Some((q, 13.0));
        }
        let s = ui.spot(q, &format!("{}. {}", h.title, h.kind), 13.0, Act::Result(i));
        s.role = Role::Radio(i == st.selected);
        s.alt = match (&h.act, &h.icon) {
            (Act::Launch(id), _) => Act::Open(What::Menu(Menu::StartApp(id.clone()))),
            (_, IconRef::File(p)) => Act::Open(What::Menu(Menu::File(p.clone()))),
            _ => Act::None,
        };
        let mut r = q.inset(10.0, 0.0);
        ui.picture(&h.icon, r.cut_left(30.0).center(28.0, 28.0));
        r.cut_left(12.0);
        let w = ui.p.measure(h.kind, 11.5, 400) + 4.0;
        ui.right(h.kind, r.cut_right(w), 11.5, 400, c.faint);
        r.cut_right(8.0);
        if h.sub.is_empty() {
            ui.text(&h.title, r, 13.5, 600, c.text);
        } else {
            ui.text(&h.title, rect(r.x, r.y + 5.0, r.w, 20.0), 13.5, 600, c.text);
            ui.text(&h.sub, rect(r.x, r.y + 24.0, r.w, 17.0), 11.5, 400, c.dim);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ardor_core::config::Config;

    fn state(cfg: Config) -> State {
        State::new(cfg, ardor_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None })
    }

    #[test]
    fn the_first_drop_uses_the_search_field_without_moving_the_list() {
        let mut st = state(Config::default());
        let panel = rect(120.0, 50.0, 640.0, 550.0);
        let (field, shelf, list) = header(&st, panel);
        assert_eq!(shelf.h, 0.0);
        assert_eq!(quick_target(&st, panel, field.cx(), field.cy()), None);
        st.quick_drag = Some(QuickDrag { id: "Mail".into(), source: QuickSource::AllApps, target: None });
        assert_eq!(header(&st, panel).2, list);
        assert_eq!(quick_target(&st, panel, field.cx(), field.cy()), Some(0));
        assert_eq!(quick_target(&st, panel, list.cx(), list.cy()), None);
        st.drafts.insert(Field::Search, ardor_core::edit::TextBox::new("notes"));
        assert_eq!(quick_target(&st, panel, field.cx(), field.cy()), None);
        st.cfg.bar.quick_launch.insert("Notes", 0).unwrap();
        assert_eq!(header(&st, panel).1.h, 0.0);
        st.drafts.clear();
        let shelf = header(&st, panel).1;
        assert_eq!(quick_target(&st, panel, field.cx(), field.cy()), None);
        assert_eq!(quick_target(&st, panel, shelf.x + 5.0, shelf.cy()), Some(0));
        assert_eq!(quick_target(&st, panel, shelf.right() - 5.0, shelf.cy()), Some(1));
    }

    #[test]
    fn quick_launch_targets_match_the_visible_icons_in_both_reading_directions() {
        use crate::ui::tests::{screen, Easel};
        let mut st = state(Config::default());
        let (easel, ctx) = (Easel::new(), screen(1080.0));
        st.cfg.search.start_size = StartSize::Small;
        for index in 0..ardor_core::start::QuickLaunch::LIMIT {
            st.cfg.bar.quick_launch.insert(&index.to_string(), index).unwrap();
        }
        let (width, height) = size(&st, ctx);
        let panel = rect(120.0, 50.0, width, height);
        for rtl in [false, true] {
            st.rtl = rtl;
            st.quick_drag = None;
            let out = easel.draw(&st, ctx, (width, height), draw);
            let icons: Vec<_> = out.spots.iter().filter(|spot| matches!(spot.act, Act::Launch(_))).collect();
            assert_eq!(icons.len(), st.cfg.bar.quick_launch.ids().len());
            st.quick_drag = Some(QuickDrag { id: "0".into(), source: QuickSource::Shelf, target: None });
            for (index, spot) in icons.iter().enumerate() {
                assert!(matches!(&spot.alt, Act::Open(What::Menu(Menu::StartApp(id))) if *id == index.to_string()));
                assert!(spot.r.bottom() <= out.body.unwrap().0.y && spot.r.w >= ICON_SIZE + 12.0);
                assert_eq!(quick_target(&st, panel, panel.x + spot.r.cx(), panel.y + spot.r.cy()), Some(index));
            }
            assert_eq!(quick_target(&st, panel, panel.cx(), panel.bottom()), None);
        }
    }

    #[test]
    fn start_in_the_middle_keeps_its_field_in_place_and_off_the_bar() {
        let mut cfg = Config::default();
        cfg.search.start_at = StartAt::Middle;
        let mut st = state(cfg);
        st.taskbar_pins = (0..20).map(|i| i.to_string()).collect();
        for size in [StartSize::Small, StartSize::Normal, StartSize::Large] {
            st.cfg.search.start_size = size;
            for (w, h) in [(1920.0, 1080.0), (1366.0, 768.0), (960.0, 540.0)] {
                let ctx = Ctx { apps: 0, monitor: 0, w, h };
                st.drafts.clear();
                let start = middle(&st, ctx, super::size(&st, ctx));
                st.drafts.insert(Field::Search, ardor_core::edit::TextBox::new("notes"));
                let search = middle(&st, ctx, super::size(&st, ctx));
                assert!(start.x >= 0.0 && start.right() <= w && start.bottom() <= h - 60.0, "{start:?} on {w}x{h}");
                assert!(search.bottom() <= h && search.y <= start.y, "{search:?} on {w}x{h}");
                assert!(h < 600.0 || search.y == start.y);
            }
        }
    }
    #[test]
    fn every_result_has_a_row_in_the_list() {
        use crate::ui::tests::{screen, Easel};
        let easel = Easel::new();
        let mut st = state(Config::default());
        st.drafts.insert(Field::Search, ardor_core::edit::TextBox::new("app"));
        st.apps = (0..20).map(|i| ardor_platform::apps::App { id: i.to_string(), name: format!("App {i}"), ..Default::default() }).collect();
        st.results = crate::search::results(&st, "app");
        st.selected = st.results.len() - 1;
        let ctx = screen(1080.0);
        let (area, whole) = easel.draw(&st, ctx, super::size(&st, ctx), super::draw).body.unwrap();
        let list = easel.draw(&st, ctx, (area.w, whole), super::body);
        assert!(area.h < whole && list.spots.len() == st.results.len());
        assert!(matches!(list.spots.last().unwrap().act, Act::Result(i) if i == st.selected));
        assert!(list.ring.unwrap().0.bottom() > area.h, "the chosen one is below what is seen at first");
    }
    #[test]
    fn a_letter_leads_to_where_its_apps_are() {
        let mut st = state(Config::default());
        st.apps = ["Alpha", "Beta", "Bravo", "Calc", "Delta", "Echo", "Fax", "Golf"].map(|n| ardor_platform::apps::App { id: n.into(), name: n.into(), ..Default::default() }).into();
        let top = pins_height(&st, usize::MAX) + HEADING;
        assert_eq!(letters(&st).iter().find(|l| l.0 == 'G'), Some(&('G', top + TILE)));
        st.cfg.search.recent_first = true;
        assert!(letters(&st).is_empty());
        st.cfg.search.recent_first = false;
        assert_eq!(letters(&st).last(), Some(&('G', top + TILE)));
        st.cfg.search.recent_first = true;
        st.cfg.search.apps_as = AppsAs::List;
        assert_eq!(letters(&st)[1], ('B', top + LETTER + APP));
        assert_eq!(list_height(&st), top + 7.0 * LETTER + 8.0 * APP);
        st.cfg.search.hidden = vec!["Alpha".into()];
        assert_eq!(letters(&st)[0], ('B', top));
        st.apps[1].uninstalls = true;
        assert_eq!(listed(&st).len(), 6);
        (st.cfg.search.pinned, st.cfg.search.all_apps) = (false, false);
        assert_eq!(list_height(&st), 0.0);
    }
    #[test]
    fn the_most_used_apps_are_one_row_without_what_is_pinned_or_hidden() {
        let mut st = state(Config::default());
        st.apps = (0..9).map(|i| ardor_platform::apps::App { id: i.to_string(), name: i.to_string(), ..Default::default() }).collect();
        st.taskbar_pins = vec!["1".into()];
        st.cfg.search.hidden = vec!["2".into()];
        let day = st.today();
        for i in 0..9 {
            st.screen.add(day, &i.to_string(), 90 - i);
        }
        st.screen.add(day, "gone", 999);
        let ids = |st: &State| used(st).iter().map(|a| a.id.clone()).collect::<String>();
        assert_eq!(ids(&st), "");
        let (before, first) = (list_height(&st), letters(&st)[0].1);
        st.cfg.search.most_used = true;
        assert_eq!(ids(&st), "034567");
        assert_eq!((list_height(&st), letters(&st)[0].1), (before + HEADING + TILE, first + HEADING + TILE));
        // Without the pins above them, these are the only place for a pinned app.
        st.cfg.search.pinned = false;
        assert_eq!(ids(&st), "013456");
    }

    #[test]
    fn recently_used_apps_are_one_row_without_pinned_open_or_hidden_ones() {
        let mut st = state(Config::default());
        st.apps = (0..8).map(|i| ardor_platform::apps::App { id: i.to_string(), name: i.to_string(), ..Default::default() }).collect();
        st.taskbar_pins = vec!["1".into()];
        st.cfg.search.hidden = vec!["2".into()];
        st.tasks = vec![ardor_core::tasks::Task { id: "3".into(), windows: vec![30], ..Default::default() }];
        for id in ["0", "1", "2", "3", "4", "5"] {
            st.screen.remember(id);
        }
        let ids = |st: &State| recent_apps(st).iter().map(|a| a.id.clone()).collect::<String>();
        assert_eq!(ids(&st), "");
        let (before, first) = (list_height(&st), letters(&st)[0].1);
        st.cfg.search.recent_apps = true;
        assert_eq!(ids(&st), "540");
        assert_eq!((list_height(&st), letters(&st)[0].1), (before + HEADING + TILE, first + HEADING + TILE));
        st.cfg.search.pinned = false;
        assert_eq!(ids(&st), "5410");
    }
    #[test]
    fn the_grid_groups_apps_as_the_list_does() {
        let mut st = state(Config::default());
        let app = |name: &str, folder: &str| ardor_platform::apps::App { id: name.into(), name: name.into(), folder: folder.into(), ..Default::default() };
        st.apps = vec![app("Delta", "Tools"), app("Alpha", "Tools"), app("Calc", ""), app("Beta", "tools"), app("Echo", "Solo")];
        (st.cfg.search.pinned, st.cfg.search.recent, st.cfg.search.folders) = (false, false, true);
        let all = listed(&st);
        assert_eq!(cells_of(&st, &all), [Cell::App(2), Cell::App(4), Cell::Folder { name: "Tools".into(), apps: vec![1, 3, 0] }], "a folder of one stays a plain app tile");
        let top = HEADING;
        assert_eq!(letters(&st), [('C', top), ('E', top), ('T', top)]);
        assert_eq!(list_height(&st), HEADING + TILE);
        st.apps_folder = Some("Tools".into());
        assert_eq!(open_folder(&st), Some(("Tools".into(), vec![1, 3, 0])));
        assert_eq!(list_height(&st), APPS_FOLDER_HEAD + TILE);
        assert_eq!(letters(&st)[2], ('D', APPS_FOLDER_HEAD));
        assert_eq!(folder_app_ids(&st, "Tools"), ["Alpha", "Beta", "Delta"], "pinning takes the apps as they are shown in the folder");
        st.cfg.search.folders = false;
        assert_eq!(open_folder(&st), None, "without folders there is no folder to be inside");
    }

    #[test]
    fn folder_previews_centre_each_row_inside_the_tile() {
        let r = rect(31.5, 72.0, ICON_SIZE, ICON_SIZE);
        for count in 1..=4 {
            let icons: Vec<_> = (0..count).map(|i| miniature(r, 1.0, count, i)).collect();
            for row in icons.chunks(2) {
                assert_eq!((row[0].x + row.last().unwrap().right()) / 2.0, r.cx());
                if row.len() == 2 {
                    assert!(row[0].right() <= row[1].x);
                }
            }
            assert_eq!((icons[0].y + icons.last().unwrap().bottom()) / 2.0, r.cy());
            if count > 2 {
                assert!(icons[0].bottom() < icons[2].y);
            }
        }
    }

    #[test]
    fn start_apps_show_their_full_name_in_a_tooltip() {
        let easel = crate::ui::tests::Easel::new();
        let mut st = state(Config::default());
        let ae24 = "Adobe After Effects 2024";
        let ae25 = "Adobe After Effects 2025";
        st.apps =
            [ardor_platform::apps::App { id: "ae24".into(), name: ae24.into(), ..Default::default() }, ardor_platform::apps::App { id: "ae25".into(), name: ae25.into(), ..Default::default() }].into();
        st.taskbar_pins = vec!["ae24".into(), "ae25".into()];
        let out = easel.draw(&st, crate::ui::tests::screen(1080.0), (604.0, 400.0), body);
        let pinned = out.spots.iter().find(|s| matches!(&s.act, Act::StartTile(Tile::App(id)) if id == "ae24"));
        assert_eq!(pinned.and_then(|s| s.tip.as_deref()), Some(ae24));
        let all_app = out.spots.iter().find(|s| matches!(&s.act, Act::Launch(id) if id == "ae25"));
        assert_eq!(all_app.and_then(|s| s.tip.as_deref()), Some(ae25));

        let mut pins = st.start_pins();
        pins.group(&Tile::App("ae25".into()), &Tile::App("ae24".into()), "Adobe");
        st.cfg.bar.start_pins = Some(pins);
        st.start_folder = Some(1);
        let folder_out = easel.draw(&st, crate::ui::tests::screen(1080.0), (400.0, 200.0), folder_body);
        let in_folder = folder_out.spots.iter().find(|s| matches!(&s.act, Act::StartTile(Tile::App(id)) if id == "ae24"));
        assert_eq!(in_folder.and_then(|s| s.tip.as_deref()), Some(ae24));

        // In list view, long names get a tooltip when they do not fit.
        let long = "Adobe After Effects 2025 Enterprise Edition With Extra Long Name";
        st.apps.push(ardor_platform::apps::App { id: "long".into(), name: long.into(), ..Default::default() });
        st.cfg.search.apps_as = AppsAs::List;
        st.cfg.search.pinned = false;
        let list_out = easel.draw(&st, crate::ui::tests::screen(1080.0), (200.0, 400.0), body);
        let long_row = list_out.spots.iter().find(|s| matches!(&s.act, Act::Launch(id) if id == "long"));
        assert_eq!(long_row.and_then(|s| s.tip.as_deref()), Some(long));
    }

    #[test]
    fn list_folder_rows_have_a_menu_when_the_folder_is_pinned() {
        use crate::ui::tests::{screen, Easel};
        let easel = Easel::new();
        let app = |name: &str| ardor_platform::apps::App { id: name.into(), name: name.into(), folder: "Tools".into(), ..Default::default() };
        let mut st = state(Config::default());
        st.apps = vec![app("Alpha"), app("Beta")];
        (st.cfg.search.pinned, st.cfg.search.recent, st.cfg.search.folders, st.cfg.search.apps_as) = (false, false, true, AppsAs::List);
        let alt = |st: &State| {
            let out = easel.draw(st, screen(1080.0), (400.0, 400.0), body);
            out.spots.iter().find(|s| matches!(&s.act, Act::AppFolder(name) if name == "Tools")).map(|s| s.alt.clone()).unwrap()
        };
        assert!(matches!(alt(&st), Act::None), "no pinned folder, no menu");
        let mut pins = ardor_core::start::StartPins::default();
        assert!(pins.set_windows_folder("Tools", &["Alpha".into(), "Beta".into()], true));
        st.cfg.bar.start_pins = Some(pins);
        assert!(matches!(&alt(&st), Act::Open(What::Menu(Menu::AppsFolder(name))) if name == "Tools"));
        let pins =
            ardor_core::start::StartPins(vec![ardor_core::start::Pin::Folder(ardor_core::start::Folder { id: 1, name: "Tools".into(), apps: vec!["Alpha".into(), "Beta".into()], windows: false })]);
        st.cfg.bar.start_pins = Some(pins);
        assert!(matches!(&alt(&st), Act::Open(What::Menu(Menu::StartFolder(1)))));
    }

    #[test]
    fn searching_is_active_during_ime_preedit() {
        let mut st = state(Config::default());
        assert!(!searching(&st));
        let mut box_ = ardor_core::edit::TextBox::default();
        box_.set_preedit("zalo", 4);
        st.drafts.insert(Field::Search, box_);
        assert!(searching(&st));
        st.drafts.get_mut(&Field::Search).unwrap().set_preedit("   ", 3);
        assert!(!searching(&st));
        st.drafts.get_mut(&Field::Search).unwrap().preedit = None;
        assert!(!searching(&st));
    }
}
