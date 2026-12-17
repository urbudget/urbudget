//! Discovery folding for intent phrases, names and Learn text (plan section 4, localization
//! bullet). Thin adapter: the matcher agent owns `search::normalize`, the canonical folding for
//! transaction text and amounts; when it merges, [`fold`] delegates to it and the script cases
//! below become its tests' concern. Identities are never merged by folding: a folded form only
//! finds candidates, and exact spellings decide (Payee is, duplicate paths).
//!
//! What folds: case (with Turkish dotted and dotless i to i), Latin accents, German ß to ss,
//! Arabic vowel marks, tatweel and alef variants, ة to ه and ى to ي, full-width forms, Arabic-Indic
//! digits and separators, and Unicode minus. Words such as `ألوان` and `ألف` keep their letters:
//! only marks and variant forms fold, and the definite article is removed only for fallback
//! suggestions ([`without_article`]).

/// Folds `text` for discovery: lowercase, accents and marks removed, variants unified, runs of
/// spaces and punctuation collapsed to one space (digits keep `.` `,` `-` between them).
pub fn fold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        push_folded(c, &mut out);
    }
    tidy(&out)
}

fn push_folded(c: char, out: &mut String) {
    let c = match c {
        // Full-width ASCII and the ideographic space.
        '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
        '\u{3000}' => ' ',
        // Arabic-Indic and Eastern Arabic-Indic digits, the Arabic decimal and group separators.
        '\u{0660}'..='\u{0669}' => char::from_u32('0' as u32 + (c as u32 - 0x0660)).unwrap_or(c),
        '\u{06F0}'..='\u{06F9}' => char::from_u32('0' as u32 + (c as u32 - 0x06F0)).unwrap_or(c),
        '\u{066B}' => '.',
        '\u{066C}' => ',',
        '\u{2212}' | '\u{2012}' | '\u{2013}' => '-',
        _ => c,
    };
    match c {
        // Arabic vowel marks, shadda, sukun, superscript alef, Quranic marks and tatweel.
        '\u{064B}'..='\u{065F}' | '\u{0670}' | '\u{06D6}'..='\u{06ED}' | '\u{0640}' => {}
        // Alef with hamza or madda, and alef wasla, read as alef.
        'أ' | 'إ' | 'آ' | 'ٱ' => out.push('ا'),
        'ة' => out.push('ه'),
        'ى' => out.push('ي'),
        // Turkish dotted capital I and dotless i, and the combining dot above.
        'İ' | 'ı' | 'I' => out.push('i'),
        '\u{0307}' => {}
        'ß' | 'ẞ' => out.push_str("ss"),
        // Combining diacritics of decomposed Latin text.
        '\u{0300}'..='\u{036F}' => {}
        _ => {
            if let Some(base) = latin_base(c) {
                out.push(base);
            } else {
                for lower in c.to_lowercase() {
                    out.push(lower);
                }
            }
        }
    }
}

/// The base letter of a precomposed Latin letter with a diacritic, lowercase.
fn latin_base(c: char) -> Option<char> {
    const TABLE: &[(&str, char)] = &[
        ("àáâãäåāăąǎȁȃȧạảấầẩẫậắằẳẵặÀÁÂÃÄÅĀĂĄǍ", 'a'),
        ("çćĉċčÇĆĈĊČ", 'c'),
        ("ďđĎĐ", 'd'),
        ("èéêëēĕėęěȅȇẹẻẽếềểễệÈÉÊËĒĔĖĘĚ", 'e'),
        ("ĝğġģǧĜĞĠĢ", 'g'),
        ("ĥħĤĦ", 'h'),
        ("ìíîïĩīĭįǐȉȋịỉÌÍÎÏĨĪĬĮ", 'i'),
        ("ĵĴ", 'j'),
        ("ķĶ", 'k'),
        ("ĺļľŀłĹĻĽĿŁ", 'l'),
        ("ñńņňŉÑŃŅŇ", 'n'),
        ("òóôõöøōŏőǒȍȏọỏốồổỗộớờởỡợơÒÓÔÕÖØŌŎŐƠ", 'o'),
        ("ŕŗřŔŖŘ", 'r'),
        ("śŝşšșŚŜŞŠȘ", 's'),
        ("ţťŧțŢŤŦȚ", 't'),
        ("ùúûüũūŭůűųǔưụủứừửữựÙÚÛÜŨŪŬŮŰŲƯ", 'u'),
        ("ŵŴ", 'w'),
        ("ýÿŷỳỵỷỹÝŸŶ", 'y'),
        ("źżžŹŻŽ", 'z'),
    ];
    if c.is_ascii() {
        return None;
    }
    TABLE.iter().find(|(set, _)| set.contains(c)).map(|(_, base)| *base)
}

