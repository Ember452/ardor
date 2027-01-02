//! Doing what was asked for.
use crate::app::{App, Tick};
use crate::jobs;
use crate::overlay::{floats, grows_from, Slot};
use crate::state::*;
use crate::surface::{Poke, STEP};
use crate::views::topic;
use crate::win;
use ardor_core::agents::Maker;
use ardor_core::config::{AppsAs, Edge, Island, OpenOnScreen, Several, Tool, Tools};
use ardor_core::edit::TextBox;
use ardor_core::folders;
use ardor_core::i18n::tr;
use ardor_core::layout::Seat;
use ardor_core::removal::Remove;
use ardor_core::route::Ask;
use ardor_core::start::{Folder, QuickLaunch, StartPins, Tile};
use ardor_core::stash::StashKind;
use ardor_core::store::{OwnEvent, Todo};
use ardor_core::tasks::{show_desktop, Desktop};
use ardor_core::toast::Click;
use ardor_core::{feeds, quickadd, rect, Rect};
use ardor_platform::{apps, audio, clipboard, desks, media, net, notify, power, speed, stats, taskbar, tray, util, vault, wallpaper, wins};
use std::time::{Duration, Instant};
use windows::Win32::UI::Input::KeyboardAndMouse::VK_SHIFT;

/// Where an action was started.
#[derive(Clone, Copy)]
pub struct At {
    pub monitor: isize,
    pub slot: Slot,
    pub from: Rect,
    pub x: f32,
    pub y: f32,
}

/// Open an address, a file or a program, or what stands in for it. Takes a while, so call it on its own thread.
pub fn launch(tools: &Tools, target: &str) {
    vault::lend(target);
    // Only Explorer knows the names Windows has for its folders.
    let place = Some(target).filter(|t| t.starts_with("shell:") && tools.chosen(Tool::Files).is_some()).and_then(util::place);
    let at = place.as_deref().unwrap_or(target);
    if let Some((t, words)) = Tool::of(at, std::path::Path::new(at).is_dir()) {
        // One that is gone leaves the work to Windows again.
        if let Some(p) = tools.chosen(t).filter(|p| std::path::Path::new(p).is_file()) {
            util::run(p, &words, false);
            return;
        }
    }
    util::open(target);
}

/// Whether an entry of a menu is done at once, without a window or a panel that would want the keyboard.
fn brings_nothing(a: &Act) -> bool {
    matches!(
        a,
        Act::None
            | Act::Pin(..)
            | Act::Unpin(..)
            | Act::MovePin(..)
            | Act::StartPin(..)
            | Act::QuickLaunch(..)
            | Act::ResetIcon(_)
            | Act::HideApp(_)
            | Act::CloseApp(_)
            | Act::EndTask(..)
            | Act::EndProcess(_)
            | Act::EndProgram(_)
            | Act::Set(_)
            | Act::AlertSound(_)
            | Act::Sticky(crate::sticky::Ask::HideAll)
            | Act::Hush(..)
            | Act::Only(_)
            | Act::RestartExplorer
            | Act::Keyboard(_)
            | Act::KeyboardMode
    )
}

