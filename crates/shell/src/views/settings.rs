//! Settings. Each page is a list of rows; every change applies at once.
use super::bar::{limit, utc};
use super::welcome::mark;
use crate::ask::{Outcome, Who};
use crate::state::*;
use crate::ui::*;
use ardor_core::color::{rgb, Color, Palette};
use ardor_core::config::*;
use ardor_core::date::minutes;
use ardor_core::i18n::{capital, english_all, percent, plural, tr, weekday_alone};
use ardor_core::release::Version;
use ardor_core::search::mentions;
use ardor_core::stash::Stash;
use ardor_core::tasks::Aside;
use ardor_core::usage::seats;
use ardor_core::{rect, Rect};
use std::rc::Rc;

pub const W: f32 = 920.0;
pub const H: f32 = 680.0;
const NAV: f32 = 216.0;
const ROW_PAD: f32 = 16.0;
const ROW_RADIUS: f32 = 14.0;
/// Between the cards of two groups of rows.
const GAP: f32 = 8.0;
/// The heading of a folded part.
const HEAD: f32 = 40.0;

fn page(p: Page) -> (Option<char>, &'static str) {
    match p {
        Page::General => (Some(g::SETTINGS), tr("General")),
        Page::Look => (Some(g::BRUSH), tr("Appearance")),
        Page::Bar => (Some(g::BAR), tr("Bar")),
        Page::Islands => (Some(g::ISLANDS), tr("Islands")),
        // The pill has no glyph: it is drawn, as the rounded thing it is.
        Page::Pill => (None, tr("Pill")),
        Page::Apps => (Some(g::APPS), tr("Apps and windows")),
        Page::Home => (Some(g::HOME), tr("Home panel")),
        Page::Quick => (Some(g::SLIDERS), tr("Quick settings")),
        Page::Search => (Some(g::SEARCH), tr("Start and search")),
        Page::Alerts => (Some(g::BELL), tr("Notifications")),
        Page::Keys => (Some(g::KEYBOARD), tr("Shortcuts and clipboard")),
        Page::Ai => (Some(g::BOLT), tr("AI limits")),
        Page::About => (Some(g::INFO), tr("About")),
    }
}

/// The pages of the navigation in their groups, in order. About stands apart below them all.
const GROUPS: [&[Page]; 5] = [&[Page::General], &[Page::Look, Page::Bar, Page::Islands, Page::Pill, Page::Apps], &[Page::Search, Page::Home, Page::Quick], &[Page::Alerts, Page::Keys], &[Page::Ai]];
fn group(i: usize) -> &'static str {
    [tr("System"), tr("Appearance and bar"), tr("Panels"), tr("Alerts and efficiency"), tr("Extensions")][i]
}
/// The colour of the icons of each group of the navigation, low in saturation: they point the way without shouting.
const HUES: [Color; 5] = [rgb(0xf472b6), rgb(0x7aa2f7), rgb(0x2dd4bf), rgb(0xfbbf24), rgb(0xa78bfa)];
fn hue(col: Color, c: &Palette) -> Color {
    let (h, s, _) = col.hsl();
    if c.dark {
        Color::from_hsl(h, s * 0.55, 0.72)
    } else {
        Color::from_hsl(h, s * 0.6, 0.4)
    }
}

pub fn draw(ui: &mut Ui, p: Page) {
    let c = ui.c;
    let mut a = ui.p.area();
    let mut nav = a.cut_left(NAV).inset(12.0, 14.0);
    let mut top = nav.cut_top(46.0);
    top.cut_left(8.0);
    mark(ui, top.cut_left(22.0).center(20.0, 20.0));
    top.cut_left(10.0);
    ui.text(ardor_core::APP, top, 15.0, 600, c.text);
    nav.cut_top(4.0);
    ui.field(nav.cut_top(34.0), Field::Find, tr("Find a setting"), Some(g::SEARCH), 13.0);
    nav.cut_top(8.0);
    let finding = finding(ui.st);
    // About keeps its place at the bottom, with the dot of a new version, whatever the height of the window.
    let about = nav.cut_bottom(36.0);
    let line = nav.cut_bottom(12.0);
    ui.p.fill(rect(line.x + 12.0, line.cy(), line.w - 24.0, 1.0), 0.0, c.line);
    // Every page gets the same share of what is left under the group headings, but no more than is comfortable. In a low
    // window the headings give way first.
    let (head, gap) = if nav.h >= 440.0 { (24.0, 6.0) } else { (16.0, 2.0) };
    let headings = 2.0 + GROUPS.len() as f32 * head + (GROUPS.len() - 1) as f32 * gap;
    let step = ((nav.h - headings) / (Page::ALL.len() - 1) as f32).min(36.0);
    for (i, g) in GROUPS.iter().enumerate() {
        nav.cut_top(if i == 0 { 2.0 } else { gap });
        let h = nav.cut_top(head);
        ui.text(group(i), h.inset(15.0, 0.0), 11.0, 600, c.faint);
        for &x in g.iter() {
            nav_item(ui, nav.cut_top(step).inset(0.0, 1.0), x, x == p && !finding, hue(HUES[i], &c));
        }
    }
    nav_item(ui, about.inset(0.0, 1.0), Page::About, p == Page::About && !finding, c.dim);
    ui.p.fill(rect(a.x, a.y + 16.0, 1.0, a.h - 32.0), 0.0, c.line);
    let mut a = a.inset(26.0, 16.0);
    let mut head = a.cut_top(42.0);
    ui.icon_button(head.cut_right(34.0).center(32.0, 32.0), g::CLOSE, tr("Close"), Act::Close);
    ui.text(if finding { tr("Find a setting") } else { page(p).1 }, head, 20.0, 600, c.text);
    a.cut_top(8.0);
    // Measure the page by laying it out without painting.
    let h = 1e5 - fill(ui, rect(0.0, 0.0, a.w, 1e5), true, p);
    if finding && h == 0.0 {
        ui.center(tr("Nothing found"), a.center(a.w, 60.0), 13.5, 400, c.dim);
    }
    ui.out.body = Some((a, h + 12.0));
}

/// One page of the navigation, marked as the one shown while `on`; `tint` is the colour of its icon.
fn nav_item(ui: &mut Ui, r: Rect, x: Page, on: bool, tint: Color) {
    let c = ui.c;
    let (gl, name) = page(x);
    if on {
        ui.out.ring = Some((r, 12.0));
        // The mark of the page shown: a bar of the accent colour that glides from one page to the next.
        ui.out.sprites.push(Sprite { key: "settings:nav".into(), r: rect(r.x + 3.0, r.cy() - 8.0, 3.0, 16.0), draw: Drawn::Dot(c.accent), badge: None, magnify: false });
    }
    ui.spot(r, name, 12.0, Act::Open(What::Settings(x))).role = Role::Radio(on);
    let mut q = r.inset(11.0, 0.0);
    let icon = q.cut_left(18.0);
    let ink = if on { c.accent } else { tint };
    match gl {
        Some(gl) => ui.p.icon(gl, icon, 15.0, ink),
        None => ui.p.fill(icon.center(16.0, 10.0), 5.0, ink),
    }
    q.cut_left(11.0);
    ui.text(name, q, 13.0, if on { 600 } else { 400 }, c.text);
    if x == Page::About && ui.st.update.newer().is_some() {
        ui.p.circle(r.right() - 14.0, r.cy(), 3.5, c.accent);
    }
}

pub fn body(ui: &mut Ui, p: Page) {
    let a = ui.p.area();
    fill(ui, a, false, p);
}

/// Whether something is looked for, instead of a page being shown. What an input method is still composing counts too.
pub fn finding(st: &State) -> bool {
    !st.query(Field::Find).trim().is_empty()
}
/// The rows of a page, or those of all pages that have to do with what is looked for. Returns the height that is left.
fn fill(ui: &mut Ui, a: Rect, dry: bool, p: Page) -> f32 {
    // The rows under one heading share a card, which is drawn under the first of them down to the last: so where it ends
    // is laid out once without painting before anything is.
    let groups = if dry { Vec::new() } else { measured(ui, a.w, p) };
    let anchor = if dry || finding(ui.st) { None } else { ui.st.settings_anchor.clone() };
    let mut l = List {
        ui,
        a,
        at: (a.x, a.y),
        dry,
        tape: false,
        warn: false,
        lost: None,
        find: None,
        gate: None,
        also: Vec::new(),
        anchor,
        anchored: false,
        grouped: false,
        seen: 0,
        card: None,
        beneath: None,
        groups,
    };
    lay(&mut l, p);
    l.a.h
}

/// Where the card of every group of rows is, from its first row to its last.
fn measured(ui: &mut Ui, w: f32, p: Page) -> Vec<Rect> {
    let mut l = List {
        ui,
        a: rect(0.0, 0.0, w, 1e5),
        at: (0.0, 0.0),
        dry: true,
        tape: true,
        warn: false,
        lost: None,
        find: None,
        gate: None,
        also: Vec::new(),
        anchor: None,
        anchored: false,
        grouped: false,
        seen: 0,
        card: None,
        beneath: None,
        groups: Vec::new(),
    };
    lay(&mut l, p);
    l.groups
}

/// The rows of a page, or, while something is looked for, those of all pages that have to do with it.
fn lay(l: &mut List, p: Page) {
    if !finding(l.ui.st) {
        rows(l, p);
        return;
    }
    for p in Page::ALL {
        l.find = Some(Find { page: Some(p), section: "" });
        l.page_link(p);
        rows(l, p);
    }
}

struct List<'u, 'a, 'p> {
    ui: &'u mut Ui<'a, 'p>,
    a: Rect,
    /// Where `a` began: the cards of the groups are laid out from zero.
    at: (f32, f32),
    dry: bool,
    /// Set while the groups are only laid out, to learn where their cards end.
    tape: bool,
    /// What the next row says below its title is a warning.
    warn: bool,
    /// The islands without room on the screen the settings are on, once somebody has asked.
    lost: Option<Vec<Island>>,
    /// Set while only the rows are wanted that have to do with what is looked for.
    find: Option<Find>,
    /// Set while the rows are only there because another one is on, and it is not: while something is looked for, each
    /// says that instead of standing away.
    gate: Option<String>,
    /// Further words a row is found by, such as the choices of a picker, while something is looked for.
    also: Vec<String>,
    /// The title of the row chosen in a search, which is brought into sight and lit when its page opens.
    anchor: Option<String>,
    /// Whether the row of `anchor` has stood on its page already.
    anchored: bool,
    /// Whether the last row stands under the same heading as the next one, so that they share a card.
    grouped: bool,
    /// How many groups of rows began so far.
    seen: usize,
    /// The card of the group being drawn.
    card: Option<Rect>,
    /// Where the rows under a folded heading that is open begin: they lie on a ground of their own.
    beneath: Option<f32>,
    /// The card of every group of rows, from its first row to its last.
    groups: Vec<Rect>,
}
struct Find {
    /// Whose name goes above the next row; none once it stands there.
    page: Option<Page>,
    section: &'static str,
}

type Pick<'x> = (&'x str, bool, Change);

/// What a row says below its title. Away from its page it says where it belongs (`section`) and what it needs to be
/// there (`need`); on its own page only its own words.
fn said(section: &str, sub: &str, need: Option<&str>) -> String {
    [section, sub].into_iter().chain(need).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" · ")
}