/// Collapses separators: letters and digits stay, `.` `,` `-` `/` stay between digits (amounts and
/// dates), everything else becomes a single space.
fn tidy(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut space = false;
    for (i, &c) in chars.iter().enumerate() {
        let keep = c.is_alphanumeric()
            || (matches!(c, '.' | ',' | '/' | ':') && i > 0 && chars[i - 1].is_ascii_digit() && chars.get(i + 1).is_some_and(|n| n.is_ascii_digit()))
            || (c == '-' && chars.get(i + 1).is_some_and(|n| n.is_ascii_digit()) && (i == 0 || !chars[i - 1].is_alphanumeric()))
            || (c == '\'' && i > 0 && chars[i - 1].is_alphabetic() && chars.get(i + 1).is_some_and(|n| n.is_alphabetic()));
        if keep {
            if space && !out.is_empty() {
                out.push(' ');
            }
            space = false;
            if c != '\'' {
                out.push(c);
            }
        } else {
            space = true;
        }
    }
    out
}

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
pub fn contains_all(text: &str, query: &[String]) -> bool {
    let words: Vec<&str> = text.split(' ').collect();
    query.iter().all(|q| {
        if q.chars().next().is_some_and(unspaced) {
            text.contains(q.as_str())
        } else {
            words.iter().any(|w| w.starts_with(q.as_str())) || (q.chars().count() >= 3 && text.contains(q.as_str()))
        }
    })
}

/// Whether every unit starts a word of `text`, the first starting the text (a word prefix match).
pub fn prefix_of(text: &str, query: &[String]) -> bool {
    let Some(first) = query.first() else { return false };
    if !text.starts_with(first.as_str()) {
        return false;
    }
    let words: Vec<&str> = text.split(' ').collect();
    query.iter().all(|q| {
        if q.chars().next().is_some_and(unspaced) {
            text.contains(q.as_str())
        } else {
            words.iter().any(|w| w.starts_with(q.as_str()))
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
    fold(&words.join(" "))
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
    fn scripts_fold_for_discovery() {
        // Arabic vowel marks and tatweel, alef variants, ة/ه and ى/ي.
        assert_eq!(fold("بَقَّالَة"), fold("بقالة"));
        assert_eq!(fold("بقالـــة"), fold("بقاله"));
        assert_eq!(fold("أحمد"), fold("احمد"));
        assert_eq!(fold("إيجار"), fold("ايجار"));
        assert_eq!(fold("مستشفى"), fold("مستشفي"));
        // Words that only look like they start with the article keep their letters.
        assert_eq!(fold("ألوان"), "الوان");
        assert_eq!(without_article("ألوان"), "الوان");
        assert_eq!(without_article("ألف"), "الف");
        assert_eq!(without_article("البقالة"), fold("بقالة"));
        // German ß, Turkish i, Latin accents, full width.
        assert_eq!(fold("Straße"), "strasse");
        assert_eq!(fold("İstanbul"), "istanbul");
        assert_eq!(fold("ıspanak"), "ispanak");
        assert_eq!(fold("Café"), "cafe");
        assert_eq!(fold("Cafe\u{301}"), "cafe");
        assert_eq!(fold("ＭＡＰＬＥ"), "maple");
        // Digits and separators, with amounts kept whole.
        assert_eq!(fold("٧٢٫٤٠"), "72.40");
        assert_eq!(fold("７２．４０"), "72.40");
        assert_eq!(fold("−72.40"), "-72.40");
        assert_eq!(fold("Market: West"), "market west");
        assert_eq!(fold("Bus, Rail"), "bus rail");
        assert_eq!(fold("How much did I spend?"), "how much did i spend");
        assert_eq!(fold("what's left"), "whats left");
    }

    #[test]
    fn unspaced_scripts_split_into_units() {
        assert_eq!(units(&fold("先月の食料品")), vec!["先", "月", "の", "食", "料", "品"]);
        assert_eq!(join(&units(&fold("先月の食料品"))), "先月の食料品");
        assert_eq!(units(&fold("Maple 先月")), vec!["maple", "先", "月"]);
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
