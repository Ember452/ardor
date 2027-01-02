//! Quick settings: what the status island grows into.
use super::bar::{battery_color, cut_off, device_color, device_glyph, draw_battery, net_glyph, percent, volume_glyph};
use crate::state::*;
use crate::ui::*;
use ardor_core::aids::{Aid, Switch};
use ardor_core::config::{Theme, Tile};
use ardor_core::i18n::{pair, tr};
use ardor_core::{rect, Rect};
use ardor_platform::aids;
use ardor_platform::drives::Drive;
use ardor_platform::net::{Bluetooth, Wifi};
use ardor_platform::power::Mode;
use ardor_platform::vpn;
use std::rc::Rc;

const W: f32 = 384.0;
const PAD: f32 = 16.0;
const TRAY_COLS: usize = 8;
/// Where Windows has its Bluetooth devices, and pairs new ones.
const DEVICES: &str = "ms-settings:bluetooth";
/// Where Windows itself goes to sign in to a network, which answers with its own page.
const PORTAL: &str = "http://www.msftconnecttest.com/redirect";

/// The icons in the quick settings themselves.
fn tray(st: &State) -> Vec<usize> {
    if st.cfg.bar.tray_arrow {
        vec![]
    } else {
        st.tray_icons()
    }
}
/// All that can be pinned, and last those that are hidden.
fn every_tray(st: &State) -> Vec<usize> {
    let hidden = |i: &usize| st.tray[*i].listed() && st.cfg.bar.tray_hidden.iter().any(|k| st.tray[*i].matches_pin(k));
    st.tray_icons().into_iter().chain((0..st.tray.len()).filter(hidden)).collect()
}

fn tray_label(st: &State, i: usize) -> String {
    let tip = &st.tray[i].tip;
    if tip.is_empty() {
        tr("App in the background").to_string()
    } else {
        tip.replace(['\r', '\n'], " ")
    }
}

pub(super) fn toggle_pin(key: String) -> Act {
    Act::Set(Rc::new(move |cfg| cfg.bar.toggle_tray_pin(&key)))
}

pub(super) fn toggle_hidden(key: String) -> Act {
    Act::Set(Rc::new(move |cfg| cfg.bar.toggle_tray_hidden(&key)))
}

pub(super) fn toggle_words(key: String) -> Act {
    Act::Set(Rc::new(move |cfg| cfg.bar.toggle_tray_words(&key)))
}

pub(super) fn tray_icon(ui: &mut Ui, i: usize, q: Rect) {
    tray_button(ui, i, q, q);
}
/// The picture in `at`, and all of `q` to click.
pub(super) fn tray_button(ui: &mut Ui, i: usize, q: Rect, at: Rect) {
    let (tip, key) = (tray_label(ui.st, i), ui.st.tray_cfg_key(i));
    if ui.st.tray_drag.as_ref().is_some_and(|d| d.key == key) {
        // It hangs on the pointer, and this is where it would go.
        ui.p.fill(at.center(26.0, 26.0), 9.0, ui.c.track);
    } else {
        ui.picture(&IconRef::File(format!("tray:{i}")), at.center(16.0, 16.0));
    }
    let s = ui.spot(q, &tip, 11.0, Act::Tray(i));
    s.alt = Act::TrayMenu(i);
    s.tip = Some(tip);
    s.drag = Some(key.clone());
    s.tray = Some(key);
}
fn tray_rows(ui: &mut Ui, a: &mut Rect, icons: &[usize], cols: usize, pins: bool) {
    for row in icons.chunks(cols) {
        for (i, r) in row.iter().zip(a.cut_top(42.0).columns(cols, 0.0)) {
            let q = r.center(38.0, 38.0);
            tray_icon(ui, *i, q);
            if pins {
                tray_pin(ui, *i, q);
            }
        }
    }
}
/// The pin button in the corner of a background icon. It is always available to the keyboard and
/// screen readers, but only drawn on hover, on focus or when pinned.
fn tray_pin(ui: &mut Ui, i: usize, q: Rect) {
    let (st, c) = (ui.st, ui.c);
    let key = st.tray_cfg_key(i);
    let on = st.cfg.bar.tray_pins.contains(&key);
    let r = rect(q.right() - 14.0, q.y - 1.0, 15.0, 15.0);
    let pointed = [&st.tray_pointed, &st.tray_focused].iter().any(|k| k.as_deref() == Some(&*key));
    if on || pointed {
        ui.p.circle(r.cx(), r.cy(), r.w / 2.0, if on { c.accent } else { c.raised });
        ui.p.icon(g::PIN, r, 9.0, if on { c.on_accent } else { c.text });
    }
    let label = if on { tr("Unpin from the bar") } else { tr("Pin to the bar") };
    let s = ui.spot(r, &format!("{label}: {}", tray_label(st, i)), r.w / 2.0, toggle_pin(key.clone()));
    s.role = Role::Toggle(on);
    s.alt = Act::TrayMenu(i);
    s.tip = Some(label.into());
    s.tray = Some(key);
}
/// How many of `n` stand next to each other behind the arrow: one row, or a block that is wider than high with as few gaps as can be.
fn across(n: usize) -> usize {
    if n <= 5 {
        return n.max(1);
    }
    (3..=6usize).filter(|c| (2..*c).contains(&n.div_ceil(*c))).min_by_key(|c| (n.next_multiple_of(*c) - n, n.div_ceil(*c))).unwrap_or(6)
}
#[test]
fn icons_behind_the_arrow_take_no_more_room_than_they_need() {
    let shape = |n: usize| (across(n), n.div_ceil(across(n)));
    assert_eq!([0, 1, 5, 6, 7, 11, 16, 20, 40].map(shape), [(1, 0), (1, 1), (5, 1), (3, 2), (4, 2), (6, 2), (6, 3), (5, 4), (6, 7)]);
    assert!((6..25).all(|n| n % across(n) != 1), "none is alone in the last row");
}
const TRAY_FOOT: f32 = 44.0;
/// Where an icon dropped on the tray panel goes into the hidden ones.
pub fn tray_drop_zone(r: Rect) -> Rect {
    rect(r.x + 7.0, r.bottom() - 7.0 - TRAY_FOOT + 4.0, r.w - 14.0, TRAY_FOOT - 4.0)
}
pub fn tray_size(st: &State, ctx: Ctx) -> (f32, f32) {
    let n = super::bar::other_tray(st, ctx).len().max(1);
    (across(n) as f32 * 42.0 + 14.0, n.div_ceil(across(n)) as f32 * 42.0 + 14.0 + TRAY_FOOT)
}
pub fn tray_panel(ui: &mut Ui) {
    let icons = super::bar::other_tray(ui.st, ui.ctx);
    let mut a = ui.p.area().inset(7.0, 7.0);
    let foot = a.cut_bottom(TRAY_FOOT).inset(2.0, 4.0);
    if ui.st.tray_drag.is_some() {
        let over = matches!(ui.st.tray_drag.as_ref().map(|d| &d.to), Some(ardor_core::config::TrayDrop::Hide));
        if over {
            ui.chosen(foot, 13.0, 0.24);
        } else {
            ui.plate(foot, 13.0, ui.c.card);
        }
        ui.center(tr("Drop here to hide"), foot, 12.5, 600, if over { ui.c.accent } else { ui.c.dim });
    } else {
        ui.button(foot, Some(g::MEMORY), tr("What uses memory"), Kind::Normal, Act::Open(What::Widget(ardor_core::config::Island::Memory)));
    }
    tray_rows(ui, &mut a, &icons, across(icons.len()), false);
}
fn brightness(st: &State, ctx: Ctx) -> Option<&ardor_platform::power::Screen> {
    let all = || st.screens.first().filter(|_| st.cfg.quick.all_screens);
    st.screens.iter().find(|s| s.monitor == ctx.monitor).or_else(all)
}

#[test]
fn brightness_never_controls_a_different_screen() {
    let look = ardor_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
    let mut st = State::new(Default::default(), look);
    let ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
    st.screens.push(ardor_platform::power::Screen { monitor: 2, level: 0.5 });
    assert!(brightness(&st, ctx).is_none());
    st.screens.push(ardor_platform::power::Screen { monitor: 1, level: 0.3 });
    assert_eq!(brightness(&st, ctx).unwrap().level, 0.3);
    // Unless it is there for all of them.
    st.screens.pop();
    st.cfg.quick.all_screens = true;
    assert_eq!(brightness(&st, ctx).unwrap().level, 0.5);
}

#[test]
fn one_click_does_not_cut_the_connection() {
    let look = ardor_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
    let mut st = State::new(Default::default(), look);
    let net = |ssid: &str, connected| Wifi { ssid: ssid.into(), secure: true, known: connected, connected, ..Default::default() };
    let (home, other) = (net("home", true), net("other", false));
    assert!(matches!(click(&st, &home), Some(Act::Network(s)) if s == "home"));
    assert!(matches!(click(&st, &other), Some(Act::Connect(s, true)) if s == "other"));
    st.wifi_open = Some("home".into());
    assert!(opened(&st, &home) && !opened(&st, &other));
    // A saved network opens its buttons the same way, and one that was never saved never does.
    let saved_open = Wifi { known: true, ..Wifi { ssid: "other".into(), secure: true, known: true, connected: false, ..Default::default() } };
    st.wifi_open = Some("other".into());
    assert!(opened(&st, &saved_open));
    st.wifi_open = Some("guest".into());
    assert!(!opened(&st, &Wifi { ssid: "guest".into(), ..Default::default() }));
    st.wifi_open = Some("home".into());
    st.net.joining = Some("other".into());
    assert!(click(&st, &other).is_none());

    // A password is hidden until somebody wants to see it, and nothing else ever is.
    assert!(st.masked(Field::WifiPassword) && !st.masked(Field::Search));
    st.wifi_show = true;
    assert!(!st.masked(Field::WifiPassword));

    // One that could not be joined can be forgotten, if there is something to forget.
    (st.net.joining, st.net.failed) = (None, Some("other".into()));
    assert!(!opened(&st, &other));
    let saved = Wifi { known: true, ..other };
    assert!(opened(&st, &saved));
    st.net.joining = Some("other".into());
    assert!(!opened(&st, &saved));
}

