//! Looking up the website of a browser window title in the local history of Chrome, Brave and Vivaldi. Read-only,
//! local only, and nothing is sent anywhere. A missing, locked or newer database simply gives nothing.
use crate::sqlite::Db;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Browser {
    Chrome,
    Brave,
    Vivaldi,
}
impl Browser {
    pub fn from_exe(exe: &str) -> Option<Self> {
        let name = exe.rsplit(['\\', '/']).next().unwrap_or(exe).to_lowercase();
        match name.as_str() {
            "chrome.exe" => Some(Self::Chrome),
            "brave.exe" => Some(Self::Brave),
            "vivaldi.exe" => Some(Self::Vivaldi),
            _ => None,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Self::Chrome => "chrome",
            Self::Brave => "brave",
            Self::Vivaldi => "vivaldi",
        }
    }
    fn user_data(self) -> Option<PathBuf> {
        let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from)?;
        Some(match self {
            Self::Chrome => local.join(r"Google\Chrome\User Data"),
            Self::Brave => local.join(r"BraveSoftware\Brave-Browser\User Data"),
            Self::Vivaldi => local.join(r"Vivaldi\User Data"),
        })
    }
}

/// The title as the browser writes it, without the suffix it adds to the window caption.
pub fn clean_title(title: &str, browser: Browser) -> String {
    let suffix = match browser {
        Browser::Chrome => [" - Google Chrome", " — Google Chrome"],
        Browser::Brave => [" - Brave", " — Brave"],
        Browser::Vivaldi => [" - Vivaldi", " — Vivaldi"],
    };
    let mut out = title.trim();
    for s in suffix {
        if let Some(rest) = out.strip_suffix(s) {
            out = rest.trim_end();
        }
    }
    out.to_string()
}

fn lookup_in(path: &std::path::Path, title: &str) -> Option<String> {
    let db = Db::open(path)?;
    let rows = db.rows_text(c"SELECT url FROM urls WHERE title = ?1 ORDER BY last_visit_time DESC LIMIT 1", title)?;
    let url = rows.first()?.first()?;
    ardor_core::store::website(url)
}

/// The website host for a window title, from the first profile of that browser whose history knows it.
pub fn lookup(browser: Browser, title: &str) -> Option<String> {
    let title = clean_title(title, browser);
    if title.is_empty() {
        return None;
    }
    let dir = browser.user_data()?;
    let mut profiles: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(&dir)
        .ok()?
        .flatten()
        .filter_map(|e| {
            let p = e.path();
            if !p.is_dir() {
                return None;
            }
            let history = p.join("History");
            let at = std::fs::metadata(&history).ok()?.modified().ok()?;
            Some((at, history))
        })
        .collect();
    // The most recently used profile first, and only a few of them.
    profiles.sort_by_key(|p| std::cmp::Reverse(p.0));
    profiles.truncate(8);
    profiles.into_iter().find_map(|(_, p)| lookup_in(&p, &title))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn browsers_are_known_by_their_program_and_title_suffixes_go() {
        assert_eq!(Browser::from_exe(r"C:/Apps/Chrome/chrome.exe"), Some(Browser::Chrome));
        assert_eq!(Browser::from_exe(r"C:/Apps/Brave/Brave.EXE"), Some(Browser::Brave));
        assert_eq!(Browser::from_exe(r"C:/Apps/Vivaldi/vivaldi.exe"), Some(Browser::Vivaldi));
        assert_eq!(Browser::from_exe(r"C:/Apps/Firefox/firefox.exe"), None);
        assert_eq!(clean_title("Example - Google Chrome", Browser::Chrome), "Example");
        assert_eq!(clean_title("Example - Vivaldi", Browser::Vivaldi), "Example");
        assert_eq!(clean_title("Example — Brave", Browser::Brave), "Example");
    }
    #[test]
    fn a_missing_history_gives_nothing_instead_of_failing() {
        let _ = lookup(Browser::Chrome, "no such title");
    }
}