impl List<'_, '_, '_> {
    /// What comes now stands on its own: the rows after it do not share a card with the rows before it.
    fn fresh(&mut self) {
        (self.grouped, self.beneath) = (false, None);
    }
    /// The next row, `h` high. The card of its group is drawn under the first row of it, and the others get a hairline
    /// above. None while only the height is wanted.
    fn cut(&mut self, h: f32) -> Option<Rect> {
        let first = !std::mem::replace(&mut self.grouped, true);
        if first {
            self.a.cut_top(GAP);
        }
        let r = self.a.cut_top(h);
        if self.tape {
            if first {
                self.groups.push(r);
            } else if let Some(g) = self.groups.last_mut() {
                g.h = r.bottom() - g.y;
            }
        }
        if self.dry {
            return None;
        }
        if first {
            self.card = self.groups.get(self.seen).copied().map(|g| g.offset(self.at.0, self.at.1));
            self.seen += 1;
            if let Some(g) = self.card {
                self.ui.group(g);
            }
        } else {
            self.ui.p.fill(rect(r.x + 16.0, r.y, r.w - 32.0, 1.0), 0.0, self.ui.c.line);
        }
        // The rows under a folded heading lie on a ground of their own, from under the heading to the end of the card.
        if let (Some(y), Some(g)) = (self.beneath.take(), self.card) {
            let (h, well) = (g.bottom() - y, self.ui.c.well);
            let fade = (14.0 / h.max(1.0)).min(1.0);
            self.ui.p.fill_gradient(rect(g.x, y, g.w, h), ROW_RADIUS, &[(0.0, well.alpha(0.0)), (fade, well), (1.0, well)], false);
        }
        Some(r)
    }
    fn section(&mut self, s: &'static str) {
        self.fresh();
        if let Some(f) = &mut self.find {
            f.section = s;
            return;
        }
        self.a.cut_top(8.0);
        let r = self.a.cut_top(28.0);
        if !self.dry {
            self.ui.text(s, r.inset(4.0, 0.0), 12.5, 600, self.ui.c.dim);
        }
    }
    /// A part of the page that starts folded, so that what is used most stays in sight. It opens by itself once one of
    /// `keys` in it is not as it was at first, or while something is looked for; then its rows are only there, under its
    /// name. `summary` says what is in it while it is closed. Says whether it is open.
    fn section_fold(&mut self, id: &'static str, title: &'static str, summary: &str, keys: &'static [&'static str]) -> bool {
        self.fresh();
        if let Some(f) = &mut self.find {
            f.section = title;
            return true;
        }
        let st = self.ui.st;
        // Not as it came: then it is open by itself, and the heading has a dot while somebody keeps it closed all the same.
        let changed = st.cfg.reset(keys) != st.cfg;
        // A row chosen in a search may lie inside, so every folded part opens for it.
        let open = st.settings_anchor.is_some() || st.folds.get(id).copied().unwrap_or(changed);
        let Some(r) = self.cut(HEAD) else { return open };
        let c = self.ui.c;
        // Both keep clear of the sign: in a narrow row the summary gives way first, and then the title ends short.
        let tw = self.ui.p.measure(title, 13.5, 600).min(r.w - 2.0 * ROW_PAD - 34.0);
        self.ui.text(title, rect(r.x + ROW_PAD, r.y, tw, r.h), 13.5, 600, c.text);
        let mut end = r.right() - 34.0;
        if changed {
            end -= 14.0;
            self.ui.p.circle(end + 7.0, r.cy(), 3.0, c.accent);
        }
        if !summary.is_empty() {
            let x = r.x + ROW_PAD + tw + 16.0;
            self.ui.right(summary, rect(x, r.y, (end - x).max(0.0), r.h), 12.0, 400, c.dim);
        }
        // The sign comes last, so that nothing is drawn over it.
        self.ui.p.icon(if open { g::DOWN } else { g::RIGHT }, rect(r.right() - 34.0, r.y, 20.0, r.h), 12.0, c.dim);
        let s = self.ui.spot(r, title, ROW_RADIUS, Act::Fold(id, !open));
        s.role = Role::Toggle(open);
        s.detail = summary.into();
        self.beneath = open.then_some(r.bottom());
        open
    }
    /// The rows that are only there while another one, `title`, is on. While something is looked for they are there all
    /// the same, and each says what it needs.
    fn under(&mut self, on: bool, title: &'static str, rows: impl FnOnce(&mut List)) {
        self.unless(on, || tr("Only while “{}” is on").replace("{}", title), rows);
    }
    /// The same, while another one is set to `value`, or as long as it is not.
    fn under_value(&mut self, on: bool, title: &'static str, value: &'static str, rows: impl FnOnce(&mut List)) {
        self.unless(on, || tr("Only while “{}” is {}").replacen("{}", title, 1).replace("{}", value), rows);
    }
    fn under_not(&mut self, on: bool, title: &'static str, value: &'static str, rows: impl FnOnce(&mut List)) {
        self.unless(on, || tr("Only while “{}” is not {}").replacen("{}", title, 1).replace("{}", value), rows);
    }
    /// The same, while another one is off, or while either of two is on.
    fn under_off(&mut self, on: bool, title: &'static str, rows: impl FnOnce(&mut List)) {
        self.unless(on, || tr("Only while “{}” is off").replace("{}", title), rows);
    }
    fn under_either3(&mut self, on: bool, one: &'static str, two: &'static str, three: &'static str, rows: impl FnOnce(&mut List)) {
        self.unless(on, || tr("Only while any of “{}”, “{}” or “{}” is on").replacen("{}", one, 1).replacen("{}", two, 1).replacen("{}", three, 1), rows);
    }
    fn unless(&mut self, on: bool, need: impl FnOnce() -> String, rows: impl FnOnce(&mut List)) {
        if on || self.find.is_some() {
            let was = self.gate.take();
            if on {
                self.gate = was.clone();
            } else {
                let need = need();
                self.gate = Some(match &was {
                    Some(before) => format!("{before} · {need}"),
                    None => need,
                });
            }
            rows(self);
            self.gate = was;
        }
    }
    /// The rows of `f` are laid out with `terms` as further words to be found by.
    fn with_terms<T>(&mut self, terms: &[String], f: impl FnOnce(&mut List) -> T) -> T {
        let was = std::mem::replace(&mut self.also, terms.to_vec());
        let out = f(self);
        self.also = was;
        out
    }
    /// Whether this row has to do with what is looked for. Above the first one of a page goes the name of the page.
    fn wanted(&mut self, title: &str, sub: &str) -> bool {
        let Some(f) = &self.find else { return true };
        let section = f.section;
        let query = self.ui.st.query(Field::Find);
        let mut texts: Vec<String> = Vec::new();
        let add = |t: &str, texts: &mut Vec<String>| {
            if t.is_empty() {
                return;
            }
            texts.push(t.to_string());
            // Those who read about a setting in English find it in every language, and common names find it too.
            for key in english_all(t) {
                texts.push(key.to_string());
                texts.extend(aliases(key).iter().map(|a| a.to_string()));
            }
            texts.extend(aliases(t).iter().map(|a| a.to_string()));
        };
        for t in [title, sub, section] {
            add(t, &mut texts);
        }
        for t in &self.also {
            add(t, &mut texts);
        }
        let words: Vec<&str> = texts.iter().map(String::as_str).collect();
        if !mentions(&query, &words) {
            return false;
        }
        if let Some(p) = self.find.as_mut().and_then(|f| f.page.take()) {
            self.fresh();
            self.a.cut_top(8.0);
            let r = self.a.cut_top(28.0);
            if !self.dry {
                let (name, c) = (page(p).1, self.ui.c);
                let w = self.ui.p.measure(name, 12.5, 600) + 30.0;
                let r = rect(r.x - 4.0, r.y, w, r.h);
                self.ui.spot(r, name, 9.0, Act::SettingsHit(p, title.to_string()));
                self.ui.text(name, r.inset(8.0, 0.0), 12.5, 600, c.dim);
                self.ui.p.icon(g::RIGHT, rect(r.right() - 20.0, r.y, 12.0, r.h), 9.0, c.dim);
            }
        }
        true
    }
    /// The names of the page and of the group it stands in, and the English behind them.
    fn page_matches(&self, p: Page) -> bool {
        if self.find.is_none() {
            return false;
        }
        let mut texts: Vec<String> = Vec::new();
        for t in [Some(page(p).1), group_of(p)].into_iter().flatten() {
            texts.push(t.to_string());
            for key in english_all(t) {
                texts.push(key.to_string());
                texts.extend(aliases(key).iter().map(|a| a.to_string()));
            }
            texts.extend(aliases(t).iter().map(|a| a.to_string()));
        }
        let query = self.ui.st.query(Field::Find);
        let words: Vec<&str> = texts.iter().map(String::as_str).collect();
        mentions(&query, &words)
    }
    /// A page whose name is what is looked for, as a row that opens it.
    fn page_link(&mut self, p: Page) {
        if !self.page_matches(p) {
            return;
        }
        if let Some(f) = self.find.as_mut() {
            f.page = None;
        }
        // The link stands on its own, and the rows of the page below it begin a card of their own.
        self.fresh();
        let r = self.cut(44.0);
        self.fresh();
        let Some(r) = r else { return };
        if self.dry {
            return;
        }
        let name = page(p).1;
        let q = r.inset(ROW_PAD, 0.0);
        self.ui.spot(r, name, ROW_RADIUS, Act::Open(What::Settings(p)));
        self.ui.text(name, rect(q.x, q.y, q.w - 24.0, q.h), 13.5, 600, self.ui.c.text);
        self.ui.p.icon(g::RIGHT, rect(r.right() - 34.0, r.y, 16.0, r.h), 11.0, self.ui.c.dim);
    }
    /// Inline controls use the padded content area. A switch uses the entire row.
    fn row(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        self.card(title, sub, ctl).map(|r| r.inset(ROW_PAD, 0.0))
    }
    fn card(&mut self, title: &str, sub: &str, ctl: f32) -> Option<Rect> {
        let warn = std::mem::take(&mut self.warn);
        if !self.wanted(title, sub) {
            return None;
        }
        // There is a network island and a symbol for the network.
        let sub = self.find.as_ref().map_or_else(|| sub.to_string(), |f| said(f.section, sub, self.gate.as_deref()));
        let w = self.a.w - 2.0 * ROW_PAD - ctl - 14.0;
        // Away from its page a row says where it is and what it needs: that may take more than one line, rather than be cut off.
        let lines = if self.find.is_some() && !sub.is_empty() { self.ui.p.shared().measure(&sub, 12.0, 400, Some(w)).1.max(18.0) } else { 18.0 };
        let r = self.cut(if sub.is_empty() { 44.0 } else { 29.0 + lines + 9.0 })?;
        let c = self.ui.c;
        // The row chosen in a search is lit, and brought into the middle of the list.
        if !self.anchored && self.anchor.as_deref() == Some(title) {
            self.anchored = true;
            if !self.dry {
                self.ui.p.fill(r.inset(4.0, 2.0), ROW_RADIUS, c.accent.alpha(if c.dark { 0.18 } else { 0.11 }));
                self.ui.out.centre = Some(r);
            }
        }
        let q = r.inset(ROW_PAD, 0.0);
        if sub.is_empty() {
            self.ui.text(title, rect(q.x, q.y, w, q.h), 13.5, 400, c.text);
        } else {
            let color = if warn { c.warn } else { c.faint };
            self.ui.text(title, rect(q.x, q.y + 9.0, w, 20.0), 13.5, 400, c.text);
            let at = rect(q.x, q.y + 29.0, w, lines);
            if self.find.is_some() {
                self.ui.para(&sub, at, 12.0, color);
            } else {
                self.ui.text(&sub, at, 12.0, 400, color);
            }
        }
        Some(r)
    }
    /// What to say about an island on the screen the settings are on: nothing, or that it has no room there.
    fn room(&mut self, i: Island) -> &'static str {
        let ui = &self.ui;
        self.warn = self.lost.get_or_insert_with(|| crate::layout::no_room(ui.st, ui.p.shared(), ui.ctx)).contains(&i);
        if self.warn {
            tr("Not enough room on this screen")
        } else {
            ""
        }
    }
    fn toggle(&mut self, title: &str, sub: &str, on: bool, f: fn(&mut Config)) {
        self.switch(title, sub, on, Act::Set(Rc::new(f)));
    }
    fn switch(&mut self, title: &str, sub: &str, on: bool, act: Act) {
        if let Some(r) = self.card(title, sub, 44.0) {
            self.ui.toggle(r, ROW_PAD, ROW_RADIUS, on, title, act);
        }
    }
    /// A switch that cannot be moved, such as the last bar that always stays: shown, without a place to click.
    fn switch_locked(&mut self, title: &str, sub: &str) {
        if let Some(r) = self.card(title, sub, 44.0) {
            let c = self.ui.c;
            let t = rect(r.right() - ROW_PAD - 42.0, r.cy() - 12.0, 42.0, 24.0);
            self.ui.p.fill(t, 12.0, c.track);
            self.ui.p.circle(t.right() - 12.0, t.cy(), 8.5, c.dim.alpha(0.55));
        }
    }
    fn pick(&mut self, title: &str, sub: &str, items: &[Pick]) {
        self.choose(title, sub, &items.iter().map(|(l, on, f)| (l.to_string(), *on, Act::Set(f.clone()))).collect::<Vec<_>>());
    }
    fn choose(&mut self, title: &str, sub: &str, items: &[(String, bool, Act)]) {
        // A value that is none of the choices, such as one from a hand-edited file, is shown as one of its own.
        let mut own: Vec<(String, bool, Act)> = Vec::new();
        let items = if !items.is_empty() && !items.iter().any(|i| i.1) {
            own.extend(items.iter().cloned());
            own.push((tr("Custom").to_string(), true, Act::None));
            &own[..]
        } else {
            items
        };
        let texts = items.iter().map(|i| self.ui.p.measure(&i.0, 12.5, 600) + 26.0);
        let (sum, widest) = texts.fold((0.0, 0.0), |(sum, widest): (f32, f32), w| (sum + w, widest.max(w)));
        // Where equal parts take too much, `segments` shares by need, and the rest is for the words beside it.
        let most = (self.a.w - 2.0 * ROW_PAD) * 0.62;
        let even = widest * items.len() as f32;
        let w = if even <= most { even } else { sum.min(most) };
        // What the choices are called is looked for as well, so that "24 h" finds its row.
        let terms: Vec<String> = items.iter().map(|i| i.0.clone()).collect();
        let Some(q) = self.with_terms(&terms, |l| l.row(title, sub, w)) else { return };
        let r = rect(q.right() - w, q.cy() - 17.0, w, 34.0);
        let from = self.ui.out.spots.len();
        self.ui.segments(r, items);
        // Whoever cannot see the row hears which one it is.
        self.ui.out.spots[from..].iter_mut().for_each(|s| s.detail = title.into());
    }
    /// A choice among many, which opens as a menu under the pointer.
    fn select(&mut self, title: &str, sub: &str, label: &str, widest: f32, menu: Menu) {
        let w = (widest + 68.0).min((self.a.w - 2.0 * ROW_PAD) * 0.5);
        let mut terms = vec![label.to_string()];
        terms.extend(menu_terms(self.ui.st, &menu));
        let Some(q) = self.with_terms(&terms, |l| l.row(title, sub, w)) else { return };
        let r = rect(q.right() - w, q.cy() - 16.0, w, 32.0);
        let s = self.ui.button(r, None, "", Kind::Normal, Act::Open(What::Menu(menu)));
        s.label = label.into();
        s.detail = title.into();
        // The words keep clear of the sign, and it comes last so that nothing is drawn over it.
        self.ui.center(label, rect(r.x + 14.0, r.y, r.w - 44.0, r.h), 13.0, 600, self.ui.c.text);
        self.ui.p.icon(g::DOWN, rect(r.right() - 30.0, r.y, 20.0, r.h), 12.0, self.ui.c.dim);
    }
    /// A slider with the number it stands for.
    fn amount(&mut self, title: &str, label: &str, at: f32, slide: Slide) {
        let Some(q) = self.row(title, "", 250.0) else { return };
        self.ui.slider(rect(q.right() - 198.0, q.cy() - 14.0, 132.0, 28.0), at, None, title, slide);
        let color = self.ui.c.text;
        self.ui.right(label, rect(q.right() - 58.0, q.y, 58.0, q.h), 12.5, 400, color);
    }
    fn button(&mut self, title: &str, sub: &str, label: &str, act: Act) {
        let w = self.ui.p.measure(label, 13.0, 600) + 32.0;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.button(rect(q.right() - w, q.cy() - 16.0, w, 32.0), None, label, Kind::Normal, act).detail =
                [title, sub].iter().filter(|s| !s.is_empty()).map(|s| s.to_string()).collect::<Vec<_>>().join(", ");
        }
    }
    fn field(&mut self, title: &str, sub: &str, f: Field, hint: &str) {
        self.field_as(title, sub, f, hint, None);
    }
    /// A field with a plus that adds what was typed, like Enter.
    fn field_add(&mut self, title: &str, sub: &str, f: Field, hint: &str) {
        self.field_as(title, sub, f, hint, Some(g::ADD));
    }
    fn field_as(&mut self, title: &str, sub: &str, f: Field, hint: &str, glyph: Option<char>) {
        let w = (self.a.w - 2.0 * ROW_PAD) * 0.36;
        if let Some(q) = self.row(title, sub, w) {
            self.ui.field(rect(q.right() - w, q.cy() - 17.0, w, 34.0), f, hint, glyph, 13.0);
            if let Some(s) = self.ui.out.spots.last_mut() {
                s.detail = title.into();
            }
        }
    }
    fn note(&mut self, s: &str) {
        if self.find.is_some() {
            return;
        }
        self.fresh();
        let w = self.a.w - 8.0;
        let h = self.ui.p.shared().measure(s, 12.5, 400, Some(w)).1;
        let r = self.a.cut_top(h + 12.0);
        if !self.dry {
            self.ui.para(s, rect(r.x + 4.0, r.y + 4.0, w, h), 12.5, self.ui.c.dim);
        }
    }
}

macro_rules! picks {
    ($cur:expr, $a:ident . $b:ident; $($label:expr => $val:expr),+ $(,)?) => {
        &[$(($label, $cur == $val, Rc::new(|c: &mut Config| c.$a.$b = $val) as Change)),+]
    };
}

/// Words that also find a row, besides what it says: common names, in English and Chinese.
fn aliases(text: &str) -> &'static [&'static str] {
    if text.starts_with("Version ") || text.starts_with("版本 ") {
        return &["update", "version", "更新", "版本"];
    }
    const TERMS: &[(&str, &[&str])] = &[
        ("Start with Windows", &["startup", "autostart", "开机启动", "开机自启", "自启动", "自启"]),
        ("Settings in a file", &["export", "save", "导出", "保存设置", "备份"]),
        ("Settings from a file", &["import", "load", "导入", "加载设置", "恢复设置"]),
        ("Look for new versions", &["update", "updates", "检查更新", "更新"]),
        ("Look for a new version…", &["update", "更新"]),
        ("Look for a new one", &["update", "更新"]),
        ("Look again", &["update", "更新"]),
        ("Looking for a new version…", &["update", "更新"]),
        ("This is the newest version", &["update", "更新", "最新版本"]),
        ("Fetching the new version", &["update", "下载", "更新"]),
        ("Version", &["update", "version", "更新", "版本"]),
        ("Size", &["scale", "dpi", "缩放", "界面缩放", "大小"]),
        ("Interface scale", &["size", "scale", "dpi", "界面缩放", "缩放", "大小"]),
        ("Where quick settings open", &["quick settings", "quick", "快速设置"]),
        ("Layout preset", &["layout", "islands", "preset", "布局", "预设", "组件"]),
        ("Focus timer", &["focus", "timer", "专注", "计时"]),
        ("Order of all apps", &["sort", "order", "recent", "排序", "最近"]),
        ("Shortcuts and clipboard", &["shortcuts", "clipboard", "快捷键", "剪贴板"]),
        ("Language", &["chinese", "english", "中文", "英文", "语言"]),
        ("Typeface", &["font", "typeface", "字体"]),
        ("Colour scheme", &["color", "colour", "theme", "配色", "颜色", "主题"]),
        ("Theme", &["color", "colour", "dark", "light", "主题", "深色", "浅色", "颜色"]),
        ("Reset all settings", &["reset", "restore", "defaults", "恢复默认", "重置"]),
        ("Reset this page", &["reset", "defaults", "恢复默认", "重置"]),
        ("Step aside for games", &["game", "games", "游戏", "全屏"]),
        ("Open apps", &["open", "apps", "应用", "打开"]),
        ("Recycle Bin", &["recycle", "bin", "回收站"]),
    ];
    TERMS.iter().find(|(k, _)| *k == text).map_or(&[], |(_, words)| *words)
}

/// The group of the navigation a page stands in, if any.
fn group_of(p: Page) -> Option<&'static str> {
    GROUPS.iter().position(|g| g.contains(&p)).map(group)
}

/// The names of what a menu offers, so that searching for a choice finds the row it belongs to.
fn menu_terms(st: &State, menu: &Menu) -> Vec<String> {
    match menu {
        Menu::Language => ardor_core::i18n::locales().iter().map(|l| l.name().to_string()).chain([tr("Auto").to_string()]).collect(),
        Menu::Fonts => st.fonts.iter().cloned().chain([tr("Like Windows").to_string()]).collect(),
        Menu::Engine => Engine::KNOWN.iter().map(|k| k.1.to_string()).chain([tr("Another one").to_string()]).collect(),
        Menu::AtRest => at_rest().iter().map(|r| r.1.to_string()).collect(),
        Menu::Limits => details().iter().map(|d| d.1.to_string()).collect(),
        Menu::AlertSound => AlertSound::ALL.iter().map(|s| alert_sound_name(*s).to_string()).collect(),
        Menu::Date => DateShows::ALL.iter().map(|d| date_name(st, *d)).collect(),
        Menu::Calendar => Calendar::MAIN.iter().map(|c| calendar_name(*c).to_string()).collect(),
        Menu::SecondCalendar => Calendar::ALL.iter().map(|c| calendar_name(*c).to_string()).collect(),
        Menu::Drive => [tr("All together").to_string()].into_iter().chain(st.stats.disks.iter().map(|d| d.name())).collect(),
        Menu::Adapter => st.adapters.iter().map(|a| a.name.clone()).chain([tr("Automatic").to_string()]).collect(),
        Menu::Card => st.cards().into_iter().map(str::to_string).chain([tr("Automatic").to_string()]).collect(),
        Menu::Screens => st.choice().iter().map(|d| d.name.clone()).chain([tr("All screens").to_string()]).collect(),
        Menu::Zones => st.zones.iter().map(|z| z.name.clone()).collect(),
        Menu::Keyboard => st.keyboard.layouts.iter().map(|l| l.name.clone()).collect(),
        _ => Vec::new(),
    }
}

/// The name of a ready-made colour scheme, as the settings show it.
fn preset_name(p: Preset) -> &'static str {
    match p {
        Preset::Default => tr("Default"),
        Preset::Catppuccin => "Catppuccin",
        Preset::TokyoNight => "Tokyo Night",
        Preset::Nord => "Nord",
        Preset::RosePine => "Rosé Pine",
        Preset::Oled => tr("OLED"),
    }
}

pub fn calendar_name(of: Calendar) -> &'static str {
    match of {
        Calendar::Off => tr("Off"),
        Calendar::Gregorian => tr("Gregorian calendar"),
        Calendar::Persian => tr("Persian calendar"),
        Calendar::Islamic => tr("Islamic calendar"),
        Calendar::Hebrew => tr("Hebrew calendar"),
        Calendar::Chinese => tr("Chinese lunar calendar"),
        Calendar::Vietnamese => tr("Vietnamese lunar calendar"),
        Calendar::Korean => tr("Korean lunar calendar"),
    }
}

/// A way to show the date is called what it looks like today.
pub fn date_name(st: &State, d: DateShows) -> String {
    if d == DateShows::Off {
        tr("Off").into()
    } else {
        st.bar_date(d)
    }
}

/// The ways of the pill to rest, with their names.
pub fn at_rest() -> [(AtRest, &'static str); 6] {
    [
        (AtRest::Greeting, tr("Greeting")),
        (AtRest::Date, tr("Date")),
        (AtRest::Weather, tr("Weather")),
        (AtRest::Words, tr("Your own words")),
        (AtRest::Dot, tr("Only a dot")),
        (AtRest::Nothing, tr("Nothing")),
    ]
}

/// How much of the limits the bar can show.
pub fn details() -> [(Detail, &'static str); 5] {
    [(Detail::Rings, tr("Only rings")), (Detail::Apart, tr("A ring for each account")), (Detail::Numbers, tr("Numbers")), (Detail::Marks, tr("Symbols too")), (Detail::Names, tr("Names too"))]
}

pub fn island_name(i: Island) -> &'static str {
    match i {
        Island::Status => tr("Clock and status"),
        Island::Tray => tr("Tray icons"),
        Island::Desktops => tr("Virtual desktops"),
        Island::TaskView => tr("Task View"),
        Island::StickyNotes => tr("Sticky notes"),
        Island::Pill => tr("Pill"),
        Island::Apps => tr("Apps"),
        Island::System => tr("System monitor"),
        Island::Memory => tr("Memory"),
        Island::Cpu => tr("Processor"),
        Island::Gpu => tr("Graphics card"),
        Island::Disk => tr("Disks"),
        Island::Network => tr("Network"),
        Island::Ai => tr("AI limits"),
        Island::Github => "GitHub",
        Island::ScreenTime => tr("Screen time"),
        Island::Wallpaper => tr("Wallpaper"),
        Island::Notifications => tr("Notifications"),
        Island::Switcher => tr("Switch windows"),
        Island::ShowDesktop => tr("Show desktop"),
    }
}

/// The keys whose settings are on a page.
fn keys_of(p: Page) -> &'static [&'static str] {
    match p {
        Page::General => &["general.language", "general.size", "games.step_aside", "games.exes", "tools.task_manager", "tools.file_manager", "tools.settings", "tools.disk_cleaner", "feeds.websites"],
        Page::Look => &[
            "look.theme",
            "look.preset",
            "look.glass",
            "look.tint",
            "look.shadows",
            "look.corners",
            "look.border",
            "look.accent",
            "look.font",
            "look.animations",
            "look.style",
            "look.speed",
            "look.marquee",
            "look.saving",
        ],
        Page::Bar => &[
            "general.replace_taskbar",
            "bar.edge",
            "bar.all_screens",
            "bar.screens.edge",
            "bar.screens.hide",
            "bar.apps_on",
            "bar.floating_panels",
            "bar.hover_lift",
            "bar.hide",
            "bar.hide_delay_seconds",
            "bar.edge_glow",
            "bar.edge_glow_apps",
            "bar.edge_glow_seconds",
            "bar.line",
            "bar.on_alert",
            "bar.fullscreen_reveal",
            "bar.fullscreen_reveal_ms",
            "bar.reserve_space",
            "bar.height",
            "bar.distance",
            "bar.backing",
            "bar.backing_style",
            "bar.wide",
            "bar.locked",
            "bar.hide_quit",
            "bar.scrolling",
            "bar.volume_wheel",
        ],
        Page::Islands => &[
            "bar.order",
            "bar.left",
            "bar.right",
            "bar.screens.without",
            "bar.item_sizes",
            "bar.meters",
            "bar.system_curve",
            "bar.memory_alert",
            "bar.disk",
            "bar.drive",
            "bar.adapter",
            "bar.bits",
            "bar.gpu",
            "bar.card",
            "bar.desktops",
            "bar.tray_arrow",
            "general.clock",
            "status.seconds",
            "status.date",
            "status.two_lines",
            "status.calendar",
            "status.zones",
            "status.hidden",
            "status.battery_percent",
            "status.battery_style",
            "status.devices",
            "status.keyboard",
            "status.keyboard_pill",
            "weather.units",
            "weather.air",
        ],
        Page::Pill => &[
            "pill.at_rest",
            "pill.brightness",
            "pill.levels",
            "pill.changes",
            "pill.level",
            "pill.width",
            "pill.music",
            "pill.cover",
            "pill.keys",
            "pill.progress",
            "pill.progress_background",
            "pill.player",
            "pill.lyrics",
            "home.new_songs",
            "look.album_colour",
        ],
        Page::Apps => &[
            "bar.icon_size",
            "bar.icon_gap",
            "bar.magnify",
            "bar.growth",
            "bar.neighbours",
            "bar.hop",
            "bar.round_icons",
            "bar.round_maximised",
            "bar.recycle_bin",
            "bar.running_only",
            "bar.middle_click_closes",
            "bar.open_on_screen",
            "bar.several",
            "bar.wheel",
            "bar.marks",
            "bar.recent",
            "bar.titles",
            "bar.labels",
            "bar.jumps",
            "bar.badges",
            "bar.previews",
            "bar.peek",
            "general.alt_tab",
            "switcher.same_app",
            "switcher.place",
            "switcher.this_screen",
            "switcher.by_click",
        ],
        Page::Home => &[
            "home.media",
            "home.timer",
            "home.stash",
            "home.todo",
            "home.notifications",
            "home.calendar",
            "general.calendar",
            "general.second_calendar",
            "general.week",
            "home.remind_minutes",
            "home.focus_minutes",
            "home.break_minutes",
            "home.timers",
            "home.ring",
        ],
        Page::Quick => &["quick.tiles", "quick.wide", "quick.percent", "quick.all_screens", "quick.chime", "quick.drives", "quick.at_pill"],
        Page::Search => &[
            "search.engine",
            "search.files",
            "search.everything",
            "search.windows_start",
            "search.start_on_hover",
            "search.start_at",
            "search.start_size",
            "search.pinned",
            "search.most_used",
            "search.recent_apps",
            "search.recent",
            "search.places",
            "search.all_apps",
            "search.apps_as",
            "search.recent_first",
            "search.folders",
            "bar.start_button",
        ],
        Page::Alerts => &[
            "alerts.do_not_disturb",
            "alerts.quiet_shared",
            "alerts.in_pill",
            "alerts.card",
            "alerts.only_ours",
            "alerts.flashing",
            "alerts.screen",
            "alerts.codes",
            "alerts.over_full",
            "alerts.seconds",
            "alerts.sound",
            "alerts.sound_volume",
            "alerts.agents",
            "alerts.copilot",
            "alerts.opencode",
            "alerts.shots",
            "alerts.downloads",
            "focus.with_timer",
            "focus.reduced_motion",
            "focus.important_agents",
            "focus.hidden_islands",
            "focus.selected_apps_only",
            "focus.apps",
        ],
        Page::Keys => &[
            "general.win_key",
            "general.media_keys",
            "general.clips_key",
            "general.clips_at",
            "general.number_keys",
            "general.search_key",
            "feeds.clipboard",
            "feeds.skip_secrets",
            "feeds.forget_days",
            "feeds.remember",
        ],
        Page::Ai => &["ai.t3", "ai.claude", "ai.codex", "ai.ask_claude", "ai.ask_codex", "ai.orca", "ai.number", "ai.both", "ai.count", "ai.detail", "ai.grouped", "ai.warn"],
        Page::About => &["general.updates"],
    }
}
/// What starts over with a page and what that is called. With About it is everything that is on a page.
pub fn reset(p: Page) -> (&'static str, Vec<&'static str>) {
    match p {
        Page::About => (tr("Reset all settings"), Page::ALL.into_iter().flat_map(keys_of).copied().collect()),
        p => (tr("Reset this page"), keys_of(p).into()),
    }
}

