//! The emoji catalogue and search.
use crate::search::plain;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

#[derive(Deserialize)]
struct Data {
    emojis: Vec<EmojiRaw>,
    groups: Vec<String>,
    /// Keywords per locale: one list of words per emoji.
    keywords: BTreeMap<String, Vec<Vec<String>>>,
}

#[derive(Deserialize)]
struct EmojiRaw {
    glyph: String,
    group: String,
}

/// One emoji of the catalogue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Emoji {
    pub glyph: String,
    pub group: String,
}

static DATA: OnceLock<Data> = OnceLock::new();

fn data() -> &'static Data {
    DATA.get_or_init(|| {
        let text = include_str!("emoji/emoji_data.json");
        serde_json::from_str(text).expect("the emoji data is valid")
    })
}

/// Every emoji, in the order the Unicode test file gives.
pub fn all() -> Vec<Emoji> {
    data().emojis.iter().map(|e| Emoji { glyph: e.glyph.clone(), group: e.group.clone() }).collect()
}

/// The group names, for the category buttons.
pub fn groups() -> &'static [String] {
    &data().groups
}

/// The emoji with this glyph, if the catalogue has it.
pub fn find(glyph: &str) -> Option<Emoji> {
    data().emojis.iter().find(|e| e.glyph == glyph).map(|e| Emoji { glyph: e.glyph.clone(), group: e.group.clone() })
}

/// The keywords of every locale, folded once for the whole life of the program.
fn plain_keywords() -> &'static BTreeMap<String, Vec<Vec<String>>> {
    static PLAIN: OnceLock<BTreeMap<String, Vec<Vec<String>>>> = OnceLock::new();
    PLAIN.get_or_init(|| data().keywords.iter().map(|(locale, lists)| (locale.clone(), lists.iter().map(|words| words.iter().map(|w| plain(w)).collect()).collect())).collect())
}

/// Find emoji by any of their words, in one language or the English fallback.
/// Every word of the query has to be somewhere in the keywords of either.
pub fn search(query: &str, locale: &str) -> Vec<Emoji> {
    let terms: Vec<String> = query.split_whitespace().map(plain).collect();
    if terms.is_empty() {
        return all();
    }
    // The words are compared after plain(), so the search is accent-blind.
    let all = plain_keywords();
    let en = all.get("en");
    let loc = all.get(locale);
    let has = |words: Option<&Vec<Vec<String>>>, at: usize, t: &str| words.and_then(|w| w.get(at)).is_some_and(|ws| ws.iter().any(|w| w.contains(t)));
    data().emojis.iter().enumerate().filter(|(i, _)| terms.iter().all(|t| has(en, *i, t) || has(loc, *i, t))).map(|(_, e)| Emoji { glyph: e.glyph.clone(), group: e.group.clone() }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_query_gives_every_emoji() {
        assert_eq!(search("", "en"), all());
    }

    #[test]
    fn english_search_finds_heart() {
        let found = search("heart", "en");
        assert!(!found.is_empty());
        assert!(found.iter().any(|e| e.glyph.contains('❤')));
    }

    #[test]
    fn chinese_search_finds_heart() {
        let found = search("心", "zh-tw");
        assert!(!found.is_empty());
        assert!(found.iter().any(|e| e.glyph.contains('❤')));
        // The English keywords are always there too, whatever the language.
        assert!(search("heart", "zh-cn").iter().any(|e| e.glyph.contains('❤')));
    }

    #[test]
    fn simplified_chinese_finds_smile() {
        assert!(search("笑", "zh-cn").iter().any(|e| e.glyph.contains('😀')));
    }

    #[test]
    fn unknown_search_is_empty() {
        assert!(search("qqqzzz", "en").is_empty());
    }

    #[test]
    fn every_emoji_has_a_group() {
        for e in all() {
            assert!(!e.group.is_empty(), "{} has no group", e.glyph);
        }
    }

    #[test]
    fn find_by_glyph() {
        let heart = find("❤️").expect("the red heart is in the catalogue");
        assert!(heart.group.contains("Smileys"));
    }
}
