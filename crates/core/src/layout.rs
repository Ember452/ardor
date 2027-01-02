//! Where the islands go: side by side, a row in the middle of the screen and one at each end. On an upright bar a row is
//! a column, and what is a width here is a height there.

use crate::config::Edge;
use crate::finger::Glide;
use crate::wheel::{Steps, NOTCH};
use crate::{rect, Rect};
use std::time::Instant;

/// A place as the bar sees it: where along the bar it begins and how long it is, how far from the edge of the screen it
/// begins and how deep it reaches into it. For a bar that lies those are a width and a height, for an upright one the
/// other way round.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Seat {
    pub at: f32,
    pub len: f32,
    pub off: f32,
    pub deep: f32,
}
impl Seat {
    pub fn end(self) -> f32 {
        self.at + self.len
    }
    pub fn middle(self) -> f32 {
        self.at + self.len / 2.0
    }
    /// How far from the edge it ends.
    pub fn far(self) -> f32 {
        self.off + self.deep
    }
}

/// Everything about the bar is said along it and across it, and only here it is known which way that is.
impl Edge {
    pub fn upright(self) -> bool {
        matches!(self, Edge::Left | Edge::Right)
    }
    /// Is the edge at the end of the way across, where the numbers are large?
    fn last(self) -> bool {
        matches!(self, Edge::Bottom | Edge::Right)
    }
    /// A point or a size as `(along, across)`, and such a pair as a point or a size again.
    pub fn turn(self, (x, y): (f32, f32)) -> (f32, f32) {
        if self.upright() {
            (y, x)
        } else {
            (x, y)
        }
    }
    /// So far away from the edge, into the screen.
    pub fn inward(self, by: f32) -> (f32, f32) {
        self.turn((0.0, if self.last() { -by } else { by }))
    }
    /// The same place, but it begins there along the bar.
    pub fn slide(self, r: Rect, at: f32) -> Rect {
        let (x, y) = self.turn((at, self.turn((r.x, r.y)).1));
        rect(x, y, r.w, r.h)
    }
    /// The middle of the side towards the edge, as a part of a width and a height.
    pub fn anchor(self) -> (f32, f32) {
        self.turn((0.5, if self.last() { 1.0 } else { 0.0 }))
    }
    pub fn seat(self, screen: (f32, f32), r: Rect) -> Seat {
        let ((at, y), (len, deep)) = (self.turn((r.x, r.y)), self.turn((r.w, r.h)));
        Seat { at, len, off: if self.last() { self.turn(screen).1 - y - deep } else { y }, deep }
    }
    pub fn place(self, screen: (f32, f32), s: Seat) -> Rect {
        let y = if self.last() { self.turn(screen).1 - s.off - s.deep } else { s.off };
        let ((x, y), (w, h)) = (self.turn((s.at, y)), self.turn((s.len, s.deep)));
        rect(x, y, w, h)
    }
}

/// A point inside an island can land on the padding between a button and the screen edge.
/// Keep a hit on the page itself ahead of one projected from the edge. Empty chrome still owns the point.
/// `projected_hit` is used for a point in the island's own padding: buttons that can be moved by themselves
/// leave that padding to the island, as beside them the bar itself is taken.
pub fn bar_hit<T>(local: Option<(f32, f32)>, projected: impl FnOnce() -> Option<(f32, f32)>, hit: impl Fn(f32, f32) -> Option<T>, projected_hit: impl Fn(f32, f32) -> Option<T>) -> Option<Option<T>> {
    if let Some((x, y)) = local {
        return Some(hit(x, y).or_else(|| projected().and_then(|(x, y)| projected_hit(x, y))));
    }
    projected().map(|(x, y)| hit(x, y))
}

/// The played part of a music pill: left to right when lying down and top to bottom when upright.
pub fn played_area(area: Rect, position: f64, duration: f64, upright: bool) -> Option<Rect> {
    if !position.is_finite() || !duration.is_finite() || position <= 0.0 || duration <= 0.0 || area.w <= 0.0 || area.h <= 0.0 {
        return None;
    }
    let fraction = (position / duration).min(1.0) as f32;
    Some(if upright { rect(area.x, area.y, area.w, area.h * fraction) } else { rect(area.x, area.y, area.w * fraction, area.h) })
}

/// How far a point is from a rectangle, in the direction that is further away. Zero inside it.
pub fn gap(r: Rect, x: f32, y: f32) -> f32 {
    let dx = (r.x - x).max(x - r.right()).max(0.0);
    let dy = (r.y - y).max(y - r.bottom()).max(0.0);
    dx.max(dy)
}

/// Left, top, right and bottom, in pixels.
pub type Sides = [i32; 4];