fn rows(l: &mut List, p: Page) {
    page_rows(l, p);
    let (what, keys) = reset(p);
    let cfg = &l.ui.st.cfg;
    // Only a page that is not as it was at first can start over. So a search lists a reset for the pages that have
    // something to reset, not one under every page.
    if cfg.reset(&keys) != *cfg {
        l.fresh();
        l.button(what, tr("What you pinned, hid or named stays"), tr("Reset"), Act::Open(What::Menu(Menu::Reset(p))));
    }
    // The way out stands below everything, after what can still be started over.
    if p == Page::About {
        l.fresh();
        l.button(tr("Quit"), tr("The Windows taskbar comes back at once"), tr("Quit"), Act::Quit);
    }
}
fn page_rows(l: &mut List, p: Page) {
    match p {
        Page::General => general(l),
        Page::Look => look(l),
        Page::Bar => bar(l),
        Page::Islands => islands(l),
        Page::Pill => pill(l),
        Page::Apps => apps(l),
        Page::Home => home(l),
        Page::Quick => quick(l),
        Page::Search => search(l),
        Page::Alerts => alerts(l),
        Page::Keys => keys(l),
        Page::Ai => ai(l),
        Page::About => about(l),
    }
}

fn general(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("Basics"));
    let all = ardor_core::i18n::locales();
    let label = ardor_core::i18n::find(&cfg.general.language).map_or(tr("Auto"), |l| l.name());
    let widest = all.iter().map(|l| l.name()).chain([tr("Auto")]).map(|n| l.ui.p.measure(n, 13.0, 600)).fold(0.0, f32::max);
    l.select(tr("Language"), "", label, widest, Menu::Language);
    l.field(tr("What to call you"), "", Field::Name, st.user.split(' ').next().unwrap_or(""));
    let size = st.size.unwrap_or(cfg.general.size);
    l.amount(tr("Interface scale"), &format!("{size}%"), (size - General::SIZE_MIN) / (General::SIZE_MAX - General::SIZE_MIN), Slide::Size);
    l.section("Windows");
    if !st.installed {
        l.button(tr("Install Ardor"), tr("Copies it to your programs and adds it to Start and to Installed apps"), tr("Install"), Act::Install);
    }
    l.switch(tr("Start with Windows"), "", st.autostart, Act::Autostart(!st.autostart));
    l.toggle(tr("Step aside for games"), tr("Hides the bar in full-screen games. Win and Alt+Tab follow your shortcut settings"), cfg.games.step_aside, |c| c.games.step_aside ^= true);
    let games = cfg.games.exes.clone();
    l.under(cfg.games.step_aside, tr("Step aside for games"), move |l| {
        for game in &games {
            let gone = game.clone();
            l.button(game, "", tr("Remove"), Act::Set(Rc::new(move |c| c.games.exes.retain(|x| x != &gone))));
        }
        l.field_add(tr("Add a game"), tr("Its process name, such as game.exe"), Field::Game, "game.exe");
    });
    // What stands in for a program of Windows is named while this is closed, so that it is found again.
    let stand = |t: Tool, name| (cfg.tools.chosen(t).is_some(), name);
    let summary = chosen(
        [stand(Tool::TaskManager, tr("Task Manager")), stand(Tool::Files, tr("File manager")), stand(Tool::Settings, tr("Windows settings")), stand(Tool::Cleaner, tr("Disk cleanup"))],
        tr("As in Windows"),
    );
    if l.section_fold("general.programs", tr("Programs"), &summary, &["tools.task_manager", "tools.file_manager", "tools.settings", "tools.disk_cleaner"]) {
        stand_ins(l);
    }
    l.section(tr("Network"));
    speed_test_row(l);
    l.section(tr("Privacy"));
    l.note(tr("There is no account and no tracking. Notes, clipboard and screen time live in one folder on this PC and are never sent anywhere."));
    l.note(tr("Login codes are forgotten when Ardor closes, unless you pin one. Notifications are only read while the home panel, the pill or login codes need them."));
    l.button(tr("Clipboard"), tr("What you copied, with pictures and a search"), tr("Clipboard settings"), Act::Open(What::Settings(Page::Keys)));
    l.toggle(tr("Websites in screen time"), tr("Reads the local history of Chrome, Brave and Vivaldi; nothing leaves this PC and nothing is changed"), cfg.feeds.websites, |c| {
        c.feeds.websites ^= true
    });
    l.under(cfg.feeds.websites, tr("Websites in screen time"), |l| {
        l.button(tr("Forget website history"), tr("Removes the stored website names and times from screen.json"), tr("Forget"), Act::ForgetSites);
    });
    l.section(tr("Your data"));
    your_data(l);
    l.section(tr("What goes online"));
    l.note(tr("GitHub is asked for new versions, unless you switch that off. The rest only if you switch it on: weather (Open-Meteo), calendars at the addresses you add, public contributions from GitHub. Web searches open in your browser."));
    l.note(tr("Lyrics come from lrclib.net, also only if you switch them on. It is told the title and the artist of each song, once."));
}

/// The three programs of Windows another one can take the place of.
fn stand_ins(l: &mut List) {
    for (t, title) in [(Tool::TaskManager, tr("Task Manager")), (Tool::Files, tr("File manager")), (Tool::Settings, tr("Windows settings")), (Tool::Cleaner, tr("Disk cleanup"))] {
        match l.ui.st.cfg.tools.chosen(t) {
            Some(p) => l.button(title, p, tr("Reset"), Act::Set(Rc::new(move |c| c.tools.slot(t).clear()))),
            None => l.button(title, tr("The one that comes with Windows"), tr("Choose"), Act::ChooseTool(t)),
        }
    }
}

/// The folder everything of Ardor is in, and the settings as a file, to keep or to take along.
fn your_data(l: &mut List) {
    l.button(tr("Your data"), "", tr("Open folder"), Act::Url(ardor_platform::util::data_dir().to_string_lossy().into_owned()));
    l.button(tr("Settings in a file"), tr("For another PC or to be safe. The addresses of your calendars are in it too"), tr("Save…"), Act::KeepSettings);
    l.button(tr("Settings from a file"), tr("Takes the place of what is set now"), tr("Load…"), Act::Open(What::Menu(Menu::LoadSettings)));
}

/// Measures the connection on demand, with its progress or last result below the title.
fn speed_test_row(l: &mut List) {
    let st = l.ui.st;
    let title = tr("Test connection speed");
    if let Some(run) = &st.speed_run {
        let stage = match run.stage {
            ardor_platform::speed::Stage::Ping => tr("Ping"),
            ardor_platform::speed::Stage::Down => tr("Download"),
            ardor_platform::speed::Stage::Up => tr("Upload"),
        };
        let sub = format!("{} · {} {}%", tr("Testing connection…"), stage, percent((run.progress.clamp(0.0, 1.0) * 100.0).round() as u32));
        l.button(title, &sub, tr("Cancel"), Act::SpeedCancel);
    } else if let Some(rep) = &st.speed {
        let sub = format!("{} {:.0} ms · {} {:.1} Mbps · {} {:.1} Mbps", tr("Ping"), rep.ping_ms, tr("Download"), rep.down_mbps, tr("Upload"), rep.up_mbps);
        l.button(title, &sub, tr("Test again"), Act::SpeedTest);
    } else {
        let sub = st.speed_error.as_deref().unwrap_or(tr("Measured with Cloudflare, up to 30 MB"));
        l.button(title, sub, tr("Test"), Act::SpeedTest);
    }
}

/// The names of what is switched on in a folded part, for its heading while it is closed; `none` when nothing is.
fn chosen<T: AsRef<str>>(on: impl IntoIterator<Item = (bool, T)>, none: &'static str) -> String {
    let on: Vec<_> = on.into_iter().filter(|(on, _)| *on).map(|(_, name)| name.as_ref().to_string()).collect();
    if on.is_empty() {
        none.into()
    } else {
        on.join(" · ")
    }
}

fn look(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("Glass"));
    // What would change nothing is not there, and the reason is.
    let own = st.contrast.is_none();
    if !own {
        l.note(tr("A contrast theme is switched on in Windows, so its colours are used here too."));
    }
    l.unless(own, || tr("Only while no contrast theme is used in Windows").to_string(), |l| {
        l.pick(tr("Theme"), "", picks!(cfg.look.theme, look.theme; tr("Dark") => Theme::Dark, tr("Light") => Theme::Light, tr("Like Windows") => Theme::Auto));
        presets(l);
        let transparency = st.look.transparency;
        if !transparency {
            l.note(tr("Transparency effects are switched off in Windows, so the glass is solid."));
        }
        l.unless(transparency, || tr("Only while transparency effects are on in Windows").to_string(), |l| {
            l.pick(
                tr("Background"),
                tr("Live blurs what is behind; wallpaper costs less"),
                picks!(cfg.look.glass, look.glass; tr("Live") => Glass::Live, tr("Frosted") => Glass::Frosted, tr("Liquid") => Glass::Liquid, tr("Wallpaper") => Glass::Wallpaper, tr("Solid") => Glass::Solid),
            );
            if matches!(cfg.look.glass, Glass::Live | Glass::Frosted | Glass::Liquid) && st.saving() {
                l.note(tr("Power is being saved, so the glass is made from the wallpaper for now."));
            }
        });
        if let Some(q) = l.row(tr("Tint"), tr("How strongly the glass is coloured"), 230.0) {
            let r = rect(q.right() - 220.0, q.cy() - 15.0, 220.0, 30.0);
            l.ui.slider(r, (cfg.look.tint - 0.1) / 0.85, None, tr("Tint"), Slide::Tint);
        }
        l.amount(tr("Shadows"), &percent(cfg.look.shadows), cfg.look.shadows / 100.0, Slide::Shadows);
    });
    l.amount(tr("Round corners"), &percent(cfg.look.corners), cfg.look.corners / 100.0, Slide::Corners);
    l.unless(
        own,
        || tr("Only while no contrast theme is used in Windows").to_string(),
        |l| {
            l.pick(tr("Border"), "", picks!(cfg.look.border, look.border; tr("Off") => Border::Off, tr("Normal") => Border::Normal, tr("Clearer") => Border::Clear));
        },
    );
    l.pick(
        tr("Save power"),
        tr("Calmer, with the wallpaper as glass"),
        picks!(cfg.look.saving, look.saving; tr("Like Windows") => Saving::Windows, tr("Always") => Saving::Always, tr("Never") => Saving::Never),
    );
    l.unless(own, || tr("Only while no contrast theme is used in Windows").to_string(), accent);
    let font = Some(cfg.look.font.as_str()).filter(|f| !f.is_empty()).unwrap_or(tr("Like Windows"));
    let wide = l.ui.p.measure(font, 13.0, 600).max(100.0);
    l.select(tr("Typeface"), "", font, wide, Menu::Fonts);
    l.section(tr("Motion"));
    l.pick(tr("Animations"), "", picks!(cfg.look.animations, look.animations; tr("Like Windows") => Animations::Windows, tr("On") => Animations::On, tr("Off") => Animations::Off));
    let moves = st.moves();
    if !moves && cfg.look.animations == Animations::Windows {
        l.note(tr("Animation effects are switched off in Windows, so everything appears at once here too."));
    }
    l.unless(
        moves,
        || tr("Only while animation effects are on in Windows").to_string(),
        |l| {
            l.pick(tr("Character"), "", picks!(cfg.look.style, look.style; tr("Springy") => MotionStyle::Springy, tr("Calm") => MotionStyle::Calm));
            l.pick(tr("Speed"), "", picks!(cfg.look.speed, look.speed; tr("Relaxed") => MotionSpeed::Relaxed, tr("Normal") => MotionSpeed::Normal, tr("Snappy") => MotionSpeed::Snappy));
            l.toggle(tr("Scroll long titles"), "", cfg.look.marquee, |c| c.look.marquee ^= true);
        },
    );
}

/// The choice of the screen that the rest of the page is about, if it is one alone. What is looked for is found among the
/// settings for all of them.
fn only(l: &mut List) -> Option<String> {
    let st = l.ui.st;
    if st.choice().is_empty() {
        return None;
    }
    let widest = st.choice().iter().map(|d| d.name.as_str()).chain([tr("All screens")]).map(|n| l.ui.p.measure(n, 13.0, 600)).fold(0.0, f32::max);
    l.select(tr("Settings for"), "", st.only().map_or(tr("All screens"), |d| &d.name), widest, Menu::Screens);
    st.only().filter(|_| l.find.is_none()).map(|d| d.key.clone())
}
/// Whether that screen has a bar. Returns what it is now.
fn has_bar(l: &mut List, key: &str) -> bool {
    let st = l.ui.st;
    let all: Vec<String> = st.displays.iter().map(|d| d.key.clone()).collect();
    let bars = st.cfg.bar.bars(&all.iter().map(|k| k.as_str()).collect::<Vec<_>>());
    let on = bars.iter().any(|n| all[*n] == key);
    let screen = key.to_owned();
    let toggle = Act::Set(Rc::new(move |c| c.bar.toggle_screen(&screen, &all.iter().map(|k| k.as_str()).collect::<Vec<_>>())));
    if on && bars.len() == 1 {
        l.switch_locked(tr("Bar on this screen"), tr("One screen always keeps its bar"));
    } else {
        l.switch(tr("Bar on this screen"), "", on, toggle);
    }
    on
}
fn hiding(l: &mut List, now: Hide, set: impl Fn(Hide) -> Change) {
    let items = [(tr("Never"), Hide::Never), (tr("When in the way"), Hide::Covered), (tr("Always"), Hide::Always)];
    l.pick(tr("Hide by itself"), tr("Touch the screen edge to bring it back"), &items.map(|(name, h)| (name, now == h, set(h))));
}
fn hiding_note(l: &mut List, now: Hide) {
    match now {
        Hide::Never => {}
        Hide::Covered => l.note(tr("The bar leaves while a window reaches it. The pill still comes out for notifications, codes and the volume.")),
        Hide::Always => l.note(tr("The pill still comes out for notifications, codes and the volume.")),
    }
}

fn screen_position(l: &mut List, key: &str) {
    let bar = &l.ui.st.cfg.bar;
    let current = bar.screens.get(key).and_then(|s| s.edge);
    let choices = [(tr("Automatic"), None), (tr("Bottom"), Some(Edge::Bottom)), (tr("Top"), Some(Edge::Top)), (tr("Left"), Some(Edge::Left)), (tr("Right"), Some(Edge::Right))];
    let default = choices.iter().find(|(_, edge)| *edge == Some(bar.edge)).unwrap().0;
    let items = choices.map(|(name, edge)| {
        let key = key.to_owned();
        let change: Change = Rc::new(move |c| c.bar.on_screen(&key, |s| s.edge = edge));
        (name, current == edge, change)
    });
    l.pick(tr("Place on the screen"), &format!("{} · {default}", tr("All screens")), &items);
}