impl App {
    /// Switch something of the network on or off. Answers from before that do not count.
    fn switch(&mut self, c: net::Cmd) {
        self.switched += 1;
        let _ = self.to.net.send(c);
    }
    pub fn run_dialog(&mut self) {
        self.close(false);
        util::thread("run", || {
            taskbar::run_dialog();
        });
    }
    pub fn show_desktop(&mut self) {
        self.close_popover(false);
        // Another program in place of Explorer has no taskbar of Explorer's to ask.
        if !taskbar::toggle_desktop() {
            self.clear_desktop();
        }
    }
    /// What Explorer does on "Show desktop", by hand.
    fn clear_desktop(&mut self) {
        let here = |h: isize| wins::exists(h) && !wins::elsewhere(h);
        let open: Vec<isize> = self.st.wins.iter().map(|w| w.hwnd).filter(|h| here(*h) && !wins::minimized(*h)).collect();
        self.away.retain(|h| here(*h) && wins::minimized(*h));
        match show_desktop(&mut self.away, &open) {
            Desktop::Clear(all) => all.into_iter().for_each(wins::minimize),
            Desktop::Back(all) => {
                let front = all.last().copied();
                all.into_iter().for_each(wins::restore);
                if let Some(h) = front {
                    wins::front(h);
                }
            }
        }
    }
    /// Does something with the virtual desktops, or says that Windows did not take it.
    fn at_desks(&mut self, done: impl FnOnce() -> bool) {
        self.close_popover(false);
        if !self.run.hands_off && !done() {
            self.say(tr("Virtual desktops"), tr("That did not work"));
        }
    }
    /// So many desktops further, but not past the last or the first one.
    pub fn next_desk(&mut self, by: isize) {
        if self.st.desks.all.is_empty() {
            return;
        }
        let now = self.st.desks.shown as isize;
        let to = (now + by).clamp(0, self.st.desks.all.len() as isize - 1);
        if to != now {
            self.at_desks(|| desks::go(to - now));
        }
    }
    /// Start walking a folder for the disk space panel on a worker, replacing any scan before it.
    fn start_space(&mut self, drive: char, root: String, title: String, back: Vec<(String, String, ardor_platform::space::Summary)>) {
        if let Some(old) = &self.st.space {
            old.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
        }
        self.space_token += 1;
        let token = self.space_token;
        let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        self.st.space = Some(SpaceState { token, drive, root: root.clone(), title, scanning: true, cancel: cancel.clone(), summary: None, scanned: 0, error: None, back });
        jobs::space(&self.link, root, token, cancel);
        self.dirty |= topic::DISKS;
    }
    pub fn act(&mut self, a: Act, at: At) {
        // A menu is gone once something was chosen from it.
        let chosen = at.slot == Slot::Menu;
        if chosen {
            self.close_menu();
        }
        // Using another control on the settings page takes the draft of the setting field that had the caret.
        if !matches!(a, Act::Field(_) | Act::Submit(_) | Act::None | Act::Slide(_)) {
            self.commit_setting_field();
        }
        // A mark of a search result is left as soon as anything else is chosen, unless that is the result itself.
        if !matches!(&a, Act::SettingsHit(..)) {
            self.st.settings_anchor = None;
        }
        let done = chosen && brings_nothing(&a);
        match a {
            Act::None | Act::Slide(_) => {}
            Act::Open(What::Menu(m)) => {
                let mut point = (at.x, at.y);
                // A menu of the bar has nothing to do with the panel that is open next to it.
                if let Slot::Bar(i) = at.slot {
                    if self.panel().is_some_and(|p| grows_from(&self.st, at.monitor, p) != Some(i)) {
                        let was = self.screen(at.monitor).and_then(|s| s.island(i));
                        // The keyboard goes back to the same window, only later.
                        let before = self.before;
                        self.close(false);
                        self.before = before;
                        if let Some((was, is)) = was.zip(self.screen(at.monitor).and_then(|s| s.resting_island(&self.st, i))) {
                            point = crate::layout::follow_island(self.st.edge_on(at.monitor), point, was, is);
                        }
                    }
                }
                self.open_menu(What::Menu(m), at.monitor, point.0, point.1)
            }
            // It must not take the keyboard from whatever the screenshot is for.
            Act::Open(What::Shot) => self.open_soft(What::Shot, at.monitor, at.from),
            Act::SettingsHit(p, title) => {
                self.st.settings_anchor = Some(title);
                self.open(What::Settings(p), Some(at.monitor), None)
            }
            Act::Open(w) => {
                let from = matches!(w, What::Windows(_)).then_some(at.from);
                self.open(w, Some(at.monitor), from)
            }
            Act::Toggle(What::Start) if uses_windows_start(self.st.cfg.search.windows_start, self.st.cfg.general.win_key) => {
                self.close(false);
                taskbar::open_start();
            }
            Act::Toggle(w) => {
                if self.is_open(&w, at.monitor) && !self.soft {
                    self.close(true)
                } else {
                    // The pill is somewhere else than the button that was clicked.
                    let moved = matches!(w, What::Quick(_)) && self.st.cfg.quick.at_pill;
                    let from = (floats(&self.st, at.monitor, &w) && !moved || matches!(w, What::Widget(ardor_core::config::Island::Apps))).then_some(at.from);
                    self.open(w, Some(at.monitor), from)
                }
            }
            Act::Close => self.close(true),
            // The menu has the keyboard at the moment.
            Act::Keyboard(id) => self.type_with(if self.before != 0 { self.before } else { wins::foreground() }, id),
            Act::KeyboardMode => self.toggle_keyboard_mode(if self.before != 0 { self.before } else { wins::foreground() }),

            Act::App(id) if self.is_icon(at.slot) && self.st.cfg.bar.several == Several::Show && self.windows_of(&id, at.monitor).len() > 1 => {
                let w = What::Windows(id);
                // Those that pointing has brought stay with the first click.
                if self.is_open(&w, at.monitor) && !self.soft {
                    self.close(true)
                } else {
                    self.open(w, Some(at.monitor), (at.slot != Slot::Pop).then_some(at.from))
                }
            }
            // In a folder there is no room for their pictures, so they take its place.
            Act::App(id) if at.slot == Slot::Pop && matches!(self.panel(), Some(What::BarFolder(_))) && self.st.cfg.bar.several != Several::Next && self.windows_of(&id, at.monitor).len() > 1 => {
                let from = self.shown.panel.as_ref().map(|p| p.from);
                self.open(What::Windows(id), Some(at.monitor), from)
            }
            Act::App(id) => self.app(&id, at.monitor),
            Act::Seek(to) => {
                if let Some(t) = self.st.track.as_mut().filter(|t| t.can_seek) {
                    (t.position, t.at) = (to, Instant::now());
                    let _ = self.to.media.send(media::Cmd::Seek(to));
                    self.dirty |= topic::MEDIA;
                }
            }
            Act::Playing(id) => {
                let own: Vec<(isize, &str)> = self.st.wins.iter().filter(|w| self.st.owner.get(&w.hwnd) == Some(&id)).map(|w| (w.hwnd, w.title.as_str())).collect();
                let song = self.st.track.as_ref().map_or("", |t| &t.title);
                self.bring(&id, ardor_core::tasks::playing(song, &own, self.st.active));
            }
            Act::One(id, w) => self.turn_to(&self.st.icon_of(&id, w), &[w], at.monitor),
            Act::Windows(id) => self.open(What::Windows(id), Some(at.monitor), Some(at.from)),
            Act::Launch(id) => self.launch(id, false, Some(at.monitor)),
            Act::Admin(id) => self.launch(id, true, Some(at.monitor)),
            Act::Jump(exe, args, admin) => {
                self.plan_open(&exe, at.monitor);
                self.expect();
                self.close_popover(false);
                util::thread("launch", move || {
                    util::run(&exe, &args, admin);
                });
            }
            Act::Document(id, file) => self.open_files(id, vec![file], Some(at.monitor)),
            Act::NewWindow(id) => self.launch(id, false, Some(at.monitor)),
            Act::Pin(id, monitor) => {
                let (mut v, on) = (self.st.pins_on(monitor).to_vec(), self.st.pins_of(monitor).map(str::to_owned));
                if !v.contains(&id) {
                    v.push(id.clone());
                }
                let profile = self.st.profile(&id).cloned();
                self.set(|c| {
                    c.bar.set_pins(on.as_deref(), v);
                    c.bar.hidden_apps.retain(|h| *h != id);
                    c.bar.profiles.extend(profile.map(|p| (id, p)));
                });
            }
            Act::Unpin(id, monitor) => {
                let (mut v, on) = (self.st.pins_on(monitor).to_vec(), self.st.pins_of(monitor).map(str::to_owned));
                v.retain(|p| *p != id);
                self.set(|c| c.bar.set_pins(on.as_deref(), v));
            }
            Act::MovePin(id, from, to) => self.move_pin(id, from, to),
            Act::StartPin(id, on) => {
                self.arrange(|p| p.set_pin(&id, on));
            }
            Act::QuickLaunch(id, true) => self.add_quick_launch(id, self.st.cfg.bar.quick_launch.ids().len()),
            Act::QuickLaunch(id, false) => self.set(|c| c.bar.quick_launch.remove(&id)),
            Act::StartTile(Tile::App(id)) => self.launch(id, false, Some(at.monitor)),
            Act::StartTile(Tile::Folder(id)) => {
                // A folder of the Windows menu opens where its apps are now, like in All apps.
                match self.st.cfg.bar.start_pins.as_ref().and_then(|p| p.folder(id)).filter(|f| f.windows).map(|f| f.name.clone()) {
                    Some(name) => self.show_apps_folder(Some(name)),
                    None => self.show_folder(Some(id)),
                }
            }
            Act::EditFolder(id) => {
                self.show_folder(Some(id));
                let Some(f) = self.st.start_folder() else { return };
                let mut name = TextBox::new(&f.name);
                name.select_all();
                self.st.drafts.insert(Field::FolderName, name);
                self.set_field(Some(Field::FolderName));
            }
            Act::BarGroup(id, onto) => self.group_on_bar(&id, &onto, at.monitor),
            Act::BarOut(id) => {
                let mut all = self.st.cfg.bar.folders.clone();
                folders::take_out(&mut all, &mut self.st.order, &id);
                self.regroup(all);
            }
            Act::BarUngroup(id) => {
                let mut all = self.st.cfg.bar.folders.clone();
                all.retain(|f| f.id != id);
                self.regroup(all);
            }
            Act::NameBarFolder(id) => self.name_bar_folder(id, at.monitor),
            Act::TakePins => jobs::start_pins(&self.link),
            Act::AppFolder(name) => {
                if self.st.cfg.search.apps_as == AppsAs::Grid || self.st.start_pins().windows_folder(&name).is_some() {
                    self.show_apps_folder(Some(name));
                } else {
                    if !self.st.open_folders.remove(&name) {
                        self.st.open_folders.insert(name);
                    }
                    self.dirty |= topic::VIEW;
                }
            }
            Act::AppFolderBack => self.show_apps_folder(None),
            Act::AppsFolderPin(name, on) => {
                let apps = if on { crate::views::start::folder_app_ids(&self.st, &name) } else { Vec::new() };
                self.arrange(|p| {
                    p.set_windows_folder(&name, &apps, on);
                });
            }
            Act::Letter(l) => self.go_to_letter(at.monitor, l, false),
            Act::Ungroup(id) => self.arrange(|p| p.ungroup(id)),
            Act::Group(app, with) => self.arrange(|p| {
                p.group(&Tile::App(app), &with, tr("New folder"));
            }),
            Act::MoveOut(id, app) => self.arrange(|p| {
                p.move_out(id, &app);
            }),
            Act::Uninstall(id) => {
                self.expect();
                self.close(false);
                if let Some(a) = self.st.app(&id).cloned() {
                    if matches!(a.remove, Remove::Package(_)) {
                        self.say(&tr("Uninstalling {}").replace("{}", &a.name), "");
                    }
                    jobs::uninstall(&self.link, a);
                }
            }
            Act::HideApp(id) => {
                let profile = self.st.profile(&id).cloned();
                self.set(|c| {
                    if !c.bar.hidden_apps.contains(&id) {
                        c.bar.hidden_apps.push(id.clone());
                    }
                    c.bar.profiles.extend(profile.map(|p| (id, p)));
                });
            }
            Act::ChooseIcon(id) => {
                self.close(false);
                jobs::choose_icon(&self.link, id);
            }
            Act::ResetIcon(id) => self.set(|c| {
                c.bar.icons.remove(&id);
                if id == crate::views::bar::START {
                    c.bar.start_button = ardor_core::config::StartButton::Ardor;
                }
            }),
            Act::CloseApp(id) => {
                for h in self.windows_of(&id, at.monitor) {
                    wins::close(h);
                }
            }
            Act::EndTask(id, window) => {
                let pids = self.st.programs(&id, window);
                let failed = pids.into_iter().filter(|p| !wins::end_task(*p)).count();
                if failed > 0 {
                    self.say(tr("Windows did not allow it"), &self.st.app_name(&id));
                }
            }
            Act::EndProcess(pid) => {
                if !wins::end_task(pid) {
                    self.say(tr("Windows did not allow it"), "");
                }
            }
            Act::EndProgram(p) => {
                if !stats::end(&p) {
                    self.say(tr("Windows did not allow it"), &self.st.app_name(&p.exe));
                }
                self.later(Tick::Stats, 200);
            }
            Act::Window(h) => {
                let move_to = (matches!(self.panel(), Some(What::Windows(_))) && self.st.cfg.bar.open_on_screen == OpenOnScreen::All && at.monitor != 0).then_some(at.monitor);
                self.go_to_on(h, move_to);
            }
            Act::ShowDesktop => self.show_desktop(),
            Act::Desktop(n) if n == self.st.desks.shown => self.at_desks(desks::task_view),
            Act::Desktop(n) => self.next_desk(n as isize - self.st.desks.shown as isize),
            Act::NewDesktop => self.at_desks(desks::add),
            Act::CloseDesktop => self.at_desks(desks::close),
            Act::TaskView => self.at_desks(desks::task_view),
            Act::EmptyRecycleBin => {
                self.expect();
                self.close_popover(false);
                util::thread("empty bin", util::empty_recycle_bin);
            }
            Act::Hush(id, raw, flash) => {
                if self.st.toast.as_ref().is_some_and(|t| self.st.sender(&t.note) == id) {
                    self.st.toast = None;
                    self.dirty |= topic::NOTES;
                }
                let alerts = &self.st.cfg.alerts;
                let mut list = if flash { alerts.no_flash.clone() } else { alerts.muted.clone() };
                let before = list.len();
                list.retain(|saved| if flash { saved != &id } else { !self.st.same_sender(saved, &id, &raw) });
                if list.len() == before {
                    list.push(id);
                }
                self.set(|c| if flash { c.alerts.no_flash = list } else { c.alerts.muted = list });
            }
            Act::Eject(n) => {
                if let Some(d) = self.st.drives.iter().find(|d| d.number == n && !self.st.ejecting.contains(&n)).cloned() {
                    self.st.ejecting.push(n);
                    self.dirty |= topic::POWER;
                    jobs::eject(&self.link, d);
                }
            }
            Act::CloseWindow(h) => self.close_window(h),
            Act::Sticky(a) => {
                self.close(false);
                self.stickies.ask(a);
            }
            Act::Song(key) => {
                let _ = self.to.media.send(media::Cmd::Pick(key));
                let w = self.st.pill_panel(&Pill::Media);
                if ![What::Player, What::Home].iter().any(|w| self.is_open(w, at.monitor)) {
                    self.open(w, Some(at.monitor), None);
                }
            }
            Act::Snap(h) => {
                self.close(false);
                let group = self.st.snaps.iter().find(|s| s.windows.iter().any(|w| w.0 == h));
                let windows: Vec<isize> = group.map(|s| s.windows.iter().map(|w| w.0).collect()).unwrap_or_default();
                wins::raise_group(&windows, h);
            }
            Act::MinimizeWindow(h) => {
                wins::minimize(h);
                self.dirty |= topic::ALL;
                self.after(Tick::Windows, 200);
            }

            Act::Media(c) => {
                if c == media::Cmd::Toggle {
                    // Do not wait for the player to answer.
                    if let Some(t) = &mut self.st.track {
                        (t.position, t.at, t.playing) = (t.now(), Instant::now(), !t.playing);
                        if let Some(k) = &mut self.st.keys {
                            k.hold = true;
                        }
                        self.dirty |= topic::MEDIA;
                    }
                }
                let _ = self.to.media.send(c);
            }
            Act::Timer(s) => self.timer(Timer::new(s, false)),
            Act::Focus => self.timer(Timer::new(self.st.cfg.home.focus_minutes * 60, true)),
            Act::ToggleFocusMode => {
                self.st.toggle_focus_mode();
                self.dirty |= crate::views::topic::VIEW;
            }
            Act::Stopwatch => self.timer(Timer::up(Duration::ZERO)),
            Act::SystemTab(tab) => {
                let w = What::Widget(Island::System);
                if at.slot != Slot::Pop && self.is_open(&w, at.monitor) && !self.soft && self.st.system_tab == tab {
                    self.close(true);
                } else {
                    self.st.system_tab = tab.min(2);
                    self.dirty |= topic::STATS | topic::VIEW;
                    self.later(Tick::Stats, 0);
                    if at.slot != Slot::Pop || !self.is_open(&w, at.monitor) {
                        let from = (floats(&self.st, at.monitor, &w) && at.from.w > 1.0 && at.from.h > 1.0).then_some(at.from);
                        self.open(w, Some(at.monitor), from);
                    }
                }
            }
            Act::FreeSpace => {
                self.expect();
                self.close(false);
                let tools = self.st.cfg.tools.clone();
                util::thread("open", move || {
                    if let Some(p) = tools.chosen(Tool::Cleaner).filter(|p| std::path::Path::new(p).is_file()) {
                        util::open(p);
                    } else {
                        launch(&tools, "ms-settings:storagesense");
                    }
                });
            }
            Act::TimerPause(id) => {
                self.st.timers.pause(id);
                self.timer_changed();
            }
            Act::TimerStop(id) => {
                self.st.reset_timer_focus_choice();
                self.st.timers.stop(id);
                self.timer_changed();
            }
            Act::TimerMore => {
                self.set_field(None);
                self.st.timer_more ^= true;
                self.dirty |= topic::TIMER;
            }

            Act::Join(link) => {
                if let Some(id) = self.st.toast.as_ref().filter(|t| matches!(t.to, To::Event(_))).map(|t| t.note.id) {
                    self.dismiss(id);
                }
                self.act(Act::Url(link), at);
            }
            Act::Snooze => {
                if let Some(Toast { to: To::Timer(focus), .. }) = self.st.toast {
                    self.dismiss(0);
                    self.timer(Timer::new(5 * 60, focus));
                }
            }
            Act::Tab(t) => {
                self.set_field(None);
                self.st.tab = t;
                if self.screen(at.monitor).is_some_and(|s| crate::views::crowded_out(&self.st, s.ctx)) {
                    self.st.month = false;
                }
                self.dirty |= topic::VIEW;
            }
            Act::Only(key) => {
                self.st.only = key;
                self.dirty |= topic::VIEW;
            }
            Act::Fold(id, open) => {
                self.st.folds.insert(id, open);
                self.dirty |= topic::VIEW;
            }
            Act::Paste(id) => self.paste(id),
            Act::StashCopy(id) => self.copy_item(id),
            Act::Words(path) => {
                self.close(true);
                jobs::words(&self.link, path);
            }
            Act::ReadCode(path) => {
                self.close(true);
                jobs::read_code(&self.link, path);
            }
            Act::Peek => self.peek(),
            Act::Sort(s) => self.sort_clips(s),
            Act::Edit(p) => self.draw_on(p),
            Act::StashPin(id) => {
                if let Some(i) = self.st.stash.items.iter_mut().find(|i| i.id == id) {
                    i.pinned ^= true;
                }
                self.forget_pictures(vec![]);
            }
            Act::StashDelete(id) => {
                let gone = self.st.stash.remove(id);
                self.forget_pictures(gone);
            }
            Act::StashClear => {
                let gone = self.st.stash.clear();
                self.forget_pictures(gone);
            }
            Act::TodoDone(i) => {
                if let Some(t) = self.st.todos.get_mut(i) {
                    t.done ^= true;
                }
                self.todos_changed();
            }
            Act::TodoDelete(i) => {
                if i < self.st.todos.len() {
                    self.st.todos.remove(i);
                }
                self.todos_changed();
            }
            Act::Agent(id) => {
                if self.st.toast.as_ref().is_some_and(|t| t.to == To::Thread(id.clone())) {
                    self.st.toast = None;
                    self.dirty |= topic::NOTES;
                }
                let session = self.st.agents.iter().flatten().find(|a| a.id == id && a.by != Maker::T3);
                let shows = self.st.app_by(Maker::OpenCode).filter(|_| session.is_some_and(|a| a.by == Maker::OpenCode));
                if let Some(app) = shows {
                    self.act(Act::Url(ardor_platform::opencode::link(&app.name, &id)), at);
                } else if let Some(a) = session {
                    let (window, title) = (self.st.window(a).map(|w| w.hwnd), a.title.clone());
                    match window {
                        Some(h) => self.act(Act::Window(h), at),
                        None => self.say(tr("Its window was not found"), &title),
                    }
                } else if let Some(link) = ardor_platform::agents::root().and_then(|r| ardor_platform::agents::link(&r, &id)) {
                    self.act(Act::Url(link), at);
                }
            }
            Act::NoteOpen(id) => {
                let note = self.st.note(id).cloned();
                // After a while of focus: to the break that has begun, and to what came in the meantime.
                let home = self.st.toast.as_ref().is_some_and(|t| t.note.id == id && t.to == To::Timer(true));
                self.dismiss(id);
                match note {
                    _ if home => self.open(What::Home, Some(at.monitor), None),
                    Some(notify::Note { click: Some(Click::Open(l)), .. }) => self.act(Act::Url(l), at),
                    Some(notify::Note { click: Some(c @ Click::Tell(_)), aumid, app, .. }) if !aumid.is_empty() => self.hand_over(aumid, &app, c),
                    Some(n) if n.tray.as_ref().is_some_and(tray::balloon_clicked) => {
                        // Not every program listens. Then its window has to do.
                        let front = wins::foreground();
                        let there = n.tray.as_ref().is_some_and(|i| tray::owner_pid(i) == tray::window_pid(front));
                        if !n.aumid.is_empty() && !there {
                            self.unanswered = Some((self.st.sender(&n), front));
                            self.later(Tick::Answer, 1000);
                        }
                    }
                    Some(notify::Note { click: Some(c), aumid, app, .. }) if !aumid.is_empty() => self.hand_over(aumid, &app, c),
                    Some(n) if !n.aumid.is_empty() => self.show(&self.st.sender(&n)),
                    _ => {}
                }
            }
            Act::NoteDismiss(id) => self.dismiss(id),
            Act::NotesDismiss(ids) => ids.into_iter().for_each(|id| self.dismiss(id)),
            Act::Unfold(from) => {
                self.st.unfolded = Some(from).filter(|f| self.st.unfolded.as_ref() != Some(f));
                self.dirty |= topic::NOTES;
            }
            Act::NotesClear => {
                self.to.notes(notify::Cmd::Clear);
                self.st.clear_notes();
                self.st.toast = None;
                self.dirty |= topic::NOTES;
            }
            Act::CopyCode => {
                if let Some(c) = self.st.code.clone() {
                    if self.copy_code(&c.digits) {
                        self.st.code = Some(Code { copied: true, until: Instant::now() + Duration::from_millis(1800), ..c });
                        self.dirty |= topic::PILL;
                    }
                }
            }

            Act::Day(d) => {
                self.st.day = d;
                self.dirty |= topic::VIEW;
            }
            Act::Forecast(n) => {
                self.st.forecast = n;
                self.dirty |= topic::VIEW;
            }
            Act::Month => {
                // The one for a to-do may have to leave.
                self.set_field(None);
                self.st.month ^= true;
                self.dirty |= topic::VIEW;
            }
            Act::EventDelete(i) => {
                if i < self.st.own.len() {
                    self.st.own.remove(i);
                }
                self.events_changed();
            }
            Act::Field(f) => self.set_field(Some(f)),
            Act::Submit(f) => self.submit(f),
            Act::Result(i) => {
                if let Some(h) = self.st.results.get(i).cloned() {
                    self.chose(&h);
                    self.act(h.act, at);
                }
            }

            Act::Session(s) => {
                // As in Windows, Shift with Restart leads to the recovery options.
                let shift = win::held(VK_SHIFT);
                self.close(false);
                self.save_now();
                match s {
                    Session::Lock => util::session::lock(),
                    Session::Sleep => util::session::sleep(),
                    Session::Hibernate => util::session::hibernate(),
                    Session::SignOut => util::session::sign_out(),
                    Session::Restart => util::session::restart(shift),
                    Session::ShutDown => util::session::shut_down(),
                }
            }

            Act::Wifi(on) => {
                self.st.net.wifi = Some(on);
                self.switch(net::Cmd::WifiPower(on));
                if on {
                    self.after(Tick::Rescan, 0);
                }
                self.dirty |= topic::NET;
            }
            Act::RefreshWifi => self.after(Tick::Rescan, 0),
            Act::RefreshLimits => {
                if !self.st.limits_busy {
                    self.st.limits_busy = true;
                    self.dirty |= topic::LIMITS;
                    let by = match self.panel() {
                        Some(What::Widget(Island::Ai) | What::Settings(Page::Ai)) => crate::ask::Audience::Panel,
                        _ if self.shows(|i| i == Island::Ai) => crate::ask::Audience::Bar,
                        _ => crate::ask::Audience::Nobody,
                    };
                    jobs::limits(&self.link, &self.st.cfg.ai, by, true);
                }
            }
            Act::Airplane(on) => self.switch(net::Cmd::Airplane(on)),
            Act::Hotspot(on) => {
                self.st.net.hotspot = Some(on);
                self.switch(net::Cmd::Hotspot(on));
                self.dirty |= topic::NET;
            }
            // Shown as it is until it has changed: Windows asks first, and the answer may be no.
            Act::Ethernet(on) => self.switch(net::Cmd::Ethernet(on)),
            Act::DiskScan(letter) => {
                let root = format!("{letter}:\\");
                let title = format!("{letter}:\\");
                self.start_space(letter, root, title, vec![]);
            }
            Act::SpaceOpen(path, name) => {
                let drive = self.st.space.as_ref().map_or('C', |s| s.drive);
                let mut back = self.st.space.as_ref().map_or_else(Vec::new, |s| {
                    let mut b = s.back.clone();
                    if let Some(summary) = &s.summary {
                        b.push((s.root.clone(), s.title.clone(), summary.clone()));
                    }
                    b.truncate(16);
                    b
                });
                if self.st.space.as_ref().is_some_and(|s| s.scanning) {
                    back.truncate(16);
                }
                self.start_space(drive, path, name, back);
            }
            Act::SpaceBack => {
                if let Some(s) = self.st.space.as_mut() {
                    s.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                    self.space_token += 1;
                    if let Some((root, title, summary)) = s.back.pop() {
                        s.root = root;
                        s.title = title;
                        s.summary = Some(summary);
                        s.scanning = false;
                        s.error = None;
                        s.token = self.space_token;
                    } else {
                        self.st.space = None;
                    }
                    self.dirty |= topic::DISKS;
                }
            }
            Act::SpaceCancel => {
                if let Some(s) = self.st.space.as_mut().filter(|s| s.scanning) {
                    s.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
            Act::ForgetSites => {
                self.st.screen.clear_sites();
                self.unsaved.screen = true;
                self.after(Tick::Save, 0);
                self.dirty |= topic::SCREEN;
            }
            Act::SpeedTest => {
                // Only a click starts it, one at a time, and not again immediately after the last one.
                let cooling = self.st.speed_done.is_some_and(|t| t.elapsed() < Duration::from_secs(5));
                if self.st.speed_run.is_none() && !cooling {
                    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                    self.st.speed_error = None;
                    self.st.speed_run = Some(SpeedRun { cancel: cancel.clone(), stage: speed::Stage::Ping, progress: 0.0 });
                    self.dirty |= topic::TRAFFIC;
                    let link = self.link.clone();
                    util::thread("speed", move || {
                        let mut last = Instant::now() - Duration::from_secs(1);
                        let mut last_stage = None;
                        let result = speed::run(&cancel, &mut |stage, progress| {
                            if last_stage != Some(stage) || last.elapsed() >= Duration::from_millis(100) {
                                last = Instant::now();
                                last_stage = Some(stage);
                                link.send(jobs::Msg::Speed(stage, progress));
                            }
                        });
                        link.send(jobs::Msg::SpeedDone(result));
                    });
                }
            }
            Act::SpeedCancel => {
                if let Some(run) = &self.st.speed_run {
                    run.cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                }
            }
            Act::Vpn(name, on) => {
                let _ = self.to.net.send(net::Cmd::Vpn(name, on));
            }
            Act::Night(on) => {
                self.st.night = Some(on);
                // Windows may miss one of two changes made at the same time.
                self.later(Tick::Night, 150);
                self.dirty |= topic::POWER;
            }
            Act::Aid(aid, on) => {
                if !self.run.hands_off && self.st.aids.ask(aid, on) {
                    jobs::switch_aid(&self.link, aid, on);
                    self.dirty |= topic::POWER;
                }
            }
            Act::AllDark(on) => {
                self.st.all_dark = on;
                util::thread("dark mode", move || util::set_all_dark(on));
                self.dirty |= topic::POWER;
            }
            Act::Bluetooth(on) => {
                self.st.net.bluetooth = Some(on);
                self.switch(net::Cmd::BluetoothPower(on));
                self.dirty |= topic::NET;
            }
            Act::Device(id, connect) => {
                let _ = self.to.net.send(net::Cmd::Ask(id, connect));
            }
            Act::Connect(ssid, ask) => {
                (self.st.wifi_open, self.st.wifi_forget, self.st.wifi_show) = (None, None, false);
                if ask {
                    self.st.drafts.insert(Field::WifiPassword, TextBox::default());
                    self.st.wifi_ask = Some(ssid);
                    self.set_field(Some(Field::WifiPassword));
                    self.dirty |= topic::VIEW;
                } else {
                    self.st.wifi_ask = None;
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, None));
                }
            }
            Act::Network(ssid) => {
                let open = (self.st.wifi_open.as_ref() != Some(&ssid)).then_some(ssid);
                self.set_field(None);
                self.forget_password();
                self.st.wifi_open = open;
                self.dirty |= topic::VIEW;
            }
            Act::Disconnect => {
                self.st.wifi_open = None;
                self.dirty |= topic::VIEW;
                let _ = self.to.net.send(net::Cmd::Disconnect);
            }
            Act::ShowPassword => {
                self.st.wifi_show ^= true;
                self.dirty |= topic::VIEW | topic::EDIT;
            }
            Act::AskForget(ssid) => {
                self.st.wifi_forget = ssid;
                self.dirty |= topic::VIEW;
            }
            Act::Forget(ssid) => {
                (self.st.wifi_open, self.st.wifi_forget) = (None, None);
                self.dirty |= topic::VIEW;
                let _ = self.to.net.send(net::Cmd::Forget(ssid));
            }
            Act::AskUnpair(ids) => {
                self.st.unpair_ask = ids;
                self.dirty |= topic::VIEW;
            }
            Act::Unpair(ids) => {
                self.st.unpair_ask = None;
                self.dirty |= topic::VIEW;
                let _ = self.to.net.send(net::Cmd::Unpair(ids));
            }
            Act::Output(id) => {
                self.st.sound.device.clone_from(&id);
                self.st.output_list = false;
                let _ = self.to.audio.send(audio::Cmd::Device(id));
                self.dirty |= topic::SOUND;
            }
            Act::OutputList => {
                self.st.output_list ^= true;
                self.dirty |= topic::SOUND;
            }
            Act::Mixer => {
                self.st.mixer ^= true;
                self.st.outputs = None;
                self.dirty |= topic::SOUND;
            }
            Act::Mute => {
                self.st.sound.muted ^= true;
                let _ = self.to.audio.send(audio::Cmd::ToggleMute);
                if self.st.volume_until.is_some() {
                    self.st.volume_until = Some(Instant::now() + crate::input::LEVEL);
                    self.dirty |= topic::PILL;
                }
                self.dirty |= topic::SOUND;
            }
            // Shown only once it is true: somebody relies on not being heard.
            Act::Quiet(on) => {
                let _ = self.to.audio.send(audio::Cmd::MuteMicrophones(on));
            }
            Act::MuteApp(exe, on) => {
                for s in self.st.sound.sessions.iter_mut().filter(|s| s.exe.eq_ignore_ascii_case(&exe)) {
                    s.muted = on;
                }
                if let Some(l) = &mut self.st.louder {
                    if l.exe.eq_ignore_ascii_case(&exe) {
                        l.muted = on;
                    }
                }
                if self.st.volume_until.is_some() {
                    self.st.volume_until = Some(Instant::now() + crate::input::LEVEL);
                    self.dirty |= topic::PILL;
                }
                let _ = self.to.audio.send(audio::Cmd::SessionMute(exe, on));
                self.dirty |= topic::SOUND;
            }
            Act::Outputs(exe) => {
                let open = self.st.outputs.as_ref().is_none_or(|o| o.0 != exe);
                self.st.outputs = open.then(|| (exe.clone(), None));
                if open {
                    let _ = self.to.route.send(Ask { exe, to: None });
                }
                self.dirty |= topic::SOUND;
            }
            Act::PlayThrough(exe, id) => {
                self.st.outputs = Some((exe.clone(), Some(id.clone())));
                let _ = self.to.route.send(Ask { exe, to: Some(id) });
                self.dirty |= topic::SOUND;
            }
            Act::Mode(m) => {
                self.st.mode = Some(m);
                let _ = self.to.power.send(power::Pick::Mode(m));
                self.dirty |= topic::POWER;
            }
            Act::Plan(id) => {
                self.st.plans.iter_mut().for_each(|p| p.active = p.id == id);
                let _ = self.to.power.send(power::Pick::Plan(id));
                self.dirty |= topic::POWER;
            }

            Act::Tray(i) => {
                let again = self.tray_click.take().is_some_and(|(k, t)| k == i && t.elapsed() < tray::double_click_time());
                if again {
                    self.cancel(Tick::TrayClick);
                } else {
                    self.tray_click = Some((i, Instant::now()));
                    self.later(Tick::TrayClick, tray::double_click_time().as_millis() as u64);
                }
                self.tray_icon(i, at, if again { tray::Click::Double } else { tray::Click::Left });
            }
            Act::AppMenu(id) => {
                // The tray may have been reordered or the app closed while the menu was open.
                if let Some(i) = self.tray_index(&id).filter(|&i| tray::reachable(&self.st.tray[i])) {
                    self.tray_icon(i, at, tray::Click::Right);
                }
            }
            Act::TrayMenu(i) => {
                self.tray_click = None;
                self.cancel(Tick::TrayClick);
                self.tray_icon(i, at, tray::Click::Right);
            }

            Act::Wallpaper(p) => {
                let (x, y) = self.screen(at.monitor).map_or((0, 0), |s| (s.m.x + s.m.w / 2, s.m.y + s.m.h / 2));
                util::thread("set wallpaper", move || {
                    wallpaper::set(&p, x, y);
                })
            }
            Act::ScreenDay(d) => {
                self.st.screen_day = d.clamp(-59, 0);
                self.dirty |= topic::VIEW | topic::SCREEN;
            }
            Act::RunDialog => self.run_dialog(),
            Act::Terminal(admin) => {
                self.expect();
                self.close(false);
                util::thread("terminal", move || {
                    // Where Windows has no terminal of its own, there is PowerShell.
                    let own = std::env::var("LOCALAPPDATA").map(|d| d + r"\Microsoft\WindowsApps\wt.exe").ok().filter(|p| std::fs::symlink_metadata(p).is_ok());
                    util::run(&own.unwrap_or_else(|| util::system(r"WindowsPowerShell\v1.0\powershell.exe")), "", admin);
                });
            }
            Act::Url(u) => {
                self.expect();
                self.close(false);
                let shot = u.starts_with("ms-screenclip:");
                let tools = self.st.cfg.tools.clone();
                util::thread("open", move || {
                    if shot {
                        // Our own panel should not be in the picture.
                        std::thread::sleep(Duration::from_millis(350));
                    }
                    launch(&tools, &u);
                });
            }
            Act::Unlist(p) => {
                self.st.recent.retain(|r| !r.1.eq_ignore_ascii_case(&p));
                self.dirty |= topic::SEARCH;
                jobs::forget_recent(&self.link, p);
            }
            Act::Reveal(p) => {
                self.expect();
                self.close(false);
                let tools = self.st.cfg.tools.clone();
                // How to select a file is different in every program, so another one shows the folder.
                util::thread("open", move || {
                    vault::lend(&p);
                    match std::path::Path::new(&p).parent().and_then(|d| d.to_str()) {
                        Some(d) if tools.chosen(Tool::Files).is_some() => launch(&tools, d),
                        _ => util::reveal(&p),
                    }
                });
            }
            Act::Copy(t) => {
                if self.copy(&t) {
                    self.close(true);
                    self.say(tr("Copied"), &t);
                }
            }
            Act::Town(t) => {
                self.st.drafts.insert(Field::Town, TextBox::default());
                self.set_field(None);
                self.set(|c| c.weather.town = Some(t));
            }
            Act::Here => jobs::here(&self.link),
            Act::Set(f) => self.set(|c| f(c)),
            Act::Autostart(on) => {
                if let Err(e) = crate::install::set_autostart(on) {
                    self.say(tr("That did not work"), &e.message());
                }
                self.st.autostart = crate::install::autostart();
                self.dirty |= topic::VIEW;
            }
            Act::Install => {
                if let Err(e) = crate::install::begin() {
                    self.say(tr("That did not work"), &e.message());
                }
            }
            Act::ChooseTool(t) => {
                self.close(false);
                jobs::choose_tool(&self.link, t);
            }
            Act::KeepSettings => {
                self.close(false);
                jobs::keep_settings(&self.link, self.st.cfg.clone());
            }
            Act::LoadSettings => {
                self.close(false);
                jobs::load_settings(&self.link, self.st.cfg.clone());
            }
            Act::Claude(to) => {
                let done = if to == Claude::Code { crate::install::claude_setup() } else { crate::install::claude_undo() };
                match &done {
                    Ok(()) if to == Claude::Code => self.say("Claude Code", tr("Connected. The limits appear after its next answer.")),
                    Ok(()) => {}
                    Err(e) => self.say(tr("That did not work"), e),
                }
                if done.is_ok() || to == Claude::Off {
                    self.set(|c| {
                        c.ai.claude = to != Claude::Off;
                        // Off is off: nothing is started either.
                        c.ai.ask_claude &= c.ai.claude;
                    });
                }
                self.after(Tick::Limits, 0);
                self.st.claude_ready = crate::install::claude_ready();
                self.dirty |= topic::VIEW | topic::LIMITS;
            }
            Act::LookForUpdate => self.look_for_update(),
            Act::Update => {
                if let (Some(r), false) = (self.st.update.newer().cloned(), self.st.update.busy()) {
                    self.st.update.stage = Stage::Fetching(0.0);
                    self.dirty |= topic::UPDATE;
                    crate::update::fetch(&self.link, r, self.run.trial);
                }
            }
            Act::ColorPicker => {
                self.close(false);
                crate::pick::colour(&self.link);
            }
            Act::Quit => self.quit(),
            Act::AlertSound(s) => {
                self.set(|c| c.alerts.sound = s);
                self.alert_sound();
            }
            Act::TestAlert => {
                self.say(tr("Notification"), tr("This is how notifications sound in the pill"));
                self.alert_sound();
            }
            Act::RestartExplorer => util::thread("explorer", || {
                let mut pids: Vec<u32> = taskbar::explorer_bars().into_iter().map(wins::pid).collect();
                pids.dedup();
                for p in pids {
                    wins::end(p);
                }
                // Windows usually starts it again by itself.
                std::thread::sleep(Duration::from_secs(3));
                if taskbar::explorer_bars().is_empty() {
                    util::run(&util::explorer(), "", false);
                }
            }),
        }
        if done {
            self.leave_menu();
        }
    }