/// How tiles look and what they are called.
pub fn tile(t: Tile) -> (char, &'static str) {
    match t {
        Tile::Network => (g::WIFI[4], tr("Network")),
        Tile::Bluetooth => (g::BLUETOOTH, "Bluetooth"),
        Tile::Sound => (g::SPEAKER, tr("Sound")),
        Tile::Power => (g::SPEED, tr("Power")),
        Tile::Vpn => (g::VPN, "VPN"),
        Tile::Quiet => (g::BELL, tr("Do not disturb")),
        Tile::Focus => (g::FOCUS, tr("Focus timer")),
        Tile::Theme => (g::BRUSH, tr("Theme")),
        Tile::Screenshot => (g::PICTURE, tr("Screenshot")),
        Tile::ColourPicker => (g::PICKER, tr("Colour picker")),
        Tile::NightLight => (g::NIGHT, tr("Night light")),
        Tile::DarkMode => (g::CONTRAST, tr("Dark mode")),
        Tile::Airplane => (g::AIRPLANE, tr("Airplane mode")),
        Tile::Hotspot => (g::HOTSPOT, tr("Hotspot")),
        Tile::Ethernet => (g::ETHERNET, tr("Ethernet")),
        Tile::BatterySaver => (g::LEAF, tr("Battery saver")),
        Tile::Microphones => (g::MIC_OFF, tr("Mute microphones")),
        Tile::Cast => (g::CAST, tr("Cast")),
        Tile::Project => (g::SCREEN, tr("Project")),
        Tile::Accessibility => (g::ACCESS, tr("Accessibility")),
    }
}
/// Where a right click leads: to the page Windows has for it, or else to the list of tiles.
fn page(t: Tile) -> Act {
    let page = match t {
        Tile::Network => "ms-settings:network",
        Tile::Bluetooth => DEVICES,
        Tile::Sound | Tile::Microphones => "ms-settings:sound",
        Tile::Power => "ms-settings:powersleep",
        Tile::Vpn => vpn::PAGE,
        Tile::NightLight => "ms-settings:nightlight",
        Tile::DarkMode => "ms-settings:personalization-colors",
        Tile::Airplane => ardor_platform::net::AIRPLANE_PAGE,
        Tile::Hotspot => ardor_platform::hotspot::PAGE,
        Tile::Ethernet => ardor_platform::ethernet::PAGE,
        Tile::BatterySaver => "ms-settings:batterysaver",
        Tile::Project => "ms-settings:display",
        Tile::Accessibility => "ms-settings:easeofaccess",
        _ => return Act::Open(What::Settings(Page::Quick)),
    };
    Act::Url(page.into())
}
/// Whether this computer has any use for it.
pub fn useful(st: &State, t: Tile) -> bool {
    t != Tile::BatterySaver || st.battery.is_some()
}
/// Those of one kind that are shown, in their order.
fn tiles(st: &State, wide: bool) -> Vec<Tile> {
    st.cfg.quick.tiles.iter().copied().filter(|t| st.cfg.quick.is_wide(*t) == wide && useful(st, *t)).collect()
}
const WIDE: (usize, f32) = (2, 62.0);
const SMALL: (usize, f32) = (4, 66.0);
/// What so many tiles take up, with the gap below them.
fn tiles_height(n: usize, (cols, h): (usize, f32)) -> f32 {
    match n.div_ceil(cols) {
        0 => 0.0,
        rows => rows as f32 * (h + 8.0) + 4.0,
    }
}
fn small_height(st: &State) -> f32 {
    let h = tiles_height(tiles(st, false).len(), SMALL);
    if !st.mixer {
        return h;
    }
    // The mixer takes their place, and has to fit into it.
    let h = h.max(tiles_height(8, SMALL));
    if open_list(st) {
        // What is above moves up to make room for the outputs.
        h.max((MIXER_HEAD + session_height(st) + MIXER_FOOT).min(MIXER_MOST))
    } else {
        h
    }
}

/// The drives that can be pulled out. With more of them there would be no room for the rest.
fn drives(st: &State) -> &[Drive] {
    let n = if st.cfg.quick.drives { st.drives.len().min(4) } else { 0 };
    &st.drives[..n]
}
fn drives_height(st: &State) -> f32 {
    drives(st).len() as f32 * 54.0
}
/// The icons in the background, and the last row.
fn foot_height(st: &State) -> f32 {
    match tray(st).len().div_ceil(TRAY_COLS) {
        0 => 36.0,
        rows => 28.0 + rows as f32 * 42.0 + 8.0 + 36.0,
    }
}

fn main_height(st: &State, ctx: Ctx) -> f32 {
    let sliders = 1.0 + brightness(st, ctx).is_some() as u8 as f32;
    PAD * 2.0 + tiles_height(tiles(st, true).len(), WIDE) + sliders * 48.0 + small_height(st) + drives_height(st) + foot_height(st)
}

pub fn size(st: &State, ctx: Ctx, q: Quick) -> (f32, f32) {
    let base = main_height(st, ctx);
    let h = match q {
        Quick::Main => base,
        // Pages open at the height of the main one, so that going into one does not make the panel jump.
        Quick::Wifi | Quick::Bluetooth | Quick::Vpn | Quick::Sound | Quick::Power | Quick::Battery => base.max(360.0),
        Quick::Aids => PAD * 2.0 + 48.0 + st.aids.0.len() as f32 * 48.0 + 46.0,
        Quick::Tray => (PAD * 2.0 + 48.0 + every_tray(st).len().max(1) as f32 * 46.0).min(500.0),
    };
    (W, h.min(ctx.h - 24.0))
}

pub fn draw(ui: &mut Ui, q: Quick) {
    let a = ui.p.area().inset(PAD, PAD);
    match q {
        Quick::Main => main(ui, a),
        Quick::Tray => {
            let mut a = a;
            head(ui, &mut a, tr("Show on the bar"), None);
            let n = every_tray(ui.st).len();
            if n == 0 {
                ui.center(tr("No tray icons"), a, 13.0, 400, ui.c.dim);
            } else {
                ui.out.body = Some((a, n as f32 * 46.0));
            }
        }
        Quick::Wifi => wifi(ui, a),
        Quick::Bluetooth => bluetooth(ui, a),
        Quick::Vpn => {
            let mut a = a;
            head(ui, &mut a, "VPN", None);
            ui.button(a.cut_bottom(36.0), Some(g::SETTINGS), tr("Windows settings"), Kind::Normal, page(Tile::Vpn));
            a.cut_bottom(10.0);
            let n = ui.st.net.vpns.len();
            if n == 0 {
                ui.empty(a, g::VPN, tr("No VPN is set up"), "");
            } else {
                ui.out.body = Some((a, n as f32 * 48.0));
            }
        }
        Quick::Aids => {
            let mut a = a;
            head(ui, &mut a, tr("Accessibility"), None);
            ui.button(a.cut_bottom(36.0), Some(g::SETTINGS), tr("Windows settings"), Kind::Normal, page(Tile::Accessibility));
            a.cut_bottom(10.0);
            ui.out.body = Some((a, ui.st.aids.0.len() as f32 * 48.0));
        }
        Quick::Sound => {
            let mut a = a;
            head(ui, &mut a, tr("Sound"), None);
            let st = ui.st;
            ui.out.body = Some((a, sound_height(st)));
        }
        Quick::Power => power(ui, a),
        Quick::Battery => battery_page(ui, a),
    }
}

fn head(ui: &mut Ui, a: &mut Rect, title: &str, switch: Option<(bool, Act)>) {
    let mut h = a.cut_top(36.0);
    a.cut_top(12.0);
    // A page reached from the settings leads back there; otherwise to the list of quick settings.
    let back = match ui.st.return_page {
        Some(p) => Act::Open(What::Settings(p)),
        None => Act::Open(What::Quick(Quick::Main)),
    };
    ui.icon_button(h.cut_left(34.0).center(32.0, 32.0), g::BACK, tr("Back"), back);
    h.cut_left(8.0);
    if let Some((on, act)) = switch {
        ui.toggle(h.cut_right(46.0), 0.0, 12.0, on, title, act);
    }
    ui.text(title, h, 15.0, 600, ui.c.text);
}

/// Where the icon circle, labels, and optional trailing arrow button sit inside a wide tile.
fn wide_parts(r: Rect, has_more: bool) -> (Rect, Rect, Option<Rect>) {
    let mut a = r;
    a.cut_left(11.0);
    let icon = a.cut_left(36.0).center(36.0, 36.0);
    a.cut_left(10.0);
    let more = if has_more {
        let b = a.cut_right(34.0);
        a.cut_right(4.0);
        Some(b)
    } else {
        a.cut_right(11.0);
        None
    };
    (icon, a, more)
}

/// A wide tile: the left part switches, the arrow leads further.
#[allow(clippy::too_many_arguments)]
fn wide(ui: &mut Ui, r: Rect, t: Tile, glyph: char, title: &str, sub: &str, on: bool, act: Act, more: Option<Act>) {
    let c = ui.c;
    if on {
        ui.chosen(r, 17.0, 0.24);
    } else {
        ui.plate(r, 17.0, c.card);
    }
    // Some have nothing to switch and only lead further.
    let role = if matches!(act, Act::Open(_) | Act::Url(_) | Act::ColorPicker) { Role::Button } else { Role::Toggle(on) };
    let s = ui.spot(r, &pair(title, sub), 17.0, act);
    s.role = role;
    s.alt = page(t);
    let (i, a, arrow) = wide_parts(r, more.is_some());
    ui.p.circle(i.cx(), i.cy(), 18.0, if on { c.accent } else { c.track });
    ui.p.icon(glyph, i, 16.0, if on { c.on_accent } else { c.text });
    if let (Some(m), Some(b)) = (more, arrow) {
        ui.p.icon(g::RIGHT, b, 11.0, c.dim);
        ui.spot(b, &pair(title, tr("more")), 17.0, m);
    }
    if sub.is_empty() {
        ui.text(title, rect(a.x, a.cy() - 9.0, a.w, 18.0), 13.0, 600, c.text);
    } else {
        ui.text(title, rect(a.x, a.cy() - 18.0, a.w, 18.0), 13.0, 600, c.text);
        ui.text(sub, rect(a.x, a.cy() + 1.0, a.w, 16.0), 11.5, 400, c.dim);
    }
}

fn small(ui: &mut Ui, r: Rect, t: Tile, glyph: char, label: &str, on: Option<bool>, act: Act) {
    let c = ui.c;
    let lit = on == Some(true);
    if lit {
        ui.p.fill(r, 15.0, c.accent);
    } else {
        ui.plate(r, 15.0, c.card);
    }
    ui.p.icon(glyph, rect(r.x, r.y + 9.0, r.w, 24.0), 17.0, if lit { c.on_accent } else { c.text });
    let name = rect(r.x + 2.0, r.bottom() - 25.0, r.w - 4.0, 16.0);
    // The same name as in the settings, or a shorter one where a language has no room for it.
    let short = if label == tr("Do not disturb") && ui.p.measure(label, 10.8, 400) > name.w { tr("Quiet") } else { label };
    // Some languages need a little more room. Smaller letters are a little wider in proportion.
    let size = (10.8 * (name.w - 1.0) / ui.p.measure(short, 10.8, 400)).clamp(9.6, 10.8);
    ui.center(short, name, size, 400, if lit { c.on_accent } else { c.dim });
    let s = ui.spot(r, label, 15.0, act);
    s.alt = page(t);
    if let Some(v) = on {
        if !matches!(s.act, Act::Open(_) | Act::Url(_)) {
            s.role = Role::Toggle(v);
        }
    }
}

fn state_sub(v: Option<bool>) -> &'static str {
    match v {
        Some(true) => tr("On"),
        Some(false) => tr("Off"),
        None => tr("Not available"),
    }
}

pub fn mode_name(m: Mode) -> &'static str {
    match m {
        Mode::Efficiency => tr("Efficiency"),
        Mode::Balanced => tr("Balanced"),
        Mode::Performance => tr("Performance"),
    }
}