fn bar(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    if let Some(key) = only(l) {
        if has_bar(l, &key) {
            screen_position(l, &key);
            let (now, all) = (cfg.bar.hide_on(&key), cfg.bar.hide);
            // What is like on the other screens goes on following them.
            hiding(l, now, |h| {
                let key = key.clone();
                Rc::new(move |c: &mut Config| c.bar.on_screen(&key, |s| s.hide = (h != all).then_some(h)))
            });
            hiding_note(l, now);
        }
        return;
    }
    l.section(tr("Windows taskbar"));
    l.toggle(tr("Replace the taskbar"), tr("The Windows taskbar hides while this runs"), cfg.general.replace_taskbar, |c| c.general.replace_taskbar ^= true);
    l.section(tr("Position"));
    l.pick(tr("Place on the screen"), "", picks!(cfg.bar.edge, bar.edge; tr("Bottom") => Edge::Bottom, tr("Top") => Edge::Top, tr("Left") => Edge::Left, tr("Right") => Edge::Right));
    l.amount(tr("Height"), &format!("{} px", cfg.bar.height as u32), (cfg.bar.height - Bar::HEIGHT_MIN) / (Bar::HEIGHT_MAX - Bar::HEIGHT_MIN), Slide::Height);
    l.amount(tr("Distance from the edge"), &format!("{} px", cfg.bar.distance as u32), cfg.bar.distance / Bar::DISTANCE_MAX, Slide::Distance);
    l.toggle(tr("On every screen"), "", cfg.bar.all_screens, |c| c.bar.all_screens ^= true);
    l.under(cfg.bar.all_screens, tr("On every screen"), |l| {
        l.pick(
            tr("Open apps"),
            tr("On the bar of each screen"),
            picks!(cfg.bar.apps_on, bar.apps_on; tr("Every app") => AppsOn::Everywhere, tr("All on main") => AppsOn::MainAndOwn, tr("Only its own") => AppsOn::Own),
        );
    });
    hiding(l, cfg.bar.hide, |h| Rc::new(move |c: &mut Config| c.bar.hide = h));
    let (never, reserve, upright) = (cfg.bar.hide == Hide::Never, cfg.bar.reserve_space, cfg.bar.edge.upright());
    l.under_value(never, tr("Hide by itself"), tr("Never"), |l| {
        let ends = if upright { tr("Maximised windows end beside it") } else { tr("Maximised windows end above it") };
        l.toggle(tr("Keep space for the bar"), ends, reserve, |c| c.bar.reserve_space ^= true);
    });
    hiding_note(l, cfg.bar.hide);
    // What happens while the bar is away is in sight; how it glows is a detail, folded away until one of it is changed.
    let hidden = cfg.bar.hide != Hide::Never || st.choice().iter().any(|d| cfg.bar.hide_on(&d.key) != Hide::Never);
    l.under_not(hidden, tr("Hide by itself"), tr("Never"), |l| {
        let delay = cfg.bar.hide_delay_seconds;
        let label = if delay == 0 { tr("Off").to_string() } else { ardor_core::i18n::exact(delay as i64) };
        l.amount(tr("Delay before hiding"), &label, delay as f32 / Bar::HIDE_DELAY_MAX as f32, Slide::HideDelay);
    });
    let (glow, apps, seconds) = (cfg.bar.edge_glow, cfg.bar.edge_glow_apps, cfg.bar.edge_glow_seconds);
    let summary = chosen([(glow, tr("Glow at the screen edge").to_string()), (apps, format!("{} · {seconds} s", tr("Glow when an app opens or flashes")))], tr("Off"));
    l.under_not(hidden, tr("Hide by itself"), tr("Never"), |l| {
        l.toggle(tr("Thin line while hidden"), tr("Shows where the bar comes out, and turns amber when a program wants you"), cfg.bar.line, |c| c.bar.line ^= true);
        l.toggle(tr("Come out when a program wants you"), tr("And stay until you have looked at it"), cfg.bar.on_alert, |c| c.bar.on_alert ^= true);
        if l.section_fold("bar.glow", tr("Edge glow"), &summary, &["bar.edge_glow", "bar.edge_glow_apps", "bar.edge_glow_seconds"]) {
            l.toggle(tr("Glow at the screen edge"), "", glow, |c| c.bar.edge_glow ^= true);
            l.toggle(tr("Glow when an app opens or flashes"), "", apps, |c| c.bar.edge_glow_apps ^= true);
            l.under(apps, tr("Glow when an app opens or flashes"), |l| {
                l.pick(tr("For how long"), "", picks!(cfg.bar.edge_glow_seconds, bar.edge_glow_seconds; tr("1 s") => 1, tr("2 s") => 2, tr("3 s") => 3, tr("5 s") => 5));
            });
        }
    });
    l.toggle(tr("Reveal in full screen"), tr("Hold the pointer at the screen edge to bring the bar out. Never in games"), cfg.bar.fullscreen_reveal, |c| c.bar.fullscreen_reveal ^= true);
    l.under(cfg.bar.fullscreen_reveal, tr("Reveal in full screen"), |l| {
        let ms = cfg.bar.fullscreen_reveal_ms;
        let at = (ms - Bar::FULLSCREEN_REVEAL_MIN) as f32 / (Bar::FULLSCREEN_REVEAL_MAX - Bar::FULLSCREEN_REVEAL_MIN) as f32;
        l.amount(tr("Edge hold delay"), &format!("{ms} ms"), at, Slide::FullscreenReveal);
    });
    l.section(tr("Layout"));
    let layout = |to: Layout| -> Change { Rc::new(move |c: &mut Config| c.bar.arrange(to)) };
    let now = cfg.bar.layout();
    l.pick(tr("Layout preset"), "", &[(tr("Middle"), Layout::Middle), (tr("As in Windows"), Layout::Windows)].map(|(name, to)| (name, now == Some(to), layout(to))));
    l.pick(
        tr("Background behind the bar"),
        tr("One strip of glass from side to side"),
        picks!(cfg.bar.backing, bar.backing; tr("Off") => Backing::Off, tr("When maximised") => Backing::Filled, tr("Always") => Backing::Always),
    );
    l.under_not(cfg.bar.backing != Backing::Off, tr("Background behind the bar"), tr("Off"), |l| {
        l.pick(
            tr("Backing style"),
            "",
            picks!(cfg.bar.backing_style, bar.backing_style; tr("Glass") => BackingStyle::Glass, tr("Blur") => BackingStyle::Blur, tr("Acrylic") => BackingStyle::Acrylic, tr("Opaque") => BackingStyle::Opaque),
        );
    });
    l.toggle(tr("Full width"), tr("The apps take the room the other islands leave"), cfg.bar.wide, |c| c.bar.wide ^= true);
    l.toggle(tr("Lock the layout"), tr("Islands and apps stay where they are"), cfg.bar.locked, |c| c.bar.locked ^= true);
    l.button(tr("Reset the layout"), tr("The islands you see at the start come back to their places"), tr("Reset"), Act::Open(What::Menu(Menu::ResetLayout)));
    l.section(tr("Behaviour"));
    l.toggle(tr("Hide Quit from the menu"), tr("The item that ends Ardor is left out of the menu of the bar"), cfg.bar.hide_quit, |c| c.bar.hide_quit ^= true);
    if st.has_horizontal_bar() {
        l.toggle(tr("Floating panels"), tr("Open panels without moving the icons on the bar"), cfg.bar.floating_panels, |c| c.bar.floating_panels ^= true);
    }
    l.toggle(tr("Hover lift"), tr("Islands rise slightly under the pointer"), cfg.bar.hover_lift, |c| c.bar.hover_lift ^= true);
    l.pick(tr("Mouse wheel over the bar"), "", picks!(cfg.bar.scrolling, bar.scrolling; tr("Volume") => Scrolling::Volume, tr("Switch desktops") => Scrolling::Desktops));
    l.under_value(cfg.bar.scrolling == Scrolling::Volume, tr("Mouse wheel over the bar"), tr("Volume"), |l| {
        l.pick(
            tr("Volume wheel area"),
            "",
            picks!(
                cfg.bar.volume_wheel,
                bar.volume_wheel;
                tr("Pill & status") => VolumeWheel::PillAndStatus,
                tr("All islands") => VolumeWheel::AllIslands,
                tr("Whole bar") => VolumeWheel::WholeEdge
            ),
        );
    });
}

fn islands(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    if let Some(key) = only(l) {
        if !has_bar(l, &key) {
            return;
        }
        l.section(tr("On the bar of this screen"));
        for i in cfg.bar.islands().filter(|i| *i != Island::Tray || cfg.bar.has_tray()) {
            let (on, key) = (cfg.bar.is_on(i, &key), key.clone());
            let act = Act::Set(Rc::new(move |c: &mut Config| {
                c.bar.on_screen(&key, |s| {
                    s.without.retain(|x| *x != i);
                    s.without.extend(on.then_some(i));
                })
            }));
            let here = st.only().is_some_and(|d| d.monitor == l.ui.ctx.monitor);
            let sub = if here { l.room(i) } else { "" };
            l.switch(island_name(i), sub, on, act);
        }
        return;
    }
    l.section(tr("On the bar"));
    if !cfg.bar.locked {
        l.note(tr("Drag islands along the bar to arrange them."));
    }
    let ends = match cfg.bar.edge.upright() {
        true => [tr("Top"), tr("Bottom")],
        // Where one reads from right to left, the first group is on the right.
        false if st.rtl => [tr("Right"), tr("Left")],
        false => [tr("Left"), tr("Right")],
    };
    for i in Island::ALL.iter().copied() {
        let now = cfg.bar.zone(i);
        let places = [(tr("Off"), None), (ends[0], Some(Zone::Left)), (tr("Middle"), Some(Zone::Middle)), (ends[1], Some(Zone::Right))];
        // The tray is there as soon as something is pinned to it.
        let places = places.iter().filter(|p| p.1.is_some() || (!i.fixed() && i != Island::Tray) || i == Island::Pill);
        let places: Vec<_> = places
            .map(|(name, z)| {
                (*name, now == *z, {
                    let z = *z;
                    Rc::new(move |c: &mut Config| c.bar.put(i, z)) as Change
                })
            })
            .collect();
        match i {
            Island::Tray if !cfg.bar.has_tray() => {}
            _ => {
                let sub = l.room(i);
                l.pick(island_name(i), sub, &places)
            }
        }
        if i == Island::System {
            let on = now.is_some();
            l.under(on, island_name(Island::System), |l| {
                l.toggle(tr("Show CPU curve"), "", cfg.bar.system_curve, |c| c.bar.system_curve ^= true);
                let no_disk = cfg.bar.zone(Island::Disk).is_none();
                l.under_value(no_disk, island_name(Island::Disk), tr("Off"), |l| {
                    l.pick(tr("Disk readout"), "", picks!(cfg.bar.disk, bar.disk; tr("Free space") => DiskShows::Free, tr("Activity") => DiskShows::Activity, tr("Speeds") => DiskShows::Speed));
                });
            });
            let parts = [Island::Memory, Island::Cpu, Island::Disk].into_iter().any(|x| cfg.bar.zone(x).is_some());
            if parts {
                l.under_value(!on, island_name(Island::System), tr("Off"), |l| {
                    l.button(tr("Combine CPU, memory and disk"), tr("Merge into one system monitor capsule"), tr("Merge"), Act::Set(Rc::new(|c: &mut Config| c.bar.merge_system())));
                });
            }
        }
        // Whose contributions the island shows is set beside it.
        if i == Island::Github {
            l.field("GitHub", tr("Shows public contributions of this user"), Field::Github, tr("User name"));
        }
        if i == Island::Desktops {
            l.under(now.is_some(), island_name(Island::Desktops), |l| {
                l.pick(tr("On the desktops island"), "", picks!(cfg.bar.desktops, bar.desktops; tr("Dots") => Desks::Dots, tr("Numbers") => Desks::Numbers))
            });
        }
    }
    // On an upright bar there is only room for the compact form.
    if Island::ALL.iter().any(|i| i.meter() && cfg.bar.zone(*i).is_some()) && st.has_horizontal_bar() {
        l.pick(
            tr("Meters"),
            tr("Memory, processor and the like"),
            picks!(cfg.bar.meters, bar.meters; tr("Full") => Meters::Full, tr("Compact") => Meters::Compact, tr("Only the number") => Meters::Number),
        );
    }
    l.section(tr("Item sizes"));
    for i in Island::ALL.iter().copied().filter(|i| cfg.bar.zone(*i).is_some()) {
        let cur = cfg.bar.item_size(i);
        let sizes = [(tr("Compact"), ItemSize::Compact), (tr("Normal"), ItemSize::Normal), (tr("Wide"), ItemSize::Wide)]
            .map(|(name, size)| (name, cur == size, Rc::new(move |c: &mut Config| c.bar.set_item_size(i, size)) as Change));
        l.pick(island_name(i), "", &sizes);
    }
    l.section(tr("Tray"));
    l.button(tr("Tray icons"), "", tr("Choose"), Act::Open(What::Quick(Quick::Tray)));
    l.toggle(tr("An arrow for the other tray icons"), tr("Opens them next to the bar instead of in quick settings"), cfg.bar.tray_arrow, |c| {
        c.bar.tray_arrow ^= true;
        c.bar.place_tray();
    });
    hardware(l);
    l.section(island_name(Island::Status));
    let symbol = |l: &mut List, name: &str, s: Symbol| {
        let on = cfg.status.shows(s);
        l.switch(name, "", on, Act::Set(Rc::new(move |c| c.status.show(s, !on))));
    };
    let clock = cfg.status.shows(Symbol::Clock);
    symbol(l, tr("Clock"), Symbol::Clock);
    // How the clock reads goes with the clock, wherever it shows.
    l.pick(tr("Time format"), "", picks!(cfg.general.clock, general.clock; tr("Automatic") => Clock::Auto, tr("24 h") => Clock::H24, tr("12 h") => Clock::H12));
    let (seconds, two_lines, date_off) = (cfg.status.seconds, cfg.status.two_lines, cfg.status.date == DateShows::Off);
    l.under(clock, tr("Clock"), |l| l.toggle(tr("Show seconds"), "", seconds, |c| c.status.seconds ^= true));
    let widest = DateShows::ALL.iter().map(|d| l.ui.p.measure(&date_name(st, *d), 13.0, 600)).fold(0.0, f32::max);
    l.select(tr("Date"), "", &date_name(st, cfg.status.date), widest, Menu::Date);
    l.under(clock && !date_off, tr("Date"), |l| l.toggle(tr("Date below the time"), "", two_lines, |c| c.status.two_lines ^= true));
    l.pick(tr("A click on the clock opens"), "", picks!(cfg.status.calendar, status.calendar; tr("Home") => false, tr("Calendar") => true));
    // The weather is shown once there is a place it is the weather of.
    l.unless(cfg.weather.town.is_some(), || tr("Only while {} is chosen").replace("{}", tr("Town")), |l| symbol(l, tr("Weather"), Symbol::Weather));
    symbol(l, tr("Network"), Symbol::Network);
    symbol(l, tr("Sound"), Symbol::Sound);
    if st.battery.is_some() {
        symbol(l, tr("Battery"), Symbol::Battery);
    }
    symbol(l, tr("Microphone in use"), Symbol::Microphone);
    symbol(l, tr("Camera in use"), Symbol::Camera);
    l.pick(
        tr("Keyboard language"),
        tr("Automatic: when there is more than one"),
        picks!(cfg.status.keyboard, status.keyboard; tr("Automatic") => Shows::Auto, tr("Always") => Shows::Always, tr("Never") => Shows::Never),
    );
    let (pill, keyboard) = (cfg.status.keyboard_pill, cfg.status.keyboard);
    l.under_not(keyboard != Shows::Never, tr("Keyboard language"), tr("Never"), |l| {
        l.toggle(tr("Name it in the pill"), tr("For a moment, when the language changes"), pill, |c| c.status.keyboard_pill ^= true)
    });
    if !super::bar::opens_quick(st) {
        l.note(tr("Right-click the bar to open the quick settings."));
    }
    zones(l);
    weather(l);
}

/// Each says how late it is there, so that one sees at once what it is for.
fn zones(l: &mut List) {
    let st = l.ui.st;
    l.section(tr("Clocks for other time zones"));
    for id in &st.cfg.status.zones {
        let clock = st.clocks.iter().find(|k| k.id == *id);
        let sub = clock.map_or(String::new(), |k| {
            let (time, day) = st.elsewhere(k);
            [day, &time].join(" ").trim_start().into()
        });
        let gone = id.clone();
        // One that Windows does not know goes by what stands in the settings.
        l.button(clock.map_or(id, |k| &k.name), &sub, tr("Remove"), Act::Set(Rc::new(move |c| c.status.zones.retain(|z| *z != gone))));
    }
    l.button(tr("Add a time zone"), tr("Shown in Home, in the calendar, and when you point at the clock"), tr("Choose"), Act::Open(What::Menu(Menu::Zones)));
}

/// What the meters on the bar measure, and of what: folded away, as it is only for those who have the island.
fn hardware(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let on = |i: Island| cfg.bar.zone(i).is_some();
    let (memory, disk, network, gpu) = (on(Island::Memory), on(Island::Disk), on(Island::Network), on(Island::Gpu));
    let battery = st.battery.is_some() && cfg.status.shows(Symbol::Battery);
    let summary =
        chosen([(memory, island_name(Island::Memory)), (disk, island_name(Island::Disk)), (network, island_name(Island::Network)), (gpu, island_name(Island::Gpu)), (battery, tr("Battery"))], "");
    if !l.section_fold(
        "islands.hardware",
        tr("Hardware details"),
        &summary,
        &["bar.memory_alert", "bar.disk", "bar.drive", "bar.adapter", "bar.bits", "bar.gpu", "bar.card", "status.battery_percent", "status.battery_style", "status.devices"],
    ) {
        return;
    }
    l.under(memory, island_name(Island::Memory), |l| {
        l.toggle(tr("Show on alert"), &of_island(Island::Memory, tr("Only while memory stays above 85% for 10 seconds")), cfg.bar.memory_alert, |c| c.bar.memory_alert ^= true);
    });
    l.under(disk, island_name(Island::Disk), |l| {
        l.pick(
            tr("On the disk island"),
            &of_island(Island::Disk, ""),
            picks!(cfg.bar.disk, bar.disk; tr("Free space") => DiskShows::Free, tr("Activity") => DiskShows::Activity, tr("Speeds") => DiskShows::Speed),
        );
        // Known since the island measures them.
        if st.stats.disks.len() > 1 {
            let all = [tr("All together").to_string()].into_iter().chain(st.stats.disks.iter().map(|d| d.name())).collect::<Vec<_>>();
            let widest = all.iter().map(|n| l.ui.p.measure(n, 13.0, 600)).fold(0.0, f32::max);
            let name = match cfg.bar.drives(&st.stats.disks, |d| d.letter) {
                [d] => d.name(),
                _ => all[0].clone(),
            };
            l.select(tr("Drive"), &of_island(Island::Disk, ""), &name, widest, Menu::Drive);
        }
    });
    l.under(network, island_name(Island::Network), |l| {
        // Its name is known from the menu, and before that from measuring it.
        let id = &cfg.bar.adapter;
        let name = match st.adapters.iter().find(|a| a.id == *id) {
            _ if id.is_empty() => tr("Automatic"),
            Some(a) => &a.name,
            None if st.stats.adapter.is_empty() => tr("Not connected"),
            None => &st.stats.adapter,
        };
        let w = l.ui.p.measure(name, 13.0, 600);
        l.select(tr("Network adapter"), &of_island(Island::Network, ""), name, w, Menu::Adapter);
        let bytes = format!("{}{}", tr("MB"), tr("/s"));
        l.pick(tr("Speeds"), &of_island(Island::Network, ""), picks!(cfg.bar.bits, bar.bits; bytes.as_str() => false, tr("Mbps") => true));
    });
    l.under(gpu, island_name(Island::Gpu), |l| {
        let (cards, card) = (st.cards(), cfg.bar.card.as_str());
        if cards.len() > 1 || !card.is_empty() {
            let name = match card {
                "" => tr("Automatic"),
                _ if cards.contains(&card) || cards.is_empty() => card,
                _ => tr("Not connected"),
            };
            let w = l.ui.p.measure(name, 13.0, 600);
            l.select(tr("Card to show"), &of_island(Island::Gpu, ""), name, w, Menu::Card);
        }
        // One that was chosen may only be asleep.
        l.warn = cfg.bar.gpu == GpuShows::Temperature && card.is_empty() && st.stats.gpus.first().is_some_and(|g| g.celsius.is_none());
        let sub = if l.warn { tr("This card does not tell its temperature") } else { "" };
        l.pick(
            tr("On the graphics card island"),
            &of_island(Island::Gpu, sub),
            picks!(cfg.bar.gpu, bar.gpu; tr("Load") => GpuShows::Load, tr("Video memory") => GpuShows::Memory, tr("Temperature") => GpuShows::Temperature),
        );
    });
    if st.battery.is_some() {
        l.under(cfg.status.shows(Symbol::Battery), tr("Battery"), |l| {
            l.pick(
                tr("Battery percentage"),
                &tr("Low is {} or less").replace("{}", &percent(Status::LOW)),
                picks!(cfg.status.battery_percent, status.battery_percent; tr("Always") => Percentage::Always, tr("When low") => Percentage::Low, tr("Never") => Percentage::Never),
            );
            l.pick(
                tr("Battery icon"),
                "",
                picks!(cfg.status.battery_style, status.battery_style; tr("Classic") => BatteryStyle::Classic, tr("Capsule") => BatteryStyle::Capsule, tr("Segmented") => BatteryStyle::Segmented, tr("Upright") => BatteryStyle::Upright),
            );
        });
    }
    let sub = device_batteries_sub(st);
    l.toggle(tr("Batteries of devices"), &sub, cfg.status.devices, |c| c.status.devices ^= true);
}

/// What stands below "Batteries of devices": the devices that were found, or what it is for while none are known.
fn device_batteries_sub(st: &State) -> String {
    let devices: Vec<&str> = st.net.receivers.iter().filter(|d| d.connected && d.battery.is_some()).map(|d| d.name.as_str()).collect();
    if devices.is_empty() {
        tr("Connected Bluetooth devices with a battery").to_string()
    } else {
        devices.join(" · ")
    }
}

/// What a row of the hardware details says below its title: the island it is about, as it no longer stands under it.
fn of_island(i: Island, sub: &str) -> String {
    if sub.is_empty() {
        island_name(i).to_string()
    } else {
        format!("{} · {sub}", island_name(i))
    }
}

/// Where the weather is that is shown, and in what.
fn weather(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("Weather"));
    match &cfg.weather.town {
        Some(t) => l.button(&t.name, &t.region, tr("Remove"), Act::Set(Rc::new(|c| c.weather.town = None))),
        None => {
            l.field(tr("Town"), tr("Weather comes from Open-Meteo once you choose one"), Field::Town, tr("Search for a town"));
            for t in st.towns.iter().take(6) {
                l.button(&t.name, &t.region, tr("Choose"), Act::Town(t.clone()));
            }
            l.button(tr("Where I am"), tr("Asks Windows once, to about a kilometre"), tr("Choose"), Act::Here);
        }
    }
    l.pick(tr("Units"), "", picks!(cfg.weather.units, weather.units; "°C" => Units::Celsius, "°F" => Units::Fahrenheit));
    let air = cfg.weather.air;
    l.unless(
        cfg.weather.town.is_some(),
        || tr("Only while {} is chosen").replace("{}", tr("Town")),
        |l| l.toggle(tr("Air quality"), tr("With °C by the European index, with °F by the American one"), air, |c| c.weather.air ^= true),
    );
}

