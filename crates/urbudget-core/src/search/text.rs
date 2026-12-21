//! The words global search matches names, intent phrases and Learn text by (plan section 4):
//! units (words, and each character of scripts written without spaces), word-prefix and
//! any-order matches, and typo distance for suggestions. Text is folded first by the matcher's
//! `normalize::discovery`, the one folding every search uses; identities are never merged by
//! folding: a folded form only finds candidates, and exact spellings decide (Payee is, duplicate
//! paths). The definite article is removed only for fallback suggestions ([`without_article`]).
use super::normalize::discovery;

/// Whether a character is written without spaces between words (Han, kana): each is its own unit.
pub fn unspaced(c: char) -> bool {
    matches!(c as u32,
        0x3040..=0x30FF   // Hiragana, Katakana
        | 0x3400..=0x4DBF // CJK extension A
        | 0x4E00..=0x9FFF // CJK unified ideographs
        | 0xF900..=0xFAFF // compatibility ideographs
        | 0x31F0..=0x31FF // Katakana phonetic extensions
        | 0xFF66..=0xFF9F) // half-width Katakana
}

/// The units a folded text is matched in: words, and each unspaced character on its own.
pub fn units(folded: &str) -> Vec<String> {
    let mut out = vec![];
    for word in folded.split(' ').filter(|w| !w.is_empty()) {
        let mut run = String::new();
        for c in word.chars() {
            if unspaced(c) {
                if !run.is_empty() {
                    out.push(std::mem::take(&mut run));
                }
                out.push(c.to_string());
            } else {
                run.push(c);
            }
        }
        if !run.is_empty() {
            out.push(run);
        }
    }
    out
}

/// Joins units back into text: no space beside an unspaced unit.
pub fn join(units: &[String]) -> String {
    let mut out = String::new();
    for (i, u) in units.iter().enumerate() {
        let tight = |s: &str| s.chars().next().is_some_and(unspaced);
        if i > 0 && !(tight(u) || tight(&units[i - 1])) {
            out.push(' ');
        }
        out.push_str(u);
    }
    out
}

/// Whether every unit of `query` is found in `text` (both folded), in any order. Unspaced units
/// match anywhere; spaced ones match whole words or word starts.
/// Runs for every field of every transaction on each keystroke, so it allocates nothing.
pub fn contains_all(text: &str, query: &[String]) -> bool {
    query.iter().all(|q| {
        if q.chars().next().is_some_and(unspaced) {
            text.contains(q.as_str())
        } else {
            text.split(' ').any(|w| w.starts_with(q.as_str())) || (q.chars().count() >= 3 && text.contains(q.as_str()))
        }
    })
}

/// Whether every unit starts a word of `text`, the first starting the text (a word prefix match).
pub fn prefix_of(text: &str, query: &[String]) -> bool {
    let Some(first) = query.first() else { return false };
    if !text.starts_with(first.as_str()) {
        return false;
    }
    query.iter().all(|q| {
        if q.chars().next().is_some_and(unspaced) {
            text.contains(q.as_str())
        } else {
            text.split(' ').any(|w| w.starts_with(q.as_str()))
        }
    })
}

/// The Arabic definite article removed from each word of the person's own text, then folded: for
/// fallback suggestions only. Only a plain `ال` is taken, so a word whose alef carries a hamza
/// (`ألوان`, `ألف`) keeps its letters, and so does a word with fewer than two letters after it.
pub fn without_article(text: &str) -> String {
    let words: Vec<&str> = text
        .split_whitespace()
        .map(|w| match w.strip_prefix("ال") {
            Some(rest) if rest.chars().filter(|c| c.is_alphabetic()).count() >= 2 => rest,
            _ => w,
        })
        .collect();
    discovery(&words.join(" "))
}

/// Optimal string alignment distance (Damerau–Levenshtein with adjacent transpositions), capped:
/// returns `limit + 1` as soon as the distance must exceed `limit`.
pub fn distance(a: &str, b: &str, limit: usize) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    if a.len().abs_diff(b.len()) > limit {
        return limit + 1;
    }
    let mut prev2 = vec![0usize; b.len() + 1];
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    let mut cur = vec![0usize; b.len() + 1];
    for i in 1..=a.len() {
        cur[0] = i;
        let mut best = cur[0];
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                cur[j] = cur[j].min(prev2[j - 2] + 1);
            }
            best = best.min(cur[j]);
        }
        if best > limit {
            return limit + 1;
        }
        std::mem::swap(&mut prev2, &mut prev);
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[b.len()]
}

/// How far a misspelling may be from a name to be suggested: none for short words, digits or
/// identifiers (plan section 4: typo suggestions only for longer names; never correct amounts or
/// identifiers).
pub fn typo_limit(word: &str) -> usize {
    let n = word.chars().count();
    if word.chars().any(|c| !c.is_alphabetic()) || word.chars().any(unspaced) {
        0
    } else if n >= 9 {
        2
    } else if n >= 5 {
        1
    } else {
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_article_is_removed_only_from_a_plain_al() {
        // Words that only look like they start with the article keep their letters.
        assert_eq!(without_article("ألوان"), "الوان");
        assert_eq!(without_article("ألف"), "الف");
        assert_eq!(without_article("البقالة"), discovery("بقالة"));
    }

    #[test]
    fn unspaced_scripts_split_into_units() {
        assert_eq!(units(&discovery("先月の食料品")), vec!["先", "月", "の", "食", "料", "品"]);
        assert_eq!(join(&units(&discovery("先月の食料品"))), "先月の食料品");
        assert_eq!(units(&discovery("Maple 先月")), vec!["maple", "先", "月"]);
        assert_eq!(join(&units("maple market")), "maple market");
    }

    #[test]
    fn typo_distance_is_capped_and_limited_to_longer_names() {
        assert_eq!(distance("mapel", "maple", 2), 1);
        assert_eq!(distance("groceries", "grocreies", 2), 1);
        assert_eq!(distance("abc", "xyz", 1), 2);
        assert_eq!(typo_limit("mapel"), 1);
        assert_eq!(typo_limit("map"), 0);
        assert_eq!(typo_limit("72.40"), 0);
        assert_eq!(typo_limit("u1234567"), 0);
    }
}