/// What the tile says about the network: its name, unless it asks for a sign-in. Why there is no internet is in the list, here is
/// little room for it, and where the check of Windows is blocked every network would seem to have none. A connection that goes
/// through the Wi-Fi, such as a VPN, says nothing about the Wi-Fi itself.
fn network(st: &State) -> &str {
    let n = &st.net;
    let wifi = n.wifi_name.as_deref().filter(|s| !s.is_empty());
    match wifi {
        Some(name) if !n.wireless => name,
        _ if n.portal => tr("No internet"),
        _ => wifi.or(Some(n.name.as_str()).filter(|s| !s.is_empty())).unwrap_or(tr("Not connected")),
    }
}
fn wide_tile(ui: &mut Ui, r: Rect, t: Tile) {
    let (st, dark) = (ui.st, ui.c.dark);
    let n = &st.net;
    let open = |q: Quick| Act::Open(What::Quick(q));
    let (glyph, name) = tile(t);
    match t {
        Tile::Network => {
            let wifi_name = n.wifi_name.as_deref().filter(|s| !s.is_empty());
            let name = network(st);
            match n.wifi {
                Some(on) if n.wireless || wifi_name.is_some() || n.name.is_empty() => {
                    let glyph = if on {
                        if n.wireless {
                            net_glyph(st)
                        } else {
                            g::WIFI[n.bars.min(4) as usize]
                        }
                    } else {
                        g::WIFI[0]
                    };
                    wide(ui, r, t, glyph, "Wi-Fi", if on { name } else { tr("Off") }, on, Act::Wifi(!on), Some(open(Quick::Wifi)))
                }
                w => {
                    let act = if w.is_some() { open(Quick::Wifi) } else { page(t) };
                    wide(ui, r, t, net_glyph(st), tr("Network"), name, n.online, act, w.map(|_| open(Quick::Wifi)))
                }
            }
        }
        Tile::Bluetooth => {
            let on = n.bluetooth.unwrap_or(false);
            // Of several the one that needs charging first.
            let device = n.devices.iter().filter(|d| d.connected).min_by_key(|d| d.battery.unwrap_or(u8::MAX));
            let device = device.map(|d| d.battery.map_or(d.name.clone(), |v| format!("{} · {}", ardor_core::i18n::percent(v), d.name)));
            let sub = match &device {
                _ if n.bluetooth.is_none() => tr("Not available"),
                _ if !on => tr("Off"),
                Some(d) => d,
                None => tr("On"),
            };
            wide(ui, r, t, g::BLUETOOTH, "Bluetooth", sub, on, Act::Bluetooth(!on), n.bluetooth.map(|_| open(Quick::Bluetooth)));
        }
        Tile::Sound => {
            let out = st.sound.devices.iter().find(|d| d.id == st.sound.device);
            let glyph = if out.is_some_and(|d| d.headphones) { g::HEADPHONES } else { g::SPEAKER };
            wide(ui, r, t, glyph, tr("Sound"), out.map_or(tr("No output"), |d| &d.name), !st.sound.muted && out.is_some(), Act::Mute, Some(open(Quick::Sound)));
        }
        Tile::Power => {
            let plan = st.mode.map(mode_name).or(st.plans.iter().find(|p| p.active).map(|p| p.name.as_str())).unwrap_or("");
            let saver = st.battery.is_some_and(|b| b.saver) || st.mode == Some(Mode::Efficiency);
            wide(ui, r, t, if saver { g::LEAF } else { g::SPEED }, tr("Power"), plan, saver, open(Quick::Power), Some(open(Quick::Power)));
        }
        Tile::Vpn => {
            let on = n.vpns.iter().find(|v| v.connected);
            let sub = match &n.dialing {
                Some((_, connect)) => under_way(*connect),
                None => on.map_or(tr("Not connected"), |v| &v.name),
            };
            wide(ui, r, t, g::VPN, "VPN", sub, on.is_some(), dial(st), Some(open(Quick::Vpn)));
        }
        Tile::Quiet => {
            let on = st.cfg.alerts.do_not_disturb;
            wide(ui, r, t, glyph, name, state_sub(Some(on)), on, Act::Set(Rc::new(|c| c.alerts.do_not_disturb ^= true)), None);
        }
        Tile::Focus => {
            let focus = st.timers.focus();
            let left = focus.map(|t| t.shown().0);
            let sub = left.as_deref().unwrap_or(tr("Off"));
            wide(ui, r, t, glyph, name, sub, focus.is_some(), focus.map_or(Act::Focus, |t| Act::TimerStop(t.id)), None);
        }
        Tile::Theme => {
            let sub = if dark { tr("Dark") } else { tr("Light") };
            wide(ui, r, t, glyph, name, sub, dark, Act::Set(Rc::new(move |c| c.look.theme = if dark { Theme::Light } else { Theme::Dark })), None);
        }
        Tile::Screenshot => wide(ui, r, t, glyph, name, "", false, Act::Url("ms-screenclip:".into()), None),
        Tile::ColourPicker => wide(ui, r, t, glyph, name, "", false, Act::ColorPicker, None),
        Tile::NightLight => wide(ui, r, t, glyph, name, state_sub(st.night), st.night == Some(true), st.night.map_or(page(t), |on| Act::Night(!on)), None),
        Tile::DarkMode => {
            let sub = if st.all_dark { tr("Dark") } else { tr("Light") };
            wide(ui, r, t, glyph, name, sub, st.all_dark, Act::AllDark(!st.all_dark), None);
        }
        Tile::Airplane => wide(ui, r, t, glyph, name, state_sub(n.airplane), n.airplane == Some(true), n.airplane.map_or(page(t), |on| Act::Airplane(!on)), None),
        Tile::Hotspot => wide(ui, r, t, glyph, name, state_sub(n.hotspot), n.hotspot == Some(true), n.hotspot.map_or(page(t), |on| Act::Hotspot(!on)), None),
        Tile::Ethernet => wide(ui, r, t, glyph, name, state_sub(n.ethernet), n.ethernet == Some(true), n.ethernet.map_or(page(t), |on| Act::Ethernet(!on)), None),
        Tile::BatterySaver => {
            let on = st.battery.map(|b| b.saver);
            wide(ui, r, t, glyph, name, state_sub(on), on == Some(true), page(t), None);
        }
        Tile::Microphones => {
            let quiet = st.sound.quiet == Some(true);
            let sub = match st.sound.quiet {
                Some(true) => tr("Muted"),
                Some(false) => tr("On"),
                None => tr("Not available"),
            };
            wide(ui, r, t, if quiet { g::MIC_OFF } else { g::MIC }, tr("Microphone"), sub, quiet, st.sound.quiet.map_or(page(t), |on| Act::Quiet(!on)), None);
        }
        Tile::Cast => wide(ui, r, t, glyph, name, "", false, Act::Url("ms-settings-connectabledevices:devicediscovery".into()), None),
        Tile::Project => wide(ui, r, t, glyph, name, "", false, Act::Url(ardor_platform::util::system("DisplaySwitch.exe")), None),
        Tile::Accessibility => wide(ui, r, t, glyph, name, "", false, open(Quick::Aids), Some(page(t))),
    }
}

fn small_tile(ui: &mut Ui, r: Rect, t: Tile) {
    let (st, dark) = (ui.st, ui.c.dark);
    let n = &st.net;
    let open = |q: Quick| Act::Open(What::Quick(q));
    let (mut glyph, mut name) = tile(t);
    let (on, act) = match t {
        Tile::Network => {
            let wifi_name = n.wifi_name.as_deref().filter(|s| !s.is_empty());
            let wifi = n.wifi.is_some() && (n.wireless || wifi_name.is_some() || n.name.is_empty());
            if wifi {
                name = "Wi-Fi";
                glyph = if n.wifi == Some(true) {
                    if n.wireless {
                        net_glyph(st)
                    } else {
                        g::WIFI[n.bars.min(4) as usize]
                    }
                } else {
                    g::WIFI[0]
                };
            } else {
                glyph = net_glyph(st);
            }
            (Some(if wifi { n.wifi == Some(true) } else { n.online }), if n.wifi.is_some() { open(Quick::Wifi) } else { page(t) })
        }
        Tile::Bluetooth => (n.bluetooth, if n.bluetooth.is_some() { open(Quick::Bluetooth) } else { page(t) }),
        Tile::Sound => {
            let out = st.sound.devices.iter().find(|d| d.id == st.sound.device);
            glyph = if out.is_some_and(|d| d.headphones) { g::HEADPHONES } else { g::SPEAKER };
            (Some(!st.sound.muted && out.is_some()), open(Quick::Sound))
        }
        Tile::Power => {
            let saver = st.battery.is_some_and(|b| b.saver) || st.mode == Some(Mode::Efficiency);
            glyph = if saver { g::LEAF } else { g::SPEED };
            (Some(saver), open(Quick::Power))
        }
        Tile::Vpn => (Some(n.vpns.iter().any(|v| v.connected)), open(Quick::Vpn)),
        Tile::Quiet => (Some(st.cfg.alerts.do_not_disturb), Act::Set(Rc::new(|c| c.alerts.do_not_disturb ^= true))),
        Tile::Focus => {
            let on = st.timers.focus();
            (Some(on.is_some()), on.map_or(Act::Focus, |t| Act::TimerStop(t.id)))
        }
        Tile::Theme => {
            name = if dark { tr("Dark") } else { tr("Light") };
            (Some(dark), Act::Set(Rc::new(move |c| c.look.theme = if dark { Theme::Light } else { Theme::Dark })))
        }
        Tile::Screenshot => (None, Act::Url("ms-screenclip:".into())),
        Tile::ColourPicker => (None, Act::ColorPicker),
        Tile::NightLight => (st.night, st.night.map_or(page(t), |on| Act::Night(!on))),
        Tile::DarkMode => (Some(st.all_dark), Act::AllDark(!st.all_dark)),
        Tile::Airplane => (n.airplane, n.airplane.map_or(page(t), |on| Act::Airplane(!on))),
        Tile::Hotspot => (n.hotspot, n.hotspot.map_or(page(t), |on| Act::Hotspot(!on))),
        Tile::Ethernet => (n.ethernet, n.ethernet.map_or(page(t), |on| Act::Ethernet(!on))),
        // Windows lets nobody else switch it.
        Tile::BatterySaver => (st.battery.map(|b| b.saver), page(t)),
        Tile::Microphones => {
            let quiet = st.sound.quiet == Some(true);
            (glyph, name) = if quiet { (g::MIC_OFF, tr("Muted")) } else { (g::MIC, tr("Microphone")) };
            (st.sound.quiet, st.sound.quiet.map_or(page(t), |on| Act::Quiet(!on)))
        }
        Tile::Cast => (None, Act::Url("ms-settings-connectabledevices:devicediscovery".into())),
        Tile::Project => (None, Act::Url(ardor_platform::util::system("DisplaySwitch.exe"))),
        Tile::Accessibility => (None, Act::Open(What::Quick(Quick::Aids))),
    };
    small(ui, r, t, glyph, name, on, act);
}

fn small_tiles(ui: &mut Ui, mut a: Rect) {
    for row in tiles(ui.st, false).chunks(SMALL.0) {
        for (t, r) in row.iter().zip(a.cut_top(SMALL.1).columns(SMALL.0, 8.0)) {
            small_tile(ui, r, *t);
        }
        a.cut_top(8.0);
    }
}

/// What a slider is set to, at its end. The filled part may reach into the text, which changes its colour there.
fn level(ui: &mut Ui, r: Rect, v: f32, text: &str) {
    if !ui.st.cfg.quick.percent {
        return;
    }
    let (mut rest, c) = (r, ui.c);
    let full = rest.cut_left(r.h + (r.w - r.h) * v.clamp(0.0, 1.0));
    for (part, ink) in [(full, c.on_accent), (rest, c.text)] {
        ui.p.clip(part);
        ui.right(text, r.inset(14.0, 0.0), 12.5, 600, ink);
        ui.p.unclip();
    }
}