fn pill(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    // What it is comes first without a heading of its own: the page is called that already.
    let rests = at_rest();
    let widest = rests.iter().map(|r| l.ui.p.measure(r.1, 13.0, 600)).fold(0.0, f32::max);
    let label = rests.iter().find(|r| r.0 == cfg.pill.at_rest).map_or("", |r| r.1);
    let what = if cfg.pill.at_rest == AtRest::Nothing { tr("It comes back for music, timers and notifications") } else { tr("What it shows while nothing is going on") };
    l.select(tr("The pill at rest"), what, label, widest, Menu::AtRest);
    let at_rest = cfg.pill.at_rest;
    l.under_value(at_rest == AtRest::Words, tr("The pill at rest"), tr("Your own words"), |l| {
        l.field(tr("Your own words"), tr("Without any, it greets you"), Field::Words, &super::bar::greeting(l.ui.st))
    });
    if at_rest == AtRest::Weather && cfg.weather.town.is_none() {
        l.button(tr("Town"), tr("Weather comes from Open-Meteo once you choose one"), tr("Choose"), Act::Open(What::Settings(Page::Islands)));
    }
    l.toggle(tr("The same height as the rest of the bar"), "", cfg.pill.level, |c| c.pill.level ^= true);
    let widths = picks!(cfg.pill.width, pill.width; tr("As it is") => PillWidth::AsIs, tr("Wide") => PillWidth::Home, tr("Medium") => PillWidth::Medium, tr("Grows") => PillWidth::Grows);
    l.pick(tr("Width of the pill"), "", widths);
    if st.bright.is_some() {
        l.toggle(tr("Brightness"), tr("The pill shows it instead of the Windows bubble"), cfg.pill.brightness, |c| c.pill.brightness ^= true);
    }
    l.pick(
        tr("Over full screen"),
        tr("Where volume and brightness show"),
        picks!(cfg.pill.levels, pill.levels; tr("Bottom") => Edge::Bottom, tr("Top") => Edge::Top, tr("Left") => Edge::Left, tr("Right") => Edge::Right),
    );
    l.toggle(tr("Small changes"), tr("Caps Lock, Num Lock and another sound output show for a moment"), cfg.pill.changes, |c| c.pill.changes ^= true);
    music(l);
}

/// What the pill does with what plays, all in one place.
fn music(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("Music and lyrics"));
    let on = cfg.pill.music;
    l.toggle(tr("Music"), tr("What plays is listed below, so that you can leave it out"), on, |c| c.pill.music ^= true);
    l.under(on, tr("Music"), |l| {
        let mut all: Vec<&String> = cfg.pill.quiet.iter().chain(st.players.iter().map(|p| &p.app)).collect();
        all.sort();
        all.dedup();
        for app in all {
            let (on, app) = (!cfg.pill.quiet.contains(app), app.clone());
            let title = tr("Music from {}").replace("{}", &super::home::player_name(st, &app));
            l.switch(&title, "", on, Act::Set(Rc::new(move |c| if on { c.pill.quiet.push(app.clone()) } else { c.pill.quiet.retain(|q| *q != app) })));
        }
        l.toggle(tr("Show new songs in the pill"), tr("For a moment, also while it shows something else"), cfg.home.new_songs, |c| c.home.new_songs ^= true);
        l.toggle(tr("Only the cover"), tr("The title comes out while you point at the pill"), cfg.pill.cover, |c| c.pill.cover ^= true);
        l.toggle(tr("Keys for the music"), tr("Previous, pause and next while you point at the pill"), cfg.pill.keys, |c| c.pill.keys ^= true);
        let about = if cfg.pill.fills_progress(st.pal.edge.is_some()) { "" } else { tr("A thin line at the bottom of the pill") };
        l.toggle(tr("How far the song is"), about, cfg.pill.progress, |c| c.pill.progress ^= true);
        let progress = cfg.pill.progress;
        l.under(progress, tr("How far the song is"), |l| {
            let sub = if st.contrast.is_some() { tr("Not while a contrast theme is on in Windows") } else { "" };
            l.toggle(tr("Fill the pill background"), sub, cfg.pill.progress_background, |c| c.pill.progress_background ^= true);
        });
        l.toggle(tr("The player on its own"), tr("A click on the music opens only the player instead of all of Home"), cfg.pill.player, |c| c.pill.player ^= true);
        l.toggle(tr("Lyrics"), tr("Title and artist of what plays go to lrclib.net"), cfg.pill.lyrics, |c| c.pill.lyrics ^= true);
    });
    if st.contrast.is_none() {
        l.toggle(tr("Colour from the album cover"), "", cfg.look.album_colour, |c| c.look.album_colour ^= true);
    }
}

fn apps(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("On the bar"));
    l.toggle(tr("Show only running apps on the taskbar"), "", cfg.bar.running_only, |c| c.bar.running_only ^= true);
    l.toggle(tr("Middle-click to close an app"), tr("Closes all its windows instead of opening a new one"), cfg.bar.middle_click_closes, |c| c.bar.middle_click_closes ^= true);
    l.pick(
        tr("Open on the clicked screen"),
        tr("Open or move to that screen"),
        picks!(cfg.bar.open_on_screen, bar.open_on_screen; tr("Off") => OpenOnScreen::Off, tr("New windows") => OpenOnScreen::New, tr("All windows") => OpenOnScreen::All),
    );
    l.pick(tr("Several windows of an app"), "", picks!(cfg.bar.several, bar.several; tr("Next one") => Several::Next, tr("Show all") => Several::Show, tr("An icon each") => Several::Apart));
    let apart = cfg.bar.several == Several::Apart;
    let titles = cfg.bar.titles;
    l.under_value(apart, tr("Several windows of an app"), tr("An icon each"), |l| {
        if st.has_horizontal_bar() {
            l.toggle(tr("Titles next to the icons"), tr("While there is room for them"), titles, |c| c.bar.titles ^= true);
        }
    });
    l.pick(tr("Scrolling over an app"), "", picks!(cfg.bar.wheel, bar.wheel; tr("Off") => Wheel::Nothing, tr("Its windows") => Wheel::Windows, tr("Volume") => Wheel::Volume));
    let n = cfg.bar.recent;
    l.amount(tr("Recently used apps"), &n.to_string(), n as f32 / Bar::RECENT_MAX as f32, Slide::Recent);
    l.toggle(tr("Recycle Bin"), tr("Behind the apps, to drop files on"), cfg.bar.recycle_bin, |c| c.bar.recycle_bin ^= true);
    l.toggle(tr("Show names while pointing"), "", cfg.bar.labels, |c| c.bar.labels ^= true);
    l.toggle(tr("What apps offer in their menu"), tr("Recent folders and the like, on a right click"), cfg.bar.jumps, |c| c.bar.jumps ^= true);
    l.toggle(tr("Show badges on apps"), tr("Such as unread messages, or how far a copy is"), cfg.bar.badges, |c| c.bar.badges ^= true);
    l.under_not(!apart, tr("Several windows of an app"), tr("An icon each"), |l| {
        let which = picks!(cfg.bar.previews, bar.previews; tr("Always") => Previews::Always, tr("Several windows") => Previews::Several, tr("Off") => Previews::Never);
        l.pick(tr("Window previews"), tr("While pointing at an app"), which);
    });
    l.toggle(tr("Peek at windows"), tr("Shows a window while pointing at its preview, and the desktop at its button"), cfg.bar.peek, |c| c.bar.peek ^= true);
    // A list that only grows: folded, and not there at all while nothing is hidden.
    let hidden: Vec<(String, String)> = cfg.bar.hidden_apps.iter().map(|id| (id.clone(), st.app_name(id))).collect();
    if !hidden.is_empty() && l.section_fold("apps.hidden", tr("Hidden from the bar"), &chosen(hidden.iter().map(|(_, name)| (true, name.as_str())), ""), &[]) {
        for (k, name) in hidden {
            l.button(&name, "", tr("Show again"), Act::Set(Rc::new(move |c| c.bar.hidden_apps.retain(|x| *x != k))));
        }
    }
    l.section(tr("Icons of the apps"));
    let size = cfg.bar.icon();
    let widest = cfg.bar.widest_icon();
    l.amount(tr("App icon size"), &format!("{} px", size as u32), (size - Bar::ICON_SIZE_MIN) / (widest - Bar::ICON_SIZE_MIN), Slide::IconSize);
    let gap = cfg.bar.icon_gap;
    let gap_label = if gap > 0.0 { format!("{} px", gap as u32) } else { tr("Default").to_string() };
    let gap_at = Bar::icon_gap_at(gap);
    l.amount(tr("App icon spacing"), &gap_label, gap_at, Slide::IconGap);
    l.toggle(tr("Magnify icons"), "", cfg.bar.magnify, |c| c.bar.magnify ^= true);
    l.under(cfg.bar.magnify, tr("Magnify icons"), |l| {
        let v = (cfg.bar.growth - Bar::GROWTH_MIN) / (Bar::GROWTH_MAX - Bar::GROWTH_MIN);
        l.amount(tr("How much they grow"), &ardor_core::i18n::percent((cfg.bar.growth * 100.0).round() as u8), v, Slide::Growth);
        l.toggle(tr("Neighbours grow too"), "", cfg.bar.neighbours, |c| c.bar.neighbours ^= true);
    });
    l.under_value(cfg.look.style == MotionStyle::Springy, tr("Character"), tr("Springy"), |l| {
        l.toggle(tr("Let icons hop"), tr("On a click, while an app starts and when it wants attention"), cfg.bar.hop, |c| c.bar.hop ^= true)
    });
    l.toggle(tr("Round off square icons"), "", cfg.bar.round_icons, |c| c.bar.round_icons ^= true);
    l.pick(tr("Marks under open apps"), "", picks!(cfg.bar.marks, bar.marks; tr("Dots") => Marks::Dots, tr("Lines") => Marks::Lines, tr("Off") => Marks::None));
    l.section(tr("All windows"));
    l.toggle(tr("Round off maximised windows"), tr("Rounds maximised and snapped windows with a DWM corner preference, where Windows supports it"), cfg.bar.round_maximised, |c| {
        c.bar.round_maximised ^= true
    });
    // The switcher is a window thing, so all of it is here and not among the keys.
    l.section("Alt+Tab");
    l.toggle("Alt+Tab", tr("Live window switcher; type to filter, Del or Ctrl+W closes"), cfg.general.alt_tab, |c| c.general.alt_tab ^= true);
    let on = cfg.general.alt_tab;
    l.under(on, "Alt+Tab", |l| {
        l.toggle(tr("Alt and the key above Tab"), tr("Goes through the windows of the app in front"), cfg.switcher.same_app, |c| c.switcher.same_app ^= true);
        l.pick(tr("Place on the screen"), "", picks!(cfg.switcher.place, switcher.place; tr("Middle") => SwitcherAt::Middle, tr("At the bar") => SwitcherAt::Bar));
        l.toggle(tr("Only windows of this screen"), tr("The one the pointer is on"), cfg.switcher.this_screen, |c| c.switcher.this_screen ^= true);
        l.toggle(tr("Choose only by click"), tr("Pointing at a window does not select it"), cfg.switcher.by_click, |c| c.switcher.by_click ^= true);
    });
    // Those that were chosen stay in the list while they are closed, or they could not be switched off.
    let closed = cfg.bar.always_show.iter().filter(|id| !st.left_out.iter().any(|a| a.0 == **id)).map(|id| (id, None));
    let apps: Vec<_> = st.left_out.iter().map(|(id, why)| (id, Some(*why))).chain(closed).collect();
    if !apps.is_empty() {
        let names: Vec<_> = apps.iter().map(|(id, _)| (cfg.bar.always_show.contains(id), st.app_name(id))).collect();
        let summary = chosen(names.iter().map(|(on, name)| (*on, name.as_str())), tr("Off"));
        if l.section_fold("apps.always", tr("Always show"), &summary, &["bar.always_show"]) {
            l.note(tr("Windows of these apps stay out of the bar and Alt+Tab, as in Windows. Switch on the ones you miss."));
            for (id, why) in apps {
                let (k, on) = (id.clone(), cfg.bar.always_show.contains(id));
                let sub = match why {
                    Some(Aside::Asked) => tr("Asks to be left out"),
                    Some(Aside::ClickThrough) => tr("Lets clicks through"),
                    None => "",
                };
                l.switch(
                    &st.app_name(id),
                    sub,
                    on,
                    Act::Set(Rc::new(move |c| {
                        if on {
                            c.bar.always_show.retain(|x| *x != k);
                        } else if !c.bar.always_show.contains(&k) {
                            c.bar.always_show.push(k.clone());
                        }
                    })),
                );
            }
        }
    }
}

fn home(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("What the pill opens"));
    l.toggle(tr("Music"), "", cfg.home.media, |c| c.home.media ^= true);
    l.toggle(tr("Timer and focus"), "", cfg.home.timer, |c| c.home.timer ^= true);
    l.toggle(tr("Stash"), tr("Remembers what you copied"), cfg.home.stash, |c| c.home.stash ^= true);
    l.toggle(tr("To do"), "", cfg.home.todo, |c| c.home.todo ^= true);
    l.toggle(tr("Notifications"), "", cfg.home.notifications, |c| c.home.notifications ^= true);
    l.toggle(tr("Calendar"), "", cfg.home.calendar, |c| c.home.calendar ^= true);
    let timer = cfg.home.timer;
    l.under(timer, tr("Timer and focus"), |l| {
        l.section(tr("Timer and focus"));
        l.toggle(tr("Ring when the time is up"), "", cfg.home.ring, |c| c.home.ring ^= true);
        l.pick(tr("Quick timers"), tr("Minutes"), picks!(cfg.home.timers, home.timers; "3 · 10" => [3, 10], "5 · 15" => [5, 15], "10 · 30" => [10, 30], "20 · 60" => [20, 60]));
        // What focus does to the rest is among the alerts it quiets.
        l.button(tr("Focus mode"), "", tr("Settings"), Act::Open(What::Settings(Page::Alerts)));
        l.pick(tr("Focus timer"), tr("Minutes"), picks!(cfg.home.focus_minutes, home.focus_minutes; "15" => 15, "25" => 25, "45" => 45, "60" => 60, "90" => 90));
        l.pick(tr("Break after focus"), tr("Starts by itself"), picks!(cfg.home.break_minutes, home.break_minutes; tr("Off") => 0, "5" => 5, "10" => 10, "15" => 15));
    });
    let calendar_on = cfg.home.calendar;
    l.under(calendar_on, tr("Calendar"), calendar);
}

/// The calendar as it reads and as it is fed: which months, the second one, when the week begins, and the addresses.
fn calendar(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("Calendar"));
    let widest = Calendar::ALL.iter().map(|of| l.ui.p.measure(calendar_name(*of), 13.0, 600)).fold(0.0, f32::max);
    l.select(tr("Main calendar"), "", calendar_name(cfg.general.calendar), widest, Menu::Calendar);
    // The one in use already is no second one.
    let second = Some(cfg.general.second_calendar).filter(|of| *of != cfg.general.calendar).unwrap_or(Calendar::Off);
    l.select(tr("Second calendar"), tr("Such as lunar days, below those of the month"), calendar_name(second), widest, Menu::SecondCalendar);
    let [monday, saturday, sunday] = [0, 5, 6].map(|w| capital(weekday_alone(w)));
    l.pick(tr("First day of the week"), "", picks!(cfg.general.week, general.week; tr("Automatic") => Week::Auto, &monday => Week::Monday, &saturday => Week::Saturday, &sunday => Week::Sunday));
    l.pick(tr("Remind before events"), tr("Minutes"), picks!(cfg.home.remind_minutes, home.remind_minutes; tr("Off") => 0, "5" => 5, "10" => 10, "15" => 15, "30" => 30, "60" => 60));
    for (i, u) in cfg.feeds.calendars.iter().enumerate() {
        l.button(
            &short_url(u),
            tr("Refreshes every half hour"),
            tr("Remove"),
            Act::Set(Rc::new(move |c| {
                if i < c.feeds.calendars.len() {
                    c.feeds.calendars.remove(i);
                }
            })),
        );
    }
    l.field(tr("Add a calendar"), tr("Private .ics address from Google, Outlook or Apple"), Field::Calendar, "https://… or C:\\…ics");
    l.note(tr("Holidays come the same way: from the .ics address of a calendar with those of your country."));
}

/// What focus does, all of it: it belongs with the alerts it quiets.
fn focus_rows(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    let focus = &cfg.focus;
    l.section(tr("Focus mode"));
    l.switch(tr("Focus mode"), tr("Lasts until you turn it off or Ardor closes"), st.focus_active(), Act::ToggleFocusMode);
    l.toggle(tr("Follow the focus timer"), "", focus.with_timer, |c| c.focus.with_timer ^= true);
    l.toggle(tr("Reduce motion"), "", focus.reduced_motion, |c| c.focus.reduced_motion ^= true);
    l.toggle(tr("Allow urgent agent alerts"), "", focus.important_agents, |c| c.focus.important_agents ^= true);
    // Which islands and which apps step aside is a list each: folded, and open by itself once anything in them is not as it was.
    // Every zone is on the bar, not only the middle one, and one that was already hidden stays in the list to be switched back.
    let mut islands: Vec<Island> = Vec::new();
    for i in cfg.bar.islands().chain(focus.hidden_islands.iter().copied()) {
        if !i.fixed() && !islands.contains(&i) {
            islands.push(i);
        }
    }
    let hidden = chosen(islands.iter().map(|i| (!focus.shows_island(*i), island_name(*i))), tr("Nothing"));
    if l.section_fold("alerts.islands", tr("Hide during focus"), &hidden, &["focus.hidden_islands"]) {
        for i in islands {
            l.switch(
                island_name(i),
                "",
                !focus.shows_island(i),
                Act::Set(Rc::new(move |c| {
                    if c.focus.shows_island(i) {
                        c.focus.hidden_islands.push(i);
                    } else {
                        c.focus.hidden_islands.retain(|j| *j != i);
                    }
                })),
            );
        }
    }
    let ids: std::collections::BTreeSet<_> = st.tasks.iter().map(|t| &t.id).chain(focus.apps.iter()).collect();
    let mut rows: Vec<_> = ids.into_iter().map(|id| (st.app_name(id), id)).collect();
    rows.sort();
    let only = focus.selected_apps_only;
    let summary = if only { chosen(rows.iter().filter(|(_, id)| focus.shows_app(id)).map(|(name, _)| (true, name.as_str())), "") } else { tr("Off").into() };
    l.toggle(tr("Show only selected apps"), "", only, |c| c.focus.selected_apps_only ^= true);
    l.under(only, tr("Show only selected apps"), |l| {
        if l.section_fold("alerts.apps", tr("Apps"), &summary, &["focus.selected_apps_only", "focus.apps"]) {
            for (name, id) in rows {
                let id = id.clone();
                l.switch(
                    &name,
                    "",
                    focus.shows_app(&id),
                    Act::Set(Rc::new(move |c| {
                        if c.focus.shows_app(&id) {
                            c.focus.apps.retain(|app| app != &id);
                        } else {
                            c.focus.apps.push(id.clone());
                        }
                    })),
                );
            }
        }
    });
}

