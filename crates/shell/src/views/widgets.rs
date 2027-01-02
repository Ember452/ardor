//! The panels that open above the smaller islands.
use super::bar::*;
use crate::state::*;
use crate::ui::*;
use ardor_core::config::{Count, Island, Showing, Units};
use ardor_core::date::{Date, DAY};
use ardor_core::feeds::air_level;
use ardor_core::i18n::{capital, pair, plural, span, tr, weekday, weekday_short};
use ardor_core::usage::{seats, Plan, Window};
use ardor_core::{rect, Rect};
use ardor_platform::media::{Button, Cmd, Player};
use ardor_platform::stats::{may_end, By, Gpu};
use ardor_platform::wins::{place, Snap, Win};

const PAD: f32 = 18.0;
const TOP: usize = 6;
const PROGRAM: f32 = 38.0;
const TRANSPORT: f32 = 44.0;
const APPS_COLS: usize = 5;
const APPS_PAD: f32 = 10.0;
/// One window among those of an app.
pub const PREVIEW: (f32, f32) = (230.0, 170.0);
const CARD_GAP: f32 = 6.0;
const CARD_MIN: f32 = 120.0;
const MARGIN: f32 = 13.0;
const SPEED_H: f32 = 102.0;

/// Wide enough for the window's shape at the usual preview height, without side bands.
fn card_width_for(w: i32, h: i32) -> f32 {
    if w <= 0 || h <= 0 {
        return PREVIEW.0;
    }
    let shot = PREVIEW.1 - 42.0;
    (16.0 + shot * (w as f32 / h as f32)).clamp(CARD_MIN, PREVIEW.0)
}
fn card_width(hwnd: isize) -> f32 {
    ardor_platform::wins::extent(hwnd).map_or(PREVIEW.0, |(w, h)| card_width_for(w, h))
}
fn card_widths(list: &[&Win]) -> Vec<f32> {
    if list.is_empty() {
        return vec![PREVIEW.0];
    }
    list.iter().map(|w| card_width(w.hwnd)).collect()
}

/// How many windows of an app stand next to each other: not so many that they cover the icon at an upright bar.
fn abreast(st: &State, ctx: Ctx) -> usize {
    if st.edge_on(ctx.monitor).upright() {
        (((ctx.w - crate::layout::strip(st) - 36.0) / 236.0) as usize).clamp(1, 4)
    } else {
        4
    }
}

pub fn size(st: &State, ctx: Ctx, w: &What) -> (f32, f32) {
    let max = ctx.h - 90.0;
    match w {
        What::Weather => (400.0, WEATHER + forecast(st, max) as f32 * FORECAST),
        What::Windows(id) => {
            let list = st.windows_on(id, ctx.monitor);
            let snaps = st.snaps_on(id, ctx.monitor).len();
            let most = abreast(st, ctx);
            let total = (list.len() + snaps).max(1);
            let rows = total.div_ceil(most);
            let keys = if preview_player(st, id).is_some() { TRANSPORT } else { 0.0 };
            let widths = card_widths(&list);
            let mut width = 0.0f32;
            for row in 0..rows {
                let from = row * most;
                let list_in_row = widths.iter().skip(from).take(most.min(list.len().saturating_sub(from))).count();
                let snaps_in_row = (most.min(total - from)).saturating_sub(list_in_row);
                let sum: f32 = widths.iter().skip(from).take(list_in_row).sum::<f32>() + snaps_in_row as f32 * PREVIEW.0;
                let count = list_in_row + snaps_in_row;
                width = width.max(sum + CARD_GAP * count.saturating_sub(1) as f32);
            }
            (width + 2.0 * MARGIN, (rows as f32 * 176.0 + 20.0 + keys).min(max))
        }
        What::Widget(i) => match i {
            Island::System => {
                if st.space.is_some() {
                    (350.0, (PAD * 2.0 + 34.0 + 150.0 + 8.0 + 7.0 * 38.0 + 40.0).min(max))
                } else {
                    (396.0, (PAD * 2.0 + 30.0 + 78.0 + 12.0 + 286.0).min(max))
                }
            }
            Island::Memory | Island::Cpu => (340.0, (PAD * 2.0 + 30.0 + 92.0 + 34.0 + TOP as f32 * PROGRAM).min(max)),
            Island::Gpu => (340.0, (PAD * 2.0 + 30.0 + 92.0 + CARD + st.stats.gpus.len().saturating_sub(1) as f32 * LINE + 34.0 + TOP as f32 * 38.0).min(max)),
            Island::Network => (340.0, PAD * 2.0 + 30.0 + 150.0 + 66.0 + SPEED_H),
            Island::Disk => {
                if st.space.is_some() {
                    (350.0, (PAD * 2.0 + 34.0 + 150.0 + 8.0 + 7.0 * 38.0 + 40.0).min(max))
                } else {
                    (330.0, PAD * 2.0 + 34.0 + st.stats.disks.len().max(1) as f32 * 84.0 + 40.0)
                }
            }
            Island::Ai => (404.0, (PAD * 2.0 + 34.0 + if plans(st).next().is_none() { 210.0 } else { plans_height(st) }).min(max)),
            Island::Github => (400.0, 260.0),
            Island::ScreenTime => (350.0, PAD * 2.0 + 40.0 + 60.0 + 118.0 + 8.0 + 6.0 * 38.0 + sites_height(st)),
            Island::Wallpaper => (440.0, 460.0f32.min(max)),
            Island::Notifications => {
                let rows = st.note_rows().len();
                let list = if rows == 0 { 180.0 } else { (rows as f32 * super::home::NOTE_ROW + 34.0).min(406.0) };
                (400.0, (PAD * 2.0 + 30.0 + list).min(max))
            }
            Island::Tray => super::quick::tray_size(st, ctx),
            Island::Apps => {
                let n = st.tasks_on(ctx.monitor).len().saturating_sub(ctx.apps).max(1);
                let cols = n.min(APPS_COLS);
                (cols as f32 * slot(st) + 2.0 * APPS_PAD, (n.div_ceil(APPS_COLS) as f32 * high(st) + 2.0 * APPS_PAD).min(max))
            }
            _ => (300.0, 200.0),
        },
        _ => (300.0, 200.0),
    }
}

fn title(ui: &mut Ui, a: &mut Rect, s: &str, right: &str) {
    let mut h = a.cut_top(24.0);
    a.cut_top(6.0);
    let w = ui.p.measure(right, 12.5, 400) + 4.0;
    ui.right(right, h.cut_right(w), 12.5, 400, ui.c.dim);
    ui.text(s, h, 15.0, 600, ui.c.text);
}

/// The same with a way to the Task Manager, for those who want to know more.
fn meter_title(ui: &mut Ui, a: &mut Rect, s: &str, right: &str) {
    ui.icon_button(rect(a.right() - 26.0, a.y - 3.0, 30.0, 30.0), g::SPEED, tr("Task Manager"), Act::Url(ardor_platform::util::system("taskmgr.exe")));
    let mut t = rect(a.x, a.y, a.w - 34.0, a.h);
    title(ui, &mut t, s, right);
    *a = rect(a.x, t.y, a.w, t.h);
}