    pub fn windows_of(&self, id: &str, monitor: isize) -> Vec<isize> {
        self.st.windows_on(id, monitor).iter().map(|w| w.hwnd).collect()
    }
    /// Whether what is clicked there is an icon of the bar, or one of those that did not fit on it.
    fn is_icon(&self, slot: Slot) -> bool {
        slot == Slot::Bar(Island::Apps) || slot == Slot::Pop && matches!(self.panel(), Some(What::Widget(Island::Apps)))
    }
    /// A click on an app: start it, bring it forward, put it away, or go to its next window.
    fn app(&mut self, id: &str, monitor: isize) {
        let w = self.windows_of(id, monitor);
        if w.is_empty() {
            let own = self.st.cfg.bar.by_tray.iter().any(|x| x == id);
            let icon = self.st.blinking.get(id).cloned().or_else(|| own.then(|| self.icon_behind(id)).flatten());
            return match icon {
                Some(i) if self.windows_behind(id).is_empty() => self.call_back(id, &i, Some(monitor)),
                _ => self.launch(id.to_string(), false, Some(monitor)),
            };
        }
        self.turn_to(id, &w, monitor);
    }
    /// The same for some windows, front to back, and the picture they share.
    fn turn_to(&mut self, id: &str, w: &[isize], monitor: isize) {
        let front = w.iter().position(|h| *h == self.st.active);
        let away = front.is_some_and(|i| wins::minimized(w[i]));
        let window_monitor = front.map_or(0, |i| wins::monitor_of(w[i]));
        match click_window(w, self.st.active, away, window_monitor, monitor, self.st.cfg.bar.open_on_screen) {
            ClickWindow::Minimize(h) => {
                self.close_popover(false);
                self.poke(id, Poke::Dip);
                wins::minimize(h);
            }
            ClickWindow::Focus { hwnd, move_to } => {
                // The one at the very back comes next, so clicking again goes through all of them.
                self.go_to_on(hwnd, move_to);
                self.poke(id, Poke::Hop(STEP));
            }
        }
    }
    /// A click on a notification whose program finds the right place by itself, and comes to the front there.
    fn hand_over(&mut self, aumid: String, app: &str, click: Click) {
        let id = self.st.sender_of(&aumid, app);
        let front = wins::foreground();
        self.expect();
        self.close(false);
        // A window that stays where it is has to be brought. A program that is only starting would open two.
        if !self.windows_behind(&id).is_empty() {
            self.unanswered = Some((id.clone(), front));
            self.later(Tick::Answer, 1000);
        }
        let link = self.link.clone();
        util::thread("click", move || {
            if !notify::clicked(&aumid, &click) {
                link.send(crate::jobs::Msg::Unheard(id));
            }
        });
    }
    /// A click on something an app said: bring it forward. Unlike a click on its icon, this never puts it away.
    pub fn show(&mut self, id: &str) {
        match self.st.blinking.get(id).cloned() {
            Some(i) if self.windows_behind(id).is_empty() => self.call_back(id, &i, None),
            _ => self.bring_any(id),
        }
    }
    /// The window of it that comes first, or a new one.
    pub fn bring_any(&mut self, id: &str) {
        self.bring(id, ardor_core::tasks::to_show(&self.windows_behind(id), self.st.active));
    }
    /// Bring back a program that runs without a window: a click on its icon in the notification area. If nothing comes of
    /// it, it is started like any other.
    fn call_back(&mut self, id: &str, i: &tray::Icon, monitor: Option<isize>) {
        if let Some(m) = monitor {
            self.plan_open(id, m);
        }
        let front = wins::foreground();
        self.expect();
        self.close_popover(false);
        self.starts(id);
        let (x, y) = self.pointer();
        tray::click(i, tray::Click::Left, x, y, windows::Win32::Foundation::RECT { left: x, top: y, right: x + 1, bottom: y + 1 });
        self.unanswered = Some((id.into(), front));
        self.later(Tick::Answer, 1000);
    }
    /// The windows of whoever said something, on whatever screen they are.
    pub fn windows_behind(&self, id: &str) -> Vec<isize> {
        // A program that is not in the app list goes by its path, but its messages have the name it gives itself.
        let of = |mine: &dyn Fn(&str) -> bool| self.st.wins.iter().filter(|w| mine(&w.aumid) || self.st.owner.get(&w.hwnd).is_some_and(|o| mine(o))).map(|w| w.hwnd).collect::<Vec<_>>();
        let all = of(&|o| o == id);
        if all.is_empty() {
            // A browser does not say which of its profiles it was.
            return of(&|o| ardor_core::tasks::is_profile(o, id));
        }
        all
    }
    fn bring(&mut self, id: &str, window: Option<isize>) {
        let Some(w) = window else {
            return self.launch(id.to_string(), false, None);
        };
        self.go_to(w);
        self.poke(&self.st.icon_of(id, w), Poke::Hop(STEP));
    }
    fn launch(&mut self, id: String, admin: bool, monitor: Option<isize>) {
        if let Some(m) = monitor {
            self.plan_open(&id, m);
        }
        self.expect();
        self.close_popover(false);
        self.starts(&id);
        let profile = self.st.profile(self.st.stands_for(&id)).cloned();
        // A pin that stands for more than a program starts through its shortcut, which is where the arguments
        // are: Hyper-V Manager is one console file of many in mmc.exe, and only the shortcut names it.
        let target = if admin { id } else { ardor_core::tasks::pin_file(&id, &self.st.shortcuts).to_string() };
        util::thread("launch", move || {
            if let Some(p) = profile {
                let (program, args) = p.start();
                util::run_app(&program, &args, admin);
            } else {
                apps::launch(&target, admin);
            }
        });
    }
    /// Files were dropped on an app: it opens them.
    pub fn open_files(&mut self, id: String, files: Vec<String>, monitor: Option<isize>) {
        if let Some(m) = monitor {
            self.plan_open(&id, m);
        }
        self.expect();
        self.close_popover(false);
        self.starts(&id);
        let exe = self.st.wins.iter().find(|w| self.st.owner.get(&w.hwnd) == Some(&id)).map(|w| w.exe.clone()).unwrap_or_default();
        let (link, name, profile) = (self.link.clone(), self.st.app_name(&id), self.st.profile(self.st.stands_for(&id)).cloned());
        util::thread("open", move || {
            let opened =
                if let Some((program, own)) = profile.map(|p| p.start()) { util::run(&program, &ardor_core::tasks::arguments(&own, &files), false) } else { apps::open_files(&id, &exe, &files) };
            if !opened {
                link.send(crate::jobs::Msg::NotOpened(name));
            }
        });
    }
    fn timer(&mut self, t: Timer) {
        self.st.reset_timer_focus_choice();
        self.st.timers.start(t);
        self.st.timer_more = false;
        self.timer_changed();
        if self.panel() == Some(&What::Start) {
            self.close(true);
        }
    }
    fn dismiss(&mut self, id: u32) {
        // Windows may have filed the message of a tray icon under a number of its own.
        let shown = self.st.toast.as_ref().map(|t| &t.note).filter(|n| n.id == 0 && id == 0);
        if let Some(filed) = shown.and_then(|c| self.st.notes.iter().find(|n| self.st.same_message(c, n))).map(|n| n.id) {
            if !State::is_own_note(filed) {
                self.to.notes(notify::Cmd::Remove(filed));
            }
            self.st.remove_note(filed);
        }
        if id != 0 {
            if !State::is_own_note(id) {
                self.to.notes(notify::Cmd::Remove(id));
            }
            self.st.remove_note(id);
        }
        if let Some(Toast { to: To::Timer(_), .. }) = self.st.toast.take_if(|t| t.note.id == id) {
            audio::ring(false);
        }
        self.dirty |= topic::NOTES;
    }
    fn tray_icon(&mut self, i: usize, at: At, c: tray::Click) {
        // Keyboard users can have their pointer on an entirely different monitor.
        if let (Some(t), Some(screen)) = (self.st.tray.get(i).cloned(), self.screen(at.monitor)) {
            let point = tray_anchor(screen.edge, (screen.ctx.w, screen.ctx.h), crate::layout::strip(&self.st), (at.x, at.y), matches!(at.slot, Slot::Bar(_)));
            let (x, y, place) = screen.on_desktop(point, at.from);
            // Some programs open their menu with the left button too, from the bar or a panel.
            if matches!(c, tray::Click::Left | tray::Click::Right) || self.shown.panel.is_none() {
                self.begin_tray_menu(screen.input, t.hwnd, tray::owner_pid(&t), c == tray::Click::Right);
            } else {
                self.prepare_tray_click(screen.input);
            }
            tray::click(&t, c, x, y, place);
        }
    }
    pub fn copy(&self, t: &str) -> bool {
        // Automatic checks leave the user's clipboard alone.
        if self.run.hands_off {
            return true;
        }
        clipboard::write(self.link_host(), &clipboard::Clip::Text(t.into()))
    }
    pub fn copy_code(&self, t: &str) -> bool {
        self.run.hands_off || clipboard::write_secret(self.link_host(), t)
    }
    /// Remember what was picked for what was typed.
    pub fn chose(&mut self, h: &Hit) {
        if let Some(what) = crate::search::habit(h) {
            let typed = self.st.query(Field::Search).into_owned();
            self.st.habits.learn(&typed, what, util::now());
            self.unsaved.habits = true;
            self.after(Tick::Save, 500);
        }
    }
    fn todos_changed(&mut self) {
        self.unsaved.todos = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::LISTS;
    }
    fn events_changed(&mut self) {
        self.unsaved.own = true;
        self.after(Tick::Save, 500);
        self.dirty |= topic::AGENDA;
    }