fn quick(l: &mut List) {
    let st = l.ui.st;
    let there = |t: &Tile, wide| st.cfg.quick.is_wide(*t) == wide && super::quick::useful(st, *t);
    l.pick(tr("Where quick settings open"), "", picks!(st.cfg.quick.at_pill, quick.at_pill; tr("At its button") => false, tr("At the pill") => true));
    for (wide, title) in [(true, tr("Wide tiles")), (false, tr("Small tiles"))] {
        l.section(title);
        let shown: Vec<Tile> = st.cfg.quick.tiles.iter().copied().filter(|t| there(t, wide)).collect();
        for (i, t) in shown.iter().enumerate() {
            tile(l, *t, wide, Some((i > 0, i + 1 < shown.len())));
        }
        for t in Tile::ALL.iter().filter(|t| there(t, wide) && !shown.contains(t)) {
            tile(l, *t, wide, None);
        }
    }
    l.section(tr("Devices"));
    l.toggle(tr("Sticks and disks to eject"), tr("A line for each one, only while it is plugged in"), st.cfg.quick.drives, |c| c.quick.drives ^= true);
    l.section(tr("Sliders"));
    l.toggle(tr("Show percentages"), "", st.cfg.quick.percent, |c| c.quick.percent ^= true);
    l.toggle(tr("One brightness slider for all screens"), "", st.cfg.quick.all_screens, |c| c.quick.all_screens ^= true);
    l.toggle(tr("Sound after changing the volume"), "", st.cfg.quick.chime, |c| c.quick.chime ^= true);
}

/// `places`: whether there is another one before and after it, if it is shown.
fn tile(l: &mut List, t: Tile, wide: bool, places: Option<(bool, bool)>) {
    let name = super::quick::tile(t).1;
    let detail = if t == Tile::DarkMode { tr("Of Windows and the apps") } else { "" };
    let Some(r) = l.card(name, detail, 156.0) else { return };
    l.ui.toggle(r, ROW_PAD, ROW_RADIUS, places.is_some(), name, Act::Set(Rc::new(move |c| c.quick.toggle(t))));
    let (glyph, label) = if wide { (g::SHRINK, tr("Small tiles")) } else { (g::EXPAND, tr("Wide tiles")) };
    let mut a = rect(r.right() - ROW_PAD - 156.0, r.cy() - 16.0, 102.0, 32.0);
    if let Some((before, after)) = places {
        for (there, back, glyph, label) in [(before, true, g::UP, tr("Move up")), (after, false, g::DOWN, tr("Move down"))] {
            let b = a.cut_left(34.0).center(32.0, 32.0);
            if there {
                l.ui.icon_button(b, glyph, label, Act::Set(Rc::new(move |c| c.quick.step(t, back)))).detail = name.into();
            }
        }
    } else {
        a.cut_left(68.0);
    }
    let b = a.cut_left(34.0).center(32.0, 32.0);
    let spot = l.ui.icon_button(b, glyph, label, Act::Set(Rc::new(move |c| c.quick.set_wide(t, !wide))));
    spot.detail = name.into();
    spot.tip = Some(label.into());
}

fn search(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("Search"));
    let name = Engine::KNOWN.iter().find(|k| k.0 == cfg.search.engine).map_or(tr("Another one"), |k| k.1);
    let widest = Engine::KNOWN.iter().map(|k| k.1).chain([tr("Another one")]).map(|n| l.ui.p.measure(n, 13.0, 600)).fold(0.0, f32::max);
    l.select(tr("Search the web with"), "", name, widest, Menu::Engine);
    let own = cfg.search.engine == Engine::Own;
    l.under_value(own, tr("Search the web with"), tr("Another one"), |l| {
        let fits = cfg.search.own.is_empty() || site(&cfg.search.own).is_some();
        l.field(tr("Address of the search"), if fits { tr("With %s where your words go") } else { tr("This is not an address with %s in it") }, Field::Engine, "https://example.com/?q=%s");
    });
    let files = cfg.search.files;
    l.toggle(tr("Find files"), tr("Uses the index Windows already keeps"), files, |c| c.search.files ^= true);
    l.under(files, tr("Find files"), |l| l.toggle("Everything", tr("While that program is running, it finds the files, on all disks"), cfg.search.everything, |c| c.search.everything ^= true));
    l.section(tr("Start"));
    let look = |to: StartButton| Act::Set(Rc::new(move |c: &mut Config| c.bar.start_button = to));
    let now = cfg.bar.start_button;
    let mut buttons = vec![
        (ardor_core::APP.to_string(), now == StartButton::Ardor, look(StartButton::Ardor)),
        (tr("Squares").into(), now == StartButton::Squares, look(StartButton::Squares)),
        // Choosing it again is the way to another one.
        (tr("Picture…").into(), now == StartButton::Picture, Act::ChooseIcon(super::bar::START.into())),
    ];
    if cfg.general.win_key {
        buttons.push((tr("No button").into(), now == StartButton::Hidden, look(StartButton::Hidden)));
    }
    l.choose(tr("Start button"), if now == StartButton::Hidden && cfg.general.win_key { tr("The Windows key still opens Start") } else { "" }, &buttons);
    l.toggle(tr("Use the Start menu of Windows"), if cfg.general.search_key { tr("Win+S still opens this one") } else { "" }, cfg.search.windows_start, |c| c.search.windows_start ^= true);
    if !cfg.search.windows_start {
        l.toggle(tr("Type to search while pointing at Start"), "", cfg.search.start_on_hover, |c| c.search.start_on_hover ^= true);
    }
    // Floating panels are at their buttons, and so is Start then.
    let places = [(tr("At the pill"), StartAt::Pill), (tr("In the middle"), StartAt::Middle), (tr("At the bar"), StartAt::Bar), (tr("At its button"), StartAt::Button)];
    let places = &places[(cfg.bar.floating_panels || !l.ui.st.has_horizontal_bar()) as usize..];
    let now = places.iter().map(|p| p.1).find(|p| *p == cfg.search.start_at).unwrap_or(StartAt::Button);
    let put = |to: StartAt| -> Change { Rc::new(move |c: &mut Config| c.search.start_at = to) };
    l.pick(tr("Where Start opens"), "", &places.iter().map(|(name, to)| (*name, now == *to, put(*to))).collect::<Vec<_>>());
    l.pick(tr("Size of Start"), "", picks!(cfg.search.start_size, search.start_size; tr("Small") => StartSize::Small, tr("Normal") => StartSize::Normal, tr("Large") => StartSize::Large));
    let pinned = cfg.search.pinned;
    l.toggle(tr("Show pinned apps"), "", pinned, |c| c.search.pinned ^= true);
    l.under(pinned, tr("Show pinned apps"), |l| {
        l.button(tr("Pins of the Windows menu"), tr("Adds them to those here, once. What is in a folder comes as single apps"), tr("Take over"), Act::TakePins)
    });
    l.toggle(tr("Show most used apps"), tr("By screen time in the last 7 days, without the pinned ones"), cfg.search.most_used, |c| c.search.most_used ^= true);
    l.toggle(tr("Show recently used apps"), tr("By the last time they were used, without the pinned ones and those already open"), cfg.search.recent_apps, |c| c.search.recent_apps ^= true);
    l.toggle(tr("Show recent files"), "", cfg.search.recent, |c| c.search.recent ^= true);
    l.toggle(tr("Folders beside the power button"), tr("Documents, downloads and pictures"), cfg.search.places, |c| c.search.places ^= true);
    let all_apps = cfg.search.all_apps;
    l.toggle(tr("Show all apps"), tr("Without them only the pinned ones; search still finds everything"), all_apps, |c| c.search.all_apps ^= true);
    l.under(all_apps, tr("Show all apps"), |l| {
        l.pick(tr("Arrange all apps"), "", picks!(cfg.search.apps_as, search.apps_as; tr("Grid") => AppsAs::Grid, tr("List") => AppsAs::List));
        l.under_value(cfg.search.apps_as == AppsAs::Grid, tr("Arrange all apps"), tr("Grid"), |l| {
            l.pick(tr("Order of all apps"), "", picks!(cfg.search.recent_first, search.recent_first; tr("By name") => false, tr("Recent") => true));
        });
        l.toggle(tr("Folders of the Windows menu"), tr("Apps that Windows keeps together stay together"), cfg.search.folders, |c| c.search.folders ^= true);
    });
    // What was hidden from Start is listed under any of the lists it is missing from.
    let either = all_apps || cfg.search.most_used || cfg.search.recent_apps;
    l.under_either3(either, tr("Show all apps"), tr("Show most used apps"), tr("Show recently used apps"), |l| {
        for id in &cfg.search.hidden {
            let k = id.clone();
            l.button(&st.app_name(id), tr("Hidden from Start"), tr("Show again"), Act::Set(Rc::new(move |c| c.search.hidden.retain(|x| *x != k))));
        }
    });
    l.section(tr("Good to know"));
    l.note(tr("Type a sum to calculate it, “timer 10” to start a timer, “yt”, “gh”, “wiki” or “maps” and a few words to search there."));
}

pub fn alert_sound_name(s: AlertSound) -> &'static str {
    match s {
        AlertSound::Off => tr("Off"),
        AlertSound::Soft => tr("Soft"),
        AlertSound::Chime => tr("Chime"),
        AlertSound::Drop => tr("Drop"),
        AlertSound::Bell => tr("Bell"),
        AlertSound::System => tr("System"),
    }
}

fn alerts(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("Notifications"));
    l.toggle(tr("Do not disturb"), tr("New ones wait quietly in the home panel"), cfg.alerts.do_not_disturb, |c| c.alerts.do_not_disturb ^= true);
    l.toggle(tr("Quiet while the screen is shared"), tr("Or recorded, or shown the same by a projector"), cfg.alerts.quiet_shared, |c| c.alerts.quiet_shared ^= true);
    let places = [
        (tr("Off"), None),
        (tr("Pill"), Some(Corner::Off)),
        ("↖", Some(Corner::TopLeft)),
        ("↑", Some(Corner::Top)),
        ("↗", Some(Corner::TopRight)),
        ("↙", Some(Corner::BottomLeft)),
        ("↘", Some(Corner::BottomRight)),
    ];
    let place = cfg.alerts.in_pill.then_some(cfg.alerts.card);
    let set = |p: Option<Corner>| Rc::new(move |c: &mut Config| (c.alerts.in_pill, c.alerts.card) = (p.is_some(), p.unwrap_or(Corner::Off))) as Change;
    l.pick(tr("Show new ones"), tr("In the pill or in a corner of the screen"), &places.map(|(name, p)| (name, p == place, set(p))));
    l.under(cfg.bar.all_screens, tr("On every screen"), |l| {
        l.pick(tr("On which screen"), "", picks!(cfg.alerts.screen, alerts.screen; tr("All screens") => TellOn::All, tr("Main screen") => TellOn::Main, tr("The one in use") => TellOn::Used))
    });
    l.pick(tr("For how long"), "", picks!(cfg.alerts.seconds, alerts.seconds; tr("4 s") => 4, tr("6 s") => 6, tr("10 s") => 10, tr("20 s") => 20));
    l.toggle(tr("Over full screen"), tr("New ones and login codes also show over a video or a game"), cfg.alerts.over_full, |c| c.alerts.over_full ^= true);
    l.toggle(tr("Offer login codes"), tr("A code from a message is one click from the clipboard"), cfg.alerts.codes, |c| c.alerts.codes ^= true);
    l.toggle(tr("Screenshots"), tr("They wait in the pill for a moment, to be dragged where you need them"), cfg.alerts.shots, |c| c.alerts.shots ^= true);
    l.toggle(tr("Downloads"), tr("A file waits in the pill once it is complete, to be opened or dragged away"), cfg.alerts.downloads, |c| c.alerts.downloads ^= true);
    l.under_not(cfg.alerts.in_pill, tr("Show new ones"), tr("Off"), |l| {
        l.toggle(tr("Hide the banners of Windows"), tr("Except for calls, alarms and reminders, which have buttons"), cfg.alerts.only_ours, |c| c.alerts.only_ours ^= true);
        l.toggle(tr("When a window or a tray icon flashes"), tr("Some messengers do nothing else when somebody writes"), cfg.alerts.flashing, |c| c.alerts.flashing ^= true);
    });
    if st.notes_denied {
        l.button(tr("Windows is not sharing notifications"), tr("Allow access in Windows settings"), tr("Open settings"), Act::Url("ms-settings:privacy-notifications".into()));
    }
    l.section(tr("Sound"));
    let widest = AlertSound::ALL.iter().map(|s| l.ui.p.measure(alert_sound_name(*s), 13.0, 600)).fold(0.0, f32::max);
    l.select(tr("Notification sound"), tr("Played when a notification appears in the pill"), alert_sound_name(cfg.alerts.sound), widest, Menu::AlertSound);
    let (sound, vol) = (cfg.alerts.sound, cfg.alerts.sound_volume);
    l.under_not(!matches!(sound, AlertSound::Off), tr("Notification sound"), tr("Off"), |l| {
        l.under_not(!matches!(sound, AlertSound::System), tr("Notification sound"), alert_sound_name(AlertSound::System), |l| {
            l.amount(tr("Volume"), &percent((vol * 100.0).round() as u32), vol, Slide::AlertVolume)
        });
    });
    l.button(tr("Test notification"), tr("Shows a sample notification in the pill"), tr("Test"), Act::TestAlert);
    // The agents are each a thing of its own; folded until one of them is switched on.
    let (t3, copilot, opencode) = (cfg.alerts.agents, cfg.alerts.copilot, cfg.alerts.opencode);
    let summary = chosen([(t3 != Agents::Off, "T3 Code"), (copilot != Agents::Off, "GitHub Copilot"), (opencode != Agents::Off, "OpenCode")], tr("Off"));
    if l.section_fold("alerts.agents", tr("Agents"), &summary, &["alerts.agents", "alerts.copilot", "alerts.opencode"]) {
        l.pick(
            "T3 Code",
            if st.found.t3.is_some() { tr("The pill tells, a click opens the thread") } else { tr("T3 Code is not on this computer") },
            picks!(cfg.alerts.agents, alerts.agents; tr("Off") => Agents::Off, tr("When needed") => Agents::Needed, tr("Also when done") => Agents::All),
        );
        if st.found.copilot || copilot != Agents::Off || l.find.is_some() {
            l.pick(
                "GitHub Copilot",
                tr("The pill tells, a click opens its window"),
                picks!(cfg.alerts.copilot, alerts.copilot; tr("Off") => Agents::Off, tr("When needed") => Agents::Needed, tr("Also when done") => Agents::All),
            );
        }
        if st.found.opencode || opencode != Agents::Off || l.find.is_some() {
            l.pick(
                "OpenCode",
                tr("Cannot tell when it asks for permission"),
                picks!(cfg.alerts.opencode, alerts.opencode; tr("Off") => Agents::Off, tr("When needed") => Agents::Needed, tr("Also when done") => Agents::All),
            );
        }
    }
    // Those that were told to be quiet, or whose flashing is ignored: a list that only grows, and not there while it is empty.
    let names: Vec<String> = cfg.alerts.muted.iter().chain(&cfg.alerts.no_flash).map(|id| st.app_name(id)).collect();
    let summary = chosen(names.iter().map(|n| (true, n.as_str())), "");
    if !names.is_empty() && l.section_fold("alerts.others", tr("From other programs"), &summary, &[]) {
        for id in &cfg.alerts.muted {
            let k = id.clone();
            l.button(&st.app_name(id), tr("New ones wait quietly in the home panel"), tr("Remove"), Act::Set(Rc::new(move |c| c.alerts.muted.retain(|x| *x != k))));
        }
        for id in &cfg.alerts.no_flash {
            let k = id.clone();
            l.button(&st.app_name(id), tr("Ignore when it flashes"), tr("Remove"), Act::Set(Rc::new(move |c| c.alerts.no_flash.retain(|x| *x != k))));
        }
    }
    focus_rows(l);
}

fn keys(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("Taken over from Windows"));
    l.toggle(tr("Windows key"), tr("Start, Win+1–9, Win+A, Win+N, Win+B, Win+S, Win+X"), cfg.general.win_key, |c| c.general.win_key ^= true);
    l.under(cfg.general.win_key, tr("Windows key"), |l| {
        l.toggle("Win+1–9", tr("Open or switch to an app on the bar"), cfg.general.number_keys, |c| c.general.number_keys ^= true);
        l.toggle("Win+S", tr("Opens this search. Switched off, that of Windows"), cfg.general.search_key, |c| c.general.search_key ^= true);
    });
    l.toggle(tr("Volume keys"), tr("The pill shows the volume instead of the Windows bubble"), cfg.general.media_keys, |c| c.general.media_keys ^= true);
    // What Win+V shows, and what of the clipboard is kept for it: all in one place, as it is one thing.
    l.section(tr("Clipboard"));
    let clips = cfg.general.clips_key;
    l.toggle("Win+V", if cfg.feeds.clipboard { tr("What you copied, with pictures and a search") } else { tr("Needs “Remember what I copy”") }, clips, |c| c.general.clips_key ^= true);
    let clipboard = cfg.feeds.clipboard;
    l.under(clips, "Win+V", |l| {
        l.under(clipboard, tr("Remember what I copy"), |l| {
            l.pick(tr("Where Win+V opens"), "", picks!(cfg.general.clips_at, general.clips_at; tr("At the pill") => ClipsAt::Bar, tr("At the cursor") => ClipsAt::Cursor))
        })
    });
    l.toggle(tr("Remember what I copy"), tr("Passwords from password managers are always skipped"), clipboard, |c| c.feeds.clipboard ^= true);
    l.under(clipboard, tr("Remember what I copy"), |l| {
        l.toggle(tr("Leave out keys and tokens"), tr("Text that looks like an access key or a private key is not remembered"), cfg.feeds.skip_secrets, |c| c.feeds.skip_secrets ^= true)
    });
    // Things can also be dragged there while copying is not remembered.
    l.pick(tr("Forget copied things after"), tr("What you keep stays"), picks!(cfg.feeds.forget_days, feeds.forget_days; tr("Never") => 0, tr("1 day") => 1, tr("1 week") => 7, tr("1 month") => 30));
    l.pick(
        tr("How many copied things are remembered"),
        &tr("And up to {} pictures").replace("{}", &Stash::pictures(cfg.feeds.remember).to_string()),
        picks!(cfg.feeds.remember, feeds.remember; "50" => 50, "150" => 150, "500" => 500),
    );
    l.note(tr("There is no account and no tracking. Notes, clipboard and screen time live in one folder on this PC and are never sent anywhere."));
    l.section(tr("All shortcuts"));
    for (k, t) in [
        ("Win", tr("Start and search")),
        ("Win + 1…9", tr("Open or switch to an app on the bar")),
        ("Win + Shift + 1…9", tr("New window of that app")),
        ("Win + Ctrl + Shift + 1…9", tr("Run as administrator")),
        ("Win + A", tr("Quick settings")),
        ("Win + X", tr("System tools")),
        ("Win + N", tr("Notifications")),
        ("Win + B", tr("Apps in the background")),
        ("Win + V", tr("What you copied")),
        ("Win + Ctrl + V", tr("Sound")),
        ("Alt + Tab", tr("Switch windows")),
        ("Ctrl + ↵", tr("Open a result as administrator")),
        ("Esc", tr("Close")),
    ] {
        let w = l.ui.p.measure(k, 12.5, 600) + 20.0;
        if let Some(q) = l.row(t, "", w.max(190.0)) {
            let r = rect(q.right() - w, q.cy() - 13.0, w, 26.0);
            l.ui.plate(r, 8.0, l.ui.c.track);
            l.ui.center(k, r, 12.5, 600, l.ui.c.dim);
        }
    }
    l.note(tr("While a window that runs as administrator is in front, Windows keeps these keys to itself."));
}

