//! Right-click menus.
use crate::search;
use crate::state::*;
use crate::ui::*;
use ardor_compose::painter::Shared;
use ardor_core::config::{AlertSound, AtRest, Bar, Calendar, Config, DateShows, Detail, Engine, Hide};
use ardor_core::folders;
use ardor_core::i18n::tr;
use ardor_core::jumps;
use ardor_core::removal::{self, Remove};
use ardor_core::start::{Folder, Tile};
use ardor_core::stash::StashKind;
use ardor_core::{rect, Rect};
use ardor_platform::stats::{may_end, Process};
use ardor_platform::util;

struct Item {
    glyph: char,
    label: String,
    act: Act,
    bad: bool,
    /// The letter that chooses it at once.
    key: Option<char>,
}
const ROW: f32 = 34.0;
const GAP: f32 = 9.0;
/// Marks a line that only says something.
const QUESTION: char = ' ';
/// And one below it that says more.
const NOTE: char = '\u{1}';
const NOTE_H: f32 = 22.0;
/// Leaves the place of the icon empty.
const NONE: char = '\0';
/// The room for the letters at the end of the rows.
const KEY: f32 = 26.0;

/// Names what the uninstaller belongs to, which may be more than the app that was clicked.
pub fn question(st: &State, id: &str) -> String {
    let name = match st.app(id).map(|a| &a.remove) {
        Some(Remove::Entry(e)) => removal::title(&st.app_name(id), e),
        _ => st.app_name(id),
    };
    tr("Uninstall {}?").replace("{}", &name)
}
pub fn ending(st: &State, p: &Process) -> String {
    tr("End {}?").replace("{}", &st.app_name(&p.exe))
}
/// What can be done with a program from a list of the hungriest: nothing with most of what belongs to Windows.
pub fn program(p: &Process) -> Option<Act> {
    p.exe.contains('\\').then(|| Act::Open(What::Menu(Menu::Program(p.clone()))))
}
/// What a key chooses at once. The code of a key with a letter is that letter, also where it writes another script.
pub fn chosen(st: &State, ctx: Ctx, m: &Menu, key: u16) -> Option<Act> {
    items(st, ctx, m).into_iter().flatten().find(|i| i.key.is_some_and(|l| l as u16 == key)).map(|i| i.act)
}
/// What dragging one icon onto another does, for the keyboard.
fn grouping(st: &State, id: &str, monitor: isize) -> Vec<(char, String, Act)> {
    let all = &st.cfg.bar.folders;
    if folders::holding(all, id).is_some() {
        return vec![(g::BACK, tr("Move out of folder").into(), Act::BarOut(id.into()))];
    }
    let into = |f: &Folder| (g::FOLDER, tr("Move to {}").replacen("{}", &f.name, 1), Act::BarGroup(id.into(), Tile::Folder(f.id)));
    let mut v: Vec<_> = all.iter().take(4).map(into).collect();
    // The app next to it, or the one before the last.
    let row: Vec<String> = folders::gather(st.apps_on(monitor), all).into_iter().map(|t| t.id).collect();
    let next = row.iter().position(|t| t == id).and_then(|at| {
        let near = [Some(at + 1), at.checked_sub(1)].into_iter().flatten();
        near.filter_map(|i| row.get(i)).find(|t| folders::of_key(t).is_none())
    });
    v.extend(next.map(|n| (g::ADD, tr("New folder with {}").replacen("{}", &st.app_name(n), 1), Act::BarGroup(id.into(), Tile::App(n.clone())))));
    v
}
fn items(st: &State, ctx: Ctx, m: &Menu) -> Vec<Option<Item>> {
    let i = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: false, key: None });
    let bad = |glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: true, key: None });
    let says = |glyph, label| Some(Item { glyph, label, act: Act::None, bad: false, key: None });
    // The letters are those of an English Windows 11, in every language.
    let k = |key, glyph, label: &str, act| Some(Item { glyph, label: label.into(), act, bad: false, key: Some(key) });
    match m {
        Menu::App(id) => {
            let pinned = st.apps_on(ctx.monitor).iter().any(|t| t.id == *id && t.pinned);
            let windows = st.windows_on(id, ctx.monitor).len();
            let open = windows > 0;
            let game = id.starts_with("steam:");
            let mut v = vec![];
            // Above the rest, as on the taskbar of Windows. The other lines need about 400 pixels.
            let groups = grouping(st, id, ctx.monitor);
            let most = (((ctx.h - 480.0 - ROW * groups.len() as f32) / ROW).max(0.0) as usize).clamp(3, 12);
            for group in jumps::fit(&st.jumps, most, &["New window", tr("New window")]) {
                let glyph = match group.title.as_str() {
                    "" => g::RIGHT,
                    t if t == tr("Pinned") => g::PIN,
                    _ => g::CLOCK,
                };
                if !group.title.is_empty() {
                    v.push(i(QUESTION, &group.title, Act::None));
                }
                let act = |j: &jumps::Jump| if j.exe.is_empty() { Act::Document(id.clone(), j.args.clone()) } else { Act::Jump(j.exe.clone(), j.args.clone(), false) };
                v.extend(group.jumps.iter().map(|j| i(glyph, &j.label, act(j))));
                v.push(None);
            }
            if open && !game {
                v.push(i(g::ADD, tr("New window"), Act::NewWindow(id.clone())));
            } else if !open {
                v.push(i(g::WINDOW, tr("Open"), Act::Launch(id.clone())));
            }
            if st.has_tray_menu {
                v.push(i(g::APPS, tr("Menu"), Act::AppMenu(id.clone())));
            }
            if st.in_tray {
                let (k, on) = (id.clone(), st.cfg.bar.by_tray.contains(id));
                let act = Act::Set(std::rc::Rc::new(move |c: &mut Config| if on { c.bar.by_tray.retain(|x| *x != k) } else { c.bar.by_tray.push(k.clone()) }));
                v.push(i(if on { g::CHECK } else { NONE }, tr("Open by its tray icon"), act));
            }
            if !game {
                v.push(i(g::SHIELD, tr("Run as administrator"), Act::Admin(id.clone())));
            }
            v.extend(search::place(st, id).map(|(glyph, label, act)| i(glyph, label, act)));
            if windows > 1 {
                // The way to them without a mouse to hover with.
                v.push(i(g::APPS, tr("All windows"), Act::Windows(id.clone())));
            }
            if open {
                let session = st
                    .tasks
                    .iter()
                    .find(|t| t.id == *id)
                    .and_then(|t| t.windows.iter().find_map(|h| st.wins.iter().find(|w| w.hwnd == *h)))
                    .and_then(|w| st.sound.sessions.iter().find(|s| s.exe.eq_ignore_ascii_case(&w.exe)));
                if let Some(s) = session {
                    v.push(None);
                    let label = if s.muted { tr("Unmute").to_string() } else { format!("{} ({})", tr("Mute"), ardor_core::i18n::percent((s.volume * 100.0).round() as u8)) };
                    v.push(Some(Item { glyph: if s.muted { g::VOLUME[2] } else { g::MUTE }, label, act: Act::MuteApp(s.exe.clone(), !s.muted), bad: false, key: None }));
                    v.push(i(g::SLIDERS, tr("Volume mixer"), Act::Open(What::Quick(Quick::Sound))));
                }
            }
            v.push(None);
            v.push(if pinned { i(g::UNPIN, tr("Unpin from the bar"), Act::Unpin(id.clone(), ctx.monitor)) } else { i(g::PIN, tr("Pin to the bar"), Act::Pin(id.clone(), ctx.monitor)) });
            if pinned && !st.pin_screens().is_empty() {
                // What dragging does, for the keyboard.
                v.push(i(g::SCREEN, tr("Move to screen…"), Act::Open(What::Menu(Menu::PinTo(id.clone())))));
            }
            v.extend(groups.into_iter().map(|(glyph, label, act)| i(glyph, &label, act)));
            v.push(i(g::PICTURE, tr("Change icon…"), Act::ChooseIcon(id.clone())));
            if st.cfg.bar.icons.contains_key(id) {
                v.push(i(g::RESTART, tr("Original icon"), Act::ResetIcon(id.clone())));
            }
            v.push(i(g::HIDE, tr("Hide from the bar"), Act::HideApp(id.clone())));
            if open {
                v.push(None);
                // Explorer is also the desktop.
                if !id.eq_ignore_ascii_case(ardor_core::tasks::EXPLORER) {
                    v.push(bad(g::STOP, tr("End task"), Act::EndTask(id.clone(), None)));
                }
                // Last, where Windows has it.
                v.push(i(g::CLOSE, if windows > 1 { tr("Close all windows") } else { tr("Close") }, Act::CloseApp(id.clone())));
            }
            v
        }
        Menu::One(id, window) => {
            let mut v = items(st, ctx, &Menu::App(id.clone()));
            for i in v.iter_mut().flatten() {
                if let Act::EndTask(_, only) = &mut i.act {
                    *only = Some(*window);
                }
            }
            if st.windows_on(id, ctx.monitor).len() > 1 {
                v.push(i(g::CLOSE, tr("Close window"), Act::CloseWindow(*window)));
            }
            v
        }
        Menu::PinTo(id) => {
            let line = |d: &&Display| if d.monitor == ctx.monitor { i(g::CHECK, &d.name, Act::None) } else { i(NONE, &d.name, Act::MovePin(id.clone(), ctx.monitor, d.monitor)) };
            st.pin_screens().iter().map(line).collect()
        }
        Menu::StartApp(id) => {
            let [run, pins, gone] = search::with_app(st, id);
            let mut v = vec![i(g::WINDOW, tr("Open"), Act::Launch(id.clone()))];
            v.extend(run.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            v.push(None);
            v.push(if st.cfg.bar.quick_launch.contains(id) {
                i(g::CLOSE, tr("Remove from Quick Launch"), Act::QuickLaunch(id.clone(), false))
            } else {
                i(g::ADD, tr("Add to Quick Launch"), Act::QuickLaunch(id.clone(), true))
            });
            let start = st.start_pins();
            if let Some(f) = st.start_folder().filter(|f| f.apps.contains(id)) {
                v.push(i(g::BACK, tr("Move out of folder"), Act::MoveOut(f.id, id.clone())));
            } else if let Some(next) = start.neighbour(id) {
                // What dragging does, for the keyboard.
                v.extend(start.folders().take(4).map(|f| i(g::FOLDER, &tr("Move to {}").replacen("{}", &f.name, 1), Act::Group(id.clone(), Tile::Folder(f.id)))));
                v.push(i(g::ADD, &tr("New folder with {}").replacen("{}", &st.app_name(next), 1), Act::Group(id.clone(), Tile::App(next.into()))));
            }
            v.extend(pins.into_iter().map(|(glyph, label, act)| i(glyph, label, act)));
            let listed = !st.apps.iter().any(|a| a.id == *id && a.uninstalls);
            if (st.cfg.search.all_apps || st.cfg.search.most_used) && listed && !start.contains(id) {
                let (k, hidden) = (id.clone(), st.cfg.search.hidden.contains(id));
                let act = Act::Set(std::rc::Rc::new(move |c: &mut Config| if hidden { c.search.hidden.retain(|x| *x != k) } else { c.search.hidden.push(k.clone()) }));
                v.push(if hidden { i(g::APPS, tr("Show again"), act) } else { i(g::HIDE, tr("Hide from Start"), act) });
            }
            if !gone.is_empty() {
                v.push(None);
                v.extend(gone.into_iter().map(|(glyph, label, act)| bad(glyph, label, act)));
            }
            v
        }
        Menu::Letters => vec![],
        Menu::BarFolder(id) => {
            vec![i(g::FOLDER, tr("Open folder"), Act::Open(What::BarFolder(*id))), i(g::EDIT, tr("Rename"), Act::NameBarFolder(*id)), i(g::APPS, tr("Ungroup"), Act::BarUngroup(*id))]
        }
        Menu::StartFolder(id) => {
            vec![i(g::FOLDER, tr("Open folder"), Act::StartTile(ardor_core::start::Tile::Folder(*id))), i(g::EDIT, tr("Rename"), Act::EditFolder(*id)), i(g::APPS, tr("Ungroup"), Act::Ungroup(*id))]
        }
        Menu::AppsFolder(name) => {
            let mut v = vec![i(g::WINDOW, tr("Open"), Act::AppFolder(name.clone()))];
            // The place is only known when every shortcut of the folder was found in the same one.
            if let Some(app) = st.apps.iter().find(|a| &a.folder == name && !a.folder_path.is_empty() && std::path::Path::new(&a.folder_path).is_dir()) {
                v.push(i(g::FOLDER, tr("Open folder location"), Act::Url(app.folder_path.clone())));
            }
            if st.start_pins().windows_folder(name).is_some() {
                v.push(i(g::UNPIN, tr("Unpin"), Act::AppsFolderPin(name.clone(), false)));
            } else {
                v.push(i(g::PIN, tr("Pin to Start"), Act::AppsFolderPin(name.clone(), true)));
            }
            v
        }
        Menu::Uninstall(id) => {
            // The question comes first, right under the pointer, so a second click hits nothing.
            let first = Item { glyph: QUESTION, label: question(st, id), act: Act::None, bad: false, key: None };
            vec![Some(first), None, bad(g::DELETE, tr("Uninstall"), Act::Uninstall(id.clone())), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::Program(p) => {
            let mut v = vec![i(g::FOLDER, tr("Show in folder"), Act::Reveal(p.exe.clone()))];
            if may_end(p) {
                v.extend([None, bad(g::STOP, tr("End task"), Act::Open(What::Menu(Menu::End(p.clone()))))]);
            }
            v
        }
        Menu::Reset(p) => {
            let (what, keys) = super::settings::reset(*p);
            let does = Act::Set(std::rc::Rc::new(move |c| *c = c.reset(&keys)));
            vec![says(QUESTION, what.into()), says(NOTE, tr("What you pinned, hid or named stays").into()), None, bad(g::RESTART, tr("Reset"), does), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::LoadSettings => {
            vec![
                says(QUESTION, tr("Settings from a file").into()),
                says(NOTE, tr("Takes the place of what is set now").into()),
                None,
                i(g::SETTINGS, tr("Load…"), Act::LoadSettings),
                i(g::CLOSE, tr("Cancel"), Act::None),
            ]
        }
        Menu::ResetLayout => vec![
            says(QUESTION, tr("Reset the layout").into()),
            says(NOTE, tr("The islands you see at the start come back to their places").into()),
            None,
            bad(g::RESTART, tr("Reset"), Act::Set(std::rc::Rc::new(|c| c.bar.reset_layout()))),
            i(g::CLOSE, tr("Cancel"), Act::None),
        ],
        Menu::End(p) => {
            let lost = says(NOTE, tr("What is not saved in it is lost").into());
            vec![says(QUESTION, ending(st, p)), lost, None, bad(g::STOP, tr("End task"), Act::EndProgram(p.clone())), i(g::CLOSE, tr("Cancel"), Act::None)]
        }
        Menu::File(path) => {
            let mut v = vec![i(g::WINDOW, tr("Open"), Act::Url(path.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(path.clone())), i(g::COPY, tr("Copy the path"), Act::Copy(path.clone()))];
            // The search finds files that are on no list.
            if st.recent.iter().any(|r| r.1.eq_ignore_ascii_case(path)) {
                v.extend([None, i(g::CLOSE, tr("Remove from the list"), Act::Unlist(path.clone()))]);
            }
            v
        }
        Menu::Bar => {
            let mut v = vec![];
            if st.update.newer().is_some() {
                v = vec![i(g::DOWNLOAD, tr("Update Ardor"), Act::Open(What::Update)), None];
            }
            if !super::bar::opens_quick(st) {
                v.extend([i(g::WIFI[4], tr("Quick settings"), Act::Open(What::Quick(Quick::Main))), None]);
            }
            v.extend([
                i(g::STICKY, tr("Sticky notes"), Act::Open(What::Menu(Menu::Stickies))),
                None,
                i(g::SETTINGS, tr("Settings"), Act::Open(What::Settings(st.settings_page))),
                i(g::ISLANDS, tr("What is on the bar"), Act::Open(What::Settings(Page::Islands))),
            ]);
            let screen = st.key(ctx.monitor).to_owned();
            let main = st.key(st.main).to_owned();
            let to = if st.hide_on(ctx.monitor) == Hide::Never { Hide::Always } else { Hide::Never };
            let hides = st.hide_on(ctx.monitor) != Hide::Never;
            v.extend([
                i(
                    if hides { g::CHECK } else { NONE },
                    tr("Hide by itself"),
                    Act::Set(std::rc::Rc::new(move |c: &mut Config| {
                        if c.bar.all_screens && screen != main {
                            c.bar.on_screen(&screen, |s| s.hide = Some(to));
                        } else {
                            c.bar.toggle_hide(&screen);
                        }
                    })),
                ),
                i(if st.focus_active() { g::CHECK } else { g::FOCUS }, tr("Focus mode"), Act::ToggleFocusMode),
                None,
                i(g::SPEED, tr("Task Manager"), Act::Url(ardor_platform::util::system("taskmgr.exe"))),
                i(g::RESTART, tr("Restart Explorer"), Act::RestartExplorer),
            ]);
            // Whoever does not want to end Ardor by accident leaves the way out of the menu.
            if !st.cfg.bar.hide_quit {
                v.extend([None, i(g::CLOSE, tr("Quit"), Act::Quit)]);
            }
            v
        }
        Menu::Language => {
            let now = st.cfg.general.language.as_str();
            let line = |code: &str, label: &str| {
                let chosen = code.to_string();
                let act = Act::Set(std::rc::Rc::new(move |c: &mut Config| c.general.language = chosen.clone()));
                i(if now == code { g::CHECK } else { NONE }, label, act)
            };
            let mut v = vec![line(ardor_core::i18n::AUTO, tr("Auto"))];
            v.extend(ardor_core::i18n::locales().iter().map(|l| line(l.code, l.name())));
            v
        }
        Menu::Calendar => {
            let line = |of: Calendar| {
                i(if st.cfg.general.calendar == of { g::CHECK } else { NONE }, super::settings::calendar_name(of), Act::Set(std::rc::Rc::new(move |c: &mut Config| c.general.calendar = of)))
            };
            Calendar::MAIN.map(line).into()
        }
        Menu::AlertSound => {
            let now = st.cfg.alerts.sound;
            AlertSound::ALL.iter().copied().map(|s| i(if now == s { g::CHECK } else { NONE }, super::settings::alert_sound_name(s), Act::AlertSound(s))).collect()
        }
        Menu::SecondCalendar => {
            let line = |of: Calendar| {
                i(
                    if st.cfg.general.second_calendar == of { g::CHECK } else { NONE },
                    super::settings::calendar_name(of),
                    Act::Set(std::rc::Rc::new(move |c: &mut Config| c.general.second_calendar = of)),
                )
            };
            Calendar::ALL.iter().filter(|of| **of != st.cfg.general.calendar).map(|of| line(*of)).collect()
        }
        Menu::Fonts => {
            let now = st.cfg.look.font.as_str();
            let line = |font: &str, label: &str| {
                let chosen = font.to_string();
                let act = Act::Set(std::rc::Rc::new(move |c: &mut Config| c.look.font = chosen.clone()));
                i(if now.eq_ignore_ascii_case(font) { g::CHECK } else { NONE }, label, act)
            };
            // The one in use comes first, even if it is not installed any more.
            let used = Some(now).filter(|n| !n.is_empty()).map(|n| line(n, n));
            let others = st.fonts.iter().filter(|f| !f.eq_ignore_ascii_case(now)).map(|f| line(f, f));
            [line("", tr("Like Windows"))].into_iter().chain(used).chain([None]).chain(others).collect()
        }
        Menu::Zones => {
            let line = |z: &ardor_platform::zones::Zone| {
                let id = z.id.clone();
                i(NONE, &z.name, Act::Set(std::rc::Rc::new(move |c: &mut Config| c.status.zones.push(id.clone()))))
            };
            st.zones.iter().filter(|z| !st.cfg.status.zones.contains(&z.id)).map(line).collect()
        }
        Menu::Engine => {
            let now = st.cfg.search.engine;
            let line = |e: Engine, label: &str| i(if now == e { g::CHECK } else { NONE }, label, Act::Set(std::rc::Rc::new(move |c: &mut Config| c.search.engine = e)));
            Engine::KNOWN.iter().map(|k| line(k.0, k.1)).chain([None, line(Engine::Own, tr("Another one"))]).collect()
        }
        Menu::System => {
            let tools = [
                ('P', "Installed apps"),
                ('O', "Power options"),
                ('V', "Event Viewer"),
                ('Y', "About this PC"),
                ('M', "Device Manager"),
                ('W', "Network connections"),
                ('K', "Disk Management"),
                ('G', "Computer Management"),
            ];
            let mut v: Vec<_> = tools.into_iter().filter_map(|(key, name)| search::tool(name).map(|(glyph, label, act)| k(key, glyph, label, act))).collect();
            v.extend([
                k('I', g::CODE, tr("Terminal"), Act::Terminal(false)),
                k('A', g::SHIELD, tr("Terminal (Admin)"), Act::Terminal(true)),
                None,
                k('T', g::SPEED, tr("Task Manager"), Act::Url(util::system("taskmgr.exe"))),
                k('N', g::SETTINGS, tr("Windows settings"), Act::Url("ms-settings:".into())),
                k('E', g::FOLDER, tr("File Explorer"), Act::Url(util::files())),
                k('S', g::SEARCH, tr("Search"), Act::Open(What::Start)),
                k('R', g::WINDOW, tr("Run"), Act::RunDialog),
                None,
                k('U', g::POWER, tr("Shut down or sign out"), Act::Open(What::Menu(Menu::Power))),
                k('D', g::HIDE, tr("Show desktop"), Act::ShowDesktop),
                None,
                k('C', g::PICTURE, tr("Change icon…"), Act::ChooseIcon(super::bar::START.into())),
            ]);
            if st.cfg.bar.start_button != ardor_core::config::StartButton::Ardor || st.cfg.bar.icons.contains_key(super::bar::START) {
                v.push(k('B', g::RESTART, tr("Original icon"), Act::ResetIcon(super::bar::START.into())));
            }
            v
        }
        Menu::Stickies => {
            let notes = crate::sticky::lock(&st.stickies);
            let mut v = vec![i(g::ADD, tr("New sticky note"), Act::Sticky(crate::sticky::Ask::New))];
            if notes.0.is_empty() {
                return v;
            }
            v.push(None);
            // The newest first. The tick says which are on the desktop.
            v.extend(notes.0.iter().rev().map(|n| {
                let title = n.title().unwrap_or(tr("Empty note").into());
                i(if n.shown { g::CHECK } else { NONE }, &title, Act::Sticky(crate::sticky::Ask::Show(n.id)))
            }));
            v.push(None);
            if notes.0.iter().any(|n| !n.shown) {
                v.push(i(g::STICKY, tr("Show all notes"), Act::Sticky(crate::sticky::Ask::ShowAll)));
            }
            if notes.0.iter().any(|n| n.shown) {
                v.push(i(g::CLOSE, tr("Put all notes away"), Act::Sticky(crate::sticky::Ask::HideAll)));
            }
            v
        }
        Menu::Screens => {
            let now = st.only().map(|d| &d.key);
            let line = |key: Option<&String>, label: &str| i(if now == key { g::CHECK } else { NONE }, label, Act::Only(key.cloned()));
            [line(None, tr("All screens"))].into_iter().chain(st.choice().iter().map(|d| line(Some(&d.key), &d.name))).collect()
        }
        Menu::Date => {
            let line = |d: DateShows| {
                let act = Act::Set(std::rc::Rc::new(move |c: &mut ardor_core::config::Config| c.status.date = d));
                i(if st.cfg.status.date == d { g::CHECK } else { NONE }, &super::settings::date_name(st, d), act)
            };
            DateShows::ALL.iter().map(|d| line(*d)).collect()
        }
        Menu::Keyboard => {
            let now = &st.keyboard;
            let mut v: Vec<_> = now.layouts.iter().map(|l| i(if l.id == now.id { g::CHECK } else { NONE }, &l.name, Act::Keyboard(l.id))).collect();
            v.extend([None, i(g::SETTINGS, tr("Language settings"), Act::Url("ms-settings:regionlanguage".into()))]);
            v
        }
        Menu::AtRest => {
            let now = st.cfg.pill.at_rest;
            let line = |(which, label): (AtRest, &str)| i(if now == which { g::CHECK } else { NONE }, label, Act::Set(std::rc::Rc::new(move |c| c.pill.at_rest = which)));
            super::settings::at_rest().map(line).into()
        }
        Menu::Desktops => {
            let desks = &st.desks;
            let mut v: Vec<_> = (0..desks.all.len()).map(|n| i(if n == desks.shown { g::CHECK } else { NONE }, &super::bar::desk_name(st, n), Act::Desktop(n))).collect();
            v.extend([None, i(g::ADD, tr("New desktop"), Act::NewDesktop)]);
            if desks.all.len() > 1 {
                v.push(i(g::CLOSE, tr("Close desktop"), Act::CloseDesktop));
            }
            v.extend([i(g::TASK_VIEW, tr("Task View"), Act::TaskView), None, i(g::ISLANDS, tr("What is on the bar"), Act::Open(What::Settings(Page::Islands)))]);
            v
        }
        Menu::Drive => {
            let bar = &st.cfg.bar;
            let line = |to: String, label: &str, now| i(if now { g::CHECK } else { NONE }, label, Act::Set(std::rc::Rc::new(move |c| c.bar.drive = to.clone())));
            let shown = bar.drives(&st.stats.disks, |d| d.letter);
            let all = bar.drive == Bar::ALL_DRIVES;
            let mut v: Vec<_> = st.stats.disks.iter().map(|d| line(d.letter.into(), &d.name(), !all && shown.contains(d))).collect();
            v.push(line(Bar::ALL_DRIVES.into(), tr("All together"), all));
            v
        }
        Menu::RecycleBin => {
            vec![i(g::FOLDER, tr("Open"), Act::Url(super::bar::BIN.into())), None, bad(g::DELETE, tr("Empty Recycle Bin"), Act::EmptyRecycleBin)]
        }
        Menu::Adapter => {
            let now = &st.cfg.bar.adapter;
            let line = |id: &str, label: &str| {
                let to = id.to_string();
                i(if now == id { g::CHECK } else { NONE }, label, Act::Set(std::rc::Rc::new(move |c| c.bar.adapter = to.clone())))
            };
            std::iter::once(line("", tr("Automatic"))).chain(st.adapters.iter().map(|a| line(&a.id, &a.name))).collect()
        }
        Menu::Card => {
            let now = &st.cfg.bar.card;
            let line = |to: &str, label: &str| {
                let to = to.to_string();
                i(if *now == to { g::CHECK } else { NONE }, label, Act::Set(std::rc::Rc::new(move |c| c.bar.card = to.clone())))
            };
            std::iter::once(line("", tr("Automatic"))).chain(st.cards().iter().map(|c| line(c, c))).collect()
        }
        Menu::Limits => {
            let now = st.cfg.ai.detail;
            let line = |(which, label): (Detail, &str)| i(if now == which { g::CHECK } else { NONE }, label, Act::Set(std::rc::Rc::new(move |c| c.ai.detail = which)));
            super::settings::details().map(line).into()
        }
        Menu::Power => {
            let mut v = vec![k('L', g::LOCK, tr("Lock"), Act::Session(Session::Lock)), k('S', g::MOON, tr("Sleep"), Act::Session(Session::Sleep))];
            if st.can_hibernate {
                v.push(k('H', g::HIBERNATE, tr("Hibernate"), Act::Session(Session::Hibernate)));
            }
            v.extend([
                k('I', g::SIGN_OUT, tr("Sign out"), Act::Session(Session::SignOut)),
                None,
                k('R', g::RESTART, tr("Restart"), Act::Session(Session::Restart)),
                k('U', g::POWER, tr("Shut down"), Act::Session(Session::ShutDown)),
            ]);
            v
        }
        Menu::Tray(pid, key) => {
            let (glyph, label) = if st.cfg.bar.tray_pins.contains(key) { (g::UNPIN, tr("Unpin from the bar")) } else { (g::PIN, tr("Pin to the bar")) };
            let mut rows = vec![i(glyph, label, super::quick::toggle_pin(key.clone())), i(g::HIDE, tr("Hide this icon"), super::quick::toggle_hidden(key.clone()))];
            if !st.edge_on(ctx.monitor).upright() {
                let glyph = if st.cfg.bar.has_tray_words(key) { g::CHECK } else { g::TEXT };
                rows.insert(1, i(glyph, tr("Show its text on the bar"), super::quick::toggle_words(key.clone())));
            }
            if let Some(pid) = pid {
                rows.push(bad(g::STOP, tr("End task"), Act::EndProcess(*pid)));
            }
            rows
        }
        Menu::Sender(id, raw, flash) => {
            let mut v = vec![i(if st.muted(id, raw) { g::CHECK } else { g::MUTE }, &tr("Keep {} quiet").replace("{}", &st.app_name(id)), Act::Hush(id.clone(), raw.clone(), false))];
            if *flash {
                v.push(i(g::HIDE, tr("Ignore when it flashes"), Act::Hush(id.clone(), raw.clone(), true)));
            }
            v
        }
        Menu::Stash(id) => {
            let Some(x) = st.stash.items.iter().find(|i| i.id == *id) else { return vec![] };
            let mut v = vec![
                i(g::PASTE, tr("Paste"), Act::Paste(*id)),
                i(g::COPY, tr("Copy"), Act::StashCopy(*id)),
                i(if x.pinned { g::UNPIN } else { g::PIN }, if x.pinned { tr("Unpin") } else { tr("Keep") }, Act::StashPin(*id)),
                None,
            ];
            match &x.kind {
                StashKind::Files(f) => {
                    if let Some(f) = f.first() {
                        v.push(i(g::WINDOW, tr("Open"), Act::Url(f.clone())));
                        v.push(i(g::FOLDER, tr("Show in folder"), Act::Reveal(f.clone())));
                    }
                }
                StashKind::Text(_) if x.color().is_some() => v.extend(x.color().into_iter().flat_map(|c| [c.css_rgb(), c.css_hsl()]).map(|t| i(g::COPY, &t, Act::Copy(t.clone())))),
                StashKind::Text(_) if x.link().is_some() => v.extend(x.link().map(|l| i(g::GLOBE, tr("Open link"), Act::Url(l.into())))),
                StashKind::Image(p) => {
                    v.extend([i(g::WINDOW, tr("Open"), Act::Url(p.clone())), i(g::EDIT, tr("Draw on it"), Act::Edit(p.clone())), i(g::FOLDER, tr("Show in folder"), Act::Reveal(p.clone()))]);
                    if st.reads != Some(false) {
                        v.push(i(g::TEXT, tr("Copy the text in it"), Act::Words(p.clone())));
                    } else {
                        v.push(says(NOTE, tr("Text recognition needs a language installed in Windows").into()));
                    }
                    v.push(i(g::QR, tr("Read the QR code"), Act::ReadCode(p.clone())));
                }
                _ => {}
            }
            if v.last().is_some_and(|l| l.is_some()) {
                v.push(None);
            }
            v.push(bad(g::DELETE, tr("Delete"), Act::StashDelete(*id)));
            v
        }
    }
}

/// The letters stand in rows, so that they are close to each other.
const LETTER: f32 = 38.0;
const LETTERS: usize = 7;

fn letters(ui: &mut Ui) {
    let mut a = ui.p.area().inset(7.0, 7.0);
    let all = crate::views::start::letters(ui.st);
    for row in all.chunks(LETTERS) {
        let mut line = a.cut_top(LETTER);
        for (l, _) in row {
            let (r, l) = (line.cut_left(LETTER), l.to_string());
            ui.spot(r.inset(1.0, 1.0), &l, 11.0, Act::Letter(l.chars().next().unwrap_or_default()));
            ui.center(&l, r, 14.0, 600, ui.c.text);
        }
    }
}

/// So much of a list without end is seen at once. The half row says that there is more.
const SEEN: f32 = 10.5 * ROW;
fn scrolls(m: &Menu) -> bool {
    matches!(m, Menu::Fonts | Menu::Zones | Menu::Stickies)
}
/// The languages are read down one column after the other, so that all of them are seen at once.
fn columns(m: &Menu) -> usize {
    match m {
        Menu::Language => 3,
        _ => 1,
    }
}
fn tall(i: &Option<Item>, row: f32) -> f32 {
    match i {
        None => GAP,
        Some(i) if i.glyph == NOTE => NOTE_H,
        Some(_) => row,
    }
}
fn height(items: &[Option<Item>], row: f32) -> f32 {
    items.iter().map(|i| tall(i, row)).sum()
}
/// Less where a long menu would not fit above the bar otherwise.
fn row_height(ctx: Ctx, items: &[Option<Item>]) -> f32 {
    let rows = items.iter().flatten().count().max(1);
    let room = ctx.h - 90.0 - (items.len() - rows) as f32 * GAP;
    (room / rows as f32).floor().clamp(20.0, ROW)
}

pub fn size(st: &State, sh: &Shared, ctx: Ctx, m: &Menu) -> (f32, f32) {
    if *m == Menu::Letters {
        let n = crate::views::start::letters(st).len().max(1);
        return (n.min(LETTERS) as f32 * LETTER + 14.0, n.div_ceil(LETTERS) as f32 * LETTER + 14.0);
    }
    let v = items(st, ctx, m);
    let w = v.iter().flatten().map(|i| match i.glyph {
        QUESTION => sh.measure(&i.label, 13.0, 600, None).0 - 28.0,
        NOTE => sh.measure(&i.label, 12.0, 400, None).0 - 28.0,
        _ => sh.measure(&i.label, 13.0, 400, None).0,
    });
    let cols = columns(m);
    let w = w.fold(if cols > 1 { 0.0 } else { 120.0 }, f32::max).min(if matches!(m, Menu::App(_) | Menu::Zones) { 400.0 } else { 320.0 });
    let first = &v[..v.len().div_ceil(cols)];
    let h = if scrolls(m) { height(&v, ROW).min(SEEN) } else { height(first, row_height(ctx, first)) };
    let key = if v.iter().flatten().any(|i| i.key.is_some()) { KEY } else { 0.0 };
    ((w.ceil() + 54.0 + key) * cols as f32 + 14.0, h + 14.0)
}

pub fn draw(ui: &mut Ui, m: &Menu) {
    if *m == Menu::Letters {
        return letters(ui);
    }
    let mut a = ui.p.area().inset(7.0, 7.0);
    let mut items = items(ui.st, ui.ctx, m);
    if scrolls(m) {
        ui.out.body = Some((a, height(&items, ROW)));
        return;
    }
    let (n, w) = (items.len().div_ceil(columns(m)), a.w / columns(m) as f32);
    let row = row_height(ui.ctx, &items[..n]);
    while !items.is_empty() {
        let rest = items.split_off(n.min(items.len()));
        rows(ui, a.cut_left(w), std::mem::replace(&mut items, rest), row);
    }
}
/// The rows of a menu that scrolls.
pub fn body(ui: &mut Ui, m: &Menu) {
    rows(ui, ui.p.area(), items(ui.st, ui.ctx, m), ROW);
}
fn rows(ui: &mut Ui, mut a: Rect, items: Vec<Option<Item>>, row: f32) {
    let c = ui.c;
    for i in items {
        let r = a.cut_top(tall(&i, row));
        let Some(i) = i else {
            ui.p.fill(rect(r.x + 8.0, r.cy() - 0.5, r.w - 16.0, 1.0), 0.0, c.line);
            continue;
        };
        if i.glyph == NOTE {
            ui.text(&i.label, rect(r.x + 11.0, r.y - 5.0, r.w - 22.0, 18.0), 12.0, 400, c.dim);
            continue;
        }
        if i.glyph == QUESTION {
            ui.text(&i.label, r.inset(11.0, 0.0), 13.0, 600, c.text);
            continue;
        }
        ui.spot(r, &i.label, 11.0, i.act);
        let mut q = r.inset(11.0, 0.0);
        let col = if i.bad { c.bad } else { c.text };
        let place = q.cut_left(16.0);
        if i.glyph != NONE {
            ui.p.icon(i.glyph, place, 14.0, if i.bad { c.bad } else { c.dim });
        }
        q.cut_left(12.0);
        if let Some(l) = i.key {
            ui.right(l.encode_utf8(&mut [0; 4]), q.cut_right(KEY), 12.0, 400, c.dim);
        }
        ui.text(&i.label, q, 13.0, 400, col);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_zones_without_a_clock_are_offered() {
        let mut st = crate::ui::tests::state();
        st.zones = ["A", "B", "C"].map(|z| ardor_platform::zones::Zone { id: z.into(), name: z.to_lowercase() }).into();
        st.cfg.status.zones = vec!["B".into(), "Gone".into()];
        let list: Vec<_> = items(&st, crate::ui::tests::screen(1080.0), &Menu::Zones).into_iter().flatten().map(|i| i.label).collect();
        assert_eq!(list, ["a", "c"]);
    }
    #[test]
    fn start_app_menu_offers_one_quick_launch_action_without_changing_pins() {
        let mut st = crate::ui::tests::state();
        st.taskbar_pins.push("Mail".into());
        let actions = |st: &State| {
            items(st, crate::ui::tests::screen(1080.0), &Menu::StartApp("Mail".into()))
                .into_iter()
                .flatten()
                .filter_map(|item| match item.act {
                    Act::QuickLaunch(id, add) if id == "Mail" => Some(add),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(actions(&st), [true]);
        st.cfg.bar.quick_launch.insert("Mail", 0).unwrap();
        assert_eq!(actions(&st), [false]);
        assert!(st.start_pins().contains("Mail"));
    }
    #[test]
    fn system_menu_targets_start_and_only_offers_reset_for_a_custom_icon() {
        use ardor_core::config::StartButton;
        let mut st = crate::ui::tests::state();
        let ctx = crate::ui::tests::screen(1080.);
        let has_reset = |st: &State| items(st, ctx, &Menu::System).iter().flatten().any(|i| matches!(&i.act, Act::ResetIcon(id) if id == super::super::bar::START));
        assert!(!has_reset(&st));
        st.cfg.bar.start_button = StartButton::Picture;
        assert!(has_reset(&st));
        let menu = items(&st, ctx, &Menu::System);
        assert!(menu.iter().flatten().any(|i| matches!(&i.act, Act::ChooseIcon(id) if id == super::super::bar::START)));
    }
    #[test]
    fn running_apps_can_offer_their_menu_without_changing_how_they_open() {
        let mut st = crate::ui::tests::state();
        let count = |st: &State| items(st, crate::ui::tests::screen(1080.0), &Menu::App("Notes".into())).iter().flatten().filter(|i| matches!(&i.act, Act::AppMenu(id) if id == "Notes")).count();
        assert_eq!(count(&st), 0);
        st.has_tray_menu = true;
        assert_eq!(count(&st), 1);
    }
    #[test]
    fn the_icon_of_one_window_ends_only_its_program() {
        let mut st = crate::ui::tests::state();
        for (hwnd, pid) in [(10, 100), (11, 200), (12, 200)] {
            st.wins.push(ardor_platform::wins::Win { hwnd, title: "x".into(), aumid: "a".into(), exe: String::new(), pid, minimized: false, monitor: 1, topmost: false });
            st.owner.insert(hwnd, "a".into());
        }
        let ends = |m| {
            let act = items(&st, crate::ui::tests::screen(1080.0), &m).into_iter().flatten().find(|i| i.label == "End task").map(|i| i.act);
            let Some(Act::EndTask(id, window)) = act else { panic!("no way to end it") };
            st.programs(&id, window)
        };
        assert_eq!(ends(Menu::App("a".into())), [100, 200]);
        assert_eq!((ends(Menu::One("a".into(), 10)), ends(Menu::One("a".into(), 11))), (vec![100], vec![200]));
        assert!(ends(Menu::One("a".into(), 13)).is_empty(), "one that is gone takes no other along");
    }
    #[test]
    fn a_pin_can_go_to_any_screen_with_pins_of_its_own() {
        let mut st = crate::ui::tests::state();
        let ctx = crate::ui::tests::screen(1080.0);
        let (here, there) = (ctx.monitor, ctx.monitor + 1);
        (st.main, st.bars) = (here, vec![here, there]);
        st.displays = [(here, "Desk"), (there, "TV")].map(|(monitor, key)| Display { monitor, key: key.into(), name: key.into() }).to_vec();
        (st.cfg.bar.pins, st.tasks) = (Some(vec!["a".into()]), vec![ardor_core::tasks::Task { id: "a".into(), pinned: true, ..Default::default() }]);
        let offers = |st: &State, id: &str| items(st, ctx, &Menu::App(id.into())).iter().flatten().any(|i| matches!(&i.act, Act::Open(What::Menu(Menu::PinTo(_)))));
        assert!(!offers(&st, "a"), "every bar has the same pins");
        st.cfg.bar.apps_on = ardor_core::config::AppsOn::Own;
        assert!(offers(&st, "a") && !offers(&st, "b"), "only what is pinned can move");
        let list: Vec<_> = items(&st, ctx, &Menu::PinTo("a".into())).into_iter().flatten().collect();
        assert_eq!(list.iter().map(|i| (i.label.as_str(), i.glyph == g::CHECK)).collect::<Vec<_>>(), [("Desk", true), ("TV", false)]);
        assert!(matches!(&list[1].act, Act::MovePin(id, from, to) if id == "a" && (*from, *to) == (here, there)));
    }
    #[test]
    fn the_typeface_in_use_comes_first_and_only_once() {
        let mut st = crate::ui::tests::state();
        st.fonts = ["Arial", "Consolas", "Georgia"].map(String::from).into();
        let mut list = |font: &str| {
            st.cfg.look.font = font.into();
            let all = items(&st, crate::ui::tests::screen(1080.0), &Menu::Fonts);
            let chosen: Vec<_> = all.iter().flatten().filter(|i| i.glyph == g::CHECK).map(|i| i.label.clone()).collect();
            (chosen, all.into_iter().flatten().skip(1).map(|i| i.label).collect::<Vec<_>>())
        };
        assert_eq!(list(""), (vec!["Like Windows".into()], vec!["Arial".into(), "Consolas".into(), "Georgia".into()]));
        assert_eq!(list("georgia"), (vec!["georgia".into()], vec!["georgia".into(), "Arial".into(), "Consolas".into()]));
        assert_eq!(list("Gone").1.len(), 4, "one that is not there any more can be seen and left");
    }
    #[test]
    fn a_folder_of_all_apps_opens_and_shows_where_it_is() {
        let mut st = crate::ui::tests::state();
        let at = |name: &str, folder_path: &str| ardor_platform::apps::App { name: name.into(), folder: "Tools".into(), folder_path: folder_path.into(), ..Default::default() };
        st.apps = vec![at("Alpha", ""), at("Beta", r"C:\ArdorNoSuchFolder")];
        let ctx = crate::ui::tests::screen(1080.0);
        let shown = |st: &State| items(st, ctx, &Menu::AppsFolder("Tools".into())).into_iter().flatten().map(|i| (i.label, i.act)).collect::<Vec<_>>();
        let v = shown(&st);
        assert_eq!(v.len(), 2, "without a place on disk there is nothing to show, but the folder can still be pinned");
        assert_eq!(v[0].0, tr("Open"));
        assert!(matches!(&v[0].1, Act::AppFolder(name) if name == "Tools"), "Open goes into the folder");
        assert_eq!(v[1].0, tr("Pin to Start"));
        assert!(matches!(&v[1].1, Act::AppsFolderPin(name, true) if name == "Tools"));
        let there = std::env::temp_dir().to_string_lossy().into_owned();
        st.apps[1].folder_path = there.clone();
        let v = shown(&st);
        assert_eq!(v.len(), 3, "with a place that is there, the folder can be opened where it is");
        assert_eq!(v[1].0, tr("Open folder location"));
        assert!(matches!(&v[1].1, Act::Url(at) if *at == there));
        let mut pins = ardor_core::start::StartPins::default();
        assert!(pins.set_windows_folder("Tools", &["Alpha".into(), "Beta".into()], true));
        st.cfg.bar.start_pins = Some(pins);
        let v = shown(&st);
        assert_eq!(v.len(), 3);
        assert_eq!(v[2].0, tr("Unpin"), "a pinned folder is taken back from the same menu");
        assert!(matches!(&v[2].1, Act::AppsFolderPin(name, false) if name == "Tools"));
    }
    #[test]
    fn sticky_menu_lists_and_scrolls_every_note() {
        use crate::ui::tests::{screen, state, Easel};
        let st = state();
        crate::sticky::lock(&st.stickies).0 = (1..=15).map(|i| ardor_core::sticky::Sticky { id: i, text: format!("Note {i}"), ..Default::default() }).collect();
        let ctx = screen(1080.0);
        let all = items(&st, ctx, &Menu::Stickies);
        let shown: Vec<_> = all
            .iter()
            .flatten()
            .filter_map(|i| match i.act {
                Act::Sticky(crate::sticky::Ask::Show(id)) => Some((id, i.label.as_str())),
                _ => None,
            })
            .collect();
        assert_eq!(shown.len(), 15);
        assert_eq!(shown.first(), Some(&(15, "Note 15")), "newest first");
        assert_eq!(shown.last(), Some(&(1, "Note 1")));
        assert!(scrolls(&Menu::Stickies));

        let easel = Easel::new();
        let mut dims = (0.0, 0.0);
        easel.draw(&st, ctx, (400.0, 700.0), |ui| {
            dims = super::size(&st, ui.p.shared(), ctx, &Menu::Stickies);
            draw(ui, &Menu::Stickies);
        });
        let out = easel.draw(&st, ctx, dims, |ui| draw(ui, &Menu::Stickies));
        let (area, whole) = out.body.expect("the sticky menu scrolls");
        assert!(area.h < whole, "{area:?} {whole:?}");
        assert_eq!(dims.1, area.h + 14.0);
        let list = easel.draw(&st, ctx, (area.w, whole), |ui| body(ui, &Menu::Stickies));
        assert_eq!(list.spots.iter().filter(|s| matches!(s.act, Act::Sticky(crate::sticky::Ask::Show(_)))).count(), 15);
    }

    #[test]
    fn hide_by_itself_on_another_screen_changes_only_that_screen() {
        let mut st = crate::ui::tests::state();
        let (here, there): (isize, isize) = (0, 1);
        (st.main, st.bars) = (here, vec![here, there]);
        st.displays = [(here, "Desk"), (there, "TV")].map(|(monitor, key)| Display { monitor, key: key.into(), name: key.into() }).to_vec();
        st.cfg.bar.all_screens = true;
        let act = |st: &State, monitor: isize| {
            let ctx = Ctx { monitor, ..crate::ui::tests::screen(1080.0) };
            items(st, ctx, &Menu::Bar).into_iter().flatten().find(|i| i.label == tr("Hide by itself")).expect("the bar menu toggles hiding").act
        };
        let change = |base: &Config, act: &Act| {
            let Act::Set(f) = act else { panic!("not a setting") };
            let mut c = base.clone();
            f(&mut c);
            c
        };
        let on_tv = change(&st.cfg, &act(&st, there));
        assert_eq!(on_tv.bar.hide_on("TV"), Hide::Always);
        assert_eq!(on_tv.bar.hide, Hide::Never, "other screens are unchanged");
        st.cfg = on_tv;
        let off_tv = change(&st.cfg, &act(&st, there));
        assert_eq!(off_tv.bar.hide_on("TV"), Hide::Never);
        assert_eq!(off_tv.bar.hide, Hide::Never);
        st.cfg = off_tv;
        let again_tv = change(&st.cfg, &act(&st, there));
        assert_eq!((again_tv.bar.hide_on("TV"), again_tv.bar.hide), (Hide::Always, Hide::Never));
        // The main screen still changes the setting for all of them.
        let mut base = st.cfg.clone();
        base.bar.screens.clear();
        let on_main = change(&base, &act(&st, here));
        assert_eq!(on_main.bar.hide, Hide::Always);
        assert!(on_main.bar.screens.is_empty());
    }

    #[test]
    fn text_recognition_explains_when_no_language_is_installed() {
        let mut st = crate::ui::tests::state();
        let _ = st.stash.push(StashKind::Image("shot.png".into()), 0, None);
        let id = st.stash.items[0].id;
        let ctx = crate::ui::tests::screen(1080.0);
        let menu = |st: &State| items(st, ctx, &Menu::Stash(id)).into_iter().flatten().map(|i| (i.glyph, i.label, i.act)).collect::<Vec<_>>();
        let words = tr("Copy the text in it");
        let says = tr("Text recognition needs a language installed in Windows");
        st.reads = Some(true);
        assert!(menu(&st).iter().any(|(_, l, act)| *l == words && matches!(act, Act::Words(p) if p == "shot.png")));
        st.reads = None;
        assert!(menu(&st).iter().any(|(_, l, _)| *l == words));
        st.reads = Some(false);
        let v = menu(&st);
        assert!(!v.iter().any(|(_, _, act)| matches!(act, Act::Words(_))));
        let note = v.iter().find(|(g, l, _)| *g == NOTE && *l == says).expect("the missing action is explained");
        assert!(matches!(note.2, Act::None));
    }

    #[test]
    fn letters_choose_an_entry_of_the_system_menus() {
        let mut st = crate::ui::tests::state();
        st.can_hibernate = true;
        let ctx = crate::ui::tests::screen(1080.0);
        for m in [Menu::System, Menu::Power] {
            let all = items(&st, ctx, &m);
            let mut keys: Vec<char> = all.iter().flatten().map(|i| i.key.expect(&i.label)).collect();
            assert!(keys.iter().all(char::is_ascii_uppercase), "they are compared with the codes of the keys");
            let n = keys.len();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), n, "no letter stands for two entries");
        }
        let press = |st: &State, m: &Menu, key: char| chosen(st, ctx, m, key as u16);
        assert!(matches!(press(&st, &Menu::System, 'U'), Some(Act::Open(What::Menu(Menu::Power)))));
        assert!(matches!(press(&st, &Menu::System, 'R'), Some(Act::RunDialog)));
        for (key, to) in [('L', Session::Lock), ('S', Session::Sleep), ('H', Session::Hibernate), ('I', Session::SignOut), ('R', Session::Restart), ('U', Session::ShutDown)] {
            assert!(matches!(press(&st, &Menu::Power, key), Some(Act::Session(s)) if s == to), "{key}");
        }
        assert!(press(&st, &Menu::Power, 'X').is_none());
        assert!(press(&st, &Menu::Bar, 'U').is_none(), "other menus have none");
        st.can_hibernate = false;
        assert!(press(&st, &Menu::Power, 'H').is_none());
    }
}