    pub fn add_quick_launch(&mut self, id: String, at: usize) {
        let mut row = self.st.cfg.bar.quick_launch.clone();
        match row.insert(&id, at) {
            Ok(true) => {
                let profile = self.st.profile(&id).cloned();
                self.set(|c| {
                    c.bar.quick_launch = row;
                    c.bar.profiles.extend(profile.map(|p| (id, p)));
                });
            }
            Ok(false) => {}
            Err(_) => self.say(tr("Quick Launch"), &tr("You can add up to {} apps.").replace("{}", &QuickLaunch::LIMIT.to_string())),
        }
    }

    /// Change what is pinned in Start. From the first change on it has pins of its own.
    pub fn arrange(&mut self, f: impl FnOnce(&mut StartPins)) {
        let mut pins = self.st.start_pins();
        f(&mut pins);
        self.set(|c| c.bar.start_pins = Some(pins));
        if self.st.start_folder.is_some() && self.st.start_folder().is_none() {
            self.show_folder(None);
        }
    }
    /// Put an app of the bar into a folder, or make one of two apps. Whoever makes a folder may want to give it a name.
    pub fn group_on_bar(&mut self, app: &str, onto: &Tile, monitor: isize) {
        let mut all = self.st.cfg.bar.folders.clone();
        let Some(id) = folders::group(&mut all, &mut self.st.order, app, onto, tr("New folder")) else { return };
        let fresh = self.st.bar_folder(id).is_none();
        self.regroup(all);
        if fresh && self.st.bar_folder(id).is_some() {
            self.name_bar_folder(id, monitor);
        }
    }
    /// Other folders on the bar. What is in one is pinned.
    pub(crate) fn regroup(&mut self, all: Vec<Folder>) {
        let st = &self.st;
        let inside = |id: &String| folders::holding(&all, id).is_some();
        let pins = st.order.iter().filter(|o| st.pins().contains(o) || inside(o)).cloned().collect();
        let profiles: Vec<_> = st.order.iter().filter(|o| inside(o)).filter_map(|o| Some((o.clone(), st.profile(o)?.clone()))).collect();
        self.set(|c| {
            (c.bar.pins, c.bar.folders) = (Some(pins), all);
            c.bar.profiles.extend(profiles);
        });
    }
    fn name_bar_folder(&mut self, id: u32, monitor: isize) {
        let w = What::BarFolder(id);
        if !self.is_open(&w, monitor) || self.soft {
            self.open(w, Some(monitor), None);
        }
        // Another name that is being typed is finished first.
        self.set_field(None);
        let Some(f) = self.st.bar_folder(id) else { return };
        let mut name = TextBox::new(&f.name);
        name.select_all();
        self.st.drafts.insert(Field::FolderName, name);
        self.st.naming = Some(id);
        self.set_field(Some(Field::FolderName));
    }
    /// Go into a folder of all apps in the grid, or back out of it. The search field stays: what is typed
    /// there is looked for among all apps, as outside the folder.
    pub fn show_apps_folder(&mut self, name: Option<String>) {
        self.show_focus(None);
        self.set_field(Some(Field::Search));
        self.st.apps_folder = name;
        self.shown.tip = None;
        self.cancel(Tick::Tip);
        self.dirty |= topic::VIEW;
    }
    pub fn show_folder(&mut self, id: Option<u32>) {
        self.show_focus(None);
        self.set_field(id.is_none().then_some(Field::Search));
        self.st.start_folder = id;
        self.shown.tip = None;
        self.cancel(Tick::Tip);
        self.dirty |= topic::VIEW;
    }