pub fn draw(ui: &mut Ui, w: &What) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area().inset(PAD, PAD);
    let i = match w {
        What::Weather => return weather(ui, a),
        What::Windows(id) => return app_windows(ui, id),
        What::Carried(h) => {
            if let Some(w) = st.wins.iter().find(|w| w.hwnd == *h) {
                preview(ui, w, ui.p.area(), false, None);
            }
            return;
        }
        What::Widget(Island::Tray) => return super::quick::tray_panel(ui),
        What::Widget(i) => *i,
        _ => return,
    };
    match i {
        Island::System => {
            if let Some(space) = &st.space {
                space_panel(ui, a, space);
            } else {
                system_panel(ui, a);
            }
        }
        Island::Memory => {
            let s = &st.stats;
            meter_title(ui, &mut a, tr("Memory"), &format!("{} / {}", bytes(s.mem_used), bytes(s.mem_total)));
            big(ui, &mut a, part(s.mem_used, s.mem_total), tr("in use"));
            top(ui, a, By::Memory);
        }
        Island::Cpu => {
            let up = if st.stats.uptime > 0 { tr("Up for {}").replace("{}", &span(st.stats.uptime)) } else { String::new() };
            meter_title(ui, &mut a, tr("Processor"), &up);
            lately(ui, &mut a, st.stats.cpu, &st.cpu);
            top(ui, a, By::Cpu);
        }
        Island::Gpu => {
            meter_title(ui, &mut a, tr("Graphics card"), "");
            let Some(g) = st.card_on(ui.ctx.monitor) else {
                return ui.empty(a, g::INFO, tr("No graphics card found"), "");
            };
            lately(ui, &mut a, g.load, st.gpu.of(g.id));
            let r = a.cut_top(CARD);
            card(ui, rect(r.x, r.y - 4.0, r.w, r.h - 4.0), g);
            for g in st.stats.gpus.iter().filter(|o| o.id != g.id) {
                let mut r = a.cut_top(LINE);
                ui.right(&percent(g.load), r.cut_right(48.0).offset(-14.0, 0.0), 12.0, 600, c.dim);
                ui.text(&g.name, r.inset(14.0, 0.0), 12.0, 400, c.dim);
            }
            top(ui, a, By::Gpu);
        }
        Island::Network => {
            let bar = &st.cfg.bar;
            let name = if bar.adapter.is_empty() { &st.net.name } else { &st.stats.adapter };
            meter_title(ui, &mut a, tr("Network"), if name.is_empty() { tr("Not connected") } else { name });
            let r = a.cut_top(138.0);
            a.cut_top(12.0);
            ui.card(r);
            let peak = st.traffic.iter().flat_map(|t| [t.0, t.1]).fold(64.0 * 1024.0, f32::max);
            for (k, col) in [(0, c.accent), (1, c.good)] {
                let mut h = [0.0; 60];
                for (slot, t) in h.iter_mut().rev().zip(st.traffic.iter().rev()) {
                    *slot = if k == 0 { t.0 } else { t.1 } / peak;
                }
                ui.p.chart(r.inset(12.0, 16.0), &h, 2.0, col, k == 0);
            }
            ui.right(&speed(bar, peak as f64), rect(r.x, r.y + 5.0, r.w - 10.0, 14.0), 10.5, 400, c.faint);
            for (r, (l, v, col)) in a.columns(2, 10.0).into_iter().zip([(tr("Download"), st.stats.down, c.accent), (tr("Upload"), st.stats.up, c.good)]) {
                ui.card(r);
                ui.p.circle(r.x + 17.0, r.y + 21.0, 4.0, col);
                ui.text(l, rect(r.x + 28.0, r.y + 11.0, r.w - 34.0, 18.0), 12.0, 400, c.dim);
                ui.text(&speed(bar, v), rect(r.x + 14.0, r.y + 31.0, r.w - 20.0, 22.0), 15.0, 600, c.text);
            }
            a.cut_top(10.0);
            speed_test(ui, a.cut_top(SPEED_H - 10.0));
        }
        Island::Disk => {
            if let Some(space) = &st.space {
                space_panel(ui, a, space);
            } else {
                let read: f64 = st.stats.disks.iter().map(|d| d.read).sum();
                let write: f64 = st.stats.disks.iter().map(|d| d.write).sum();
                meter_title(ui, &mut a, tr("Disks"), &format!("↓ {}   ↑ {}", speed(&st.cfg.bar, read), speed(&st.cfg.bar, write)));
                a.cut_top(4.0);
                for d in &st.stats.disks {
                    let r = a.cut_top(84.0).inset(0.0, 4.0);
                    ui.card(r);
                    let mut q = r.inset(14.0, 11.0);
                    let name = d.name();
                    let pie_r = rect(q.right() - 34.0, r.cy() - 17.0, 34.0, 34.0);
                    let mut t = q.cut_top(20.0);
                    t.cut_right(38.0);
                    ui.right(&format!("{} · {}", tr("{} active").replace("{}", &percent(d.busy)), tr("{} free").replace("{}", &bytes(d.free))), t.cut_right(170.0), 12.0, 400, c.dim);
                    ui.text(&name, t, 13.0, 600, c.text);
                    let mut row = q.cut_top(18.0);
                    row.cut_right(38.0);
                    if d.remote {
                        let tag = tr("Network");
                        let tw = ui.p.measure(tag, 11.0, 600) + 4.0;
                        ui.text(tag, row.cut_left(tw), 11.0, 600, c.accent);
                    }
                    ui.right(&format!("↓ {}   ↑ {}", speed(&st.cfg.bar, d.read), speed(&st.cfg.bar, d.write)), row.cut_right(row.w), 11.5, 400, c.dim);
                    let b = rect(q.x, q.bottom() - 10.0, q.w - 38.0, 7.0);
                    level(ui, b, 1.0 - part(d.free, d.total));
                    ui.spot(r, &name, 16.0, Act::Url(format!("{}:\\", d.letter)));
                    // The pie beside the disk opens what takes up its space. Nothing is read until it is clicked.
                    let used = if d.total > 0 { 1.0 - part(d.free, d.total) } else { 0.0 };
                    ui.p.arc(pie_r.cx(), pie_r.cy(), 13.0, 5.0, 0.0, 1.0, c.track);
                    if used > 0.0 {
                        ui.p.arc(pie_r.cx(), pie_r.cy(), 13.0, 5.0, 0.0, used, c.accent);
                    }
                    let s = ui.spot(pie_r, tr("What takes up space"), 9.0, Act::DiskScan(d.letter));
                    s.tip = Some(tr("What takes up space").into());
                    s.glow = Some(17.0);
                }
                a.cut_top(6.0);
                ui.button(a.cut_top(34.0), None, tr("Free up space"), Kind::Normal, Act::FreeSpace);
            }
        }
        Island::Ai => limits(ui, a),
        Island::Github => github(ui, a),
        Island::ScreenTime => screen(ui, a),
        Island::Wallpaper => {
            title(ui, &mut a, tr("Wallpaper"), "");
            a.cut_top(4.0);
            let foot = a.cut_bottom(34.0);
            a.cut_bottom(10.0);
            ui.button(foot, None, tr("Personalisation"), Kind::Normal, Act::Url("ms-settings:personalization-background".into()));
            ui.out.body = Some((a, st.wallpapers.len().div_ceil(3) as f32 * 88.0));
        }
        Island::Notifications => {
            let n = st.unread();
            let right = if n > 0 { n.to_string() } else { String::new() };
            title(ui, &mut a, tr("Notifications"), &right);
            super::home::draw_notes_list(ui, a);
        }
        Island::Apps => {
            let n = st.tasks_on(ui.ctx.monitor).len().saturating_sub(ui.ctx.apps);
            ui.out.body = Some((ui.p.area().inset(APPS_PAD, APPS_PAD), n.div_ceil(APPS_COLS) as f32 * high(st)));
        }
        _ => {}
    }
}

/// The on-demand speed test: a button that starts it, progress while it runs, and the last result kept in memory.
fn speed_test(ui: &mut Ui, r: Rect) {
    let (st, c) = (ui.st, ui.c);
    ui.card(r);
    let mut q = r.inset(12.0, 9.0);
    if let Some(run) = &st.speed_run {
        let mut top = q.cut_top(28.0);
        let cancel = top.cut_right(70.0);
        ui.button(cancel, None, tr("Cancel"), Kind::Normal, Act::SpeedCancel);
        top.cut_right(8.0);
        let stage = match run.stage {
            ardor_platform::speed::Stage::Ping => tr("Ping"),
            ardor_platform::speed::Stage::Down => tr("Download"),
            ardor_platform::speed::Stage::Up => tr("Upload"),
        };
        ui.text(&format!("{} · {} {}", tr("Testing connection…"), stage, percent(run.progress)), top, 12.5, 600, c.text);
        let bar = rect(q.x, q.cy() - 2.0, q.w, 4.0);
        ui.p.fill(bar, 2.0, c.track);
        ui.p.fill(rect(bar.x, bar.y, (bar.w * run.progress.clamp(0.0, 1.0)).max(3.0), 4.0), 2.0, c.accent);
        return;
    }
    let label = if st.speed.is_some() { tr("Test again") } else { tr("Test connection speed") };
    ui.button(q.cut_top(30.0), Some(g::SPEED), label, Kind::Normal, Act::SpeedTest);
    q.cut_top(6.0);
    if let Some(rep) = &st.speed {
        for (cell, (l, v)) in q.cut_top(28.0).columns(3, 8.0).into_iter().zip([
            (tr("Ping"), format!("{:.0} ms", rep.ping_ms)),
            (tr("Download"), format!("{:.1} Mbps", rep.down_mbps)),
            (tr("Upload"), format!("{:.1} Mbps", rep.up_mbps)),
        ]) {
            ui.text(l, rect(cell.x, cell.y, cell.w, 12.0), 10.5, 400, c.dim);
            ui.text(&v, rect(cell.x, cell.y + 12.0, cell.w, 16.0), 12.5, 600, c.text);
        }
        ui.text(tr("Measured with Cloudflare, up to 30 MB"), rect(q.x, q.y, q.w, 14.0), 10.0, 400, c.faint);
    } else if let Some(e) = &st.speed_error {
        ui.text(e, rect(q.x, q.y + 2.0, q.w, 18.0), 12.0, 400, c.warn);
    } else {
        ui.text(tr("Measured with Cloudflare, up to 30 MB"), rect(q.x, q.y + 2.0, q.w, 16.0), 10.5, 400, c.faint);
    }
}

fn system_panel(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let s = &st.stats;
    let tab = st.system_tab.min(2);
    let up = if s.uptime > 0 { tr("Up for {}").replace("{}", &span(s.uptime)) } else { String::new() };
    meter_title(ui, &mut a, tr("System monitor"), &up);
    a.cut_top(2.0);

    let cols = a.cut_top(76.0).columns(3, 8.0);
    a.cut_top(12.0);
    let d = super::bar::disk(st).unwrap_or_default();
    let mem_v = part(s.mem_used, s.mem_total);
    let disk_v = if d.total > 0 { 1.0 - part(d.free, d.total) } else { 0.0 };

    for (idx, (r, title_s, val_s, sub_s, v)) in [
        (cols[0], tr("Processor"), percent(s.cpu), tr("CPU").to_string(), s.cpu),
        (cols[1], tr("Memory"), percent(mem_v), format!("{} / {}", bytes(s.mem_used), bytes(s.mem_total)), mem_v),
        (cols[2], tr("Disks"), bytes(d.free), tr("{} active").replace("{}", &percent(d.busy)), disk_v),
    ]
    .into_iter()
    .enumerate()
    {
        let active = tab as usize == idx;
        ui.p.fill(r, 14.0, if active { c.accent.alpha(if c.dark { 0.17 } else { 0.11 }) } else { c.card });
        ui.p.stroke(r, 14.0, if active { 1.2 } else { 0.8 }, if active { c.accent.alpha(0.55) } else { c.line });
        let q = r.inset(11.0, 9.0);
        let col = if v > 0.8 {
            load_color(&c, v)
        } else if active {
            c.accent
        } else {
            c.text
        };
        ui.text(title_s, rect(q.x, q.y, q.w - 18.0, 14.0), 11.0, 600, if active { c.accent } else { c.dim });
        ui.p.ring(q.right() - 8.0, q.y + 7.0, 6.5, 1.8, v, load_color(&c, v), c.track);
        ui.text(&val_s, rect(q.x, q.y + 19.0, q.w, 22.0), 16.5, 700, col);
        ui.text(&sub_s, rect(q.x, q.bottom() - 14.0, q.w, 13.0), 10.5, 400, c.dim);
        ui.spot(r, title_s, 14.0, Act::SystemTab(idx as u8));
    }

    match tab {
        0 => {
            lately(ui, &mut a, s.cpu, &st.cpu);
            top(ui, a, By::Cpu);
        }
        1 => {
            big(ui, &mut a, mem_v, &format!("{} / {}", bytes(s.mem_used), bytes(s.mem_total)));
            top(ui, a, By::Memory);
        }
        _ => {
            let mut list = a;
            let foot = list.cut_bottom(34.0);
            list.cut_bottom(6.0);
            for d in &s.disks {
                if list.h < 68.0 {
                    break;
                }
                let r = list.cut_top(68.0).inset(0.0, 3.0);
                ui.card(r);
                let mut q = r.inset(13.0, 10.0);
                let name = d.name();
                let pie_r = rect(q.right() - 34.0, r.cy() - 17.0, 34.0, 34.0);
                let mut t = q.cut_top(19.0);
                t.cut_right(38.0);
                ui.right(&format!("{} · {}", tr("{} active").replace("{}", &percent(d.busy)), tr("{} free").replace("{}", &bytes(d.free))), t.cut_right(190.0), 11.5, 400, c.dim);
                ui.text(&name, t, 13.0, 600, c.text);
                let b = rect(q.x, q.bottom() - 9.0, q.w - 38.0, 6.5);
                level(ui, b, 1.0 - part(d.free, d.total));
                ui.spot(r, &name, 14.0, Act::Url(format!("{}:\\", d.letter)));
                // The pie beside the disk opens what takes up its space.
                let used = if d.total > 0 { 1.0 - part(d.free, d.total) } else { 0.0 };
                ui.p.arc(pie_r.cx(), pie_r.cy(), 13.0, 5.0, 0.0, 1.0, c.track);
                if used > 0.0 {
                    ui.p.arc(pie_r.cx(), pie_r.cy(), 13.0, 5.0, 0.0, used, c.accent);
                }
                let s = ui.spot(pie_r, tr("What takes up space"), 9.0, Act::DiskScan(d.letter));
                s.tip = Some(tr("What takes up space").into());
                s.glow = Some(17.0);
            }
            ui.button(foot, None, tr("Free up space"), Kind::Normal, Act::FreeSpace);
        }
    }
}