fn main(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    let all = tiles(st, true);
    let mut area = a.cut_top(tiles_height(all.len(), WIDE));
    for row in all.chunks(WIDE.0) {
        // One without a neighbour has the row for itself.
        for (t, r) in row.iter().zip(area.cut_top(WIDE.1).columns(row.len(), 8.0)) {
            wide_tile(ui, r, *t);
        }
        area.cut_top(8.0);
    }
    if let Some(s) = brightness(st, ui.ctx) {
        let r = a.cut_top(38.0);
        ui.slider(r, s.level, Some(g::SUN), tr("Brightness"), Slide::Brightness(s.monitor));
        level(ui, r, s.level, &percent(s.level));
        a.cut_top(10.0);
    }
    let mut volume = a.cut_top(38.0);
    let button = volume.cut_right(38.0);
    volume.cut_right(6.0);
    let loud = if st.sound.muted { 0.0 } else { st.sound.volume };
    ui.slider(volume, loud, Some(volume_glyph(st)), tr("Volume"), Slide::Volume).alt = Act::Open(What::Quick(Quick::Sound));
    level(ui, volume, loud, &if st.sound.muted { tr("Muted").to_string() } else { percent(loud) });
    a.cut_top(10.0);

    let label = tr("Volume mixer");
    let toggle = ui.icon_button(button, if st.mixer { g::UP } else { g::DOWN }, label, Act::Mixer);
    toggle.role = Role::Toggle(st.mixer);
    toggle.tip = Some(label.into());

    // Use the tile area so the volume control and the tray stay under the pointer.
    let all = small_height(st);
    let mut area = a.cut_top(all.min((a.h - drives_height(st) - foot_height(st)).max(SMALL.1)));
    if st.mixer {
        ui.text(label, area.cut_top(MIXER_HEAD).inset(4.0, 0.0), 12.5, 600, c.dim);
        area.cut_bottom(MIXER_FOOT);
        ui.out.body = Some((area, session_height(st)));
    } else if area.h < all - 1.0 {
        // A low screen has no room for all of them at once.
        area.cut_bottom(8.0);
        ui.out.body = Some((area, all - 12.0));
    } else {
        small_tiles(ui, area);
    }
    for d in drives(st) {
        drive(ui, a.cut_top(46.0), d);
        a.cut_top(8.0);
    }
    let icons = tray(st);
    if !icons.is_empty() {
        let mut heading = a.cut_top(28.0).inset(4.0, 0.0);
        let label = tr("Pin icons");
        let width = ui.p.measure(label, 13.0, 600) + 40.0;
        ui.button(heading.cut_right(width), Some(g::PIN), label, Kind::Normal, Act::Open(What::Quick(Quick::Tray)));
        ui.text(tr("In the background"), heading, 12.5, 600, c.dim);
        tray_rows(ui, &mut a, &icons, TRAY_COLS, true);
        a.cut_top(8.0);
    }
    let mut foot = a.cut_top(36.0);
    ui.icon_button(foot.cut_right(36.0), g::POWER, tr("Power"), Act::Open(What::Menu(Menu::Power)));
    ui.icon_button(foot.cut_right(36.0), g::SETTINGS, tr("Settings"), Act::Open(What::Settings(ui.st.settings_page)));
    ui.icon_button(foot.cut_right(36.0), g::LOCK, tr("Lock"), Act::Session(Session::Lock));
    if let Some(b) = &st.battery {
        let start = foot.x;
        draw_battery(ui.p, foot.cut_left(24.0), b, st.cfg.status.battery_style, battery_color(b, &c, c.text), &c);
        foot.cut_left(6.0);
        let left = b.minutes.map(|m| format!(" · {}", ardor_core::i18n::span(m as i64 * 60))).unwrap_or_default();
        let text = ardor_core::i18n::percent(b.percent) + &left;
        let w = ui.p.measure(&text, 12.5, 400) + 2.0;
        ui.text(&text, foot.cut_left(w), 12.5, 400, c.dim);
        foot.cut_left(14.0);
        let hit = rect(start, foot.y, foot.x - start, foot.h);
        let s = ui.spot(hit, tr("Battery details"), 12.0, Act::Open(What::Quick(Quick::Battery)));
        s.tip = Some(tr("Battery details").into());
    }
    if let Some(m) = st.in_use.microphone.first() {
        ui.p.icon(g::MIC, foot.cut_left(20.0), 14.0, c.warn);
        foot.cut_left(6.0);
        let name = st.app_name(m);
        let whole = tr("{} is listening").replace("{}", &name);
        // Next to the battery there is often only room for the name.
        ui.text(if ui.p.measure(&whole, 12.5, 400) <= foot.w { &whole } else { &name }, foot, 12.5, 400, c.dim);
    }
}

/// A click opens it, the button lets go of it.
fn drive(ui: &mut Ui, r: Rect, d: &Drive) {
    let c = ui.c;
    let (name, going) = (d.name(), ui.st.ejecting.contains(&d.number));
    let free = || d.free().map(|n| tr("{} free").replace("{}", &bytes(n))).unwrap_or_default();
    let sub = if going { tr("Ejecting…").into() } else { free() };
    ui.card(r);
    let mut q = r.inset(14.0, 0.0);
    ui.p.icon(g::USB, q.cut_left(20.0), 16.0, c.text);
    q.cut_left(12.0);
    let label = tr("Eject");
    let b = q.cut_right(ui.p.measure(label, 12.0, 600) + 24.0);
    let b = b.center(b.w, 28.0);
    q.cut_right(8.0);
    ui.text(&name, if sub.is_empty() { q } else { rect(q.x, q.y + 5.0, q.w, 19.0) }, 13.0, 600, c.text);
    ui.text(&sub, rect(q.x, q.y + 23.0, q.w, 16.0), 11.5, 400, c.dim);
    if let Some(first) = d.disks.first().filter(|_| !going) {
        ui.spot(r, &name, 16.0, Act::Url(format!("{}:\\", first.letter))).detail = sub;
        ui.plate(b, 10.0, c.track);
        ui.center(label, b, 12.0, 600, c.text);
        ui.spot(b, &pair(label, name), 10.0, Act::Eject(d.number));
    }
}

/// What the battery is doing, in words.
pub fn battery(b: &ardor_platform::power::Battery) -> String {
    if b.charging {
        tr("Charging").to_string()
    } else if b.plugged {
        tr("Plugged in").to_string()
    } else {
        b.minutes.map_or(tr("On battery").to_string(), |m| tr("{} left").replace("{}", &ardor_core::i18n::span(m as i64 * 60)))
    }
}

fn wifi(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let on = st.net.wifi.unwrap_or(false);
    head(ui, &mut a, "Wi-Fi", st.net.wifi.map(|on| (on, Act::Wifi(!on))));
    let mut foot = a.cut_bottom(36.0);
    if st.net.blocked {
        let new = foot.cut_left(152.0);
        foot.cut_left(8.0);
        ui.button(new, None, tr("Windows networks"), Kind::Normal, Act::Url("ms-availablenetworks:".into()));
    } else if on {
        let refresh = foot.cut_left(132.0);
        foot.cut_left(8.0);
        if st.net.scanning {
            ui.button(refresh, None, tr("Refreshing…"), Kind::Quiet, Act::None).glow = None;
        } else {
            ui.button(refresh, Some(g::REFRESH), tr("Refresh"), Kind::Normal, Act::RefreshWifi);
        }
    }
    ui.button(foot, None, tr("Network settings"), Kind::Normal, Act::Url("ms-settings:network-wifi".into()));
    a.cut_bottom(10.0);
    if !on {
        ui.empty(a, g::WIFI[0], tr("Wi-Fi is off"), "");
    } else {
        if st.net.blocked {
            ui.text(tr("Saved networks"), a.cut_top(20.0), 11.5, 600, ui.c.dim);
            a.cut_top(6.0);
        }
        if st.net.networks.is_empty() {
            if st.net.blocked {
                ui.empty(a, g::PLACE, tr("Windows hides the network list"), tr("Allow location access for desktop apps"));
            } else {
                ui.empty(a, g::WIFI[4], tr("Looking for networks…"), "");
            }
        } else {
            let ask = st.wifi_ask.as_deref().is_some_and(|ssid| st.net.networks.iter().any(|w| w.ssid == ssid));
            let more = ask as usize + st.net.networks.iter().filter(|w| opened(st, w)).count();
            ui.out.body = Some((a, st.net.networks.len() as f32 * 48.0 + more as f32 * 46.0));
        }
    }
}

/// What a click on a paired device does. Only headphones and speakers can be asked, and one that was asked is left alone
/// until it has answered. Windows knows more about the others.
fn device(st: &State, d: &Bluetooth) -> Option<Act> {
    match st.net.asked(d) {
        Some(a) if !a.failed => None,
        _ if d.audio => Some(Act::Device(d.container, !d.connected)),
        _ => Some(Act::Url(DEVICES.into())),
    }
}

/// Whether there are buttons under a network: when the one in use was clicked, and when a saved one could not be joined.
/// Its password may have changed, and Windows asks for the new one only after the old one is forgotten.
fn opened(st: &State, w: &Wifi) -> bool {
    let is = |n: &Option<String>| n.as_deref() == Some(&w.ssid);
    !is(&st.net.joining) && ((w.connected || w.known) && is(&st.wifi_open) || w.known && is(&st.net.failed))
}

/// What a click on a network does. The one in use is not given up before somebody has seen what the button says,
/// and one that is being joined is left alone.
fn click(st: &State, w: &Wifi) -> Option<Act> {
    match () {
        _ if st.net.joining.as_deref() == Some(&w.ssid) => None,
        _ if w.connected => Some(Act::Network(w.ssid.clone())),
        _ => Some(Act::Connect(w.ssid.clone(), w.secure && !w.known)),
    }
}

/// What a click on the tile does: with a single VPN there is nothing to choose.
fn dial(st: &State) -> Act {
    let all = &st.net.vpns;
    match (all.iter().find(|v| v.connected), all.as_slice()) {
        _ if st.net.dialing.is_some() => Act::Open(What::Quick(Quick::Vpn)),
        (Some(v), _) if v.managed => Act::Vpn(v.name.clone(), false),
        // A VPN of another program connects itself, so the tile only opens the list.
        (Some(_), _) => Act::Open(What::Quick(Quick::Vpn)),
        (_, [v]) if v.managed => Act::Vpn(v.name.clone(), true),
        (_, []) => page(Tile::Vpn),
        _ => Act::Open(What::Quick(Quick::Vpn)),
    }
}

/// Whether the question to forget this device is under it.
fn unpairing(st: &State, d: &Bluetooth) -> bool {
    st.unpair_ask.as_ref() == Some(&d.ids)
}

fn bluetooth(ui: &mut Ui, mut a: Rect) {
    let st = ui.st;
    let on = st.net.bluetooth.unwrap_or(false);
    head(ui, &mut a, "Bluetooth", st.net.bluetooth.map(|on| (on, Act::Bluetooth(!on))));
    let foot = a.cut_bottom(36.0);
    ui.button(foot, Some(g::ADD), tr("Devices"), Kind::Normal, Act::Url(DEVICES.into()));
    a.cut_bottom(10.0);
    let mice = st.net.mice().count();
    if mice == 0 && !on {
        ui.empty(a, g::BLUETOOTH, tr("Bluetooth is off"), "");
    } else if mice == 0 && st.net.devices.is_empty() {
        ui.empty(a, g::BLUETOOTH, tr("No paired devices"), "");
    } else {
        let asking = st.net.devices.iter().filter(|d| unpairing(st, d)).count();
        ui.out.body = Some((a, (mice + st.net.devices.len()) as f32 * 48.0 + asking as f32 * 46.0));
    }
}