    /// Enter in a field, or the button next to it.
    pub fn submit(&mut self, f: Field) {
        let text = self.st.draft(f).trim().to_string();
        let clear = |a: &mut App| {
            a.st.drafts.insert(f, TextBox::default());
            a.dirty |= topic::EDIT;
        };
        match f {
            Field::Search | Field::Filter | Field::Clips | Field::Find => {}
            Field::FolderName => self.set_field(None),
            Field::Todo | Field::Agenda => {
                let today = self.st.today();
                // On another day's page a day has to be named only to mean a different one.
                let page = if f == Field::Agenda { self.st.day } else { today };
                let Some(e) = quickadd::parse(&text, today, page) else { return };
                let day = e.day;
                match (f, e.minutes) {
                    (Field::Todo, None) => {
                        self.st.todos.push(Todo { text: e.title, done: false, day });
                        self.todos_changed();
                    }
                    (Field::Todo, Some(_)) if !self.st.cfg.home.calendar => {
                        self.st.todos.push(Todo { text: e.title, done: false, day });
                        self.todos_changed();
                    }
                    (_, m) => {
                        self.st.own.push(OwnEvent { title: e.title, start: day.at(m.unwrap_or(0)) });
                        self.events_changed();
                        self.st.day = day;
                        self.written = Some(self.st.own.len() - 1);
                    }
                }
                clear(self);
            }
            Field::Timer => {
                if let Some(s) = quickadd::duration(&text) {
                    clear(self);
                    self.set_field(None);
                    self.timer(Timer::new(s, false));
                }
            }
            Field::WifiPassword => {
                if let Some(ssid) = self.st.wifi_ask.take() {
                    let _ = self.to.net.send(net::Cmd::Connect(ssid, Some(self.st.draft(f).to_string())));
                }
                clear(self);
                self.st.wifi_show = false;
                self.set_field(None);
                self.dirty |= topic::VIEW;
            }
            Field::Town => {
                if let Some(t) = self.st.towns.first().cloned() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| c.weather.town = Some(t));
                }
            }
            Field::Calendar => {
                let from = text.trim().trim_matches('"').to_string();
                if let Some(url) = ardor_core::feeds::calendar(&from).or_else(|| ardor_core::feeds::calendar_file(&from)) {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.feeds.calendars.contains(&url) {
                            c.feeds.calendars.push(url)
                        }
                    });
                } else if !from.is_empty() {
                    let path = from.contains('\\') || from.starts_with("file://") || (!from.contains("://") && from.contains('/'));
                    self.say(tr(if path { "There is no such file" } else { "Only addresses that start with https:// work" }), "");
                }
            }
            Field::Limits => {
                // Explorer copies paths in quotes.
                let from = text.trim().trim_matches('"').to_string();
                if from.starts_with("http://") {
                    self.say(tr("Only addresses that start with https:// work"), "");
                } else if from.starts_with("https://") || std::path::Path::new(&from).is_file() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.ai.sources.contains(&from) {
                            c.ai.sources.push(from)
                        }
                    });
                } else if !from.is_empty() {
                    self.say(tr("There is no such file"), &from);
                }
            }
            Field::Game => {
                // Explorer copies paths in quotes.
                let name = text.trim_matches('"').trim().to_string();
                if !name.is_empty() {
                    clear(self);
                    self.set_field(None);
                    self.set(|c| {
                        if !c.games.exes.iter().any(|e| e.eq_ignore_ascii_case(&name)) {
                            c.games.exes.push(name);
                        }
                    });
                }
            }
            Field::Name | Field::Words | Field::Engine | Field::Github => self.set_field(None),
        }
    }
    /// Fields that hold a setting take effect when they are left.
    pub fn commit_field(&mut self) {
        let Some(f) = self.st.field else { return };
        let t = self.st.draft(f).trim().to_string();
        match f {
            Field::FolderName if self.st.naming.is_some() => {
                let id = self.st.naming.take();
                self.set(|c| {
                    if let Some(f) = c.bar.folders.iter_mut().find(|f| Some(f.id) == id && !t.is_empty()) {
                        f.name = t;
                    }
                });
            }
            Field::FolderName => {
                if let Some(id) = self.st.start_folder().map(|f| f.id) {
                    self.arrange(|p| p.rename(id, &t));
                }
            }
            Field::Name => self.set(|c| c.general.name = t),
            Field::Words => self.set(|c| c.pill.words = t),
            Field::Engine => {
                let own = if t.is_empty() || t.contains("://") { t } else { format!("https://{t}") };
                self.set(|c| c.search.own = own)
            }
            Field::Github => {
                let name = feeds::github_user(&t).to_string();
                self.set(|c| c.feeds.github = name)
            }
            _ => {}
        }
    }
    /// Leave a setting text field whose draft takes effect when it is left, as clicking another control does.
    pub(crate) fn commit_setting_field(&mut self) {
        if self.st.field.is_some_and(setting_field) {
            self.commit_field();
            self.set_field(None);
        }
    }

    /// The colour under the pointer, and the click that takes it.
    pub fn picked(&mut self, p: Option<(ardor_core::color::Color, i32, i32, bool)>) {
        self.shown.picker = None;
        self.dirty |= topic::VIEW;
        let Some((c, x, y, taken)) = p else { return };
        let hex = c.hex();
        if taken {
            self.copy(&hex);
            // Our own copies do not come by like those of others.
            if self.st.cfg.feeds.clipboard {
                self.keep(StashKind::Text(hex.clone()));
            }
            self.say(tr("Copied"), &hex);
        } else {
            self.cursor_tip(hex, x, y);
        }
    }

    /// To-dos ticked off before today have done their duty.
    pub fn tidy(&mut self) {
        let today = self.st.today();
        self.st.todos.retain(|t| !(t.done && t.day < today));
        let old = self.st.now - 90 * 86400;
        self.st.own.retain(|e| e.start > old);
    }
}