/// The apps there was no room for on the bar.
fn more_apps(ui: &mut Ui) {
    let (st, c) = (ui.st, ui.c);
    let mut tasks = st.tasks_on(ui.ctx.monitor);
    let first = st.app_start(ui.ctx, tasks.len()).round() as usize;
    tasks.drain(first..first + ui.ctx.apps.min(tasks.len()));
    let icon = st.cfg.bar.icon();
    let mut a = ui.p.area();
    for row in tasks.chunks(APPS_COLS) {
        let mut line = a.cut_top(high(st));
        for t in row {
            let r = line.cut_left(slot(st));
            let AppButton { name, act, menu, .. } = button(st, t);
            let s = ui.spot(r.center(38.0, 34.0), &name, 11.0, act);
            s.alt = menu;
            s.tip = Some(name.clone());
            let on = t.windows.contains(&st.active);
            let alert = st.alert(t);
            if alert {
                ui.p.fill(r.center(34.0, 34.0), 10.0, c.warn.alpha(0.22));
            }
            let icon = rect(r.cx() - icon / 2.0, r.cy() - icon / 2.0 - 1.0, icon, icon);
            if ardor_core::folders::of_key(&t.id).is_some() {
                draw_sprite(ui.p, &c, &super::bar::picture(st, t, &name), icon);
            } else {
                match st.app_icon(&t.id).filter(|_| t.windows.len() > 1) {
                    Some(b) => draw_sprite(ui.p, &c, &Drawn::Stack(b), icon),
                    None => ui.picture(&IconRef::App(t.id.clone()), icon),
                }
            }
            if let Some(b) = st.badge(t) {
                b.draw(ui.p, b.place(icon));
            }
            if !t.windows.is_empty() {
                let w = if on {
                    16.0
                } else if t.windows.len() > 1 {
                    9.0
                } else {
                    4.0
                };
                let col = if alert {
                    c.warn
                } else if on {
                    c.accent
                } else {
                    c.faint
                };
                ui.p.fill(rect(r.cx() - w / 2.0, r.bottom() - 6.0, w, 3.4), 1.7, col);
            }
        }
    }
}

/// An app that is not on the bar itself, with its name.
pub fn app_tile<'a>(ui: &'a mut Ui, r: Rect, t: &ardor_core::tasks::Task, name: &str, act: Act, menu: Act) -> &'a mut Spot {
    let (st, c, r) = (ui.st, ui.c, r.inset(2.0, 2.0));
    let icon = rect(r.cx() - 18.0, r.y + 12.0, 36.0, 36.0);
    draw_sprite(ui.p, &c, &super::bar::picture(st, t, name), icon);
    if let Some(b) = st.badge(t) {
        b.draw(ui.p, b.place(icon));
    }
    ui.center(name, rect(r.x + 4.0, r.bottom() - 26.0, r.w - 8.0, 18.0), 11.5, 400, c.text);
    if !t.windows.is_empty() {
        let col = if st.alert(t) { c.warn } else { c.accent };
        ui.p.fill(rect(r.cx() - 3.0, r.y + 51.0, 6.0, 3.0), 1.5, col);
    }
    let s = ui.spot(r, name, 14.0, act);
    s.alt = menu;
    s
}

/// The place of the graphics card that is shown.
const CARD: f32 = 84.0;
fn card(ui: &mut Ui, r: Rect, g: &Gpu) {
    let c = ui.c;
    ui.card(r);
    let mut q = r.inset(14.0, 10.0);
    let mut t = q.cut_top(20.0);
    if let Some(v) = g.celsius {
        ui.right(&temperature(ui.st, v), t.cut_right(60.0), 13.0, 600, c.text);
    }
    ui.text(&g.name, t, 13.0, 600, c.text);
    t = q.cut_top(20.0);
    ui.right(&format!("{} / {}", bytes(g.used), bytes(g.total)), t.cut_right(150.0), 12.0, 400, c.dim);
    ui.text(tr("Video memory"), t, 12.0, 400, c.dim);
    level(ui, rect(q.x, q.y + 5.0, q.w, 7.0), part(g.used, g.total));
}
fn level(ui: &Ui, r: Rect, v: f32) {
    ui.p.fill(r, r.h / 2.0, ui.c.track);
    ui.p.fill(rect(r.x, r.y, (r.w * v.min(1.0)).max(r.h), r.h), r.h / 2.0, load_color(&ui.c, v));
}
/// A load now, and how it was in the last minute.
fn lately(ui: &mut Ui, a: &mut Rect, load: f32, loads: &std::collections::VecDeque<f32>) {
    let mut r = a.cut_top(80.0);
    a.cut_top(12.0);
    ui.card(r);
    r = r.inset(14.0, 12.0);
    ui.text(&percent(load), r.cut_left(86.0), 26.0, 600, ui.c.text);
    curve(ui, r, loads, 60, 2.0);
}
fn big(ui: &mut Ui, a: &mut Rect, v: f32, what: &str) {
    let c = ui.c;
    let r = a.cut_top(80.0);
    a.cut_top(12.0);
    ui.card(r);
    let mut q = r.inset(16.0, 0.0);
    let ring = q.cut_left(56.0);
    ui.p.ring(ring.cx(), ring.cy(), 24.0, 6.0, v, load_color(&c, v), c.track);
    q.cut_left(16.0);
    ui.text(&percent(v), rect(q.x, q.cy() - 25.0, q.w, 32.0), 26.0, 600, c.text);
    ui.text(what, rect(q.x, q.cy() + 7.0, q.w, 18.0), 12.5, 400, c.dim);
}

/// Small loads with a digit after the point, or everything would be 0%.
fn share(v: f32) -> String {
    let p = v * 100.0;
    ardor_core::i18n::percent(if p < 9.95 { tenths(p as f64) } else { format!("{p:.0}") })
}
fn top(ui: &mut Ui, mut a: Rect, by: By) {
    let (st, c) = (ui.st, ui.c);
    let head = match by {
        By::Memory => tr("Takes the most memory"),
        By::Cpu => tr("Works the hardest"),
        By::Gpu => tr("Uses it the most"),
    };
    ui.text(head, a.cut_top(28.0), 12.5, 600, c.dim);
    a.cut_top(6.0);
    ui.out.body = Some((a.inset(-8.0, 0.0), PROGRAM * st.top.len() as f32));
}

fn top_body(ui: &mut Ui, by: By) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    for p in &st.top {
        let all = a.cut_top(PROGRAM);
        let mut r = rect(all.x + 8.0, all.y, (all.w - 16.0).max(0.0), all.h);
        let name = st.app_name(&p.exe);
        let says = match by {
            By::Memory => bytes(p.memory),
            By::Cpu => share(p.cpu),
            By::Gpu => share(p.gpu),
        };
        if let Some(act) = super::menu::program(p) {
            let s = ui.spot(all, &name, 11.0, act.clone());
            // The right click asks to end it, with the question first; where that may not be, the same menu as the left click.
            s.alt = if may_end(p) { Act::Open(What::Menu(Menu::End(p.clone()))) } else { act };
            s.detail = says.clone();
        }
        // Keep the menu and keyboard target, but request icons only where they are visible.
        if !ui.p.sees(all) {
            continue;
        }
        ui.picture(&IconRef::App(p.exe.clone()), r.cut_left(26.0).center(24.0, 24.0));
        r.cut_left(10.0);
        ui.right(&says, r.cut_right(74.0), 12.5, 600, c.text);
        ui.text(&name, r, 13.0, 400, c.text);
    }
}

/// All but the days, and one of them.
const WEATHER: f32 = PAD * 2.0 + 64.0 + 8.0 + 46.0 + 10.0 + 92.0 + 10.0;
const FORECAST: f32 = 27.0;
fn forecast(st: &State, max: f32) -> usize {
    st.weather.as_ref().map_or(0, |w| w.days.len()).min(((max - WEATHER) / FORECAST) as usize)
}