fn power(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    head(ui, &mut a, tr("Power"), None);
    if let Some(b) = &st.battery {
        let mut r = a.cut_top(64.0);
        a.cut_top(12.0);
        ui.card(r);
        r = r.inset(16.0, 0.0);
        let ring = r.cut_left(44.0);
        let col = battery_color(b, &c, c.good);
        ui.p.ring(ring.cx(), ring.cy(), 18.0, 4.5, b.percent as f32 / 100.0, col, c.track);
        r.cut_left(12.0);
        ui.text(&ardor_core::i18n::percent(b.percent), rect(r.x, r.cy() - 21.0, r.w, 22.0), 17.0, 600, c.text);
        ui.text(&battery(b), rect(r.x, r.cy() + 2.0, r.w, 18.0), 12.5, 400, c.dim);
    }
    if let Some(m) = st.mode {
        ui.text(tr("Mode"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
        let items: Vec<_> = [Mode::Efficiency, Mode::Balanced, Mode::Performance].into_iter().map(|x| (mode_name(x).to_string(), x == m, Act::Mode(x))).collect();
        ui.segments(a.cut_top(40.0), &items);
        a.cut_top(12.0);
    }
    ui.text(tr("Plan"), a.cut_top(28.0).inset(4.0, 0.0), 12.5, 600, c.dim);
    ui.button(a.cut_bottom(36.0), None, tr("Power settings"), Kind::Normal, Act::Url("ms-settings:powersleep".into()));
    a.cut_bottom(8.0);
    ui.out.body = Some((a, st.plans.len() as f32 * 42.0));
}

/// How the battery stands, its health and what it is, and a notice when the charger is slow.
fn battery_page(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    head(ui, &mut a, tr("Battery"), None);
    let Some(b) = &st.battery else {
        ui.empty(a, g::POWER, tr("No battery"), "");
        return;
    };
    let mut r = a.cut_top(64.0);
    a.cut_top(12.0);
    ui.card(r);
    r = r.inset(16.0, 0.0);
    let ring = r.cut_left(44.0);
    let col = battery_color(b, &c, c.good);
    ui.p.ring(ring.cx(), ring.cy(), 18.0, 4.5, b.percent as f32 / 100.0, col, c.track);
    r.cut_left(12.0);
    ui.text(&ardor_core::i18n::percent(b.percent), rect(r.x, r.cy() - 21.0, r.w, 22.0), 17.0, 600, c.text);
    ui.text(&battery(b), rect(r.x, r.cy() + 2.0, r.w, 18.0), 12.5, 400, c.dim);
    if ardor_platform::power::slow_charge(b) {
        let w = a.cut_top(44.0);
        ui.card(w);
        ui.p.icon(g::SPEED, rect(w.x + 12.0, w.cy() - 9.0, 18.0, 18.0), 14.0, c.warn);
        ui.text(tr("Slow charger connected"), rect(w.x + 38.0, w.y + 5.0, w.w - 50.0, 17.0), 12.5, 600, c.warn);
        ui.text(tr("Charging is slower than usual for this battery"), rect(w.x + 38.0, w.y + 22.0, w.w - 50.0, 16.0), 11.0, 400, c.dim);
        a.cut_top(10.0);
    }
    ui.button(a.cut_bottom(36.0), None, tr("Power settings"), Kind::Normal, Act::Url("ms-settings:powersleep".into()));
    a.cut_bottom(8.0);
    let rows = battery_detail_rows(st);
    let height = if rows.is_empty() { 34.0 } else { rows.len() as f32 * 40.0 };
    ui.out.body = Some((a, height));
}

/// The rows of the battery details that are known at the moment.
fn battery_detail_rows(st: &State) -> Vec<(String, String)> {
    let Some(info) = &st.battery_info else { return vec![] };
    let mut rows = vec![];
    if let Some(h) = info.health() {
        rows.push((tr("Battery health").to_string(), format!("{:.0}%", h)));
    }
    let wh = |mwh: u64| format!("{:.1} Wh", mwh as f32 / 1000.0);
    if let Some(m) = info.design_mwh {
        rows.push((tr("Design capacity").to_string(), wh(m)));
    }
    if let Some(m) = info.full_mwh {
        rows.push((tr("Full charge capacity").to_string(), wh(m)));
    }
    if let Some(n) = info.cycle_count {
        rows.push((tr("Cycle count").to_string(), n.to_string()));
    }
    for (name, value) in [(tr("Manufacturer"), &info.manufacturer), (tr("Model"), &info.model), (tr("Chemistry"), &info.chemistry)] {
        if !value.is_empty() {
            rows.push((name.to_string(), value.clone()));
        }
    }
    rows
}

fn choice(ui: &mut Ui, r: Rect, label: &str, on: bool, act: Act) {
    let c = ui.c;
    if on {
        ui.chosen(r, 12.0, 0.22);
    } else {
        ui.plate(r, 12.0, c.card);
    }
    let mut a = r.inset(14.0, 0.0);
    if on {
        ui.p.icon(g::CHECK, a.cut_right(20.0), 13.0, c.accent);
    }
    ui.text(label, a, 13.0, if on { 600 } else { 400 }, c.text);
    ui.spot(r, label, 12.0, act).role = Role::Radio(on);
}

pub fn body(ui: &mut Ui, q: Quick) {
    let (st, c) = (ui.st, ui.c);
    let mut a = ui.p.area();
    match q {
        Quick::Tray => {
            for i in every_tray(st) {
                let r = a.cut_top(46.0).inset(0.0, 2.0);
                let key = st.tray_cfg_key(i);
                let label = tray_label(st, i);
                let on = st.cfg.bar.tray_pins.contains(&key);
                let hidden = st.cfg.bar.tray_hidden.contains(&key);
                ui.plate(r, 13.0, c.card);
                let mut row = r.inset(12.0, 0.0);
                if hidden {
                    let label = tr("Show again");
                    let w = ui.p.measure(label, 13.0, 600) + 24.0;
                    ui.button(row.cut_right(w).center(w, 28.0), None, label, Kind::Normal, toggle_hidden(key));
                    row.cut_right(8.0);
                } else {
                    ui.toggle(r, 12.0, 13.0, on, &label, toggle_pin(key.clone()));
                    row.cut_right(50.0);
                    ui.icon_button(row.cut_right(28.0).center(28.0, 28.0), g::HIDE, tr("Hide this icon"), toggle_hidden(key.clone())).tip = Some(tr("Hide this icon").into());
                    if on && !st.edge_on(ui.ctx.monitor).upright() {
                        let (r, on, label) = (row.cut_right(28.0).center(28.0, 28.0), st.cfg.bar.has_tray_words(&key), tr("Show its text on the bar"));
                        ui.p.icon(g::TEXT, r, 15.0, if on { c.accent } else { c.dim });
                        let s = ui.spot(r, label, 14.0, toggle_words(key));
                        (s.role, s.tip) = (Role::Toggle(on), Some(label.into()));
                    }
                    row.cut_right(6.0);
                }
                ui.picture(&IconRef::File(format!("tray:{i}")), row.cut_left(22.0).center(16.0, 16.0));
                row.cut_left(10.0);
                ui.text(&label, row, 13.0, 500, if hidden { c.dim } else { c.text });
            }
        }
        Quick::Wifi => {
            for w in &st.net.networks {
                let r = a.cut_top(48.0).inset(0.0, 2.0);
                let act = click(st, w);
                let joining = act.is_none();
                // With a cable in, that is what leads to the internet or not.
                let why = cut_off(st).filter(|_| w.connected && st.net.wireless);
                if let Some(act) = act {
                    let s = ui.spot(r, &w.ssid, 12.0, act);
                    (s.role, s.detail) = (Role::Radio(w.connected), why.unwrap_or_default().into());
                    s.alt = if w.connected || w.known { Act::Network(w.ssid.clone()) } else { Act::Url("ms-settings:network-wifi".into()) };
                }
                let mut r = r.inset(12.0, 0.0);
                ui.p.icon(g::WIFI[(w.signal as usize / 25).clamp(1, 4)], r.cut_left(20.0), 16.0, if w.connected { c.accent } else { c.text });
                r.cut_left(12.0);
                if w.connected || w.known {
                    let info = r.cut_right(28.0).center(26.0, 26.0);
                    ui.plate(info, 8.0, c.well);
                    ui.icon_button(info, g::SETTINGS, tr("Network settings"), Act::Url("ms-settings:network-wifi".into()));
                    r.cut_right(8.0);
                }
                if w.secure {
                    ui.p.icon(g::LOCK, r.cut_right(18.0), 11.0, c.faint);
                }
                if joining {
                    ui.text(&w.ssid, rect(r.x, r.y + 4.0, r.w, 20.0), 13.0, 600, c.text);
                    ui.text(tr("Connecting…"), rect(r.x, r.y + 22.0, r.w, 16.0), 11.5, 400, c.dim);
                } else if w.connected {
                    if why.is_some() && st.net.portal {
                        let b = r.cut_right(ui.p.measure(tr("Sign in"), 13.0, 600) + 28.0);
                        ui.button(b.center(b.w, 30.0), None, tr("Sign in"), Kind::Primary, Act::Url(PORTAL.into()));
                        r.cut_right(8.0);
                    }
                    ui.text(&w.ssid, rect(r.x, r.y + 4.0, r.w, 20.0), 13.0, 600, c.text);
                    ui.text(why.unwrap_or(tr("Connected")), rect(r.x, r.y + 22.0, r.w, 16.0), 11.5, 400, if why.is_some() && st.net.portal { c.warn } else { c.dim });
                } else if st.net.failed.as_deref() == Some(&w.ssid) {
                    ui.text(&w.ssid, rect(r.x, r.y + 4.0, r.w, 20.0), 13.0, 400, c.text);
                    ui.text(tr("Could not connect"), rect(r.x, r.y + 22.0, r.w, 16.0), 11.5, 400, c.warn);
                } else {
                    ui.text(&w.ssid, r, 13.0, 400, c.text);
                }
                if opened(st, w) {
                    let mut f = a.cut_top(46.0).inset(0.0, 4.0);
                    if st.wifi_forget.as_deref() == Some(&w.ssid) {
                        ui.button(f.cut_right(84.0), None, tr("Forget"), Kind::Primary, Act::Forget(w.ssid.clone()));
                        f.cut_right(8.0);
                        ui.button(f.cut_right(84.0), None, tr("Cancel"), Kind::Normal, Act::AskForget(None));
                        f.cut_right(8.0);
                        f.cut_left(12.0);
                        ui.text(tr("Forget this network?"), f, 13.0, 400, c.text);
                    } else {
                        if w.connected {
                            let half = if w.known { (f.w - 8.0) / 2.0 } else { f.w };
                            ui.button(f.cut_left(half), None, tr("Disconnect"), Kind::Normal, Act::Disconnect);
                            f.cut_left(8.0);
                        }
                        if w.known {
                            ui.button(f, None, tr("Forget"), Kind::Normal, Act::AskForget(Some(w.ssid.clone())));
                        }
                    }
                }
                if st.wifi_ask.as_deref() == Some(&w.ssid) {
                    let mut f = a.cut_top(46.0).inset(0.0, 4.0);
                    ui.button(f.cut_right(90.0), None, tr("Connect"), Kind::Primary, Act::Submit(Field::WifiPassword));
                    f.cut_right(4.0);
                    let eye = f.cut_right(34.0);
                    ui.icon_button(eye, if st.wifi_show { g::HIDE } else { g::SEE }, tr("Show password"), Act::ShowPassword).role = Role::Toggle(st.wifi_show);
                    f.cut_right(4.0);
                    ui.field(f, Field::WifiPassword, tr("Password"), Some(g::KEY), 13.0);
                }
            }
        }
        Quick::Bluetooth => {
            for d in st.net.mice() {
                let r = a.cut_top(48.0).inset(0.0, 2.0);
                line(ui, r, (Tile::Bluetooth, device_glyph(d.kind)), &d.name, ("USB · 2.4 GHz", c.dim), true, d.battery, None);
            }
            for d in &st.net.devices {
                let mut r = a.cut_top(48.0).inset(0.0, 2.0);
                let mut bin = r.cut_right(34.0);
                bin.cut_right(4.0);
                let (sub, col) = match st.net.asked(d) {
                    Some(a) if !a.failed => (under_way(a.connect), c.dim),
                    Some(a) => (if a.connect { tr("Could not connect") } else { tr("That did not work") }, c.warn),
                    None => (if d.connected { tr("Connected") } else { tr("Paired") }, c.dim),
                };
                line(ui, r, (Tile::Bluetooth, device_glyph(d.kind)), &d.name, (sub, col), d.connected, d.battery, device(st, d));
                let asking = unpairing(st, d);
                let toggle = Act::AskUnpair((!asking).then(|| d.ids.clone()));
                ui.icon_button(bin.center(30.0, 30.0), g::DELETE, tr("Forget"), toggle).detail = d.name.clone();
                if asking {
                    let mut f = a.cut_top(46.0).inset(0.0, 4.0);
                    ui.button(f.cut_right(84.0), None, tr("Forget"), Kind::Primary, Act::Unpair(d.ids.clone()));
                    f.cut_right(8.0);
                    ui.button(f.cut_right(84.0), None, tr("Cancel"), Kind::Normal, Act::AskUnpair(None));
                    f.cut_right(8.0);
                    f.cut_left(12.0);
                    ui.text(tr("Forget this device?"), f, 13.0, 400, c.text);
                }
            }
        }
        Quick::Vpn => {
            for v in &st.net.vpns {
                let r = a.cut_top(48.0).inset(0.0, 2.0);
                let (sub, act) = if !v.managed {
                    (if v.connected { tr("Connected") } else { tr("Not connected") }, None)
                } else {
                    match &st.net.dialing {
                        Some((name, connect)) if *name == v.name => (under_way(*connect), None),
                        _ => (if v.connected { tr("Connected") } else { tr("Not connected") }, Some(Act::Vpn(v.name.clone(), !v.connected))),
                    }
                };
                line(ui, r, (Tile::Vpn, g::VPN), &v.name, (sub, c.dim), v.connected, None, act);
            }
        }
        Quick::Aids => {
            for s in &st.aids.0 {
                aid(ui, a.cut_top(48.0).inset(0.0, 2.0), s);
            }
        }
        Quick::Sound => {
            let mut master = a.cut_top(38.0);
            let mute_btn = master.cut_left(38.0);
            master.cut_left(6.0);
            let mut_spot = ui.icon_button(mute_btn, volume_glyph(st), if st.sound.muted { tr("Unmute") } else { tr("Mute") }, Act::Mute);
            mut_spot.role = Role::Toggle(st.sound.muted);
            let loud = if st.sound.muted { 0.0 } else { st.sound.volume };
            ui.slider(master, loud, None, tr("Volume"), Slide::Volume);
            level(ui, master, loud, &if st.sound.muted { tr("Muted").to_string() } else { percent(loud) });
            a.cut_top(10.0);
            part(ui, a.cut_top(28.0), tr("Apps"), "ms-settings:apps-volume");
            a.cut_top(4.0);
            let used = session_height(st);
            sessions(ui, a.cut_top(used));
            a.cut_top(12.0);
            // Windows also has spatial sound, and an output of its own for each app.
            part(ui, a.cut_top(28.0), tr("Play through"), "ms-settings:sound");
            let folded = st.sound.devices.len() > 1 && !st.output_list;
            if folded {
                // With several outputs only the one in use shows; a click opens the list.
                let r = a.cut_top(44.0).inset(0.0, 2.0);
                let name = st.sound.devices.iter().find(|d| d.id == st.sound.device).map_or(tr("No output"), |d| &d.name);
                ui.plate(r, 12.0, c.card);
                let mut q = r.inset(14.0, 0.0);
                ui.p.icon(if st.output_list { g::UP } else { g::DOWN }, q.cut_right(20.0), 11.0, c.dim);
                ui.text(name, q, 13.0, 600, c.text);
                let s = ui.spot(r, tr("Play through"), 12.0, Act::OutputList);
                s.role = Role::Toggle(st.output_list);
                s.detail = name.into();
            } else {
                for d in &st.sound.devices {
                    let r = a.cut_top(44.0).inset(0.0, 2.0);
                    choice(ui, r, &d.name, d.id == st.sound.device, Act::Output(d.id.clone()));
                }
            }
        }
        Quick::Power => {
            for p in &st.plans {
                choice(ui, a.cut_top(42.0).inset(0.0, 2.0), &p.name, p.active, Act::Plan(p.id));
            }
        }
        Quick::Battery => {
            if st.battery_info_loading && st.battery_info.is_none() {
                ui.center(tr("Reading battery details…"), a.cut_top(34.0), 12.5, 400, c.dim);
            } else if st.battery_info.is_none() {
                ui.center(tr("Battery details are not available"), a.cut_top(34.0), 12.5, 400, c.dim);
            }
            for (name, value) in battery_detail_rows(st) {
                let r = a.cut_top(40.0).inset(0.0, 2.0);
                ui.plate(r, 12.0, c.card);
                let mut q = r.inset(14.0, 0.0);
                let w = ui.p.measure(&value, 12.5, 600) + 4.0;
                ui.right(&value, q.cut_right(w), 12.5, 600, c.text);
                ui.text(&name, q, 12.5, 400, c.dim);
            }
        }
        Quick::Main if st.mixer => sessions(ui, a),
        Quick::Main => small_tiles(ui, a),
    }
}

fn aid(ui: &mut Ui, r: Rect, s: &Switch) {
    let c = ui.c;
    let (glyph, name) = match s.aid {
        Aid::Magnifier => (g::ZOOM, tr("Magnifier")),
        Aid::ColourFilters => (g::COLOUR, tr("Colour filters")),
        Aid::Narrator => (g::SPEAKER, tr("Narrator")),
        Aid::LiveCaptions => (g::CAPTIONS, tr("Live captions")),
        Aid::StickyKeys => (g::SHIFT, tr("Sticky keys")),
        Aid::Keyboard => (g::KEYBOARD, tr("On-screen keyboard")),
    };
    let page = Act::Url(aids::page(s.aid).into());
    let sub = match () {
        _ if s.failed => Some((tr("That did not work"), c.warn)),
        _ if !s.ours => Some((tr("Windows settings"), c.dim)),
        _ => None,
    };
    let mut q = r.inset(12.0, 0.0);
    ui.p.icon(glyph, q.cut_left(20.0), 15.0, if s.on { c.accent } else { c.dim });
    q.cut_left(12.0);
    if s.ours {
        ui.toggle(r, 12.0, 12.0, s.on, name, Act::Aid(s.aid, !s.on));
        q.cut_right(50.0);
    } else {
        ui.p.icon(g::RIGHT, q.cut_right(12.0), 11.0, c.faint);
        ui.spot(r, name, 12.0, page.clone());
        q.cut_right(8.0);
    }
    if let Some(spot) = ui.out.spots.last_mut() {
        spot.alt = page;
        spot.detail = sub.map_or(String::new(), |s| s.0.into());
    }
    if let Some((sub, col)) = sub {
        ui.text(name, rect(q.x, q.y + 4.0, q.w, 20.0), 13.0, 600, c.text);
        ui.text(sub, rect(q.x, q.y + 22.0, q.w, 16.0), 11.5, 400, col);
    } else {
        ui.text(name, q, 13.0, 600, c.text);
    }
}

/// A heading with the way to the page of Windows that can do more.
fn part(ui: &mut Ui, r: Rect, title: &str, page: &str) {
    let mut r = r.inset(4.0, 0.0);
    let more = tr("Windows settings");
    let b = ui.icon_button(r.cut_right(28.0).center(28.0, 28.0), g::SETTINGS, &pair(title, more), Act::Url(page.into()));
    b.tip = Some(more.into());
    ui.text(title, r, 12.5, 600, ui.c.dim);
}

fn under_way(connect: bool) -> &'static str {
    if connect {
        tr("Connecting…")
    } else {
        tr("Disconnecting…")
    }
}
/// Something that can be connected, and how things stand. Without anything to do it is left alone.
#[allow(clippy::too_many_arguments)]
fn line(ui: &mut Ui, r: Rect, (t, glyph): (Tile, char), name: &str, (sub, col): (&str, ardor_core::color::Color), on: bool, battery: Option<u8>, act: Option<Act>) {
    let c = ui.c;
    let mut q = r.inset(12.0, 0.0);
    ui.p.icon(glyph, q.cut_left(20.0), 15.0, if on { c.accent } else { c.dim });
    q.cut_left(12.0);
    match &act {
        Some(Act::Device(_, connect) | Act::Vpn(_, connect)) => {
            let label = if *connect { tr("Connect") } else { tr("Disconnect") };
            let b = q.cut_right(ui.p.measure(label, 12.0, 600) + 22.0);
            let b = b.center(b.w, 28.0);
            ui.plate(b, 10.0, c.track);
            ui.center(label, b, 12.0, 600, c.text);
        }
        Some(_) => ui.p.icon(g::RIGHT, q.cut_right(12.0), 11.0, c.faint),
        None => {}
    }
    if let Some(b) = battery {
        q.cut_right(if act.is_some() { 10.0 } else { 0.0 });
        ui.right(&ardor_core::i18n::percent(b), q.cut_right(44.0), 12.5, 600, device_color(b, &c));
    }
    q.cut_right(8.0);
    ui.text(name, rect(q.x, q.y + 4.0, q.w, 20.0), 13.0, 600, c.text);
    ui.text(sub, rect(q.x, q.y + 22.0, q.w, 16.0), 11.5, 400, col);
    if let Some(act) = act {
        let s = ui.spot(r, name, 12.0, act);
        s.detail = sub.into();
        s.alt = page(t);
    }
}

/// How high one line in the list of outputs is.
const OUTPUT: f32 = 38.0;
/// What is above and below the programs, and how high all of it gets at most.
const MIXER_HEAD: f32 = 28.0;
const MIXER_FOOT: f32 = 12.0;
const MIXER_MOST: f32 = 400.0;
/// The output that was chosen for a program, if its list is open. Before that is known it is `Some(None)`.
fn outputs<'a>(st: &'a State, s: &ardor_platform::audio::Session) -> Option<Option<&'a str>> {
    st.outputs.as_ref().filter(|o| o.0 == s.exe && movable(st, s)).map(|o| o.1.as_deref())
}
/// Whether there is another output for it. System sounds always go where Windows does.
fn movable(st: &State, s: &ardor_platform::audio::Session) -> bool {
    st.sound.devices.len() > 1 && !s.exe.is_empty()
}
/// Whether the outputs for one of the programs are shown.
fn open_list(st: &State) -> bool {
    st.sound.sessions.iter().any(|s| outputs(st, s).is_some())
}