/// How it went when a program was asked for its limits.
fn asked(o: Outcome, who: Who) -> String {
    match o {
        Outcome::None | Outcome::Limits => tr("Starts it for a moment now and then. That costs nothing from the limit"),
        Outcome::Missing if who == Who::Claude => tr("Claude Code was not found on this computer"),
        Outcome::Missing => tr("Codex was not found on this computer"),
        Outcome::Old => tr("Your Claude Code is too old for this. Please update it"),
        Outcome::Silent => return tr("{} did not answer. Ardor will try again").replace("{}", if who == Who::Claude { "Claude Code" } else { "Codex" }),
        Outcome::Nothing => tr("It named no limits. Is it up to date and signed in with a plan?"),
        Outcome::Spent => tr("Stopped until Ardor restarts, as asking was not free"),
    }
    .into()
}
fn ai(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(tr("Where the numbers come from"));
    match st.found.t3 {
        Some(n) => {
            let sub = if cfg.ai.t3 { format!("{} {}", tr("Found:"), plural(n as u64, "account with limits", "accounts with limits")) } else { tr("Nothing is read").into() };
            l.toggle("T3 Code", &sub, cfg.ai.t3, |c| c.ai.t3 ^= true)
        }
        None => {
            l.row("T3 Code", tr("Not on this PC. It knows the limits of all accounts you use in it"), 0.0);
        }
    }
    // Orca is like the other agents: not on this computer is no reason to hide it from a search.
    if cfg.ai.orca || st.found.orca.is_some() || l.find.is_some() {
        let sub = match st.found.orca {
            Some(n) if cfg.ai.orca => format!("{} {}", tr("Found:"), plural(n as u64, "account with limits", "accounts with limits")),
            _ => tr("Nothing is read").into(),
        };
        l.toggle("Orca", &sub, cfg.ai.orca, |c| c.ai.orca ^= true);
    }
    let (now, sub) = match (cfg.ai.claude, st.claude_ready, st.found.claude) {
        (true, true, _) => (Claude::Code, tr("Connected: limits update while you use it")),
        (true, _, true) => (Claude::App, tr("Claude Code also tells when limits start over")),
        (false, _, true) => (Claude::Off, tr("Nothing is read")),
        // It is asked instead of connected.
        (true, ..) if cfg.ai.ask_claude => (Claude::Code, tr("Reads your limits from Claude Code, never your account")),
        _ => (Claude::Off, tr("Reads your limits from Claude Code, never your account")),
    };
    let mut ways = vec![(tr("Off"), Claude::Off), (tr("App"), Claude::App), ("Claude Code", Claude::Code)];
    ways.retain(|w| w.1 != Claude::App || st.found.claude);
    l.choose("Claude", sub, &ways.into_iter().map(|(n, c)| (n.to_string(), now == c, Act::Claude(c))).collect::<Vec<_>>());
    l.toggle(tr("Ask Claude Code for its limits"), &asked(st.found.asked[Who::Claude as usize], Who::Claude), cfg.ai.claude && cfg.ai.ask_claude, |c| {
        c.ai.ask_claude = !(c.ai.claude && c.ai.ask_claude);
        c.ai.claude |= c.ai.ask_claude;
    });
    l.toggle("Codex", tr("Reads what it writes down on this PC"), cfg.ai.codex, |c| {
        c.ai.codex ^= true;
        c.ai.ask_codex &= c.ai.codex;
    });
    l.toggle(tr("Ask Codex for its limits"), &asked(st.found.asked[Who::Codex as usize], Who::Codex), cfg.ai.codex && cfg.ai.ask_codex, |c| {
        c.ai.ask_codex = !(c.ai.codex && c.ai.ask_codex);
        c.ai.codex |= c.ai.ask_codex;
    });
    for (i, s) in cfg.ai.sources.iter().enumerate() {
        let name = if s.starts_with("https://") { short_url(s) } else { ardor_platform::util::file_stem(s) };
        let sub = match st.found.own.get(i) {
            Some(0) => tr("No limits in there").to_string(),
            Some(n) => plural(*n as u64, "account with limits", "accounts with limits"),
            None => String::new(),
        };
        let gone = s.clone();
        l.button(&name, &sub, tr("Remove"), Act::Set(Rc::new(move |c| c.ai.sources.retain(|x| *x != gone))));
    }
    l.field(tr("Something else"), tr("A JSON file or an https:// address"), Field::Limits, "C:\\…\\limits.json");
    l.button(tr("Example of such a file"), tr("Any program or script can write one"), tr("Copy"), Act::Copy(EXAMPLE.into()));
    if !st.accounts.is_empty() {
        l.section(tr("Accounts"));
        for (p, seat) in st.accounts.iter().zip(seats(&cfg.ai, &st.accounts)) {
            let left = match &p.shown(&cfg.ai, utc(st))[..] {
                [] => p.balance.as_ref().map_or(String::new(), |b| tr("{} left").replace("{}", &b.text())),
                [w] => limit(&cfg.ai, w.used),
                all => all.iter().map(|w| super::bar::fine(cfg.ai.shown(w.used / 100.0))).collect::<Vec<_>>().join(" · "),
            };
            let sub = [&p.maker, &left].into_iter().filter(|s| !s.is_empty() && **s != p.name).cloned().collect::<Vec<_>>().join(ardor_core::i18n::comma());
            let to = |s: Showing| -> Change {
                let id = p.id.clone();
                Rc::new(move |c: &mut Config| {
                    c.ai.accounts.insert(id.clone(), s);
                })
            };
            l.pick(&p.name, &sub, &[(tr("On the bar"), Showing::Bar), (tr("In the panel"), Showing::Panel), (tr("Hidden"), Showing::Hidden)].map(|(n, s)| (n, seat == s, to(s))));
        }
    }
    l.section(tr("On the bar"));
    let all = details();
    let widest = all.iter().map(|d| l.ui.p.measure(d.1, 13.0, 600)).fold(0.0, f32::max);
    let label = all.iter().find(|d| d.0 == cfg.ai.detail).map_or("", |d| d.1);
    l.select(tr("How much to show"), tr("A click always shows everything"), label, widest, Menu::Limits);
    l.pick(tr("Numbers and rings show"), "", picks!(cfg.ai.count, ai.count; tr("What is left") => Count::Left, tr("What is used") => Count::Used));
    let both = cfg.ai.both;
    l.toggle(tr("Session and week together"), tr("Each account has a ring of its own, the session around the week"), both, |c| c.ai.both ^= true);
    l.under_off(!both, tr("Session and week together"), |l| {
        l.pick(tr("Which limit"), "", picks!(cfg.ai.number, ai.number; tr("The most used") => Number::Fullest, tr("Session") => Number::Session, tr("Week") => Number::Week))
    });
    l.toggle(tr("Accounts of one service together"), tr("In short lines, for those who have many"), cfg.ai.grouped, |c| c.ai.grouped ^= true);
    let on = cfg.bar.zone(Island::Ai).is_some();
    let sub = l.room(Island::Ai);
    l.switch(tr("Show this island"), sub, on, Act::Set(Rc::new(move |c| c.bar.put(Island::Ai, (!on).then_some(Zone::Middle)))));
    l.section(tr("Notifications"));
    l.toggle(tr("Tell me about my limits"), tr("When one is nearly used up, and when it is back"), cfg.ai.warn, |c| c.ai.warn ^= true);
}

fn about(l: &mut List) {
    let st = l.ui.st;
    let cfg = &st.cfg;
    l.section(ardor_core::APP);
    let u = &st.update;
    let title = format!("{} {}", tr("Version"), Version::own());
    let last = || u.looked.map_or(String::new(), |t| tr("looked at {}").replace("{}", &st.clock(minutes(t))));
    match (&u.stage, u.newer()) {
        (Stage::Fetching(_) | Stage::Ready, _) => drop(l.row(&title, tr("Fetching the new version"), 0.0)),
        (_, Some(r)) => l.button(&title, &tr("Ardor {} is here").replace("{}", &r.version.to_string()), tr("See what is new"), Act::Open(What::Update)),
        (Stage::Looking, _) => drop(l.row(&title, tr("Looking for a new version…"), 0.0)),
        (Stage::Failed(e), _) => l.button(&title, e, tr("Look again"), Act::LookForUpdate),
        (Stage::Rest, None) if u.looked.is_some() => l.button(&title, &format!("{} · {}", tr("This is the newest version"), last()), tr("Look again"), Act::LookForUpdate),
        (Stage::Rest, None) => l.button(&title, "", tr("Look for a new one"), Act::LookForUpdate),
    }
    l.toggle(tr("Look for new versions"), tr("Asks GitHub a few times a day; nothing is installed by itself"), cfg.general.updates, |c| c.general.updates ^= true);
    l.note(tr("Free software under the GPL 3.0 licence. An independent project, not connected with Microsoft."));
}

/// Limits from anywhere, in the format of `usage::own`.
const EXAMPLE: &str = r#"{"name": "Budget", "windows": [{"label": "Tokens", "used": 40, "of": 200, "resets_at": "2027-02-01", "minutes": 43200}]}"#;

fn presets(l: &mut List) {
    let terms: Vec<String> = Preset::ALL.iter().map(|p| preset_name(*p).to_string()).collect();
    if !l.with_terms(&terms, |l| l.wanted(tr("Colour scheme"), "")) {
        return;
    }
    let Some(r) = l.cut(118.0) else { return };
    let st = l.ui.st;
    let cur = st.cfg.look.preset;
    let c = l.ui.c;
    let q = r.inset(ROW_PAD, 0.0);
    l.ui.text(tr("Colour scheme"), rect(q.x, q.y + 8.0, q.w, 20.0), 13.5, 400, c.text);
    let gap = 8.0;
    let cw = (q.w - gap * 2.0) / 3.0;
    let ch = 34.0;
    let y0 = q.y + 34.0;
    for (i, &preset) in Preset::ALL.iter().enumerate() {
        let col = (i % 3) as f32;
        let row = (i / 3) as f32;
        let card = rect(q.x + col * (cw + gap), y0 + row * (ch + gap), cw, ch);
        let on = preset == cur;
        l.ui.p.fill(card, 9.0, if on { c.raised } else { c.well });
        if on {
            l.ui.p.stroke(card, 9.0, 1.5, c.accent);
        } else {
            l.ui.p.stroke(card, 9.0, 1.0, c.line);
        }
        let (base, acc) = preset.scheme().swatch(c.dark, st.accent);
        let bx = card.x + 16.0;
        let by = card.cy();
        l.ui.p.circle(bx, by, 7.5, base);
        l.ui.p.ring(bx, by, 7.5, 1.0, 1.0, c.faint, c.faint);
        l.ui.p.circle(bx + 10.0, by, 5.0, acc);
        let label = preset_name(preset);
        l.ui.text(label, rect(card.x + 34.0, card.y, card.w - 42.0, card.h), 12.5, if on { 600 } else { 400 }, c.text);
        let s = l.ui.spot(card, label, 9.0, Act::Set(Rc::new(move |cfg| cfg.look.preset = preset)));
        s.role = Role::Radio(on);
        s.detail = tr("Colour scheme").into();
    }
}

fn accent(l: &mut List) {
    let st = l.ui.st;
    let cur = st.cfg.look.accent.clone();
    let Some(q) = l.row(tr("Accent"), tr("Automatic follows the wallpaper"), 321.0) else { return };
    let c = l.ui.c;
    let choices = ["", "windows", "#7aa2f7", "#a78bfa", "#f472b6", "#fb7185", "#fb923c", "#facc15", "#4ade80", "#2dd4bf", "#ffffff"];
    let mut x = q.right();
    for hex in choices.iter().rev() {
        let r = rect(x - 28.0, q.cy() - 13.0, 26.0, 26.0);
        x -= 29.0;
        let letter = match *hex {
            "" => "A",
            "windows" => "W",
            _ => "",
        };
        let own = st.look.accent.filter(|_| *hex == "windows").map(|c| ardor_core::color::readable(ardor_core::color::rgb(c)));
        let col = own.or(ardor_core::color::Color::parse(hex)).unwrap_or(st.accent);
        l.ui.p.circle(r.cx(), r.cy(), 10.0, col);
        if *hex == "#ffffff" {
            // It would be lost on light glass.
            l.ui.p.ring(r.cx(), r.cy(), 9.6, 1.0, 1.0, c.faint, c.faint);
        }
        if !letter.is_empty() {
            l.ui.center(letter, r, 11.0, 600, ardor_core::color::rgb(0x101014));
        }
        if *hex == cur {
            l.ui.p.ring(r.cx(), r.cy(), 12.6, 1.8, 1.0, c.text, c.text);
        }
        let v = hex.to_string();
        let name = match *hex {
            "" => tr("Automatic"),
            "windows" => tr("As in Windows"),
            _ => hex,
        };
        l.ui.spot(r, name, 13.0, Act::Set(Rc::new(move |c| c.look.accent = v.clone()))).role = Role::Radio(*hex == cur);
    }
}