fn weather(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let Some(w) = &st.weather else { return };
    let town = st.cfg.weather.town.as_ref().map_or("", |t| t.name.as_str());
    let mut h = a.cut_top(64.0);
    ui.p.text(sky_glyph(w.sky, w.day), h.cut_left(60.0), Ui::style(42.0, 400, c.text, ardor_compose::Align::Left));
    h.cut_left(8.0);
    ui.text(&degrees(st, w.temp), h.cut_left(84.0), 38.0, 600, c.text);
    ui.right(town, rect(h.x, h.y + 10.0, h.w, 22.0), 15.0, 600, c.text);
    ui.right(sky_name(w.sky), rect(h.x, h.y + 32.0, h.w, 18.0), 12.5, 400, c.dim);
    a.cut_top(8.0);
    let fahrenheit = st.cfg.weather.units == Units::Fahrenheit;
    // With Fahrenheit the wind goes by miles, as the temperature does.
    let (wind, wind_unit) = if fahrenheit { (w.wind * 0.621371, tr("mph")) } else { (w.wind, tr("km/h")) };
    let mut facts = vec![
        (tr("Feels like"), degrees(st, w.feels), c.dim),
        (tr("Wind"), format!("{:.0} {wind_unit}", wind.round()), c.dim),
        (tr("Humidity"), ardor_core::i18n::percent(w.humidity.round()), c.dim),
        (tr("UV index"), w.days.first().and_then(|d| d.uv).map_or("–".into(), |v| format!("{v:.0}")), c.dim),
    ];
    facts.extend(w.sun().map(|(rises, at)| (if rises { tr("Sunrise") } else { tr("Sunset") }, st.clock(at), c.dim)));
    if let Some(v) = w.air.map(|v| v[fahrenheit as usize]) {
        let (word, col) = [(tr("good"), c.dim), (tr("moderate"), c.dim), (tr("poor"), c.warn), (tr("very poor"), c.warn)][air_level(v, fahrenheit)];
        facts.push((tr("Air"), format!("{v:.0} {word}"), col));
    }
    // The longest of each column decides how wide it is.
    let wide = |ui: &Ui, n: usize| facts.iter().skip(n).step_by(3).map(|(l, v, _)| ui.p.measure(l, 12.0, 400) + 5.0 + ui.p.measure(v, 12.0, 600)).fold(0.0, f32::max).ceil() + 1.0;
    let cols = [0, 1, 2].map(|n| wide(ui, n));
    let gap = ((a.w - cols.iter().sum::<f32>()) / 2.0).clamp(6.0, 40.0);
    for row in facts.chunks(3) {
        let mut line = a.cut_top(23.0);
        for ((l, v, col), w) in row.iter().zip(cols) {
            let mut r = line.cut_left(w);
            line.cut_left(gap);
            let lw = ui.p.measure(l, 12.0, 400) + 5.0;
            ui.text(l, r.cut_left(lw), 12.0, 400, c.faint);
            ui.text(v, r, 12.0, 600, *col);
        }
    }
    a.cut_top(10.0);
    let hours = a.cut_top(92.0);
    ui.card(hours);
    // `10:00 p. m.` is wider than a column.
    let size = 10.8 * ((hours.w - 16.0) / 7.0 / (ui.p.measure(&st.clock(22 * 60), 10.8, 400) + 5.0)).min(1.0);
    let chance = |rain: f32| if rain >= 10.0 { ardor_core::i18n::percent(rain.round()) } else { String::new() };
    for (r, h) in hours.inset(8.0, 8.0).columns(7, 0.0).into_iter().zip(w.hours(st.forecast)) {
        ui.center(&st.clock(h.hour as i64 * 60), rect(r.x, r.y, r.w, 16.0), size, 400, c.faint);
        ui.p.text(sky_glyph(h.sky, h.light), rect(r.x, r.y + 18.0, r.w, 24.0), Ui::style(17.0, 400, c.text, ardor_compose::Align::Center));
        ui.center(&degrees(st, h.temp), rect(r.x, r.y + 43.0, r.w, 18.0), 13.0, 600, c.text);
        ui.center(&chance(h.rain), rect(r.x, r.y + 61.0, r.w, 14.0), 10.5, 400, c.accent);
    }
    a.cut_top(10.0);
    let shown = &w.days[..((a.h / FORECAST + 0.5) as usize).min(w.days.len())];
    let (lo, hi) = shown.iter().fold((f32::MAX, f32::MIN), |m, d| (m.0.min(d.low), m.1.max(d.high)));
    for (n, d) in shown.iter().enumerate() {
        let mut r = a.cut_top(FORECAST);
        let name = if n == 0 { tr("Today").to_string() } else { capital(weekday(d.date.weekday())) };
        let row = rect(r.x - 8.0, r.y + 1.0, r.w + 16.0, r.h - 2.0);
        if n == st.forecast {
            ui.plate(row, 9.0, c.card);
        }
        ui.spot(row, &name, 9.0, Act::Forecast(n)).role = Role::Radio(n == st.forecast);
        ui.text(&name, r.cut_left(106.0), 13.0, 400, c.text);
        ui.p.text(sky_glyph(d.sky, true), r.cut_left(28.0), Ui::style(15.0, 400, c.text, ardor_compose::Align::Center));
        ui.right(&chance(d.rain), r.cut_left(36.0), 11.5, 400, c.accent);
        ui.right(&degrees(st, d.low), r.cut_left(36.0), 12.5, 400, c.dim);
        ui.right(&degrees(st, d.high), r.cut_right(36.0), 12.5, 600, c.text);
        let b = rect(r.x + 10.0, r.cy() - 2.5, r.w - 14.0, 5.0);
        let k = (hi - lo).max(1.0);
        ui.p.fill(b, 2.5, c.track);
        ui.p.fill_gradient(rect(b.x + b.w * (d.low - lo) / k, b.y, (b.w * (d.high - d.low) / k).max(5.0), 5.0), 2.5, &[(0.0, c.accent), (1.0, c.warn)], true);
    }
}
pub fn sky_name(s: ardor_core::feeds::Sky) -> &'static str {
    use ardor_core::feeds::Sky::*;
    match s {
        Clear => tr("Clear"),
        Partly => tr("Partly cloudy"),
        Cloudy => tr("Cloudy"),
        Fog => tr("Fog"),
        Rain => tr("Rain"),
        Snow => tr("Snow"),
        Storm => tr("Storm"),
    }
}

/// What a limit is on, in words.
pub fn window_name(w: &Window) -> String {
    match w.length / DAY {
        _ if !w.label.is_empty() => &w.label,
        _ if w.length == 0 => tr("Limit"),
        0 | 1 => tr("Session"),
        2..=10 => tr("Week"),
        _ => tr("Month"),
    }
    .to_string()
}
/// The accounts of the panel.
fn plans(st: &State) -> impl Iterator<Item = &Plan> {
    st.accounts.iter().zip(seats(&st.cfg.ai, &st.accounts)).filter(|x| x.1 != Showing::Hidden).map(|x| x.0)
}
const GAP: f32 = 10.0;
const HEAD: f32 = 30.0;
const LIMIT: f32 = 44.0;
const LINE: f32 = 20.0;
/// Two limits side by side.
const PAIR: f32 = 32.0;
/// The worst that is about to happen to an account.
fn trouble(p: &Plan, now: i64) -> Option<String> {
    let soon = p.windows.iter().map(|w| w.current(now)).filter(|w| w.used < 99.5).filter_map(|w| Some((w.runs_out(now)?, w)));
    soon.min_by_key(|s| s.0).map(|(s, w)| pair(window_name(&w), tr("at this pace runs out in {}").replace("{}", &span(s))))
}
fn plan_height(p: &Plan, now: i64) -> f32 {
    let lines = trouble(p, now).is_some() as u8 + (p.spare > 0) as u8 + p.balance.is_some() as u8;
    26.0 + HEAD + p.windows.len() as f32 * LIMIT + lines as f32 * LINE
}
/// The accounts of the panel by service.
fn groups(st: &State) -> Vec<Vec<&Plan>> {
    let mut all: Vec<Vec<&Plan>> = vec![];
    for p in plans(st) {
        match all.iter_mut().find(|g| g[0].maker == p.maker) {
            Some(g) => g.push(p),
            None => all.push(vec![p]),
        }
    }
    all
}
/// An account that is alone and called like its service needs no line for its name.
fn named(group: &[&Plan]) -> bool {
    group.len() > 1 || group[0].name != group[0].maker
}
const NEXT: f32 = 8.0;
fn group_height(group: &[&Plan]) -> f32 {
    let line = if named(group) { LINE } else { 0.0 };
    26.0 + HEAD + group.iter().map(|p| line + p.windows.len().div_ceil(2) as f32 * PAIR + NEXT).sum::<f32>() - NEXT
}
fn plans_height(st: &State) -> f32 {
    // The scroll extent and the space reserved by size() must agree. A gap
    // belongs between cards, never after the last one.
    let now = utc(st);
    let all: Vec<f32> = if st.cfg.ai.grouped { groups(st).iter().map(|g| group_height(g)).collect() } else { plans(st).map(|p| plan_height(p, now)).collect() };
    all.iter().sum::<f32>() + GAP * all.len().saturating_sub(1) as f32
}