/// Where a maximised window belongs once the room for windows is another one. It reaches beyond the room by its own border,
/// `most` at most and the same on every side. `None` for one that does not fill the old room, such as one that has followed
/// already.
pub fn follow_room(window: Sides, old: Sides, new: Sides, most: i32) -> Option<Sides> {
    let beyond = [old[0] - window[0], old[1] - window[1], window[2] - old[2], window[3] - old[3]];
    let (least, largest) = (*beyond.iter().min()?, *beyond.iter().max()?);
    let uniform = largest - least <= 2;
    let side_min = beyond[0].min(beyond[2]).min(beyond[3]);
    let side_max = beyond[0].max(beyond[2]).max(beyond[3]);
    let custom_top = beyond[1] <= 2 && side_max - side_min <= 2;
    (old != new && least >= 0 && largest <= most && (uniform || custom_top)).then(|| std::array::from_fn(|i| window[i] + new[i] - old[i]))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Item<K> {
    pub kind: K,
    pub w: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Placed<K> {
    pub kind: K,
    pub x: f32,
    pub w: f32,
}

/// The three rows of a bar, from left to right: one at each end, and one in the middle of the screen, which steps aside
/// only when one of the others needs the room. When nothing helps they are one long row, and never lie on each other.
pub fn rows<K: Copy>(parts: [&[Item<K>]; 3], width: f32, gap: f32, margin: f32) -> Vec<Placed<K>> {
    // Each with the gap behind it.
    let [left, middle, right] = parts.map(|v| v.iter().map(|i| i.w + gap).sum::<f32>());
    let centred = |w: f32| ((width - w + gap) / 2.0).round();
    let (from, to) = (margin + left, (width - margin + gap - right).floor());
    let starts = if from + middle <= to {
        [margin, centred(middle).min(to - middle).max(from), to]
    } else {
        let x = centred(left + middle + right);
        [x, x + left, x + left + middle]
    };
    let mut out = Vec::with_capacity(parts.iter().map(|p| p.len()).sum());
    for (v, mut x) in parts.into_iter().zip(starts) {
        for i in v {
            out.push(Placed { kind: i.kind, x, w: i.w });
            x += i.w + gap;
        }
    }
    out
}

/// Where a dragged island belongs, held with its middle at `x`: of all the places it could have, the one closest to
/// that. `parts` are the rows without it, `now` is where it was, and so is the answer: which row, and which number in it.
/// What the bar looks like in the meantime plays no part, so nothing can jump to and fro.
pub fn drop_at<K: Copy>(parts: [&[Item<K>]; 3], held: Item<K>, x: f32, now: (usize, usize), width: f32, gap: f32, margin: f32) -> (usize, usize) {
    let away = |(z, n): (usize, usize)| {
        let mut all = parts.map(<[_]>::to_vec);
        all[z].insert(n, held);
        let before: usize = all[..z].iter().map(Vec::len).sum();
        let p = rows([&all[0], &all[1], &all[2]], width, gap, margin)[before + n];
        (p.x + p.w / 2.0 - x).abs()
    };
    let places = (0..3).flat_map(|z| (0..=parts[z].len()).map(move |n| (z, n)));
    // On a full bar the end of one row and the beginning of the next are the same place.
    let least = |p: &(usize, usize)| away(*p) - if *p == now { 1.0 } else { 0.0 };
    places.min_by(|a, b| least(a).total_cmp(&least(b))).unwrap_or(now)
}

/// One island of a bar takes a different width, and those it would touch make room. `hold` says which
/// point of it stays where it was: 0 is the left edge, 1 the right one. Who no longer fits is left out.
pub fn grow<K: Copy + PartialEq>(row: &[Placed<K>], who: K, w: f32, hold: f32, width: f32, gap: f32, margin: f32) -> Vec<Placed<K>> {
    let Some(p) = row.iter().find(|p| p.kind == who) else { return row.to_vec() };
    let last = (width - margin - w).max(margin);
    make_room(row, Placed { x: (p.x + (p.w - w) * hold).round().clamp(margin, last), w, ..*p }, width, gap, margin)
}

/// One island of a bar is somewhere else now, or larger, and the others give way as far as it touches them.
pub fn make_room<K: Copy + PartialEq>(row: &[Placed<K>], new: Placed<K>, width: f32, gap: f32, margin: f32) -> Vec<Placed<K>> {
    let Some(at) = row.iter().position(|p| p.kind == new.kind) else { return row.to_vec() };
    let mut out = vec![new];
    let mut x = new.x;
    for p in row[..at].iter().rev() {
        x = (x - gap - p.w).min(p.x);
        if x < margin {
            break;
        }
        out.insert(0, Placed { x, ..*p });
    }
    let mut x = new.x + new.w + gap;
    for p in &row[at + 1..] {
        x = x.max(p.x);
        if x + p.w > width - margin {
            break;
        }
        out.push(Placed { x, ..*p });
        x += p.w + gap;
    }
    out
}

/// How much room is left in a bar of `width` for the apps once `used` is taken and `margin` is kept at both ends.
pub fn left_over(width: f32, used: f32, margin: f32) -> f32 {
    (width - 2.0 * margin - used).max(0.0)
}

/// How many apps fit. With overflow one slot goes to the "more" button.
pub fn fit_apps(count: usize, slot: f32, pad: f32, room: f32) -> usize {
    let slots = ((room - pad) / slot).floor().max(1.0) as usize;
    if count <= slots {
        count
    } else {
        slots.saturating_sub(1)
    }
}

/// The beginning of the app strip on one screen, kept apart from the others. It counts in slots, and the apps at
/// either end may be shown in part.
#[derive(Default)]
pub struct AppViewport {
    count: usize,
    capacity: usize,
    start: f32,
    glide: Glide,
}

impl AppViewport {
    pub fn start(&self) -> f32 {
        self.start
    }

    /// `capacity` already leaves out the slot of the "more apps" button.
    pub fn resize(&mut self, count: usize, capacity: usize) {
        if (count, capacity) != (self.count, self.capacity) {
            (self.count, self.capacity) = (count, capacity);
            self.start = self.start.min(self.last());
            self.glide = Glide::default();
        }
    }

    fn last(&self) -> f32 {
        if self.capacity == 0 {
            return 0.0;
        }
        self.count.saturating_sub(self.capacity) as f32
    }

    /// Scroll towards the apps after the ones in sight. Says whether the target moved.
    pub fn wheel(&mut self, delta: i32, fine: bool, now: Instant, animate: bool) -> bool {
        let last = self.last();
        if delta == 0 || last == 0.0 {
            return false;
        }
        let slots = if fine { -(delta as f32) / NOTCH as f32 } else { -Steps::notches(delta) as f32 };
        let by = if fine && animate {
            self.glide.advance(slots, now)
        } else {
            self.glide = Glide::default();
            slots
        };
        let before = self.start;
        self.start = (before + by).clamp(0.0, last);
        if self.start == 0.0 || self.start == last {
            self.glide = Glide::default();
        }
        self.start != before
    }

    /// When an app is chosen with the keyboard, move only as far as it takes to show it whole.
    pub fn reveal(&mut self, index: usize) -> bool {
        if self.capacity == 0 || index >= self.count {
            return false;
        }
        let before = self.start;
        self.start = before.clamp((index + 1).saturating_sub(self.capacity) as f32, index as f32);
        self.glide = Glide::default();
        self.start != before
    }
}

/// Where a dragged thing belongs, given the centres of all things in order (its own included).
/// A neighbour gives way only once the pointer passes its centre.
pub fn drop_index(centres: &[f32], from: usize, x: f32) -> usize {
    let mut i = from;
    while i + 1 < centres.len() && x > centres[i + 1] {
        i += 1;
    }
    while i > 0 && x < centres[i - 1] {
        i -= 1;
    }
    i
}

/// `now` is a new order for some of `all`: they share the places they had, and those that are new come last.
pub fn reorder(all: &[String], now: &[String]) -> Vec<String> {
    let mut next = now.iter();
    let mut out: Vec<String> = all.iter().filter_map(|k| if now.contains(k) { next.next() } else { Some(k) }).cloned().collect();
    out.extend(next.cloned());
    out
}

pub fn move_item<T>(v: &mut Vec<T>, from: usize, to: usize) {
    if from != to && from < v.len() && to < v.len() {
        let x = v.remove(from);
        v.insert(to, x);
    }
}

/// Where a window of that size goes when it is dropped at a point: around it, but never over the
/// edges of `work`, and no larger than that.
pub fn land(size: (f32, f32), at: (f32, f32), work: Rect) -> Rect {
    let (w, h) = (size.0.min(work.w), size.1.min(work.h));
    let within = |v: f32, a: f32, b: f32| v.clamp(a, b.max(a)).round();
    rect(within(at.0 - w / 2.0, work.x, work.right() - w), within(at.1 - h / 2.0, work.y, work.bottom() - h), w, h)
}

/// Which of these windows, front to back, sit side by side and fill `work` together, as a snap
/// layout leaves them: indices of each such group, the front one first. A window that covers a
/// group or hides behind one belongs to none.
pub fn snap_groups(work: Rect, wins: &[Rect]) -> Vec<Vec<usize>> {
    const EDGE: f32 = 8.0;
    let full = work.w * work.h;
    let inside = |r: &Rect| r.x >= work.x - EDGE && r.y >= work.y - EDGE && r.right() <= work.right() + EDGE && r.bottom() <= work.bottom() + EDGE;
    let shared = |a: &Rect, b: &Rect| (a.right().min(b.right()) - a.x.max(b.x)).max(0.0) * (a.bottom().min(b.bottom()) - a.y.max(b.y)).max(0.0);
    let mut left: Vec<usize> = (0..wins.len()).filter(|&i| inside(&wins[i]) && wins[i].w * wins[i].h < full * 0.95).collect();
    let mut groups = vec![];
    // The front window may be one over them, so each is tried as the first of a group.
    let from = |left: &[usize], s: usize| {
        let (mut group, mut covered) = (Vec::<usize>::new(), 0.0);
        for &i in &left[s..] {
            let r = &wins[i];
            if group.iter().all(|&j| shared(r, &wins[j]) < EDGE * r.h.min(r.w)) {
                group.push(i);
                covered += r.w * r.h;
            }
        }
        (group.len() >= 2 && covered >= full * 0.97).then_some(group)
    };
    while let Some(group) = (0..left.len()).find_map(|s| from(&left, s)) {
        left.retain(|i| !group.contains(i));
        groups.push(group);
    }
    groups
}

/// How a window of a snap group is found again.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Seen {
    Gone,
    Minimised,
    /// Snapped, and seen there.
    Snapped(Rect),
    /// Neither snapped nor minimised.
    Loose,
}
/// Whether a snap group seen before still stands while some of it is minimised: a minimised window
/// is snapped no more, so its group is told by the rest, which has to be where it was.
pub fn still_a_group(members: &[(isize, Rect)], seen: impl Fn(isize) -> Seen) -> bool {
    let near = |a: &Rect, b: &Rect| (a.x - b.x).abs() < 2.0 && (a.y - b.y).abs() < 2.0 && (a.w - b.w).abs() < 2.0 && (a.h - b.h).abs() < 2.0;
    let mut minimised = false;
    let all = members.iter().all(|(h, r)| match seen(*h) {
        Seen::Minimised => {
            minimised = true;
            true
        }
        Seen::Snapped(now) => near(&now, r),
        Seen::Gone | Seen::Loose => false,
    });
    all && minimised
}

/// The left or right half of an area: the same halves `Win` and the arrow keys give a window.
pub fn half(area: Rect, left: bool) -> Rect {
    let w = (area.w / 2.0).floor().max(1.0);
    rect(if left { area.x } else { area.x + area.w - w }, area.y, w, area.h)
}

/// The half of `work` a window dropped at `at` goes to, when that is within `edge` of its left
/// or right side: thrown at the edge, it takes that side, as with `Win+Left` and `Win+Right`.
pub fn half_at(work: Rect, at: (f32, f32), edge: f32) -> Option<Rect> {
    if !(at.1 >= work.y && at.1 < work.bottom()) {
        return None;
    }
    if at.0 - work.x < edge {
        Some(half(work, true))
    } else if work.right() - 1.0 - at.0 < edge {
        Some(half(work, false))
    } else {
        None
    }
}

/// Tight bounding box `(x, y, w, h)` covering `boxes`, clamped to `0..w` and `0..h`.
/// Empty input yields `(0, 0, 1, 1)` so an input window stays tiny and never spans the screen.
pub fn input_bounds(boxes: &[(i32, i32, i32, i32, i32)], w: i32, h: i32) -> (i32, i32, i32, i32) {
    let (mw, mh) = (w.max(0), h.max(0));
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (i32::MAX, i32::MAX, i32::MIN, i32::MIN);
    for &(l, t, r, b, _) in boxes {
        let (l, t, r, b) = (l.clamp(0, mw), t.clamp(0, mh), r.clamp(0, mw), b.clamp(0, mh));
        if r > l && b > t {
            min_x = min_x.min(l);
            min_y = min_y.min(t);
            max_x = max_x.max(r);
            max_y = max_y.max(b);
        }
    }
    if min_x < max_x && min_y < max_y {
        (min_x, min_y, max_x - min_x, max_y - min_y)
    } else {
        (0, 0, 1, 1)
    }
}

/// How high the window that draws is to be, on a screen of `full`. `rest`: what the bar needs, or `None` while something is open
/// that can be anywhere. It grows at once, and shrinks only when nothing moves any more.
pub fn show_height(now: i32, rest: Option<i32>, full: i32, still: bool) -> i32 {
    let want = rest.map_or(full, |r| r.clamp(1, full.max(1)));
    if want > now || still {
        want
    } else {
        now
    }
}

/// How much of a screen's height is left above the keyboard on it, both as `left, top, right, bottom`.
/// A small keyboard that floats somewhere, or one on another screen, takes nothing.
pub fn above_keyboard(screen: (i32, i32, i32, i32), keyboard: (i32, i32, i32, i32)) -> i32 {
    let (left, top, right, bottom) = screen;
    let whole = bottom - top;
    let across = keyboard.2.min(right) - keyboard.0.max(left);
    let docked = keyboard.1 > top && keyboard.1 < bottom && keyboard.3 >= bottom - 8 && across * 2 > right - left;
    if docked {
        // On a very low screen there is no place for both.
        (keyboard.1 - top).max(whole / 3)
    } else {
        whole
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn windows_that_fill_the_screen_side_by_side_are_a_group() {
        let work = rect(0.0, 0.0, 1920.0, 1032.0);
        let (left, right) = (rect(0.0, 0.0, 960.0, 1032.0), rect(960.0, 0.0, 960.0, 1032.0));
        assert_eq!(snap_groups(work, &[left, right]), vec![vec![0, 1]]);
        // Three of them, one half and two quarters.
        let (top, bottom) = (rect(960.0, 0.0, 960.0, 516.0), rect(960.0, 516.0, 960.0, 516.0));
        assert_eq!(snap_groups(work, &[top, left, bottom]), vec![vec![0, 1, 2]]);
        // A window in front of them leaves them a group but is not in it; one behind them neither.
        let loose = rect(300.0, 200.0, 800.0, 600.0);
        assert_eq!(snap_groups(work, &[loose, left, right, loose]), vec![vec![1, 2]]);
        // A gap is no group, and neither is a single maximised window.
        assert!(snap_groups(work, &[left, top]).is_empty());
        assert!(snap_groups(work, &[work, left]).is_empty());
        // A second group under the first.
        let (a, b) = (rect(0.0, 0.0, 640.0, 1032.0), rect(640.0, 0.0, 1280.0, 1032.0));
        assert_eq!(snap_groups(work, &[left, right, a, b]), vec![vec![0, 1], vec![2, 3]]);
    }
    #[test]
    fn a_group_stays_while_part_of_it_is_minimised() {
        let (left, right) = (rect(0.0, 0.0, 960.0, 1032.0), rect(960.0, 0.0, 960.0, 1032.0));
        let group = [(1, left), (2, right)];
        let at = |a: Seen, b: Seen| move |h| if h == 1 { a } else { b };
        assert!(still_a_group(&group, at(Seen::Minimised, Seen::Snapped(right))));
        assert!(still_a_group(&group, at(Seen::Minimised, Seen::Minimised)));
        // Nothing minimised: then its shape says whether it is a group, not this.
        assert!(!still_a_group(&group, at(Seen::Snapped(left), Seen::Snapped(right))));
        // The rest has moved, was dragged out of its place, or is gone.
        assert!(!still_a_group(&group, at(Seen::Minimised, Seen::Snapped(left))));
        assert!(!still_a_group(&group, at(Seen::Minimised, Seen::Loose)));
        assert!(!still_a_group(&group, at(Seen::Minimised, Seen::Gone)));
    }
    #[test]
    fn played_area_covers_only_the_elapsed_part() {
        let horizontal = rect(5.0, 10.0, 240.0, 46.0);
        let vertical = rect(5.0, 10.0, 46.0, 80.0);
        assert_eq!(played_area(horizontal, 25.0, 100.0, false), Some(rect(5.0, 10.0, 60.0, 46.0)));
        assert_eq!(played_area(vertical, 25.0, 100.0, true), Some(rect(5.0, 10.0, 46.0, 20.0)));
        assert_eq!(played_area(horizontal, 100.0, 100.0, false), Some(horizontal));
        assert_eq!(played_area(vertical, 150.0, 100.0, true), Some(vertical));
        for (position, duration) in [(0.0, 100.0), (-1.0, 100.0), (1.0, 0.0), (1.0, -1.0), (f64::NAN, 100.0), (1.0, f64::INFINITY)] {
            assert_eq!(played_area(horizontal, position, duration, false), None);
            assert_eq!(played_area(vertical, position, duration, true), None);
        }
    }
    #[test]
    fn padding_does_not_interrupt_a_button_on_the_way_to_the_edge() {
        for edge in [Edge::Top, Edge::Bottom, Edge::Left, Edge::Right] {
            let size = edge.turn((84.0, 48.0));
            let button = edge.place(size, Seat { at: 2.0, len: 38.0, off: 7.0, deep: 34.0 });
            for offset in -8..=24 {
                let p = edge.place(size, Seat { at: 20.0, off: offset as f32, ..Seat::default() });
                let local = rect(0.0, 0.0, size.0, size.1).contains(p.x, p.y).then_some((p.x, p.y));
                let hit = |x, y| button.contains(x, y).then_some(1);
                let target = bar_hit(local, || Some(edge.turn((20.0, 24.0))), hit, hit);
                assert_eq!(target, Some(Some(1)), "{edge:?} at {offset}");
            }
        }
    }
    #[test]
    fn direct_hits_win_and_blank_chrome_still_blocks_the_surface_behind_it() {
        assert_eq!(bar_hit(Some((1.0, 2.0)), || panic!(), |_, y| Some(y), |_, _| None), Some(Some(2.0)));
        assert_eq!(bar_hit(Some((1.0, 2.0)), || None, |_, _| None::<u8>, |_, _| None), Some(None));
        assert_eq!(bar_hit(None, || None, |_, _| None::<u8>, |_, _| None), None);
        // A point in the island's own padding does not fall to a button that moves by itself.
        let blocked = |_, _| None::<u8>;
        let allowed = |_, _| Some(1u8);
        assert_eq!(bar_hit(Some((1.0, 2.0)), || Some((3.0, 4.0)), blocked, allowed), Some(Some(1)));
        assert_eq!(bar_hit(Some((1.0, 2.0)), || Some((3.0, 4.0)), blocked, blocked), Some(None));
        assert_eq!(bar_hit(None, || Some((3.0, 4.0)), allowed, blocked), Some(Some(1)));
    }
    #[test]
    fn the_gap_between_a_button_and_its_neighbour_is_known() {
        let button = rect(10.0, 20.0, 30.0, 40.0);
        assert_eq!(gap(button, 25.0, 40.0), 0.0);
        assert_eq!(gap(button, 7.0, 40.0), 3.0);
        assert_eq!(gap(button, 25.0, 63.0), 3.0);
        assert_eq!(gap(button, 7.0, 63.0), 3.0);
    }
    #[test]
    fn a_window_dropped_at_an_edge_takes_that_half() {
        let work = rect(-1920.0, 360.0, 1920.0, 1040.0);
        assert_eq!(half_at(work, (-1919.0, 880.0), 14.0), Some(rect(-1920.0, 360.0, 960.0, 1040.0)));
        assert_eq!(half_at(work, (-1.0, 880.0), 14.0), Some(rect(-960.0, 360.0, 960.0, 1040.0)));
        // An odd width leaves the spare pixel to the left half, as `Win+Left` does.
        assert_eq!(half(rect(0.0, 0.0, 1921.0, 100.0), false), rect(961.0, 0.0, 960.0, 100.0));
        // In the middle, or past the top or bottom of the screen: no half.
        assert_eq!(half_at(work, (-960.0, 880.0), 14.0), None);
        assert_eq!(half_at(work, (-1919.0, 300.0), 14.0), None);
        assert_eq!(half_at(work, (-1919.0, 1400.0), 14.0), None);
    }
    #[test]
    fn a_place_is_the_same_seen_from_every_edge() {
        let screen = (1920.0, 1080.0);
        let seat = Seat { at: 100.0, len: 42.0, off: 8.0, deep: 46.0 };
        for (edge, r, anchor, inward) in [
            (Edge::Bottom, rect(100.0, 1026.0, 42.0, 46.0), (0.5, 1.0), (0.0, -3.0)),
            (Edge::Top, rect(100.0, 8.0, 42.0, 46.0), (0.5, 0.0), (0.0, 3.0)),
            (Edge::Left, rect(8.0, 100.0, 46.0, 42.0), (0.0, 0.5), (3.0, 0.0)),
            (Edge::Right, rect(1866.0, 100.0, 46.0, 42.0), (1.0, 0.5), (-3.0, 0.0)),
        ] {
            assert_eq!((edge.place(screen, seat), edge.seat(screen, r)), (r, seat), "{edge:?}");
            assert_eq!((edge.anchor(), edge.inward(3.0)), (anchor, inward), "{edge:?}");
            assert_eq!(edge.turn(edge.turn((3.0, 4.0))), (3.0, 4.0));
            assert_eq!(edge.slide(r, 7.0), edge.place(screen, Seat { at: 7.0, ..seat }));
        }
        assert_eq!((seat.end(), seat.middle(), seat.far()), (142.0, 121.0, 54.0));
    }
    #[test]
    fn a_docked_keyboard_takes_room_and_a_floating_one_does_not() {
        let screen = (0, 0, 2880, 1920);
        assert_eq!(above_keyboard(screen, (0, 1100, 2880, 1920)), 1100);
        assert_eq!(above_keyboard(screen, (1800, 1300, 2700, 1800)), 1920);
        assert_eq!(above_keyboard(screen, (0, 200, 2880, 1920)), 640);
        // Hidden below the edge, and on the screen next to it.
        assert_eq!(above_keyboard(screen, (0, 1920, 2880, 2700)), 1920);
        assert_eq!(above_keyboard(screen, (2880, 1100, 5760, 1920)), 1920);
        assert_eq!(above_keyboard((-1920, -200, 0, 880), (-1920, 500, 0, 880)), 700);
    }
    #[test]
    fn a_maximised_window_follows_the_room() {
        let (all, taskbar, bar) = ([0, 0, 2560, 1440], [0, 0, 2560, 1392], [0, 0, 2560, 1382]);
        assert_eq!(follow_room([-8, -8, 2568, 1400], taskbar, all, 20), Some([-8, -8, 2568, 1448]));
        assert_eq!(follow_room([-8, -8, 2568, 1448], all, bar, 20), Some([-8, -8, 2568, 1390]));
        assert_eq!(follow_room([0, 0, 2560, 1392], taskbar, bar, 20), Some(bar), "without a border");
        // To the other side of the screen, and on a screen to the left of the main one.
        assert_eq!(follow_room([-1928, 352, 8, 1390], [-1920, 360, 0, 1382], [-1920, 418, 0, 1440], 20), Some([-1928, 410, 8, 1448]));
        // It is there already, it is not that large, it was never the size of the room, or nothing has changed.
        assert_eq!(follow_room([-8, -8, 2568, 1400], bar, taskbar, 20), None);
        assert_eq!(follow_room([100, 100, 900, 700], taskbar, all, 20), None);
        assert_eq!(follow_room([-8, -8, 1288, 1400], taskbar, all, 20), None);
        assert_eq!(follow_room([-8, -8, 2568, 1400], taskbar, taskbar, 20), None);
        // Custom-titlebar maximized windows (e.g. Terminal / Chrome / Electron) may have a 0 px top border.
        assert_eq!(follow_room([-8, 0, 2568, 1400], taskbar, [0, 30, 2560, 1360], 20), Some([-8, 30, 2568, 1368]));
        assert_eq!(follow_room([-8, 0, 1288, 1400], taskbar, all, 20), None);
        assert_eq!(follow_room([100, 0, 2568, 1400], taskbar, all, 20), None);
    }
    #[test]
    fn who_is_away_keeps_the_place() {
        let s = |v: &str| v.chars().map(String::from).collect::<Vec<_>>();
        assert_eq!(reorder(&s("axbyc"), &s("cab")), s("cxayb"));
        assert_eq!(reorder(&s("ax"), &s("nam")), s("nxam"));
        assert_eq!(reorder(&[], &s("ab")), s("ab"));
    }
    #[test]
    fn the_drawing_window_is_no_larger_than_the_bar_at_rest() {
        assert_eq!(show_height(1080, Some(94), 1080, true), 94);
        // A panel opens: there is room before it is drawn. It closes: the room stays until it is gone.
        assert_eq!(show_height(94, None, 1080, false), 1080);
        assert_eq!(show_height(1080, Some(94), 1080, false), 1080);
        // A notification makes the pill taller.
        assert_eq!(show_height(94, Some(110), 1080, false), 110);
        assert_eq!(show_height(94, Some(2000), 1080, true), 1080);
    }
    #[test]
    fn a_dropped_window_stays_on_its_screen() {
        let work = rect(-1920.0, 360.0, 1920.0, 1040.0);
        assert_eq!(land((800.0, 600.0), (-960.0, 880.0), work), rect(-1360.0, 580.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1919.0, 361.0), work), rect(-1920.0, 360.0, 800.0, 600.0));
        assert_eq!(land((800.0, 600.0), (-1.0, 1399.0), work), rect(-800.0, 800.0, 800.0, 600.0));
        assert_eq!(land((2560.0, 1400.0), (-5.0, 900.0), work), work);
    }
    fn it(k: char, w: f32) -> Item<char> {
        Item { kind: k, w }
    }
    fn even(p: &[Placed<char>]) -> bool {
        p.windows(2).all(|w| (w[1].x - w[0].x - w[0].w - 8.0).abs() < 1e-3)
    }
    fn row(items: &[Item<char>], width: f32) -> Vec<Placed<char>> {
        rows([&[], items, &[]], width, 8.0, 8.0)
    }
    fn names(p: &[Placed<char>]) -> String {
        p.iter().map(|p| p.kind).collect()
    }
    #[test]
    fn the_middle_row_is_centred_whatever_is_in_it() {
        for items in [vec![it('p', 230.0)], vec![it('s', 232.0), it('p', 230.0), it('a', 346.0), it('i', 96.0)], vec![it('p', 200.0), it('a', 300.0)]] {
            // Too narrow a screen loses the same on both sides.
            for w in [1920.0, 400.0] {
                let p = row(&items, w);
                let last = p.last().unwrap();
                assert!(even(&p) && p.len() == items.len(), "{p:?}");
                assert!((p[0].x - (w - last.x - last.w)).abs() <= 1.0, "{p:?}");
            }
        }
    }
    #[test]
    fn the_rows_at_the_ends_stay_there() {
        let (l, m, r) = ([it('d', 100.0)], [it('p', 200.0), it('a', 300.0)], [it('t', 60.0), it('s', 140.0)]);
        let p = rows([&l, &m, &r], 1920.4, 8.0, 8.0);
        assert_eq!((names(&p).as_str(), p[0].x, p[1].x, p[4].x + p[4].w), ("dpats", 8.0, 706.0, 1912.0));
        // Too little room for the middle to be in the middle: it goes as far aside as it has to.
        let p = rows([&l, &m, &r], 900.0, 8.0, 8.0);
        assert_eq!((p[0].x, p[1].x, p[3].x, p[2].x + p[2].w), (8.0, 168.0, 684.0, 676.0));
        for w in (300..2000).step_by(7) {
            for parts in [[&l[..], &m, &r], [&l, &m, &[]], [&[], &m, &r], [&m, &[], &l], [&[], &[], &m]] {
                let p = rows(parts, w as f32, 8.0, 8.0);
                assert!(p.windows(2).all(|w| w[1].x - w[0].x - w[0].w >= 8.0), "{p:?} on {w}");
                let all: f32 = p.iter().map(|p| p.w + 8.0).sum::<f32>() + 8.0;
                assert!(all > w as f32 || p[0].x >= 8.0 && p.iter().all(|p| p.x + p.w <= w as f32 - 8.0), "{p:?} on {w}");
            }
        }
    }
    #[test]
    fn a_dragged_island_takes_the_place_closest_to_the_hand() {
        let (l, m, r) = ([it('d', 100.0)], [it('p', 200.0), it('a', 300.0)], [it('s', 140.0)]);
        let at = |held, parts, x, now| drop_at(parts, held, x, now, 1920.0, 8.0, 8.0);
        let c = |x| at(it('c', 120.0), [&l, &m, &r], x, (1, 2));
        // From one end of the bar to the other.
        let mut way: Vec<_> = (0..1920).map(|x| c(x as f32)).collect();
        way.dedup();
        assert_eq!(way, [(0, 0), (0, 1), (1, 0), (1, 1), (1, 2), (2, 0), (2, 1)]);
        // With nothing at the end yet, it is enough to come closer to that than to the row in the middle.
        assert_eq!(at(it('p', 200.0), [&[], &m[1..], &[]], 350.0, (1, 0)), (0, 0));
        assert_eq!(at(it('p', 200.0), [&[], &m[1..], &[]], 600.0, (1, 0)), (1, 0));
        // What is held at its far end can still be pushed into the corner of a narrow screen.
        let wide = |x, now| drop_at([&[], &[it('s', 230.0), it('p', 230.0)], &[]], it('a', 700.0), x, now, 1366.0, 8.0, 8.0);
        assert_eq!((wide(445.0, (1, 0)), wide(370.0, (1, 0)), wide(1000.0, (1, 0))), ((1, 0), (0, 0), (2, 0)));
        // Where two places are the same nobody moves for nothing.
        let full = |now| drop_at([&[it('d', 400.0)], &[it('p', 392.0)], &[]], it('c', 176.0), 504.0, now, 1000.0, 8.0, 8.0);
        assert_eq!((full((0, 1)), full((1, 0))), ((0, 1), (1, 0)));
    }
    #[test]
    fn neighbours_step_back_from_the_one_that_grows() {
        let r = row(&[it('s', 200.0), it('p', 200.0), it('a', 300.0)], 1200.0);
        let p = grow(&r, 'p', 400.0, 0.5, 1200.0, 8.0, 8.0);
        assert!(even(&p) && p.len() == 3);
        assert_eq!(p[1].x + 200.0, r[1].x + 100.0, "it stays over the same place");
        // The one at the end grows outwards and nobody has to move.
        let p = grow(&r, 's', 300.0, 1.0, 1200.0, 8.0, 8.0);
        assert_eq!((p[0].x + p[0].w, p[1], p[2]), (r[0].x + r[0].w, r[1], r[2]));
    }
    #[test]
    fn a_panel_at_one_end_leaves_the_others_alone_until_it_touches_them() {
        let r = rows([&[it('d', 100.0)], &[it('p', 200.0)], &[it('t', 60.0), it('s', 140.0)]], 1920.0, 8.0, 8.0);
        let p = grow(&r, 's', 400.0, 1.0, 1920.0, 8.0, 8.0);
        assert_eq!((&p[..2], p[2].x, p[3].x), (&r[..2], 1444.0, 1512.0));
        let p = grow(&r, 'd', 1000.0, 0.0, 1920.0, 8.0, 8.0);
        assert_eq!((p[0].x, p[1].x, &p[2..]), (8.0, 1016.0, &r[2..]));
    }
    #[test]
    fn what_grows_stays_on_the_screen() {
        let r = row(&[it('w', 100.0), it('s', 200.0), it('p', 200.0), it('a', 300.0)], 1000.0);
        let p = grow(&r, 's', 400.0, 1.0, 1000.0, 8.0, 8.0);
        assert_eq!(p[0], Placed { kind: 's', x: 8.0, w: 400.0 });
        assert!(even(&p) && p.last().unwrap().x + p.last().unwrap().w <= 992.0);
        assert_eq!(names(&p), "spa", "the outermost gives way");
    }
    #[test]
    fn overflow_keeps_room_for_more() {
        assert_eq!(fit_apps(5, 40.0, 10.0, 210.0), 5);
        assert_eq!(fit_apps(6, 40.0, 10.0, 210.0), 4);
        assert_eq!(fit_apps(3, 40.0, 10.0, 0.0), 0);
    }
    #[test]
    fn notches_move_one_app_and_never_scroll_past_the_ends() {
        let (mut apps, now) = (AppViewport::default(), Instant::now());
        apps.resize(7, 4);
        for (delta, start) in [(120, 0.0), (-120, 1.0), (-240, 3.0), (-120, 3.0), (120, 2.0), (360, 0.0)] {
            let moved = start != apps.start();
            assert_eq!(apps.wheel(delta, false, now, true), moved);
            assert_eq!(apps.start(), start);
        }
    }
    #[test]
    fn changes_to_the_list_or_screen_leave_no_empty_slots() {
        let mut apps = AppViewport::default();
        apps.resize(9, 3);
        assert!(apps.reveal(8));
        assert_eq!(apps.start(), 6.0);
        apps.resize(9, 5);
        assert_eq!(apps.start(), 4.0);
        apps.resize(6, 5);
        assert_eq!(apps.start(), 1.0);
        for (count, capacity) in [(6, 0), (6, 6), (0, 6)] {
            apps.resize(count, capacity);
            assert!(!apps.wheel(-120, false, Instant::now(), true));
            assert!(!apps.reveal(5));
            assert_eq!(apps.start(), 0.0);
        }
    }
    #[test]
    fn keyboard_reveals_partial_slots_and_leaves_visible_apps_in_place() {
        let (mut apps, now) = (AppViewport::default(), Instant::now());
        apps.resize(8, 3);
        assert!(apps.wheel(-30, true, now, true));
        assert_eq!(apps.start(), 0.25);
        assert!(!apps.reveal(2));
        assert!(!apps.reveal(8));
        assert_eq!(apps.start(), 0.25);
        assert!(apps.reveal(3));
        assert_eq!(apps.start(), 1.0);
        apps.wheel(-30, true, now, true);
        assert!(apps.reveal(1));
        assert_eq!(apps.start(), 1.0);
    }
    #[test]
    fn fine_reports_follow_the_swipe_with_one_bounded_glide() {
        let (mut apps, now) = (AppViewport::default(), Instant::now());
        apps.resize(20, 3);
        let at = |i: u64| now + std::time::Duration::from_millis(i * 10);
        for i in 0..32 {
            apps.resize(20, 3);
            let before = apps.start();
            assert!(apps.wheel(-15, true, at(i), true));
            assert!((0.0..0.5).contains(&(apps.start() - before)));
        }
        assert!(apps.start() > 4.0 && apps.start() <= 4.25);
        // Windows also sends smaller and smaller inertia reports; the list must not go backwards.
        for (i, delta) in [(32, -8), (33, -4), (34, -1)] {
            let before = apps.start();
            apps.wheel(delta, true, at(i), true);
            assert!(apps.start() > before);
        }
        let before = apps.start();
        apps.wheel(15, true, at(35), true);
        assert_eq!(apps.start(), before - 0.125);
        let before = apps.start();
        apps.wheel(15, true, at(60), true);
        assert_eq!(apps.start(), before - 0.125);
    }
    #[test]
    fn reduced_motion_and_coalesced_reports_keep_the_exact_distance() {
        let (mut apps, now) = (AppViewport::default(), Instant::now());
        apps.resize(8, 3);
        for i in 0..4 {
            apps.wheel(-30, true, now + std::time::Duration::from_millis(i * 10), false);
        }
        assert_eq!(apps.start(), 1.0);
        let later = now + std::time::Duration::from_secs(1);
        apps.wheel(-30, true, later, true);
        apps.wheel(-30, true, later, true);
        assert_eq!(apps.start(), 1.5);
    }
    #[test]
    fn neighbours_wait_for_the_pointer() {
        let c = [20.0, 60.0, 100.0, 140.0];
        assert_eq!(drop_index(&c, 1, 95.0), 1);
        assert_eq!(drop_index(&c, 1, 101.0), 2);
        assert_eq!(drop_index(&c, 1, 500.0), 3);
        assert_eq!(drop_index(&c, 3, 19.0), 0);
        let mut v = vec![1, 2, 3, 4];
        move_item(&mut v, 0, 2);
        assert_eq!(v, [2, 3, 1, 4]);
    }
    #[test]
    fn left_over_room_never_goes_below_zero() {
        assert_eq!(left_over(1920.0, 1200.0, 8.0), 704.0);
        assert_eq!(left_over(800.0, 900.0, 8.0), 0.0);
        assert_eq!(left_over(800.0, 784.0, 8.0), 0.0);
    }
    #[test]
    fn input_bounds_tightly_wraps_active_regions() {
        assert_eq!(input_bounds(&[], 1920, 1080), (0, 0, 1, 1));
        assert_eq!(input_bounds(&[(500, 500, 500, 520, 0), (-50, -50, -10, -10, 0)], 1920, 1080), (0, 0, 1, 1));
        let bar_and_panel = [(400, 1020, 1520, 1080, 20), (760, 420, 1160, 1020, 24)];
        let b = input_bounds(&bar_and_panel, 1920, 1080);
        assert_eq!(b, (400, 420, 1120, 660));
        assert!(b.2 < 1920 && b.3 < 1080);
        assert_eq!(input_bounds(&[(-40, 1030, 2000, 1120, 18)], 1920, 1080), (0, 1030, 1920, 50));
    }
}