/// Where a calendar comes from, without what is secret in its address.
fn short_url(u: &str) -> String {
    match u.split_once("://") {
        Some((_, rest)) => format!("{}/…", rest.split('/').next().unwrap_or(rest)),
        None => u.rsplit('\\').next().unwrap_or(u).into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::tests::{screen, state, Easel};
    use ardor_core::edit::TextBox;

    /// What is drawn in the rows of a page, with a window tall enough for all of it.
    fn spots(st: &State, easel: &Easel, p: Page) -> Vec<Spot> {
        easel.draw(st, screen(1080.), (640., 3000.), |ui| body(ui, p)).spots
    }
    /// The heading of a folded part, if it has one: whether it is open now, and whether a click opens it.
    fn fold(spots: &[Spot], id: &'static str) -> Option<(bool, bool)> {
        spots.iter().find_map(|s| match &s.act {
            Act::Fold(x, open) if *x == id => Some((matches!(s.role, Role::Toggle(true)), *open)),
            _ => None,
        })
    }

    #[test]
    fn place_picker_targets_the_selected_screen_and_can_follow_the_default() {
        let mut st = state();
        let easel = Easel::new();
        st.displays = [("desk", 0), ("tv", 1)].map(|(key, monitor)| crate::state::Display { key: key.into(), monitor, name: key.into() }).to_vec();
        st.only = Some("tv".into());
        st.cfg.bar.edge = Edge::Bottom;
        for (current, next) in [(tr("Automatic"), tr("Right")), (tr("Right"), tr("Automatic"))] {
            let out = easel.draw(&st, screen(1080.), (640., 650.), |ui| body(ui, Page::Bar));
            let options: Vec<_> = out.spots.iter().filter(|s| s.detail == tr("Place on the screen")).collect();
            assert_eq!(options.len(), 5);
            assert_eq!(options.iter().find(|s| matches!(s.role, Role::Radio(true))).unwrap().label, current);
            let Act::Set(change) = &options.iter().find(|s| s.label == next).unwrap().act else { panic!() };
            change(&mut st.cfg);
            assert_eq!(st.edge_on(0), Edge::Bottom);
            assert_eq!(st.edge_on(1), if next == tr("Right") { Edge::Right } else { Edge::Bottom });
        }
        assert!(st.cfg.bar.screens.is_empty());
    }

    #[test]
    fn running_only_can_be_found_toggled_and_reset_from_apps() {
        let mut st = state();
        let easel = Easel::new();
        st.drafts.insert(Field::Find, TextBox::new("running apps"));
        let out = easel.draw(&st, screen(1080.0), (W - NAV, H), |ui| body(ui, Page::General));
        let toggle = out.spots.iter().find(|s| s.label == tr("Show only running apps on the taskbar")).unwrap();
        assert_eq!(toggle.role, Role::Toggle(false));
        let Act::Set(change) = &toggle.act else { panic!("expected a setting") };
        change(&mut st.cfg);
        assert!(st.cfg.bar.running_only);
        assert!(!st.cfg.reset(&reset(Page::Apps).1).bar.running_only);
    }
    #[test]
    fn every_setting_is_on_one_page_or_stays_when_all_start_over() {
        // What people have put together themselves, or what is not on a page at all.
        let stays = [
            "general.name",
            "general.welcomed",
            "home.preferred_player",
            "bar.pins",
            "bar.screen_pins",
            "bar.folders",
            "bar.start_pins",
            "bar.quick_launch",
            "bar.hidden_apps",
            "bar.always_show",
            "bar.icons",
            "bar.profiles",
            "bar.tray_pins",
            "bar.tray_order",
            "bar.by_tray",
            "bar.tray_hidden",
            "bar.tray_words",
            "pill.words",
            "pill.quiet",
            "search.own",
            "search.hidden",
            "alerts.muted",
            "alerts.no_flash",
            "weather.town",
            "feeds.github",
            "feeds.calendars",
            "ai.sources",
            "ai.accounts",
        ];
        let on_pages = reset(Page::About).1;
        let mut all: Vec<&str> = on_pages.iter().chain(&stays).copied().collect();
        all.sort();
        assert!(all.windows(2).all(|w| w[0] != w[1]), "twice: {all:?}");
        let first = serde_json::to_value(Config::default()).unwrap();
        for (section, keys) in first.as_object().unwrap() {
            for key in keys.as_object().unwrap().keys() {
                let name = format!("{section}.{key}");
                // A map that is reset a field at a time is named by those fields.
                let split = name == "bar.screens" && on_pages.iter().any(|k| k.starts_with("bar.screens."));
                assert!(all.contains(&name.as_str()) || split, "{name} is on no page, see keys_of");
            }
        }
        // A key that was renamed would not be reset any more.
        for name in on_pages {
            let (section, key) = name.split_once('.').unwrap();
            let base = key.split('.').next().unwrap();
            assert!(!first[section][base].is_null(), "{name}");
        }
    }

    #[test]
    fn what_was_scattered_is_in_one_place() {
        for (p, keys) in [
            (Page::Pill, &["pill.music", "pill.lyrics", "pill.player", "home.new_songs", "look.album_colour"][..]),
            (Page::Keys, &["general.clips_key", "general.clips_at", "feeds.clipboard", "feeds.remember"][..]),
            (Page::Apps, &["general.alt_tab", "switcher.same_app", "switcher.place", "switcher.by_click"][..]),
            (Page::Home, &["general.calendar", "general.second_calendar", "general.week", "home.remind_minutes"][..]),
            (Page::Alerts, &["focus.apps", "focus.hidden_islands", "alerts.agents"][..]),
            (Page::Islands, &["weather.units", "general.clock", "bar.adapter"][..]),
        ] {
            let mine = reset(p).1;
            for key in keys {
                assert!(mine.contains(key), "{p:?}: {key}");
            }
        }
        // What moved is nowhere else: the `every_setting` test sees to it that it is nowhere twice.
        assert!(!reset(Page::Islands).1.contains(&"pill.width") && !reset(Page::Look).1.contains(&"look.album_colour"));
        assert!(!reset(Page::Keys).1.contains(&"general.alt_tab") && !reset(Page::General).1.contains(&"feeds.clipboard"));
    }

    #[test]
    fn every_page_is_in_the_navigation_once_and_about_stands_apart() {
        let nav: Vec<Page> = GROUPS.iter().flat_map(|g| g.iter().copied()).chain([Page::About]).collect();
        assert_eq!(nav, Page::ALL.to_vec(), "the navigation shows the pages in their order, About last and apart");
        assert!(!GROUPS.iter().flat_map(|g| g.iter()).any(|p| *p == Page::About));
        assert_eq!((Page::ALL[0], state().settings_page), (Page::General, Page::General), "the settings open at General, the first page");
    }

    #[test]
    fn the_height_and_the_pill_width_are_on_their_pages() {
        let mut st = state();
        let easel = Easel::new();
        assert!(reset(Page::Bar).1.contains(&"bar.height"));
        let pill = reset(Page::Pill).1;
        assert!(pill.contains(&"pill.level") && pill.contains(&"pill.width"));
        // The bar has a slider for its height, from 32 to 64, standing at 40.
        let out = easel.draw(&st, screen(1080.), (640., 3000.), |ui| body(ui, Page::Bar));
        let height = out.spots.iter().find(|s| s.label == tr("Height") && matches!(s.role, Role::Slider)).unwrap();
        assert!((height.value - 0.25).abs() < 0.001, "40 of 32 to 64: {}", height.value);
        // The pill can be as high as the rest, and as wide as one of four choices.
        let out = easel.draw(&st, screen(1080.), (640., 3000.), |ui| body(ui, Page::Pill));
        let level = out.spots.iter().find(|s| s.label == tr("The same height as the rest of the bar")).unwrap();
        let Act::Set(change) = &level.act else { panic!("not a switch") };
        change(&mut st.cfg);
        assert!(st.cfg.pill.level);
        let widths: Vec<_> = out.spots.iter().filter(|s| s.detail == tr("Width of the pill")).collect();
        assert_eq!(widths.len(), 4, "As it is, Wide, Medium and Grows");
        assert!(widths.iter().any(|s| s.label == tr("As it is") && matches!(s.role, Role::Radio(true))));
        for (label, want) in [(tr("Wide"), PillWidth::Home), (tr("Medium"), PillWidth::Medium), (tr("Grows"), PillWidth::Grows), (tr("As it is"), PillWidth::AsIs)] {
            let pick = widths.iter().find(|s| s.label == label).unwrap();
            let Act::Set(change) = &pick.act else { panic!("not a choice: {label}") };
            change(&mut st.cfg);
            assert_eq!(st.cfg.pill.width, want, "{label}");
        }
    }

    #[test]
    fn a_fold_opens_by_itself_for_what_is_changed_and_for_what_is_looked_for() {
        let mut st = state();
        let easel = Easel::new();
        // The glow is for while the bar is away.
        st.cfg.bar.hide = Hide::Covered;
        let glow = |spots: &[Spot]| spots.iter().any(|s| s.label == tr("Glow at the screen edge"));
        // As it came, the detail is folded and its heading asks to open it.
        let out = spots(&st, &easel, Page::Bar);
        assert_eq!(fold(&out, "bar.glow"), Some((false, true)));
        assert!(!glow(&out));
        // One of it changed: it is open by itself, and the heading asks to close it.
        st.cfg.bar.edge_glow = false;
        let out = spots(&st, &easel, Page::Bar);
        assert_eq!(fold(&out, "bar.glow"), Some((true, false)));
        assert!(glow(&out));
        // Somebody closes it all the same: it stays closed while the setting is not as it was, and the heading asks to open it again.
        st.folds.insert("bar.glow", false);
        let out = spots(&st, &easel, Page::Bar);
        assert_eq!(fold(&out, "bar.glow"), Some((false, true)));
        assert!(!glow(&out));
        st.folds.insert("bar.glow", true);
        let out = spots(&st, &easel, Page::Bar);
        assert_eq!(fold(&out, "bar.glow"), Some((true, false)));
        assert!(glow(&out));
        // Put back as it was, it goes on following the choice made, not the setting.
        st.cfg.bar.edge_glow = true;
        let out = spots(&st, &easel, Page::Bar);
        assert_eq!(fold(&out, "bar.glow"), Some((true, false)));
        assert!(glow(&out));
        // While something is looked for, nothing is folded: the rows are there and no heading is in the way.
        st.drafts.insert(Field::Find, TextBox::new("glow"));
        st.folds.insert("bar.glow", false);
        let out = spots(&st, &easel, Page::General);
        assert!(out.iter().all(|s| !matches!(s.act, Act::Fold(..))) && glow(&out));
    }

    #[test]
    fn what_is_behind_a_switch_is_found_and_says_what_it_needs() {
        let mut st = state();
        let easel = Easel::new();
        // Nothing hides the bar, so the page has nothing to glow.
        assert!(!spots(&st, &easel, Page::Bar).iter().any(|s| s.label.starts_with("Glow")));
        // Looking for it finds it, on whatever page one is, with the way to its page above.
        st.drafts.insert(Field::Find, TextBox::new("glow"));
        let out = spots(&st, &easel, Page::General);
        let found: Vec<_> = out.iter().filter(|s| s.label.starts_with("Glow")).map(|s| s.label.clone()).collect();
        assert_eq!(found, [tr("Glow at the screen edge"), tr("Glow when an app opens or flashes")]);
        let bar = out.iter().find(|s| s.label == tr("Bar")).unwrap();
        assert!(matches!(&bar.act, Act::SettingsHit(Page::Bar, at) if *at == tr("Glow at the screen edge")));
        // The detail behind the second one is found too, switched off as it is.
        st.drafts.insert(Field::Find, TextBox::new(tr("For how long")));
        let out = spots(&st, &easel, Page::Look);
        assert!(out.iter().any(|s| s.detail == tr("For how long") && matches!(s.role, Role::Radio(_))));
        // So is the meter of an island that is not on the bar, under the part that holds it.
        st.drafts.insert(Field::Find, TextBox::new(tr("Network adapter")));
        let out = spots(&st, &easel, Page::Look);
        assert!(out.iter().any(|s| s.detail == tr("Network adapter")));
        // And what waits for a choice: the address of a search of one's own, and what Start and the limits leave out.
        st.drafts.insert(Field::Find, TextBox::new(tr("Address of the search")));
        assert!(spots(&st, &easel, Page::Look).iter().any(|s| s.detail == tr("Address of the search")));
        (st.cfg.search.all_apps, st.cfg.ai.both) = (false, true);
        st.drafts.insert(Field::Find, TextBox::new(tr("Arrange all apps")));
        assert!(spots(&st, &easel, Page::Look).iter().any(|s| s.detail == tr("Arrange all apps")));
        st.drafts.insert(Field::Find, TextBox::new(tr("Which limit")));
        assert!(spots(&st, &easel, Page::Look).iter().any(|s| s.detail == tr("Which limit")));
        // On their own pages they are not there, as what they need is not on.
        st.drafts.remove(&Field::Find);
        assert!(!spots(&st, &easel, Page::Search).iter().any(|s| s.detail == tr("Arrange all apps")));
        assert!(!spots(&st, &easel, Page::Ai).iter().any(|s| s.detail == tr("Which limit")));
        // What such a row says: where it belongs, its own words, and what it needs to be on its page.
        let need = tr("Only while “{}” is on").replace("{}", tr("Glow when an app opens or flashes"));
        assert_eq!(said("Edge glow", "", Some(&need)), format!("{} · {need}", tr("Edge glow")));
        let need = tr("Only while “{}” is on").replace("{}", tr("Network"));
        assert_eq!(said(tr("Hardware details"), "Network", Some(&need)), format!("{} · Network · {need}", tr("Hardware details")));
        let need = tr("Only while “{}” is not {}").replacen("{}", tr("Hide by itself"), 1).replace("{}", tr("Never"));
        assert_eq!(said("", "", Some(&need)), need);
        let need = tr("Only while “{}” is off").replace("{}", tr("Session and week together"));
        assert_eq!(said("", "", Some(&need)), need);
        let need = tr("Only while “{}” or “{}” is on").replacen("{}", tr("Show all apps"), 1).replace("{}", tr("Show most used apps"));
        assert_eq!(said(tr("Start"), tr("Hidden from Start"), Some(&need)), format!("{} · {} · {need}", tr("Start"), tr("Hidden from Start")));
        // On its own page a row says only its own words.
        assert_eq!(said("", tr("Only while memory stays above 85% for 10 seconds"), None), tr("Only while memory stays above 85% for 10 seconds"));
    }

    #[test]
    fn only_what_was_changed_offers_to_start_over_while_looking_for_something() {
        let mut st = state();
        let easel = Easel::new();
        // What is offered to start over says what stays, so looking for that would find the reset of every page.
        st.drafts.insert(Field::Find, TextBox::new("pin"));
        let resets = |st: &State| spots(st, &easel, Page::General).into_iter().filter(|s| s.label == tr("Reset")).map(|s| s.detail.clone()).collect::<Vec<_>>();
        assert!(resets(&st).is_empty(), "nothing was changed, so nothing can start over");
        st.cfg.bar.height += 1.0;
        let found = resets(&st);
        assert!(found.iter().any(|d| d.starts_with(tr("Reset this page"))), "{found:?}");
        assert!(found.iter().any(|d| d.starts_with(tr("Reset all settings"))), "{found:?}");
        assert_eq!(found.len(), 2, "the page that was changed, and all of them: {found:?}");
    }

    #[test]
    fn window_previews_are_shown_only_where_they_work() {
        let mut st = state();
        let easel = Easel::new();
        let shown = |st: &State| spots(st, &easel, Page::Apps).iter().any(|s| s.detail == tr("Window previews") && matches!(s.role, Role::Radio(_)));
        assert_eq!(st.cfg.bar.several, Several::Next);
        assert!(shown(&st), "an app has one button, so its windows can be previewed");
        st.cfg.bar.several = Several::Apart;
        assert!(!shown(&st), "an icon for each window has nothing to preview");
        // Found by its name while it does not apply.
        st.drafts.insert(Field::Find, TextBox::new("Window previews"));
        assert!(spots(&st, &easel, Page::Apps).iter().any(|s| s.detail == tr("Window previews") && matches!(s.role, Role::Radio(_))));
    }

    #[test]
    fn backing_style_is_shown_only_when_a_backing_is_drawn() {
        let mut st = state();
        let easel = Easel::new();
        let shown = |st: &State| spots(st, &easel, Page::Bar).iter().any(|s| s.detail == tr("Backing style") && matches!(s.role, Role::Radio(_)));
        assert_eq!(st.cfg.bar.backing, Backing::Off);
        assert!(!shown(&st), "nothing is drawn to have a style");
        st.cfg.bar.backing = Backing::Always;
        assert!(shown(&st));
        st.cfg.bar.backing = Backing::Off;
        st.drafts.insert(Field::Find, TextBox::new("Backing style"));
        assert!(spots(&st, &easel, Page::Bar).iter().any(|s| s.detail == tr("Backing style") && matches!(s.role, Role::Radio(_))));
    }

    #[test]
    fn every_island_on_any_zone_can_be_hidden_during_focus() {
        let mut st = state();
        let easel = Easel::new();
        st.cfg.bar.arrange(Layout::Windows);
        // One that is no longer on the bar but was hidden before stays in the list to be switched back on.
        st.cfg.focus.hidden_islands = vec![Island::Network];
        st.folds.insert("alerts.islands", true);
        let out = spots(&st, &easel, Page::Alerts);
        let listed = |name: &str| out.iter().any(|s| s.label == name && matches!(s.role, Role::Toggle(_)));
        for i in [Island::Disk, Island::Memory, Island::Cpu, Island::Ai, Island::TaskView, Island::Network] {
            assert!(listed(island_name(i)), "{} is missing", island_name(i));
        }
        // What is not on the bar and was not hidden before is not listed.
        assert!(!listed(island_name(Island::Gpu)));
    }

    #[test]
    fn pages_and_choices_can_be_found_by_name() {
        let mut st = state();
        let easel = Easel::new();
        // A page name opens the page.
        st.drafts.insert(Field::Find, TextBox::new("About"));
        let out = spots(&st, &easel, Page::General);
        assert!(out.iter().any(|s| s.label == tr("About") && matches!(s.act, Act::Open(What::Settings(Page::About)))));
        // A group name lists its pages.
        st.drafts.insert(Field::Find, TextBox::new(tr("Panels")));
        let out = spots(&st, &easel, Page::General);
        for p in [Page::Search, Page::Home, Page::Quick] {
            assert!(out.iter().any(|s| s.label == page(p).1 && matches!(&s.act, Act::Open(What::Settings(q)) if *q == p)), "{p:?}");
        }
        // Options of a picker, the value a select shows, and a named scheme are found too.
        st.drafts.insert(Field::Find, TextBox::new("24 h"));
        assert!(spots(&st, &easel, Page::General).iter().any(|s| s.detail == tr("Time format")));
        st.drafts.insert(Field::Find, TextBox::new("DuckDuckGo"));
        assert!(spots(&st, &easel, Page::General).iter().any(|s| s.detail == tr("Search the web with") && matches!(s.role, Role::Button)));
        st.drafts.insert(Field::Find, TextBox::new("Nord"));
        assert!(spots(&st, &easel, Page::General).iter().any(|s| s.label == "Nord" && matches!(s.role, Role::Radio(_))));
        // Common names in English and Chinese find a row.
        st.drafts.insert(Field::Find, TextBox::new("DPI"));
        assert!(spots(&st, &easel, Page::General).iter().any(|s| s.label == tr("Interface scale") && matches!(s.role, Role::Slider)));
        st.drafts.insert(Field::Find, TextBox::new("自启"));
        assert!(spots(&st, &easel, Page::General).iter().any(|s| s.label == tr("Start with Windows")));
    }

    #[test]
    fn rows_that_need_something_are_found_with_a_reason() {
        let mut st = state();
        let easel = Easel::new();
        let pick = |st: &State, title: &str| spots(st, &easel, Page::General).iter().any(|s| s.detail == title && matches!(s.role, Role::Radio(_)));
        let slider = |st: &State, title: &str| spots(st, &easel, Page::General).iter().any(|s| s.label == title && matches!(s.role, Role::Slider));
        let toggle = |st: &State, title: &str| spots(st, &easel, Page::General).iter().any(|s| s.label == title && matches!(s.role, Role::Toggle(_)));
        // The bar never hides, so the delay is on no page.
        assert_eq!(st.cfg.bar.hide, Hide::Never);
        assert!(!slider(&st, tr("Delay before hiding")));
        st.drafts.insert(Field::Find, TextBox::new("Delay before hiding"));
        assert!(slider(&st, tr("Delay before hiding")));
        // The system island is not on the bar, so its curve is on no page.
        assert!(!toggle(&st, tr("Show CPU curve")));
        st.drafts.insert(Field::Find, TextBox::new("Show CPU curve"));
        assert!(toggle(&st, tr("Show CPU curve")));
        // Windows has transparency off: the background choice is still found.
        st.look.transparency = false;
        st.drafts.insert(Field::Find, TextBox::new("Background"));
        assert!(pick(&st, tr("Background")));
        // Windows has animations off: the character of the motion is still found.
        st.look.animations = false;
        st.drafts.insert(Field::Find, TextBox::new("Character"));
        assert!(pick(&st, tr("Character")));
        st.drafts.remove(&Field::Find);
        // The master switches of Home gate what belongs to them.
        st.cfg.home.timer = false;
        st.cfg.home.calendar = false;
        let out = spots(&st, &easel, Page::Home);
        assert!(!out.iter().any(|s| s.label == tr("Ring when the time is up")));
        assert!(!out.iter().any(|s| s.detail == tr("Main calendar")));
        st.drafts.insert(Field::Find, TextBox::new("Ring when the time is up"));
        assert!(toggle(&st, tr("Ring when the time is up")));
        st.drafts.insert(Field::Find, TextBox::new("Main calendar"));
        assert!(spots(&st, &easel, Page::General).iter().any(|s| s.detail == tr("Main calendar")));
    }

    #[test]
    fn focus_apps_fold_is_not_there_while_off() {
        let mut st = state();
        let easel = Easel::new();
        st.cfg.focus.selected_apps_only = false;
        st.cfg.focus.apps = vec!["notepad".into()];
        let out = spots(&st, &easel, Page::Alerts);
        assert!(fold(&out, "alerts.apps").is_none(), "a fold with no rows in it is not shown");
        st.cfg.focus.selected_apps_only = true;
        let out = spots(&st, &easel, Page::Alerts);
        assert!(fold(&out, "alerts.apps").is_some());
    }

    #[test]
    fn device_batteries_do_not_show_a_demo_device() {
        let mut st = state();
        assert_eq!(device_batteries_sub(&st), tr("Connected Bluetooth devices with a battery"));
        st.net.receivers.push(ardor_core::bluetooth::Bluetooth { name: "Mouse".into(), connected: true, battery: Some(80), ..Default::default() });
        assert_eq!(device_batteries_sub(&st), "Mouse");
    }

    #[test]
    fn the_last_bar_switch_cannot_be_clicked_off() {
        let mut st = state();
        let easel = Easel::new();
        st.only = Some("desk".into());
        st.displays = vec![crate::state::Display { key: "desk".into(), monitor: 0, name: "desk".into() }];
        let out = spots(&st, &easel, Page::Bar);
        assert!(!out.iter().any(|s| s.label == tr("Bar on this screen")), "the last bar stays and has nothing to click");
        st.displays.push(crate::state::Display { key: "tv".into(), monitor: 1, name: "tv".into() });
        let out = spots(&st, &easel, Page::Bar);
        assert!(out.iter().any(|s| s.label == tr("Bar on this screen") && matches!(s.role, Role::Toggle(true))));
    }

    #[test]
    fn a_search_result_opens_its_page_at_the_row_it_found() {
        let mut st = state();
        let easel = Easel::new();
        st.cfg.bar.hide = Hide::Covered;
        st.drafts.insert(Field::Find, TextBox::new("Delay before hiding"));
        let out = spots(&st, &easel, Page::General);
        let crumb = out.iter().find(|s| matches!(&s.act, Act::SettingsHit(Page::Bar, at) if at == tr("Delay before hiding"))).expect("the result names the page and the row");
        assert_eq!(crumb.label, tr("Bar"));
        // Opened at that row, it is the one marked to be brought into sight; without it nothing is.
        st.drafts.remove(&Field::Find);
        st.settings_anchor = Some(tr("Delay before hiding").to_string());
        let out = easel.draw(&st, screen(1080.), (640., 3000.), |ui| body(ui, Page::Bar));
        let target = out.spots.iter().find(|s| s.label == tr("Delay before hiding") && matches!(s.role, Role::Slider)).expect("the row is on the page");
        let centre = out.centre.expect("the row chosen in the search is brought into sight");
        assert!(centre.y <= target.r.y && centre.bottom() >= target.r.bottom());
        st.settings_anchor = None;
        let out = easel.draw(&st, screen(1080.), (640., 3000.), |ui| body(ui, Page::Bar));
        assert!(out.centre.is_none());
        // One inside a folded part opens the fold, so that it is there to be found.
        st.settings_anchor = Some(tr("Glow at the screen edge").to_string());
        let out = easel.draw(&st, screen(1080.), (640., 3000.), |ui| body(ui, Page::Bar));
        assert!(out.spots.iter().any(|s| s.label == tr("Glow at the screen edge") && matches!(s.role, Role::Toggle(_))));
        assert!(out.centre.is_some());
    }

    #[test]
    fn a_value_that_is_none_of_the_choices_is_shown_as_custom() {
        let mut st = state();
        let easel = Easel::new();
        let out = spots(&st, &easel, Page::Alerts);
        assert!(!out.iter().any(|s| s.label == tr("Custom")), "the value as it comes is one of the choices");
        st.cfg.alerts.seconds = 5;
        let out = spots(&st, &easel, Page::Alerts);
        assert!(out.iter().any(|s| s.label == tr("Custom") && s.detail == tr("For how long") && matches!(s.role, Role::Radio(true))));
        assert!(!out.iter().any(|s| s.label == tr("4 s") && matches!(s.role, Role::Radio(true))));
    }

    #[test]
    fn each_page_resets_only_what_it_sets() {
        let bar = reset(Page::Bar).1;
        let general = reset(Page::General).1;
        let islands = reset(Page::Islands).1;
        assert!(bar.contains(&"general.replace_taskbar") && !general.contains(&"general.replace_taskbar"));
        assert!(bar.contains(&"bar.screens.edge") && bar.contains(&"bar.screens.hide") && !bar.contains(&"bar.screens.without"));
        assert!(islands.contains(&"bar.screens.without") && !islands.contains(&"bar.screens.edge"));
        // The switch to replace the Windows taskbar is where the bar is arranged.
        let st = state();
        let easel = Easel::new();
        assert!(spots(&st, &easel, Page::Bar).iter().any(|s| s.label == tr("Replace the taskbar")));
        assert!(!spots(&st, &easel, Page::General).iter().any(|s| s.label == tr("Replace the taskbar")));
    }

    #[test]
    fn the_connection_can_be_tested_in_the_settings() {
        let mut st = state();
        let easel = Easel::new();
        let out = spots(&st, &easel, Page::General);
        assert!(out.iter().any(|s| s.detail.starts_with(tr("Test connection speed")) && matches!(s.act, Act::SpeedTest)));
        st.speed_run = Some(SpeedRun { cancel: std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)), stage: ardor_platform::speed::Stage::Ping, progress: 0.25 });
        let out = spots(&st, &easel, Page::General);
        assert!(out.iter().any(|s| s.label == tr("Cancel") && s.detail.starts_with(tr("Test connection speed")) && matches!(s.act, Act::SpeedCancel)));
    }

    #[test]
    fn the_order_of_all_apps_is_on_the_search_page() {
        let mut st = state();
        let easel = Easel::new();
        assert_eq!(st.cfg.search.apps_as, AppsAs::Grid);
        let out = spots(&st, &easel, Page::Search);
        assert!(out.iter().any(|s| s.detail == tr("Order of all apps") && matches!(s.role, Role::Radio(_))));
        st.cfg.search.apps_as = AppsAs::List;
        let out = spots(&st, &easel, Page::Search);
        assert!(!out.iter().any(|s| s.detail == tr("Order of all apps")));
        st.drafts.insert(Field::Find, TextBox::new("Order of all apps"));
        let out = spots(&st, &easel, Page::Search);
        assert!(out.iter().any(|s| s.detail == tr("Order of all apps") && matches!(s.role, Role::Radio(_))));
    }
}