fn limits(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let gear = rect(a.right() - 26.0, a.y - 3.0, 30.0, 30.0);
    let refresh = rect(gear.x - 30.0, gear.y, 30.0, 30.0);
    let what = if st.cfg.ai.count == Count::Left { tr("what is left") } else { tr("what is used") };
    let w = ui.p.measure(tr("AI limits"), 15.0, 600) + 9.0;
    ui.text(what, rect(a.x + w, a.y + 1.0, a.w - w - 66.0, 24.0), 12.5, 400, ui.c.faint);
    if st.limits_busy {
        let s = tr("Refreshing…");
        let tw = ui.p.measure(s, 11.5, 400) + 4.0;
        ui.right(s, rect(refresh.x - tw - 2.0, a.y + 2.0, tw, 20.0), 11.5, 400, ui.c.faint);
    }
    title(ui, &mut a, tr("AI limits"), "");
    ui.icon_button(gear, g::SETTINGS, tr("Settings"), Act::Open(What::Settings(Page::Ai)));
    let label = if st.limits_busy { tr("Refreshing…") } else { tr("Refresh") };
    ui.icon_button(refresh, g::REFRESH, label, Act::RefreshLimits);
    a.cut_top(4.0);
    if plans(st).next().is_none() {
        let foot = a.cut_bottom(36.0);
        ui.empty(a, g::BOLT, tr("No numbers yet"), tr("Choose where they should come from"));
        ui.button(foot, None, tr("Choose sources"), Kind::Normal, Act::Open(What::Settings(Page::Ai)));
        return;
    }
    ui.out.body = Some((a, plans_height(st)));
}
/// The card of a service, with its icon. What is left of its first line, and what is below.
fn service(ui: &mut Ui, r: Rect, maker: &str) -> (Rect, Rect) {
    let st = ui.st;
    ui.card(r);
    let mut q = r.inset(15.0, 13.0);
    let mut h = q.cut_top(HEAD).inset(0.0, 1.0);
    h.h = 22.0;
    // The program of that service lends its icon, if it is here.
    let app = st.apps.iter().find(|a| a.name.eq_ignore_ascii_case(maker)).or_else(|| st.apps.iter().find(|a| a.name.starts_with(maker)));
    let icon = h.cut_left(22.0);
    match app {
        Some(a) => ui.picture(&IconRef::App(a.id.clone()), icon),
        None if super::marks::known(maker).is_some() => super::marks::draw(ui.p, maker, icon.center(18.0, 18.0), ui.c.text),
        None => letter(ui.p, &ui.c, maker, icon),
    }
    h.cut_left(9.0);
    (h, q)
}
fn old(p: &Plan, now: i64) -> Option<String> {
    (now - p.seen > 1800).then(|| tr("Last seen {} ago").replace("{}", &span(now - p.seen)))
}
/// How full a limit is, and where an even pace would be by now.
fn limit_bar(ui: &Ui, bar: Rect, w: &Window) {
    let (c, v, ai) = (&ui.c, w.used / 100.0, &ui.st.cfg.ai);
    let (shown, round) = (ai.shown(v), bar.h / 2.0);
    ui.p.fill(bar, round, load_track(c, v));
    if shown > 0.0 {
        ui.p.fill(rect(bar.x, bar.y, (bar.w * shown.min(1.0)).max(bar.h), bar.h), round, load_color(c, v));
    }
    if let Some(g) = w.gone(utc(ui.st)) {
        let x = bar.x + bar.w * ai.shown(g);
        ui.p.fill(rect(x.clamp(bar.x + 1.0, bar.right() - 3.0), bar.y - 2.0, 2.0, bar.h + 4.0), 1.0, c.text.alpha(0.55));
    }
}
fn group(ui: &mut Ui, r: Rect, group: &[&Plan]) {
    let (st, c, now) = (ui.st, ui.c, utc(ui.st));
    let (mut head, mut q) = service(ui, r, &group[0].maker);
    let named = named(group);
    if !named {
        rest(ui, &mut head, group[0], 14.0);
    }
    ui.text(&group[0].maker, head, 14.0, 600, c.text);
    for p in group {
        if named {
            let mut l = q.cut_top(LINE);
            rest(ui, &mut l, p, 13.0);
            ui.text(&p.name, l, 13.0, 600, c.text);
        }
        for pair in p.windows.chunks(2) {
            for (w, r) in pair.iter().zip(q.cut_top(PAIR).columns(2, 14.0)) {
                let w = w.current(now);
                let v = w.used / 100.0;
                let mut t = rect(r.x, r.y, r.w, 20.0);
                // There is no room to say when it will be over, only that it will be too early.
                let col = if v > 0.8 { load_color(&c, v) } else { w.runs_out(now).map_or(c.text, |_| c.warn) };
                ui.right(&fine(st.cfg.ai.shown(v)), t.cut_right(46.0), 12.5, 600, col);
                let name = window_name(&w);
                let long = ui.p.measure(&name, 12.5, 400) + 6.0;
                ui.text(&name, t.cut_left(long), 12.5, 400, c.dim);
                // Of a limit on spending the sum says more than the time.
                let more = w.money(st.cfg.ai.shown(v)).map(|m| m.text()).or_else(|| (w.resets_at > now).then(|| span(w.resets_at - now)));
                ui.text(&more.unwrap_or_default(), t, 12.0, 400, c.faint);
                limit_bar(ui, rect(r.x, r.y + 22.0, r.w, 5.0), &w);
            }
        }
        q.cut_top(NEXT);
    }
}
/// What there is to say about an account besides its limits, at the end of its line, as far as its name leaves room.
fn rest(ui: &Ui, line: &mut Rect, p: &Plan, size: f32) {
    let name = ui.p.measure(&p.name, size, 600) + 8.0;
    let c = &ui.c;
    let balance = p.balance.as_ref().map(|b| (b.text(), if b.amount > 0.0 { c.text } else { c.bad }));
    let spare = (p.spare > 0).then(|| (plural(p.spare as u64, "reset left to use", "resets left to use"), c.dim));
    for (t, col) in [balance, spare, old(p, utc(ui.st)).map(|t| (t, c.faint))].into_iter().flatten() {
        let w = ui.p.measure(&t, 12.0, 400) + 4.0;
        if line.w < name + w {
            break;
        }
        ui.right(&t, line.cut_right(w), 12.0, 400, col);
        line.cut_right(8.0);
    }
}
fn plan(ui: &mut Ui, r: Rect, p: &Plan) {
    let (st, c, now) = (ui.st, ui.c, utc(ui.st));
    let (mut h, mut q) = service(ui, r, &p.maker);
    if let Some(old) = old(p, now) {
        let w = ui.p.measure(&old, 11.5, 400) + 4.0;
        ui.right(&old, h.cut_right(w), 11.5, 400, c.faint);
    }
    let w = ui.p.measure(&p.name, 14.0, 600).min(h.w) + 7.0;
    ui.text(&p.name, h.cut_left(w), 14.0, 600, c.text);
    if p.name != p.maker {
        ui.text(&p.maker, h, 12.0, 400, c.faint);
    }
    for w in &p.windows {
        let mut l = q.cut_top(LIMIT);
        let w = w.current(now);
        let v = w.used / 100.0;
        let shown = st.cfg.ai.shown(v);
        let mut t = l.cut_top(20.0);
        ui.right(&fine(shown), t.cut_right(48.0), 13.0, 600, if v > 0.8 { load_color(&c, v) } else { c.text });
        let left = w.resets_at - now;
        let when = match left {
            _ if w.resets_at == 0 => String::new(),
            1.. => tr("resets in {}").replace("{}", &span(left)),
            _ => tr("just reset").into(),
        };
        let long = ui.p.measure(&when, 12.0, 400) + 6.0;
        ui.right(&when, t.cut_right(long), 12.0, 400, c.faint);
        let name = window_name(&w);
        let long = ui.p.measure(&name, 13.0, 400) + 8.0;
        ui.text(&name, t.cut_left(long), 13.0, 400, c.dim);
        if let Some(m) = w.money(shown) {
            ui.text(&words(&st.cfg.ai).replace("{}", &m.text()), t, 12.0, 400, c.faint);
        }
        limit_bar(ui, rect(l.x, l.y + 5.0, l.w, 7.0), &w);
    }
    if let Some(b) = &p.balance {
        let mut l = q.cut_top(LINE);
        let b = (b.text(), if b.amount > 0.0 { c.text } else { c.bad });
        let w = ui.p.measure(&b.0, 13.0, 600) + 4.0;
        ui.right(&b.0, l.cut_right(w), 13.0, 600, b.1);
        ui.text(tr("Balance"), l, 13.0, 400, c.dim);
    }
    if let Some(t) = trouble(p, now) {
        ui.text(&t, q.cut_top(LINE), 12.0, 400, c.warn);
    }
    if p.spare > 0 {
        ui.text(&plural(p.spare as u64, "reset left to use", "resets left to use"), q.cut_top(LINE), 12.0, 400, c.dim);
    }
}

fn github(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let user = &st.cfg.feeds.github;
    let profile = Act::Url(format!("https://github.com/{user}"));
    if !user.is_empty() {
        // Also the way to see whether the name is right, as long as there is nothing else.
        let w = ui.p.measure(user, 12.5, 400) + 16.0;
        ui.spot(rect(a.right() + 8.0 - w, a.y, w, 24.0), tr("Open profile"), 8.0, profile.clone());
    }
    title(ui, &mut a, "GitHub", user);
    if user.is_empty() || st.github.is_empty() {
        ui.empty(rect(a.x, a.y, a.w, a.h - 46.0), g::CODE, if user.is_empty() { tr("Whose contributions?") } else { tr("Nothing to show yet") }, tr("Enter a user name in settings"));
        ui.button(a.cut_bottom(36.0), None, tr("Open settings"), Kind::Normal, Act::Open(What::Settings(Page::Islands)));
        return;
    }
    let today = st.today();
    let sum = |n: i64| st.github.iter().filter(|d| d.0 > today.add(-n) && d.0 <= today).map(|d| d.2 as u64).sum::<u64>();
    let row = a.cut_top(56.0).columns(4, 8.0);
    let days = |n| plural(n, "day", "days");
    for (r, (l, v)) in row.into_iter().zip([(tr("Today").into(), sum(1)), (days(7), sum(7)), (days(30), sum(30)), (tr("Streak").into(), streak(st, today))]) {
        ui.card(r);
        ui.text(&v.to_string(), rect(r.x + 11.0, r.y + 7.0, r.w - 14.0, 24.0), 18.0, 600, c.text);
        ui.text(&l, rect(r.x + 11.0, r.y + 31.0, r.w - 14.0, 16.0), 11.5, 400, c.dim);
    }
    a.cut_top(12.0);
    let weeks = 24;
    let first = today.week_start(st.first_day()).add(-(weeks - 1) * 7);
    let cell = (a.w + 3.0) / weeks as f32;
    for d in &st.github {
        let n = d.0.days() - first.days();
        if n >= 0 && d.0 <= today {
            ui.p.fill(rect(a.x + (n / 7) as f32 * cell, a.y + (n % 7) as f32 * cell, cell - 3.0, cell - 3.0), 3.4, level_color(&c, d.1));
        }
    }
    let area = rect(a.x, a.y, a.w, 7.0 * cell);
    ui.spot(area, tr("Open profile"), 6.0, profile).glow = None;
}
fn streak(st: &State, today: Date) -> u64 {
    let n = |d: Date| st.github.iter().find(|x| x.0 == d).map_or(0, |x| x.2);
    // Today does not break the streak until it is over.
    let start = if n(today) > 0 { 0 } else { 1 };
    (start..400i64).take_while(|i| n(today.add(-i)) > 0).count() as u64
}

