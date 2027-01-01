//! Where pictures come from. A key is an app id, a path, or one of these prefixes.
use ardor_platform::image::Pixels;
use ardor_platform::{apps, image, vault, wins};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering::Relaxed};
use std::time::{Duration, Instant};

/// Pixels of an app icon; depends on how fine the screens are.
pub static SIZE: AtomicI32 = AtomicI32::new(64);

/// Are they seen on a light ground? Some apps have another picture for it.
pub static LIGHT: AtomicBool = AtomicBool::new(false);

/// Do full squares get round corners?
pub static ROUND: AtomicBool = AtomicBool::new(false);

/// Pictures that came with notifications.
pub const FACE: &str = "face:";

/// Pictures to look at closely: only a few of them are kept.
pub const BIG: &str = "big:";

/// What the picture of an app is made from. Slow, too. Other pictures are not looked at again.
pub fn source(key: &str) -> Option<String> {
    let other = key.is_empty() || ["steam:", "preview:", BIG, "wall:", FACE, "tray:"].iter().any(|p| key.starts_with(p));
    let file = key.contains(":\\") && !key.to_lowercase().ends_with(".lnk");
    if other || file {
        None
    } else {
        apps::icon_source(key)
    }
}

/// Icons of apps that did not come. Right after the start Windows does not find each of them, so they are asked for a few times
/// more. Some apps have none, and are left alone then.
#[derive(Default)]
pub struct Missing(HashMap<String, (usize, Option<Instant>)>);
impl Missing {
    const AGAIN: [u64; 4] = [2, 8, 30, 120];

    pub fn failed(&mut self, key: &str, now: Instant) {
        let tried = self.0.get(key).map_or(0, |m| m.0);
        let when = Self::AGAIN.get(tried).map(|s| now + Duration::from_secs(*s));
        self.0.insert(key.into(), (tried + 1, when));
    }
    pub fn found(&mut self, key: &str) {
        self.0.remove(key);
    }
    /// Those whose time has come. They are only told once.
    pub fn due(&mut self, now: Instant) -> Vec<String> {
        let due = self.0.iter_mut().filter(|(_, m)| m.1.is_some_and(|t| t <= now));
        due.map(|(k, m)| (m.1 = None, k.clone()).1).collect()
    }
    /// When to look again, if ever.
    pub fn next(&self) -> Option<Instant> {
        self.0.values().filter_map(|m| m.1).min()
    }
}

/// Slow; runs on a worker thread. `window` is one of the app's, if it has any.
pub fn load(key: &str, window: Option<isize>) -> Option<Pixels> {
    // Windows cannot look into the pictures that were copied.
    let ours = |p, max| vault::ours(p).then(|| image::decode(&vault::read(p).ok()?, max).ok()).flatten();
    if let Some(p) = key.strip_prefix("preview:") {
        return ours(p, 256).or_else(|| apps::preview(p, 256));
    }
    if let Some(p) = key.strip_prefix(BIG) {
        let big = crate::jobs::BIG;
        return ours(p, big).or_else(|| image::load(p, big).ok()).or_else(|| apps::preview(p, 256));
    }
    if let Some(p) = key.strip_prefix("wall:") {
        return image::load(p, 280).ok();
    }
    if let Some(p) = key.strip_prefix(FACE) {
        return image::load(p, 128).ok();
    }
    if key.starts_with("tray:") || key.is_empty() {
        return None;
    }
    let round = |p| if ROUND.load(Relaxed) { image::round_off(p) } else { p };
    let ext = std::path::Path::new(key).extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    // An icon chosen by the user.
    if key.contains(":\\") && ["png", "jpg", "jpeg", "ico", "webp", "bmp"].contains(&ext.as_str()) {
        return image::load(key, SIZE.load(Relaxed).max(96) as u32).ok().map(round);
    }
    // A program that hosts others, as the one of the consoles does, shows an icon of its own in every
    // window; without an icon in the program itself Windows would only give a blank one.
    let own = window.filter(|_| ext == "exe").and_then(wins::icon).filter(image::shows);
    let app = apps::icon(key, SIZE.load(Relaxed), LIGHT.load(Relaxed));
    let own = own.filter(|own| !apps::has_icon(key) || app.as_ref().is_none_or(|app| image::differs(app, own)));
    own.or(app).or_else(|| apps::sender_icon(key)).map(round)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_icon_is_asked_for_a_few_times_only() {
        let (mut m, start) = (Missing::default(), Instant::now());
        assert_eq!(m.next(), None);
        m.failed("late", start);
        m.failed("never", start);
        let (mut asked, mut now) = (vec![], start);
        while let Some(t) = m.next() {
            assert!(t > now, "never at once");
            assert!(m.due(now).is_empty(), "not before its time");
            now = t;
            for k in m.due(now) {
                // The second time it is there.
                if k == "late" && asked.iter().filter(|a| *a == "late").count() == 1 {
                    m.found(&k);
                } else {
                    m.failed(&k, now);
                }
                asked.push(k);
            }
        }
        let times = |k: &str| asked.iter().filter(|a| *a == k).count();
        assert_eq!((times("late"), times("never")), (2, 4));
        assert_eq!(now - start, Duration::from_secs(160));
    }
}