/// The height of the sound page: the list of outputs folds to the one in use when there is a choice.
fn sound_height(st: &State) -> f32 {
    let rows = if st.sound.devices.len() > 1 && !st.output_list { 1.0 } else { st.sound.devices.len() as f32 };
    48.0 + 28.0 + rows * 44.0 + 44.0 + session_height(st)
}

fn session_height(st: &State) -> f32 {
    let list = if open_list(st) { st.sound.devices.len() as f32 + 1.0 } else { 0.0 };
    st.sound.sessions.len().max(1) as f32 * 56.0 + list * OUTPUT
}

fn sessions(ui: &mut Ui, mut a: Rect) {
    let (st, c) = (ui.st, ui.c);
    if st.sound.sessions.is_empty() {
        ui.text(tr("Nothing is playing"), a.cut_top(40.0).inset(4.0, 0.0), 13.0, 400, c.faint);
    }
    // Playing apps surface first so noisy ones are immediate to find; system sounds stay last.
    let mut ordered: Vec<_> = st.sound.sessions.iter().collect();
    ordered.sort_by_key(|s| match (s.exe.is_empty(), s.muted, s.playing) {
        (true, _, _) => 3,
        (false, false, true) => 0,
        (false, false, false) => 1,
        (false, true, _) => 2,
    });
    for s in ordered {
        let mut r = a.cut_top(56.0).inset(4.0, 2.0);
        let name = if s.exe.is_empty() { tr("System sounds").to_string() } else { st.app_name(&s.exe) };
        let i = r.cut_left(32.0).center(30.0, 30.0);
        if s.exe.is_empty() {
            ui.p.icon(g::SPEAKER, i, 18.0, if s.muted { c.faint } else { c.dim });
        } else {
            ui.picture(&IconRef::App(s.exe.clone()), i);
        }
        if s.muted {
            let badge = rect(i.right() - 12.0, i.bottom() - 12.0, 14.0, 14.0);
            ui.p.circle(badge.cx(), badge.cy(), 7.0, c.warn);
            ui.p.icon(g::MUTE, badge, 8.5, c.on_accent);
        }
        ui.spot(i, &format!("{} {name}", if s.muted { tr("Unmute") } else { tr("Mute") }), 9.0, Act::MuteApp(s.exe.clone(), !s.muted)).role = Role::Toggle(s.muted);
        r.cut_left(12.0);
        let list = outputs(st, s);
        if movable(st, s) {
            let b = r.cut_right(28.0).center(28.0, 28.0);
            let label = pair(&name, tr("Play through"));
            let toggle = ui.icon_button(b, if list.is_some() { g::UP } else { g::DOWN }, &label, Act::Outputs(s.exe.clone()));
            toggle.role = Role::Toggle(list.is_some());
            toggle.tip = Some(tr("Play through").into());
            r.cut_right(8.0);
        }
        let mut top = r.cut_top(24.0);
        ui.right(&if s.muted { tr("Muted").to_string() } else { percent(s.volume) }, top.cut_right(64.0), 11.5, 400, if s.muted { c.warn } else { c.dim });
        if s.playing && !s.muted {
            let dot = top.cut_left(10.0);
            ui.p.circle(dot.x + 3.0, dot.cy(), 3.0, c.accent);
        }
        ui.text(&name, top, 12.5, 600, if s.muted { c.dim } else { c.text });
        // The handle reaches past the end of the line, which leaves it that much room.
        let line = rect(r.x, r.y, r.w - 3.0, 18.0);
        let v = if s.muted { 0.0 } else { s.volume };
        let b = rect(line.x, line.cy() - 3.0, line.w, 6.0);
        let bar_col = if s.muted { c.dim } else { c.accent };
        ui.p.fill(b, 3.0, c.track);
        ui.p.fill(rect(b.x, b.y, (b.w * v).max(6.0), 6.0), 3.0, bar_col);
        ui.p.circle(b.x + b.w * v, b.cy(), 7.0, bar_col.mix(c.text, 0.35));
        let slider = ui.spot(line, &name, 0.0, Act::Slide(Slide::App(s.exe.clone())));
        slider.role = Role::Slider;
        slider.glow = None;
        slider.value = v;
        if let Some(chosen) = list {
            let from = a.y;
            let all = std::iter::once(("", tr("Automatic"))).chain(st.sound.devices.iter().map(|d| (d.id.as_str(), d.name.as_str())));
            for (id, label) in all {
                let mut r = a.cut_top(OUTPUT).inset(0.0, 2.0);
                r.cut_left(48.0);
                choice(ui, r, label, chosen == Some(id), Act::PlayThrough(s.exe.clone(), id.into()));
            }
            // The list may open below the edge.
            ui.out.centre = Some(rect(a.x, from - 56.0, a.w, a.y - from + 56.0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_paired_device_answers_a_click() {
        let look = ardor_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        let (phones, mouse) = (Bluetooth { container: 1, audio: true, ..Default::default() }, Bluetooth { container: 2, ..Default::default() });
        assert!(matches!(device(&st, &phones), Some(Act::Device(1, true))));
        assert!(matches!(device(&st, &Bluetooth { connected: true, ..phones.clone() }), Some(Act::Device(_, false))));
        assert!(matches!(device(&st, &mouse), Some(Act::Url(u)) if u == DEVICES));
        let asked = |failed| vec![ardor_platform::net::Asked { device: 1, connect: true, failed }];
        st.net.asked = asked(false);
        assert!(device(&st, &phones).is_none() && device(&st, &mouse).is_some());
        st.net.asked = asked(true);
        assert!(matches!(device(&st, &phones), Some(Act::Device(_, true))));
    }
    #[test]
    fn the_tile_speaks_of_the_wifi_and_not_of_what_goes_through_it() {
        let mut st = crate::ui::tests::state();
        let mut says = |portal, name: &str, wifi: Option<&str>, wireless| {
            (st.net.portal, st.net.name, st.net.wifi_name, st.net.wireless) = (portal, name.into(), wifi.map(Into::into), wireless);
            network(&st).to_string()
        };
        assert_eq!(says(false, "Home", Some("Home"), true), "Home");
        assert_eq!(says(true, "Home", Some("Home"), true), "No internet");
        assert_eq!(says(true, "Tunnel", Some("Home"), false), "Home");
        assert_eq!(says(true, "Cable", None, false), "No internet");
        assert_eq!(says(false, "Cable", None, false), "Cable");
        assert_eq!(says(false, "", None, false), "Not connected");
    }
    #[test]
    fn only_a_network_that_asks_for_it_has_a_button_to_sign_in() {
        use crate::ui::tests::{screen, state, Easel};
        let easel = Easel::new();
        let mut st = state();
        st.net.wifi = Some(true);
        st.net.name = "Hotel".into();
        st.net.networks = vec![Wifi { ssid: "Hotel".into(), connected: true, ..Default::default() }, Wifi { ssid: "Other".into(), ..Default::default() }];
        let mut buttons = |online, portal, wireless| {
            (st.net.online, st.net.portal, st.net.wireless) = (online, portal, wireless);
            let out = easel.draw(&st, screen(1080.0), (320.0, 96.0), |ui| body(ui, Quick::Wifi));
            (out.spots[0].detail.clone(), out.spots.iter().filter(|s| matches!(&s.act, Act::Url(u) if u == PORTAL)).count())
        };
        assert_eq!(buttons(false, true, true), ("Sign-in needed".into(), 1));
        assert_eq!(buttons(false, false, true), ("No internet".into(), 0));
        assert_eq!([buttons(true, false, true), buttons(false, true, false)], [(String::new(), 0), (String::new(), 0)]);
    }
    #[test]
    fn every_aid_has_a_switch_or_a_way_to_its_page() {
        use crate::ui::tests::{screen, state, Easel};
        let (easel, ctx, mut st) = (Easel::new(), screen(1080.0), state());
        let one = |aid, ours| Switch { aid, on: aid == Aid::Magnifier, ours, busy: false, failed: false };
        st.aids.found(Aid::ALL.into_iter().map(|a| one(a, a != Aid::ColourFilters)).collect());
        let (w, h) = size(&st, ctx, Quick::Aids);
        let out = easel.draw(&st, ctx, (w, h), |ui| draw(ui, Quick::Aids));
        let (area, whole) = out.body.unwrap();
        assert_eq!(area.h, whole, "all of them fit");
        let list = easel.draw(&st, ctx, (area.w, whole), |ui| body(ui, Quick::Aids));
        assert_eq!(list.spots.len(), Aid::ALL.len());
        for (s, aid) in list.spots.iter().zip(Aid::ALL) {
            match &s.act {
                Act::Aid(a, on) => assert!(*a == aid && *on != (aid == Aid::Magnifier) && s.role == Role::Toggle(!on)),
                Act::Url(u) => assert!(aid == Aid::ColourFilters && u == aids::page(aid)),
                _ => panic!("{aid:?} does nothing"),
            }
        }
    }
    #[test]
    fn the_output_list_folds_to_the_one_in_use() {
        use crate::ui::tests::{screen, state, Easel};
        let easel = Easel::new();
        let mut st = state();
        st.sound.devices = vec![
            ardor_platform::audio::Device { id: "1".into(), name: "Speakers".into(), headphones: false },
            ardor_platform::audio::Device { id: "2".into(), name: "Headphones".into(), headphones: false },
        ];
        st.sound.device = "1".into();
        let draw = |st: &State| easel.draw(st, screen(1080.0), (440.0, sound_height(st)), |ui| body(ui, Quick::Sound));
        let closed = draw(&st);
        assert!(closed.spots.iter().any(|s| matches!(s.act, Act::OutputList)));
        assert!(!closed.spots.iter().any(|s| matches!(s.act, Act::Output(_))));
        st.output_list = true;
        let opened = draw(&st);
        assert_eq!(opened.spots.iter().filter(|s| matches!(s.act, Act::Output(_))).count(), 2);
        assert!(!opened.spots.iter().any(|s| matches!(s.act, Act::OutputList)));
    }
    #[test]
    fn mixer_keeps_volume_and_tray_in_place() {
        let look = ardor_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        let ctx = Ctx { apps: 10, monitor: 1, w: 1920.0, h: 1080.0 };
        let closed = size(&st, ctx, Quick::Main);
        st.mixer = true;
        assert_eq!(size(&st, ctx, Quick::Main), closed);
        assert_eq!(session_height(&st), 56.0);
        st.sound.sessions = vec![ardor_platform::audio::Session { exe: String::new(), volume: 0.5, muted: false, playing: true }; 10];
        assert_eq!(size(&st, ctx, Quick::Main), closed);
        assert_eq!(session_height(&st), 560.0);
    }
    #[test]
    fn a_program_can_be_sent_to_another_output() {
        use crate::ui::tests::{screen, state, Easel};
        let easel = Easel::new();
        let mut st = state();
        let session = |exe: &str| ardor_platform::audio::Session { exe: exe.into(), volume: 0.5, muted: false, playing: true };
        let device = |id: &str| ardor_platform::audio::Device { id: id.into(), name: id.into(), headphones: false };
        st.sound.sessions = vec![session("a"), session("b"), session("")];
        let draw = |st: &State| easel.draw(st, screen(1080.0), (320.0, session_height(st)), |ui| sessions(ui, rect(0.0, 0.0, 320.0, session_height(st))));
        let buttons = |st: &State| draw(st).spots.iter().filter(|s| matches!(s.act, Act::Outputs(_))).count();
        st.sound.devices = vec![device("speakers")];
        assert_eq!(buttons(&st), 0, "nowhere else to go");
        st.sound.devices.push(device("headphones"));
        assert_eq!(buttons(&st), 2, "all but system sounds");

        let closed = session_height(&st);
        let chosen = |st: &State| -> Vec<(String, bool)> {
            let out = draw(st);
            assert!(out.spots.iter().all(|s| s.r.bottom() <= session_height(st)));
            let radio = |s: &crate::ui::Spot| match (&s.act, &s.role) {
                (Act::PlayThrough(exe, id), Role::Radio(on)) if exe == "a" => Some((id.clone(), *on)),
                _ => None,
            };
            out.spots.iter().filter_map(radio).collect()
        };
        let list = |on: &str| ["", "speakers", "headphones"].map(|id| (id.to_string(), id == on)).to_vec();
        st.outputs = Some(("a".into(), None));
        assert!(session_height(&st) > closed);
        // The panel makes room for the list, but not for any number of programs, and not beyond the screen.
        let ctx = |h: f32| Ctx { apps: 10, monitor: 1, w: 1920.0, h };
        let height = |st: &State, screen: f32| size(st, ctx(screen), Quick::Main).1;
        st.mixer = true;
        assert_eq!(small_height(&st), MIXER_HEAD + session_height(&st) + MIXER_FOOT);
        let grown = height(&st, 1080.0);
        let three = std::mem::take(&mut st.sound.sessions);
        st.sound.sessions = (0..20).map(|n| session(if n == 0 { "a" } else { "b" })).collect();
        assert_eq!(small_height(&st), MIXER_MOST);
        assert_eq!(height(&st, 500.0), 476.0);
        st.sound.sessions = three;
        st.outputs = None;
        assert!(height(&st, 1080.0) < grown);
        st.outputs = Some(("a".into(), None));
        assert_eq!(chosen(&st), list("not known yet"));
        st.outputs = Some(("a".into(), Some(String::new())));
        assert_eq!(chosen(&st), list(""));
        st.outputs = Some(("a".into(), Some("headphones".into())));
        assert_eq!(chosen(&st), list("headphones"));
        // The program has ended, or the other output is gone.
        st.outputs = Some(("gone".into(), None));
        assert_eq!((session_height(&st), chosen(&st).len()), (closed, 0));
        st.outputs = Some(("a".into(), None));
        st.sound.devices.pop();
        assert_eq!((session_height(&st), chosen(&st).len()), (closed, 0));
    }
    #[test]
    fn project_opens_the_windows_chooser_and_offers_display_settings() {
        use crate::ui::tests::{screen, state, Easel};
        let mut st = state();
        st.cfg.quick.tiles = vec![Tile::Project];
        let ctx = screen(1080.0);
        let out = Easel::new().draw(&st, ctx, size(&st, ctx, Quick::Main), |ui| draw(ui, Quick::Main));
        let spot = out.spots.iter().find(|s| s.label == tr("Project")).unwrap();
        assert!(matches!(spot.role, Role::Button));
        assert!(matches!(&spot.act, Act::Url(path) if path == &ardor_platform::util::system("DisplaySwitch.exe")));
        assert!(matches!(&spot.alt, Act::Url(url) if url == "ms-settings:display"));
    }
    #[test]
    fn blocked_wifi_shows_saved_networks_and_offers_windows() {
        use crate::ui::tests::{screen, state, Easel};
        let mut st = state();
        st.net.wifi = Some(true);
        st.net.blocked = true;
        st.net.networks = vec![Wifi { ssid: "Home".into(), known: true, profile: "Home".into(), ..Default::default() }];
        let out = Easel::new().draw(&st, screen(1080.0), (320.0, 360.0), |ui| {
            draw(ui, Quick::Wifi);
            body(ui, Quick::Wifi);
        });
        assert!(out.spots.iter().any(|s| s.label == "Home" && matches!(&s.act, Act::Connect(ssid, false) if ssid == "Home")), "{:?}", out.spots.iter().map(|s| s.label.clone()).collect::<Vec<_>>());
        assert!(out.spots.iter().any(|s| s.label == tr("Windows networks") && matches!(&s.act, Act::Url(u) if u == "ms-availablenetworks:")));
        assert!(out.spots.iter().any(|s| s.label == tr("Network settings") && matches!(&s.act, Act::Url(u) if u == "ms-settings:network-wifi")));
    }
    #[test]
    fn every_tile_that_was_chosen_is_there_and_answers() {
        use crate::ui::tests::{screen, state, Easel};
        let easel = Easel::new();
        let mut st = state();
        st.battery = Some(ardor_platform::power::Battery { percent: 78, charging: false, plugged: false, saver: false, minutes: None });
        let ctx = screen(1080.0);
        for n in 0..=Tile::ALL.len() {
            st.cfg.quick.tiles = Tile::ALL[..n].to_vec();
            let (w, h) = size(&st, ctx, Quick::Main);
            let out = easel.draw(&st, ctx, (w, h), |ui| draw(ui, Quick::Main));
            // Whatever is chosen, the last row ends where the panel does.
            assert_eq!(out.spots.iter().map(|s| s.r.bottom()).fold(0.0, f32::max), h - PAD);
            let slider = out.spots.iter().find(|s| matches!(s.act, Act::Slide(Slide::Volume))).unwrap().r;
            let above = out.spots.iter().filter(|s| s.r.bottom() <= slider.y && s.r.w > 100.0).count();
            let below = out.spots.iter().filter(|s| s.r.y >= slider.bottom() && s.r.h == SMALL.1).count();
            let wide = Tile::ALL[..n].iter().filter(|t| st.cfg.quick.is_wide(**t)).count();
            assert_eq!((above, below), (wide, n - wide));
        }
        // On a low screen they are in a list, and the row below stays in reach.
        let ctx = screen(420.0);
        let (w, h) = size(&st, ctx, Quick::Main);
        let out = easel.draw(&st, ctx, (w, h), |ui| draw(ui, Quick::Main));
        assert_eq!(out.spots.last().unwrap().r.bottom(), h - PAD);
        let (area, whole) = out.body.unwrap();
        let list = easel.draw(&st, ctx, (area.w, whole), |ui| body(ui, Quick::Main));
        assert!(area.h < whole && list.spots.last().unwrap().r.bottom() == whole);
    }

    #[test]
    fn background_tray_lists_program_hidden_icons_and_skips_blank_ones() {
        let look = ardor_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        let img = ardor_platform::image::Pixels { w: 1, h: 1, bgra: vec![1, 2, 3, 255] };
        let mut hidden = ardor_platform::tray::Icon::default();
        hidden.hwnd = 1;
        hidden.pin_key = "app:a:1".into();
        hidden.image = Some(img.clone().into());
        hidden.hidden = true;
        let mut visible = ardor_platform::tray::Icon::default();
        visible.hwnd = 2;
        visible.pin_key = "app:b:2".into();
        visible.image = Some(img.into());
        let mut blank = ardor_platform::tray::Icon::default();
        blank.hwnd = 3;
        blank.pin_key = "app:c:3".into();
        st.tray.extend([hidden, visible, blank]);
        assert_eq!(tray(&st), vec![0, 1]);
    }
    #[test]
    fn every_tile_can_be_wide_or_small() {
        use crate::ui::tests::{screen, state, Easel};
        let easel = Easel::new();
        let mut st = state();
        st.battery = Some(ardor_platform::power::Battery { percent: 78, charging: false, plugged: false, saver: false, minutes: None });
        st.cfg.quick.tiles = Tile::ALL.to_vec();
        let ctx = screen(1080.0);
        for wide in [Tile::ALL.to_vec(), vec![], vec![Tile::Hotspot, Tile::Sound]] {
            st.cfg.quick.wide = wide.clone();
            let (w, h) = size(&st, ctx, Quick::Main);
            let out = easel.draw(&st, ctx, (w, h), |ui| draw(ui, Quick::Main));
            let slider = out.spots.iter().find(|s| matches!(s.act, Act::Slide(Slide::Volume))).unwrap().r;
            let above = out.spots.iter().filter(|s| s.r.bottom() <= slider.y && s.r.w > 100.0).count();
            let below = out.spots.iter().filter(|s| s.r.y >= slider.bottom() && s.r.h == SMALL.1).count();
            assert_eq!((above, below), (wide.len(), Tile::ALL.len() - wide.len()));
        }
    }
    #[test]
    fn wide_accessibility_opens_aids_and_keeps_windows_settings_as_more() {
        use crate::ui::tests::{screen, state, Easel};
        let mut st = state();
        st.cfg.quick.tiles = vec![Tile::Accessibility];
        st.cfg.quick.wide = vec![Tile::Accessibility];
        let ctx = screen(1080.0);
        let out = Easel::new().draw(&st, ctx, size(&st, ctx, Quick::Main), |ui| draw(ui, Quick::Main));
        let spot = out.spots.iter().find(|s| matches!(s.act, Act::Open(What::Quick(Quick::Aids)))).expect("the tile opens Accessibility");
        assert!(matches!(spot.role, Role::Button));
        assert!(matches!(&spot.alt, Act::Url(url) if url == "ms-settings:easeofaccess"));
        assert_eq!(out.spots.iter().filter(|s| matches!(&s.act, Act::Url(url) if url == "ms-settings:easeofaccess")).count(), 1, "the arrow keeps Windows settings");
    }
    #[test]
    fn battery_saver_small_tile_is_a_button_not_a_toggle() {
        use crate::ui::tests::{screen, state, Easel};
        let mut st = state();
        st.battery = Some(ardor_platform::power::Battery { percent: 78, charging: false, plugged: false, saver: false, minutes: None });
        st.cfg.quick.tiles = vec![Tile::BatterySaver, Tile::Quiet];
        st.cfg.quick.wide = vec![];
        let ctx = screen(1080.0);
        let out = Easel::new().draw(&st, ctx, size(&st, ctx, Quick::Main), |ui| draw(ui, Quick::Main));
        let saver = out.spots.iter().find(|s| matches!(&s.act, Act::Url(url) if url == "ms-settings:batterysaver")).expect("the battery saver tile");
        assert!(matches!(saver.role, Role::Button), "it only opens Windows settings");
        let quiet = out.spots.iter().find(|s| s.label == tr("Do not disturb")).expect("the quiet tile");
        assert!(matches!(quiet.role, Role::Toggle(_)), "a switch is still a switch");
    }
    #[test]
    fn a_quick_page_reached_from_the_settings_returns_there() {
        use crate::ui::tests::{screen, state, Easel};
        let easel = Easel::new();
        let mut st = state();
        let ctx = screen(1080.0);
        st.return_page = Some(Page::Islands);
        let out = easel.draw(&st, ctx, size(&st, ctx, Quick::Aids), |ui| draw(ui, Quick::Aids));
        let back = out.spots.iter().find(|s| s.label == tr("Back")).expect("the page has a way back");
        assert!(matches!(&back.act, Act::Open(What::Settings(Page::Islands))));
        st.return_page = None;
        let out = easel.draw(&st, ctx, size(&st, ctx, Quick::Aids), |ui| draw(ui, Quick::Aids));
        let back = out.spots.iter().find(|s| s.label == tr("Back")).unwrap();
        assert!(matches!(&back.act, Act::Open(What::Quick(Quick::Main))));
    }
    #[test]
    fn the_focus_tile_says_what_it_starts() {
        assert_eq!(tile(Tile::Focus).1, tr("Focus timer"));
    }
    #[test]
    fn wide_tile_labels_stop_before_the_arrow_button() {
        let r = rect(0.0, 0.0, 172.0, WIDE.1);
        let (icon, labels, arrow) = wide_parts(r, true);
        let arrow = arrow.unwrap();
        assert!(icon.right() < labels.x && labels.right() < arrow.x);
        assert_eq!((arrow.y, arrow.h, arrow.right()), (r.y, r.h, r.right()));
        assert!(arrow.w >= 34.0);
        let (_, plain, none) = wide_parts(r, false);
        assert!(none.is_none() && plain.right() == r.right() - 11.0);
    }
}