/// What takes up the space of a disk: the pie, the largest folders and files, and where the scan is.
fn space_panel(ui: &mut Ui, mut a: Rect, space: &SpaceState) {
    let (c, st) = (ui.c, ui.st);
    let mut head = a.cut_top(30.0);
    ui.icon_button(head.cut_left(28.0).center(26.0, 26.0), g::BACK, tr("Back"), Act::SpaceBack);
    head.cut_left(8.0);
    if space.scanning {
        let label = tr("Cancel");
        let w = ui.p.measure(label, 12.5, 600) + 24.0;
        ui.button(head.cut_right(w).center(w, 26.0), None, label, Kind::Normal, Act::SpaceCancel);
        head.cut_right(8.0);
    }
    ui.text(&space.title, head, 14.0, 600, c.text);
    a.cut_top(6.0);
    if space.scanning {
        let r = a.cut_top(150.0);
        ui.card(r);
        ui.p.ring(r.cx(), r.cy() - 8.0, 26.0, 4.0, 0.35, c.accent, c.track);
        ui.center(tr("Scanning…"), rect(r.x, r.cy() + 26.0, r.w, 18.0), 12.5, 600, c.text);
        if space.scanned > 0 {
            ui.center(&bytes(space.scanned), rect(r.x, r.cy() + 44.0, r.w, 16.0), 11.5, 400, c.dim);
        }
        ui.out.body = Some((a, 0.0));
        return;
    }
    let Some(summary) = &space.summary else {
        ui.empty(a, g::DISK, space.error.as_deref().unwrap_or(tr("Nothing to show")), "");
        return;
    };
    let pie = rect(a.x + (a.w - 130.0) / 2.0, a.y, 130.0, 130.0);
    let colors = [c.accent, c.good, c.warn, c.bad, c.dim, c.faint, c.accent.alpha(0.45)];
    ui.p.arc(pie.cx(), pie.cy(), 52.0, 18.0, 0.0, 1.0, c.track);
    let sum = summary.entries.iter().map(|e| e.size).sum::<u64>().max(1);
    let mut from = 0.0f32;
    for (i, e) in summary.entries.iter().enumerate() {
        let to = (from + e.size as f32 / sum as f32).min(1.0);
        if to > from {
            ui.p.arc(pie.cx(), pie.cy(), 52.0, 18.0, from, to, colors[i % colors.len()]);
        }
        from = to;
    }
    ui.center(&bytes(summary.total), rect(pie.x, pie.cy() - 12.0, pie.w, 24.0), 15.0, 600, c.text);
    ui.center(tr("Scanned"), rect(pie.x, pie.cy() + 10.0, pie.w, 16.0), 10.5, 400, c.dim);
    a.cut_top(138.0);
    if summary.entries.is_empty() {
        ui.text(tr("Nothing larger than 1 MB"), a.cut_top(34.0), 12.5, 400, c.dim);
    }
    for e in &summary.entries {
        let r = a.cut_top(38.0).inset(0.0, 2.0);
        let act = if e.dir { Act::SpaceOpen(e.path.clone(), e.name.clone()) } else { Act::Reveal(e.path.clone()) };
        ui.p.icon(if e.dir { g::FOLDER } else { g::FILE }, rect(r.x + 8.0, r.cy() - 10.0, 20.0, 20.0), 15.0, if e.dir { c.text } else { c.dim });
        let mut q = rect(r.x + 36.0, r.y, r.w - 42.0, r.h);
        let w = ui.p.measure(&bytes(e.size), 12.0, 600) + 4.0;
        ui.right(&bytes(e.size), q.cut_right(w), 12.0, 600, c.text);
        let s = ui.spot(r, &e.name, 11.0, act);
        s.tip = Some(e.path.clone());
        ui.text(&e.name, q, 12.5, 400, c.text);
    }
    ui.out.body = Some((a, 0.0));
    let _ = st;
}

/// How much room the website rows of the screen time panel take on the selected day.
fn sites_height(st: &State) -> f32 {
    if !st.cfg.feeds.websites {
        return 0.0;
    }
    let n = st.screen.top_sites(st.today().add(st.screen_day), 6).len();
    if n == 0 {
        0.0
    } else {
        34.0 + n as f32 * 34.0
    }
}
fn screen(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let today = st.today();
    let day = today.add(st.screen_day);
    let mut h = a.cut_top(34.0);
    a.cut_top(6.0);
    if st.screen_day < 0 {
        ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::RIGHT, tr("Next day"), Act::ScreenDay(st.screen_day + 1));
    } else {
        h.cut_right(30.0);
    }
    ui.icon_button(h.cut_right(30.0).center(28.0, 28.0), g::LEFT, tr("Previous day"), Act::ScreenDay(st.screen_day - 1));
    let name = match st.screen_day {
        0 => tr("Today").to_string(),
        -1 => tr("Yesterday").to_string(),
        _ => st.long_date(day),
    };
    ui.text(tr("Screen time"), h, 15.0, 600, c.text);
    let mut t = a.cut_top(60.0);
    ui.text(&span(st.screen.total(day)), rect(t.x, t.y, t.w, 34.0), 28.0, 600, c.text);
    ui.text(&name, rect(t.x, t.y + 35.0, t.w, 18.0), 12.5, 400, c.dim);
    t = a.cut_top(118.0);
    a.cut_top(8.0);
    let first = day.week_start(st.first_day());
    let week: Vec<_> = (0..7).map(|i| first.add(i)).collect();
    let max = week.iter().map(|d| st.screen.total(*d)).max().unwrap_or(0).max(3600) as f32;
    for (d, r) in week.into_iter().zip(t.columns(7, 8.0)) {
        let v = st.screen.total(d) as f32 / max;
        let bar = rect(r.x + 4.0, r.y, r.w - 8.0, r.h - 24.0);
        ui.plate(bar, 8.0, c.card);
        let q = rect(bar.x, bar.bottom() - (bar.h * v).max(if v > 0.0 { 8.0 } else { 0.0 }), bar.w, (bar.h * v).max(8.0));
        if v > 0.0 {
            ui.p.fill(q, 8.0, if d == day { c.accent } else { c.accent.alpha(0.38) });
        }
        ui.center(
            weekday_short(d.weekday()).trim_end_matches('.'),
            rect(r.x - 4.0, r.bottom() - 19.0, r.w + 8.0, 16.0),
            11.0,
            if d == day { 600 } else { 400 },
            if d == day { c.text } else { c.faint },
        );
        if d <= today {
            ui.spot(r, &pair(weekday(d.weekday()), span(st.screen.total(d))), 9.0, Act::ScreenDay(d.days() - today.days())).role = Role::Radio(d == day);
        }
    }
    let top = st.screen.top(day, 6);
    if top.is_empty() {
        ui.text(tr("Nothing recorded that day"), a.cut_top(38.0), 13.0, 400, c.faint);
    }
    for (id, s) in top {
        let mut r = a.cut_top(38.0);
        ui.picture(&IconRef::App(id.clone()), r.cut_left(26.0).center(24.0, 24.0));
        r.cut_left(10.0);
        ui.right(&span(s), r.cut_right(74.0), 12.5, 600, c.text);
        ui.text(&st.app_name(&id), r, 13.0, 400, c.text);
    }
    if st.cfg.feeds.websites {
        let sites = st.screen.top_sites(day, 6);
        if !sites.is_empty() {
            ui.text(tr("Websites"), a.cut_top(34.0), 12.5, 600, c.dim);
            for (site, secs) in sites {
                let mut r = a.cut_top(34.0);
                ui.p.icon(g::GLOBE, r.cut_left(26.0).center(24.0, 24.0), 14.0, c.dim);
                r.cut_left(10.0);
                ui.right(&span(secs), r.cut_right(74.0), 12.5, 600, c.text);
                ui.text(&site, r, 13.0, 400, c.text);
            }
        }
    }
}

/// A preview represents the whole app. Never guess between two sessions or use the current player as a fallback.
fn preview_player<'a>(st: &'a State, id: &str) -> Option<&'a Player> {
    if !st.cfg.home.media || st.players.is_empty() {
        return None;
    }
    let windows = st.wins.iter().filter_map(|w| Some((st.owner.get(&w.hwnd)?.as_str(), w.aumid.as_str(), w.exe.as_str())));
    let mut matches = st.players.iter().filter(|p| ardor_core::tasks::media_owner(&p.app, windows.clone()) == Some(id));
    let p = matches.next()?;
    (matches.next().is_none() && (p.can_prev || p.can_play_pause || p.can_next)).then_some(p)
}

/// Whether it is this window that plays. Windows only names the program, so of several it is the one with the song in its title.
fn plays(st: &State, id: &str, w: &Win) -> bool {
    st.owner.values().filter(|o| *o == id).count() < 2 || st.track.as_ref().is_some_and(|t| ardor_core::tasks::names(&w.title, &t.title))
}