/// Place a bar tray click on the inner edge of the bar so native menus open clear of it instead of underneath it.
fn tray_anchor(edge: Edge, screen: (f32, f32), strip: f32, at: (f32, f32), on_bar: bool) -> (f32, f32) {
    if !on_bar {
        return at;
    }
    let s = Seat { off: strip, ..edge.seat(screen, rect(at.0, at.1, 0.0, 0.0)) };
    let r = edge.place(screen, s);
    (r.x, r.y)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ClickWindow {
    Minimize(isize),
    Focus { hwnd: isize, move_to: Option<isize> },
}

/// Decide what clicking an app's icon on `clicked_monitor` does to its windows `w` (front to back).
fn click_window(w: &[isize], active: isize, active_minimized: bool, window_monitor: isize, clicked_monitor: isize, mode: OpenOnScreen) -> ClickWindow {
    let front = w.iter().position(|h| *h == active);
    let move_on_all = (mode == OpenOnScreen::All && clicked_monitor != 0).then_some(clicked_monitor);
    match front.filter(|_| !active_minimized) {
        Some(i) if w.len() == 1 => {
            if move_on_all.is_some_and(|m| window_monitor != m) {
                ClickWindow::Focus { hwnd: w[i], move_to: move_on_all }
            } else {
                ClickWindow::Minimize(w[i])
            }
        }
        Some(_) => ClickWindow::Focus { hwnd: *w.last().unwrap(), move_to: move_on_all },
        None => ClickWindow::Focus { hwnd: w[0], move_to: move_on_all },
    }
}

/// Whether clicking the Start button on the bar should open the Windows Start menu.
fn uses_windows_start(windows_start: bool, win_key: bool) -> bool {
    windows_start || !win_key
}

/// Setting fields whose draft takes effect when they are left, and never the searches and other live fields.
fn setting_field(f: Field) -> bool {
    matches!(f, Field::Name | Field::Words | Field::Engine | Field::Github)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn active_single_window_on_another_screen_moves_instead_of_minimizing() {
        assert_eq!(click_window(&[10], 10, false, 1, 2, OpenOnScreen::All), ClickWindow::Focus { hwnd: 10, move_to: Some(2) });
        assert_eq!(click_window(&[10], 10, false, 2, 2, OpenOnScreen::All), ClickWindow::Minimize(10));
        assert_eq!(click_window(&[10], 10, false, 1, 2, OpenOnScreen::New), ClickWindow::Minimize(10));
        assert_eq!(click_window(&[10], 10, false, 1, 2, OpenOnScreen::Off), ClickWindow::Minimize(10));
    }

    #[test]
    fn inactive_minimized_and_multi_window_clicks_move_only_in_all_mode() {
        assert_eq!(click_window(&[10], 10, true, 1, 2, OpenOnScreen::All), ClickWindow::Focus { hwnd: 10, move_to: Some(2) });
        assert_eq!(click_window(&[10], 99, false, 1, 2, OpenOnScreen::All), ClickWindow::Focus { hwnd: 10, move_to: Some(2) });
        assert_eq!(click_window(&[10, 20], 10, false, 1, 2, OpenOnScreen::All), ClickWindow::Focus { hwnd: 20, move_to: Some(2) });
        assert_eq!(click_window(&[10, 20], 10, false, 1, 2, OpenOnScreen::New), ClickWindow::Focus { hwnd: 20, move_to: None });
        assert_eq!(click_window(&[10], 99, false, 1, 0, OpenOnScreen::All), ClickWindow::Focus { hwnd: 10, move_to: None });
    }

    #[test]
    fn bar_tray_clicks_anchor_on_inner_edge() {
        let screen = (1920.0, 1080.0);
        let strip = 42.0;
        assert_eq!(tray_anchor(Edge::Top, screen, strip, (1600.0, 20.0), true), (1600.0, 42.0));
        assert_eq!(tray_anchor(Edge::Bottom, screen, strip, (1600.0, 1060.0), true), (1600.0, 1038.0));
        assert_eq!(tray_anchor(Edge::Left, screen, strip, (20.0, 600.0), true), (42.0, 600.0));
        assert_eq!(tray_anchor(Edge::Right, screen, strip, (1900.0, 600.0), true), (1878.0, 600.0));
        assert_eq!(tray_anchor(Edge::Top, screen, strip, (1600.0, 200.0), false), (1600.0, 200.0));
    }
    #[test]
    fn start_button_follows_windows_key_setting() {
        assert!(!uses_windows_start(false, true));
        assert!(uses_windows_start(true, true));
        assert!(uses_windows_start(false, false));
        assert!(uses_windows_start(true, false));
    }
    #[test]
    fn only_setting_fields_are_committed_by_another_control() {
        for f in [Field::Name, Field::Words, Field::Engine, Field::Github] {
            assert!(setting_field(f), "{f:?} takes effect when left");
        }
        for f in [
            Field::Search,
            Field::Find,
            Field::Filter,
            Field::Clips,
            Field::Town,
            Field::Game,
            Field::FolderName,
            Field::Todo,
            Field::Agenda,
            Field::Timer,
            Field::WifiPassword,
            Field::Calendar,
            Field::Limits,
        ] {
            assert!(!setting_field(f), "{f:?} is not committed by clicking elsewhere");
        }
    }
}