/// All windows of one app, as live pictures.
fn app_windows(ui: &mut Ui, id: &str) {
    let st = ui.st;
    let mut list = st.windows_on(id, ui.ctx.monitor);
    list.sort_by_key(|w| place(w.hwnd));
    let mut area = ui.p.area();
    let player = preview_player(st, id);
    if let Some(p) = player {
        let keys = area.cut_bottom(TRANSPORT).offset(0.0, -10.0);
        let cmd = |b| Cmd::Preview(p.key, b);
        let toggle = if p.playing { Button::Pause } else { Button::Play };
        super::home::transport_keys(ui, keys, p.playing, p.can_prev.then(|| cmd(Button::Previous)), p.can_play_pause.then(|| cmd(toggle)), p.can_next.then(|| cmd(Button::Next)));
    }
    let snaps = st.snaps_on(id, ui.ctx.monitor);
    let most = abreast(st, ui.ctx);
    let rows = (list.len() + snaps.len()).div_ceil(most).max(1);
    let step = ((area.h - 20.0) / rows as f32).min(176.0);
    let widths = card_widths(&list);
    let mut next_x = vec![MARGIN; rows];
    for (row, (items, widths)) in list.chunks(most).zip(widths.chunks(most)).enumerate() {
        let mut x = MARGIN;
        let y = MARGIN + row as f32 * step;
        for (w, width) in items.iter().zip(widths) {
            let r = rect(x, y, *width, step - 6.0);
            let on = w.hwnd == st.active;
            if on {
                ui.chosen(r, 15.0, 0.18);
            }
            ui.spot(r, &w.title, 15.0, Act::Window(w.hwnd)).role = Role::Radio(on);
            preview(ui, w, r, true, player.filter(|_| plays(st, id, w)));
            x += *width + CARD_GAP;
        }
        next_x[row] = x;
    }
    for (i, (s, h)) in snaps.into_iter().enumerate() {
        let n = list.len() + i;
        let row = n / most;
        let x = next_x[row];
        let r = rect(x, MARGIN + row as f32 * step, PREVIEW.0, step - 6.0);
        next_x[row] += PREVIEW.0 + CARD_GAP;
        snap_preview(ui, s, h, r);
    }
}
/// A snap group: its windows as they lie on their screen, side by side.
fn snap_preview(ui: &mut Ui, s: &Snap, h: isize, r: Rect) {
    let st = ui.st;
    let titles: Vec<&str> = s.windows.iter().filter_map(|(w, _)| st.wins.iter().find(|x| x.hwnd == *w)).map(|w| w.title.as_str()).collect();
    ui.spot(r, &titles.join(" + "), 15.0, Act::Snap(h));
    // Titles of windows are long, so the apps say whose they are: their icons first, which stay
    // when the names do not fit.
    let mut apps: Vec<&String> = vec![];
    for id in s.windows.iter().filter_map(|(w, _)| st.owner.get(w)) {
        if !apps.contains(&id) {
            apps.push(id);
        }
    }
    let mut head = rect(r.x + 10.0, r.y + 4.0, r.w - 14.0, 28.0);
    for id in &apps {
        ui.picture(&IconRef::App((*id).clone()), head.cut_left(16.0).center(16.0, 16.0));
        head.cut_left(5.0);
    }
    let names: Vec<String> = apps.iter().map(|id| st.app_name(id)).collect();
    ui.text(&names.join(" + "), head, 12.0, 400, ui.c.text);
    let shot = rect(r.x + 8.0, r.y + 34.0, r.w - 16.0, r.h - 42.0);
    if shot.h <= 0.0 {
        return;
    }
    ui.plate(shot, 9.0, ui.c.card);
    let k = (shot.w / s.work.w).min(shot.h / s.work.h);
    let (x, y) = (shot.x + (shot.w - s.work.w * k) / 2.0, shot.y + (shot.h - s.work.h * k) / 2.0);
    for (w, at) in &s.windows {
        let at = rect(x + (at.x - s.work.x) * k, y + (at.y - s.work.y) * k, at.w * k, at.h * k).inset(1.5, 1.5);
        // The window manager keeps the last picture of a minimised one, which covers its icon. One that was never open has none.
        if let Some(id) = st.owner.get(w).filter(|_| st.wins.iter().any(|x| x.hwnd == *w && x.minimized) || st.away.contains(w)) {
            ui.p.fill(at, 6.0, ui.c.text.alpha(0.06));
            let side = (at.w.min(at.h) - 8.0).clamp(0.0, 32.0);
            ui.picture(&IconRef::App(id.clone()), at.center(side, side));
        }
        ui.out.thumbs.push((*w, at));
    }
}
/// The name of a window and what it looks like now. `closes`: with a button for that.
fn preview(ui: &mut Ui, w: &Win, r: Rect, closes: bool, player: Option<&Player>) {
    let mut h = rect(r.x + 10.0, r.y + 4.0, r.w - 14.0, 28.0);
    let x = h.cut_right(26.0);
    if closes {
        ui.icon_button(x.center(24.0, 24.0), g::CLOSE, &format!("{} {}", tr("Close"), w.title), Act::CloseWindow(w.hwnd)).tip = None;
        if !w.minimized {
            let m = h.cut_right(26.0);
            ui.icon_button(m.center(24.0, 24.0), g::MINUS, &format!("{} {}", tr("Minimize"), w.title), Act::MinimizeWindow(w.hwnd)).tip = None;
        }
    }
    if let Some(id) = ui.st.owner.get(&w.hwnd) {
        ui.picture(&IconRef::App(id.clone()), h.cut_left(16.0).center(16.0, 16.0));
        h.cut_left(6.0);
    }
    ui.text(&w.title, h, 12.0, 400, ui.c.text);
    let shot = rect(r.x + 8.0, r.y + 34.0, r.w - 16.0, r.h - 42.0);
    if shot.h <= 0.0 {
        return;
    }
    ui.plate(shot, 9.0, ui.c.card);
    if w.minimized {
        if let (Some(p), Some(t), Some(cover)) = (player, &ui.st.track, &ui.st.cover) {
            if shot.h > 24.0 && p.app.eq_ignore_ascii_case(&t.app) {
                let side = (shot.h - 16.0).min(104.0);
                let tint = music_color(ui.st);
                ui.wash(shot, 9.0, tint, 0.08);
                ui.p.image(&cover.1, shot.center(side, side), 10.0, 1.0);
                return;
            }
        }
    }
    // Minimized or off-desktop windows have no live thumbnail, so their icon stands in.
    if w.minimized || ui.st.away.contains(&w.hwnd) {
        if let Some(id) = ui.st.owner.get(&w.hwnd) {
            ui.picture(&IconRef::App(id.clone()), shot.center(40.0, 40.0));
        }
    }
    ui.out.thumbs.push((w.hwnd, shot));
}

pub fn body(ui: &mut Ui, w: &What) {
    let st = ui.st;
    let mut a = ui.p.area();
    match w {
        What::Widget(Island::Memory) => return top_body(ui, By::Memory),
        What::Widget(Island::Cpu) => return top_body(ui, By::Cpu),
        What::Widget(Island::Gpu) => return top_body(ui, By::Gpu),
        What::Widget(Island::System) => {
            if st.space.is_some() {
                return;
            }
            match st.system_tab {
                0 => top_body(ui, By::Cpu),
                1 => top_body(ui, By::Memory),
                _ => {}
            }
            return;
        }
        _ => {}
    }
    if *w == What::Widget(Island::Ai) {
        if st.cfg.ai.grouped {
            for g in groups(st) {
                group(ui, a.cut_top(group_height(&g)), &g);
                a.cut_top(GAP);
            }
            return;
        }
        let all: Vec<_> = plans(st).cloned().collect();
        let now = utc(st);
        for (i, p) in all.iter().enumerate() {
            if i > 0 {
                a.cut_top(GAP);
            }
            plan(ui, a.cut_top(plan_height(p, now)), p);
        }
        return;
    }
    if *w == What::Widget(Island::Notifications) {
        return super::home::draw_notes_body(ui);
    }
    if *w == What::Widget(Island::Apps) {
        return more_apps(ui);
    }
    if *w != What::Widget(Island::Wallpaper) {
        return;
    }
    for row in st.wallpapers.chunks(3) {
        for (p, r) in row.iter().zip(a.cut_top(88.0).columns(3, 8.0)) {
            let r = rect(r.x, r.y, r.w, r.h - 8.0);
            match st.icon(&format!("wall:{p}")) {
                Some(b) => ui.p.image(&b, r, 12.0, 1.0),
                None => ui.plate(r, 12.0, ui.c.card),
            }
            let name = ardor_platform::util::file_stem(p);
            ui.spot(r, &name, 12.0, Act::Wallpaper(p.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::Easel;
    use ardor_core::feeds::{Day, Sky, Weather};

    #[test]
    fn limits_fit_the_last_warning_and_scroll_only_at_the_screen_edge() {
        let mut st = example();
        let ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
        let panel = What::Widget(Island::Ai);
        assert_eq!(size(&st, ctx, &panel).1, PAD * 2.0 + 34.0 + 210.0);
        for i in 1..=5 {
            let w = Window { used: 87.0, resets_at: utc(&st) + 4000, length: 7200, ..Default::default() };
            st.accounts.push(Plan { id: i.to_string(), windows: vec![w], spare: 1, ..Default::default() });
            let cards = i as f32 * (26.0 + HEAD + LIMIT + 2.0 * LINE) + (i - 1) as f32 * GAP;
            assert_eq!(plans_height(&st), cards);
            assert_eq!(size(&st, ctx, &panel).1, PAD * 2.0 + 34.0 + cards);
        }
        assert_eq!(size(&st, Ctx { h: 520.0, ..ctx }, &panel).1, 430.0);
        st.cfg.ai.accounts.insert("5".into(), Showing::Hidden);
        assert_eq!(plans(&st).count(), 4);
        assert_eq!(size(&st, ctx, &panel).1, PAD * 2.0 + 34.0 + plans_height(&st));
    }

    #[test]
    fn a_little_is_not_shown_as_nothing() {
        let said = [0.0, 0.0001, 0.0019, 0.0099, 0.01, 0.034, 0.5, 0.9981, 0.99999, 1.0].map(fine);
        assert_eq!(said, ["0%", "0.1%", "0.2%", "1%", "1%", "3%", "50%", "99.8%", "99.9%", "100%"]);
    }
    #[test]
    fn accounts_of_one_service_share_a_card() {
        let mut st = example();
        st.cfg.ai.grouped = true;
        let plan = |name: &str, maker: &str, n| Plan { id: name.into(), name: name.into(), maker: maker.into(), windows: vec![Window::default(); n], ..Default::default() };
        st.accounts = vec![plan("Claude", "Claude", 3), plan("Codex", "Codex", 2), plan("Claude work", "Claude", 2)];
        assert_eq!(groups(&st).iter().map(|g| (g[0].maker.as_str(), g.len(), named(g))).collect::<Vec<_>>(), [("Claude", 2, true), ("Codex", 1, false)]);
        assert_eq!(plans_height(&st), 2.0 * (26.0 + HEAD) + GAP + 2.0 * LINE + 4.0 * PAIR + NEXT);
    }

    #[test]
    fn the_weather_fits_and_each_day_can_be_chosen() {
        let easel = Easel::new();
        let mut st = example();
        let first = Date::new(2026, 12, 24);
        let day = |i| Day { date: first.add(i), low: -20.0, high: 30.0, sky: Sky::Rain, rain: 100.0, uv: None, sun: None };
        let days: Vec<_> = (0..7).map(day).collect();
        st.weather = Some(Weather { at: (first, 0), temp: 1.0, feels: 1.0, wind: 1.0, humidity: 1.0, sky: Sky::Rain, day: true, air: None, hours: vec![], days });
        for (h, n) in [(1080.0, 7), (540.0, 6), (480.0, 4)] {
            let ctx = Ctx { apps: 10, monitor: 1, w: 960.0, h };
            let (w, tall) = size(&st, ctx, &What::Weather);
            let days: Vec<_> = easel.draw(&st, ctx, (w, tall), |ui| draw(ui, &What::Weather)).spots.into_iter().filter(|s| matches!(s.act, Act::Forecast(_))).collect();
            assert_eq!(days.len(), n, "on {h}");
            assert!(tall <= h - 90.0 && days.iter().all(|d| d.r.bottom() <= tall - PAD + 1.0));
        }
    }

    #[test]
    fn previews_of_windows_leave_the_icons_of_an_upright_bar_free() {
        use ardor_core::config::Edge;
        let mut st = example();
        for hwnd in 10..16 {
            st.owner.insert(hwnd, "Player".into());
            st.wins.push(Win { hwnd, ..st.wins[0].clone() });
        }
        let what = What::Windows("Player".into());
        for (w, cols) in [(1920.0, 4), (1080.0, 4), (900.0, 3), (720.0, 2), (400.0, 1)] {
            let ctx = Ctx { apps: 10, monitor: 1, w, h: 1920.0 };
            for (edge, off) in [(Edge::Left, 12.0), (Edge::Right, w - 12.0 - 38.0)] {
                st.cfg.bar.edge = edge;
                let s = size(&st, ctx, &what);
                assert_eq!(s.0, cols as f32 * 236.0 + 20.0, "on {w}");
                let (icon, r) = (rect(off, 900.0, 38.0, 38.0), crate::layout::above(&st, ctx, rect(off, 900.0, 38.0, 38.0), s, 10.0));
                assert!(r.x >= icon.right() || r.right() <= icon.x, "{edge:?} on {w}: {r:?}");
            }
        }
        st.cfg.bar.edge = Edge::Bottom;
        assert_eq!(size(&st, Ctx { apps: 10, monitor: 1, w: 720.0, h: 1280.0 }, &what).0, 4.0 * 236.0 + 20.0);
    }

    fn example() -> State {
        let mut st = State::new(Default::default(), ardor_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None });
        st.owner.insert(1, "Player".into());
        st.wins.push(Win { hwnd: 1, title: "Other.exe".into(), aumid: "Player.Id".into(), exe: r"C:\Apps\Player.exe".into(), pid: 1, minimized: false, monitor: 1, topmost: false });
        for (key, app) in [(1, "Other.exe"), (2, "player.EXE")] {
            st.players.push(Player { key, app: app.into(), playing: key == 1, can_play_pause: true, can_prev: false, can_next: false });
        }
        st
    }

    #[test]
    fn shared_executable_does_not_target_another_profile() {
        let mut st = example();
        st.owner.insert(2, "Work".into());
        st.wins.push(Win { hwnd: 2, aumid: "Work.Id".into(), ..st.wins[0].clone() });
        assert!(preview_player(&st, "Player").is_none());
        assert!(preview_player(&st, "Work").is_none());
        st.players[1].app = "Work.Id".into();
        assert!(preview_player(&st, "Player").is_none());
        assert_eq!(preview_player(&st, "Work").unwrap().key, 2);
    }

    #[test]
    fn whole_numbers_have_no_zero_behind_them() {
        assert_eq!([80 << 20, 900 << 20, 3 << 29, 16 << 30].map(bytes), ["80 MB", "900 MB", "1.5 GB", "16 GB"]);
        assert_eq!([0.0, 0.004, 0.06, 0.0999, 0.12].map(share), ["0%", "0.4%", "6%", "10%", "12%"]);
    }

    #[test]
    fn preview_targets_the_owner_even_when_paused() {
        let mut st = example();
        assert_eq!(preview_player(&st, "Player").unwrap().key, 2);
        assert!(preview_player(&st, "Unrelated").is_none());
        for name in ["PLAYER.ID", "player", r"C:\Apps\Player.exe"] {
            st.players[1].app = name.into();
            assert_eq!(preview_player(&st, "Player").unwrap().key, 2);
        }
        st.players.pop();
        assert!(preview_player(&st, "Player").is_none());
    }

    #[test]
    fn preview_has_no_controls_for_ambiguous_disabled_or_read_only_sessions() {
        let mut st = example();
        st.players[0].app = "Player.exe".into();
        assert!(preview_player(&st, "Player").is_none());
        st.players.pop();
        st.cfg.home.media = false;
        assert!(preview_player(&st, "Player").is_none());
        st.cfg.home.media = true;
        st.players[0].can_play_pause = false;
        assert!(preview_player(&st, "Player").is_none());
        st.players[0].can_next = true;
        assert!(preview_player(&st, "Player").is_some());
    }

    #[test]
    fn preview_cards_follow_the_shape_of_their_window() {
        assert_eq!(card_width_for(0, 0), PREVIEW.0);
        assert_eq!(card_width_for(16, 9), PREVIEW.0);
        let portrait = card_width_for(305, 320);
        assert!(portrait > CARD_MIN && portrait < PREVIEW.0, "{portrait}");
        assert_eq!(card_width_for(100, 1000), CARD_MIN);
    }
    #[test]
    fn preview_reserves_one_row_per_app_and_respects_screen_height() {
        let mut st = example();
        let mut ctx = Ctx { w: 1366.0, h: 768.0, monitor: 1, apps: 1 };
        let what = What::Windows("Player".into());
        let height = size(&st, ctx, &what).1;
        st.cfg.home.media = false;
        assert_eq!(height, size(&st, ctx, &what).1 + TRANSPORT);
        st.cfg.home.media = true;
        ctx.h = 300.0;
        assert_eq!(size(&st, ctx, &what).1, 210.0);
    }

    #[test]
    fn minimized_windows_have_a_picture_too_unless_they_play() {
        use windows::Win32::System::WinRT::*;
        // The compositor wants one on its thread.
        let queue = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
        let _queue = unsafe { CreateDispatcherQueueController(queue) }.unwrap();
        let gfx = ardor_compose::Gfx::new().unwrap();
        let ctx = Ctx { w: 1920.0, h: 1080.0, monitor: 1, apps: 1 };
        let what = What::Windows("Player".into());
        let shown = |st: &State| {
            let (w, h) = size(st, ctx, &what);
            let mut list = vec![];
            gfx.offscreen(w.ceil() as u32, h.ceil() as u32, 1.0, |p| {
                p.inner(rect(0.0, 0.0, w, h), |p| {
                    let mut ui = Ui::new(p, st, ctx);
                    draw(&mut ui, &what);
                    list = ui.out.thumbs.iter().map(|t| t.0).collect();
                })
            })
            .unwrap();
            list
        };
        let mut st = example();
        let open = shown(&st);
        st.wins.iter_mut().for_each(|w| w.minimized = true);
        assert!(!open.is_empty());
        assert_eq!(shown(&st), open);
        // The cover of what plays says more than the window did.
        let app = st.wins[0].aumid.clone();
        st.players[1].app = app.clone();
        st.cover = Some((std::sync::Arc::new(ardor_platform::image::Pixels { w: 1, h: 1, bgra: vec![255; 4] }), ardor_compose::Bitmap::new(1, 1, vec![255; 4]), None));
        st.track = Some(ardor_platform::media::Track {
            app,
            title: "Song".into(),
            artist: String::new(),
            cover: None,
            playing: true,
            position: 0.0,
            duration: 0.0,
            at: std::time::Instant::now(),
            can_next: true,
            can_prev: true,
            can_seek: false,
            repeat: ardor_platform::media::Repeat::Off,
            can_repeat: false,
            shuffle: false,
            can_shuffle: false,
            sources: 1,
            source: None,
        });
        assert!(shown(&st).is_empty());
        // Of several windows only the one that plays has it, also when that one is not shown here.
        st.owner.insert(2, "Player".into());
        st.wins.push(Win { hwnd: 2, title: "(3) SONG - Videos".into(), ..st.wins[0].clone() });
        assert_eq!(shown(&st), [1]);
        st.away = vec![2];
        assert_eq!(shown(&st), [1]);
        st.track.as_mut().unwrap().title = " ".into();
        st.away.clear();
        assert_eq!(shown(&st), [1, 2], "nobody knows which one it is");
    }

    #[test]
    fn system_panel_disk_pie_opens_the_space_scan() {
        let easel = Easel::new();
        let mut st = example();
        st.stats.disks = vec![ardor_platform::stats::Disk { letter: 'C', label: "Windows".into(), free: 40 << 30, total: 100 << 30, ..Default::default() }];
        st.system_tab = 2;
        let ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
        let what = What::Widget(Island::System);
        let out = easel.draw(&st, ctx, size(&st, ctx, &what), |ui| draw(ui, &what));
        let pie = out.spots.iter().find(|s| matches!(s.act, Act::DiskScan('C'))).expect("the pie starts a scan");
        assert_eq!(pie.label, tr("What takes up space"));
        assert!(pie.tip.is_some());
        assert!(out.spots.iter().any(|s| matches!(&s.act, Act::Url(url) if url == "C:\\")));
        assert!(out.spots.iter().any(|s| matches!(s.act, Act::FreeSpace)));

        st.space = Some(SpaceState {
            token: 1,
            drive: 'C',
            root: "C:\\".into(),
            title: "C:\\".into(),
            scanning: true,
            cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
            summary: None,
            scanned: 0,
            error: None,
            back: vec![],
        });
        let disk = What::Widget(Island::Disk);
        assert_eq!(size(&st, ctx, &what), size(&st, ctx, &disk));
        assert_eq!(size(&st, ctx, &what), (350.0, (PAD * 2.0 + 34.0 + 150.0 + 8.0 + 7.0 * 38.0 + 40.0).min(ctx.h - 90.0)));
        let out = easel.draw(&st, ctx, size(&st, ctx, &what), |ui| draw(ui, &what));
        assert!(out.spots.iter().any(|s| matches!(s.act, Act::SpaceBack)));
        assert!(!out.spots.iter().any(|s| matches!(s.act, Act::SystemTab(_))));
    }

    #[test]
    fn system_memory_scrolls_right_clicks_to_end_and_disk_opens_cleaner() {
        let easel = Easel::new();
        let mut st = example();
        st.top = (1..=10)
            .map(|i| ardor_platform::stats::Process {
                exe: format!(r"C:\Apps\Worker{i}.exe"),
                memory: i as u64 * (128 << 20),
                cpu: 0.05,
                gpu: 0.0,
                all: vec![ardor_core::stats::Instance { pid: i + 100, started: 1 }],
                window: true,
            })
            .collect();
        let ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };

        st.system_tab = 1;
        let mem_what = What::Widget(Island::System);
        let mem_size = size(&st, ctx, &mem_what);
        let mem_out = easel.draw(&st, ctx, mem_size, |ui| draw(ui, &mem_what));
        let (body_r, total_h) = mem_out.body.expect("memory process list should be scrollable");
        assert_eq!(total_h, 10.0 * 38.0);
        assert!(total_h > body_r.h);
        let body_out = easel.draw(&st, ctx, (body_r.w, total_h), |ui| body(ui, &mem_what));
        assert_eq!(body_out.spots.len(), 10);
        assert!(matches!(body_out.spots[0].alt, Act::Open(What::Menu(Menu::End(_)))));

        st.system_tab = 2;
        let sys_disk = easel.draw(&st, ctx, size(&st, ctx, &mem_what), |ui| draw(ui, &mem_what));
        assert!(sys_disk.spots.iter().any(|s| matches!(s.act, Act::FreeSpace)));
        let disk_what = What::Widget(Island::Disk);
        let disk_out = easel.draw(&st, ctx, size(&st, ctx, &disk_what), |ui| draw(ui, &disk_what));
        assert!(disk_out.spots.iter().any(|s| matches!(s.act, Act::FreeSpace)));
    }
}
