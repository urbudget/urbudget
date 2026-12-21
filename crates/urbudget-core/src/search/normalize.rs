//! How search compares text and reads amounts (plan section 4, "How matching works").
//!
//! [`fold`] is the one folding every client's search uses, in all 14 languages: case (Unicode
//! lowercase, Turkish dotted and dotless i alike), accents and other marks on Latin, Greek and
//! Cyrillic letters, `ß` as `ss`, `ł` as `l`, full-width and other compatibility forms
//! (`Ｍａｒｔ`, `７２`), Arabic vowel marks and tatweel, alef with hamza or madda as alef, `ة` as
//! `ه`, `ى` as `ي`, and Arabic-Indic digits as 0–9. Marks that change a letter elsewhere are kept:
//! Japanese voicing (`が` stays apart from `か`), Hangul and Devanagari. No word is shortened: the
//! Arabic article stays, so `ألوان` and `ألف` keep their letters.
//!
//! Folding is for discovery only. Display keeps the stored text, and an exact payee
//! (`payee is`) compares the stored spelling. Global search folds names, intent phrases and Learn
//! text with [`discovery`]: this folding, with punctuation read as spaces.
//!
//! [`NumberFormat`] reads an amount in the budget's own format (`numberFormat` with the defaults
//! the apps use) into integer hundredths, after [`digits`] has made Arabic-Indic and full-width
//! digits, `٫`, `٬`, `．`, `，` and the Unicode minus plain.
use crate::domain::Budget;
use icu_normalizer::{ComposingNormalizerBorrowed, DecomposingNormalizerBorrowed};
use serde_json::Value;

/// Text as search compares it. See the module's notes.
pub fn fold(text: &str) -> String {
    // Most stored text is plain ASCII: lowercase is all it needs.
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    let decomposed = DecomposingNormalizerBorrowed::new_nfkd().normalize(text);
    let mut out = String::with_capacity(decomposed.len());
    for c in decomposed.chars() {
        if dropped(c) {
            continue;
        }
        match c {
            'ß' | 'ẞ' => out.push_str("ss"),
            'ı' | 'İ' | 'I' => out.push('i'),
            'ł' | 'Ł' => out.push('l'),
            'ٱ' | 'ٲ' | 'ٳ' | 'ٵ' => out.push('ا'),
            'ة' => out.push('ه'),
            'ى' | 'ی' => out.push('ي'),
            'ک' => out.push('ك'),
            '\u{0660}'..='\u{0669}' => out.push(char::from(b'0' + (c as u32 - 0x0660) as u8)),
            '\u{06F0}'..='\u{06F9}' => out.push(char::from(b'0' + (c as u32 - 0x06F0) as u8)),
            _ if c.is_uppercase() => out.extend(c.to_lowercase()),
            _ => out.push(c),
        }
    }
    // Put back together what the decomposition took apart and was kept (が, 한).
    match ComposingNormalizerBorrowed::new_nfc().normalize(&out) {
        std::borrow::Cow::Borrowed(_) => out,
        std::borrow::Cow::Owned(composed) => composed,
    }
}

/// Marks a search ignores: combining accents on Latin, Greek and Cyrillic letters, Arabic vowel
/// marks (harakat, shadda, sukun, superscript alef, Quranic marks) and tatweel. Kana voicing
/// marks, Hangul jamo and Indic vowel signs are letters' own parts and are kept.
fn dropped(c: char) -> bool {
    matches!(c,
        '\u{0300}'..='\u{036F}'
        | '\u{1AB0}'..='\u{1AFF}'
        | '\u{1DC0}'..='\u{1DFF}'
        | '\u{20D0}'..='\u{20FF}'
        | '\u{FE20}'..='\u{FE2F}'
        | '\u{0610}'..='\u{061A}'
        | '\u{064B}'..='\u{065F}'
        | '\u{0670}'
        | '\u{06D6}'..='\u{06DC}'
        | '\u{06DF}'..='\u{06E4}'
        | '\u{06E7}'..='\u{06E8}'
        | '\u{06EA}'..='\u{06ED}'
        | '\u{0640}'
        | '\u{200C}' | '\u{200D}' | '\u{200E}' | '\u{200F}' | '\u{2066}'..='\u{2069}' | '\u{202A}'..='\u{202E}'
    )
}

/// The words of folded text: runs between white space.
pub fn words(folded: &str) -> impl Iterator<Item = &str> {
    folded.split_whitespace()
}

/// [`fold`] for discovery: what global search compares names, intent phrases and Learn text with.
/// The same folding as transactions, after [`digits`] (in the default format: `٫` as `.`, `٬` as
/// `,`, the Unicode minus as `-`), with punctuation and runs of spaces as one space. Digits keep
/// `.` `,` `/` `:` between them and a leading `-`, so amounts and dates stay whole; an apostrophe
/// inside a word is dropped ("what's" is "whats").
pub fn discovery(text: &str) -> String {
    tidy(&fold(&digits(text, &NumberFormat::default())))
}

/// Separators as single spaces (see [`discovery`]).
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

/// Digits and separators made plain for reading an amount: Arabic-Indic, Extended Arabic-Indic and
/// full-width digits as 0–9; `٫` as the budget's decimal separator and `٬` as its group separator;
/// full-width `．` and `，` as `.` and `,`; the Unicode minus, full-width minus and plus as `-` and
/// `+`; no-break and thin spaces as spaces; bidi controls dropped.
pub fn digits(text: &str, format: &NumberFormat) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\u{0660}'..='\u{0669}' => out.push(char::from(b'0' + (c as u32 - 0x0660) as u8)),
            '\u{06F0}'..='\u{06F9}' => out.push(char::from(b'0' + (c as u32 - 0x06F0) as u8)),
            '\u{FF10}'..='\u{FF19}' => out.push(char::from(b'0' + (c as u32 - 0xFF10) as u8)),
            '\u{066B}' => out.push(format.decimal),
            '\u{066C}' => if let Some(g) = format.group { out.push(g) },
            '\u{FF0E}' => out.push('.'),
            '\u{FF0C}' => out.push(','),
            '\u{2212}' | '\u{FF0D}' | '\u{2012}' | '\u{2013}' => out.push('-'),
            '\u{FF0B}' => out.push('+'),
            '\u{00A0}' | '\u{202F}' | '\u{2009}' | '\u{3000}' => out.push(' '),
            '\u{200E}' | '\u{200F}' | '\u{2066}'..='\u{2069}' | '\u{202A}'..='\u{202E}' => {}
            _ => out.push(c),
        }
    }
    out
}

/// Currencies the apps show without decimals (`investment_stats::NO_DECIMALS`, desktop
/// `usesWholeUnits`). Amounts are still kept in hundredths.
const WHOLE_UNITS: &[&str] = &["BIF", "CLP", "DJF", "GNF", "ISK", "JPY", "KMF", "KRW", "PYG", "RWF", "UGX", "VND", "VUV", "XAF", "XOF", "XPF"];

/// The budget's number format, as the apps read typed amounts (desktop `evaluateAmount`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NumberFormat {
    pub decimal: char,
    /// None when the budget groups no digits.
    pub group: Option<char>,
    /// Shown without decimals (VND, JPY…).
    pub whole_units: bool,
}
impl Default for NumberFormat {
    fn default() -> Self {
        Self { decimal: '.', group: Some(','), whole_units: false }
    }
}
impl NumberFormat {
    /// The budget's `numberFormat` (`{"decimal": "." | ",", "group": "," | "." | " " | "'" | ""}`),
    /// with the apps' defaults for what it leaves out.
    pub fn of(b: &Budget) -> Self {
        let saved = b.extra.get("numberFormat");
        let text = |key: &str| saved.and_then(|f| f.get(key)).and_then(Value::as_str);
        let decimal = match text("decimal") { Some(",") => ',', _ => '.' };
        let group = match text("group") {
            Some("") => None,
            Some(g) => g.chars().next().filter(|g| *g != decimal).or(if decimal == ',' { Some('.') } else { Some(',') }),
            None => Some(if decimal == ',' { '.' } else { ',' }),
        };
        Self { decimal, group, whole_units: WHOLE_UNITS.contains(&b.currency.as_str()) }
    }

    /// A typed amount as hundredths, sign kept: `72.40`, `1,234.50`, `-20`, `٧٢٫٤٠`, `７２．４０`,
    /// and in a dot-grouped budget `25.000` as 25,000 whole units. None for anything else: a
    /// group of other than three digits, more than two decimals, letters, or an empty number.
    pub fn parse(&self, text: &str) -> Option<i64> {
        let plain = digits(text, self);
        let s = plain.trim();
        let (negative, s) = match s.strip_prefix('-') {
            Some(rest) => (true, rest.trim_start()),
            None => (false, s.strip_prefix('+').map(str::trim_start).unwrap_or(s)),
        };
        if s.is_empty() || !s.chars().any(|c| c.is_ascii_digit()) {
            return None;
        }
        let mut parts = s.split(self.decimal);
        let integer = parts.next()?;
        let fraction = parts.next().unwrap_or("");
        if parts.next().is_some() || fraction.len() > 2 || !fraction.chars().all(|c| c.is_ascii_digit()) {
            return None;
        }
        let groups: Vec<&str> = match self.group {
            Some(g) => integer.split(g).collect(),
            None => vec![integer],
        };
        if groups.len() > 1 && (!(1..=3).contains(&groups[0].len()) || groups[1..].iter().any(|g| g.len() != 3)) {
            return None;
        }
        let whole: String = groups.concat();
        if !whole.chars().all(|c| c.is_ascii_digit()) || (whole.is_empty() && fraction.is_empty()) {
            return None;
        }
        let units: i64 = if whole.is_empty() { 0 } else { whole.parse().ok()? };
        let cents = units.checked_mul(100)?.checked_add(format!("{fraction:0<2}").parse::<i64>().ok()?)?;
        if cents > 1_000_000_000_000 {
            return None;
        }
        Some(if negative { -cents } else { cents })
    }

    /// A magnitude as plain digits with the budget's decimal separator and no grouping, as a
    /// search's text holds amounts: `72.40`, `72,40`, and `25000` for whole units.
    pub fn plain(&self, cents: i64) -> String {
        let cents = cents.unsigned_abs();
        let (units, fraction) = (cents / 100, cents % 100);
        if self.whole_units && fraction == 0 {
            units.to_string()
        } else {
            format!("{units}{}{fraction:02}", self.decimal)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folding_covers_case_accents_and_scripts() {
        assert_eq!(fold("Café Crème"), "cafe creme");
        assert_eq!(fold("CAFÉ"), "cafe");
        assert_eq!(fold("بَقَّالَة"), fold("بقالة"));
        assert_eq!(fold("بـقـالـة"), fold("بقالة"), "tatweel");
        assert_eq!(fold("أحمد"), fold("احمد"));
        assert_eq!(fold("إسلام"), fold("اسلام"));
        assert_eq!(fold("آمال"), fold("امال"));
        assert_eq!(fold("مكتبة"), fold("مكتبه"));
        assert_eq!(fold("مستشفى"), fold("مستشفي"));
        // No article is removed: ألوان and ألف keep every letter.
        assert_eq!(fold("ألوان"), "الوان");
        assert_eq!(fold("ألف"), "الف");
        assert_eq!(fold("Straße"), "strasse");
        assert_eq!(fold("STRASSE"), "strasse");
        assert_eq!(fold("İstanbul"), "istanbul");
        assert_eq!(fold("ISTANBUL"), "istanbul");
        assert_eq!(fold("Işık"), "isik");
        assert_eq!(fold("Łódź"), "lodz");
        assert_eq!(fold("Ёлка"), "елка");
        assert_eq!(fold("Ｆｕｌｌ Ｍａｒｔ"), "full mart");
        assert_eq!(fold("７２．４０"), "72.40");
        assert_eq!(fold("٧٢"), "72");
        // Marks that make another letter are kept.
        assert_ne!(fold("が"), fold("か"));
        assert_eq!(fold("が"), "が");
        assert_eq!(fold("한국"), "한국");
        assert_eq!(fold("超市"), "超市");
        assert_eq!(fold("नमस्ते"), "नमस्ते");
    }

    /// Global search's names, phrases and Learn text fold as transactions do, with punctuation
    /// as spaces (these were the cases of the engine's earlier stand-in, `search::text::fold`).
    #[test]
    fn discovery_folds_as_transactions_do_with_separators_as_spaces() {
        // Arabic vowel marks and tatweel, alef variants, ة/ه and ى/ي.
        assert_eq!(discovery("بَقَّالَة"), discovery("بقالة"));
        assert_eq!(discovery("بقالـــة"), discovery("بقاله"));
        assert_eq!(discovery("أحمد"), discovery("احمد"));
        assert_eq!(discovery("إيجار"), discovery("ايجار"));
        assert_eq!(discovery("مستشفى"), discovery("مستشفي"));
        // Words that only look like they start with the article keep their letters.
        assert_eq!(discovery("ألوان"), "الوان");
        assert_eq!(discovery("ألف"), "الف");
        // German ß, Turkish i, Latin accents, full width.
        assert_eq!(discovery("Straße"), "strasse");
        assert_eq!(discovery("İstanbul"), "istanbul");
        assert_eq!(discovery("ıspanak"), "ispanak");
        assert_eq!(discovery("Café"), "cafe");
        assert_eq!(discovery("Cafe\u{301}"), "cafe");
        assert_eq!(discovery("ＭＡＰＬＥ"), "maple");
        // Digits and separators, with amounts kept whole.
        assert_eq!(discovery("٧٢٫٤٠"), "72.40");
        assert_eq!(discovery("７２．４０"), "72.40");
        assert_eq!(discovery("−72.40"), "-72.40");
        assert_eq!(discovery("03/04"), "03/04");
        assert_eq!(discovery("Market: West"), "market west");
        assert_eq!(discovery("Bus, Rail"), "bus rail");
        assert_eq!(discovery("How much did I spend?"), "how much did i spend");
        assert_eq!(discovery("what's left"), "whats left");
        assert_eq!(discovery("  Food &  Drinks "), "food drinks");
        // The same letters as the register's folding: a name found in one is found in the other.
        for name in ["Maple Market", "Café Crème", "بَقَّالَة", "İstanbul Şube", "Łódź", "Ёлка", "Ｆｕｌｌ Ｍａｒｔ", "が", "한국"] {
            assert_eq!(discovery(name), fold(name).split_whitespace().collect::<Vec<_>>().join(" "), "{name}");
        }
    }

    #[test]
    fn amounts_read_in_the_budgets_format() {
        let dot = NumberFormat::default();
        assert_eq!(dot.parse("72.40"), Some(7240));
        assert_eq!(dot.parse("72.4"), Some(7240));
        assert_eq!(dot.parse("1,234.50"), Some(123_450));
        assert_eq!(dot.parse("-20"), Some(-2000));
        assert_eq!(dot.parse("\u{2212}20"), Some(-2000));
        assert_eq!(dot.parse("٧٢٫٤٠"), Some(7240));
        assert_eq!(dot.parse("７２．４０"), Some(7240));
        assert_eq!(dot.parse("١٬٢٣٤٫٥٠"), Some(123_450));
        assert_eq!(dot.parse("72.405"), None);
        assert_eq!(dot.parse("12,34"), None);
        assert_eq!(dot.parse("apples"), None);
        assert_eq!(dot.parse("."), None);
        let comma = NumberFormat { decimal: ',', group: Some('.'), whole_units: false };
        assert_eq!(comma.parse("72,40"), Some(7240));
        assert_eq!(comma.parse("٧٢٫٤٠"), Some(7240));
        let vnd = NumberFormat { decimal: ',', group: Some('.'), whole_units: true };
        assert_eq!(vnd.parse("25.000"), Some(2_500_000));
        assert_eq!(vnd.plain(2_500_000), "25000");
        assert_eq!(dot.plain(-7240), "72.40");
        assert_eq!(comma.plain(7240), "72,40");
    }

    #[test]
    fn the_budgets_saved_format_is_read_with_defaults() {
        let mut b = Budget { currency: "VND".into(), ..Budget::default() };
        assert_eq!(NumberFormat::of(&b), NumberFormat { decimal: '.', group: Some(','), whole_units: true });
        b.extra.insert("numberFormat".into(), serde_json::json!({"decimal": ",", "group": ".", "symbol": "after"}));
        assert_eq!(NumberFormat::of(&b), NumberFormat { decimal: ',', group: Some('.'), whole_units: true });
        b.extra.insert("numberFormat".into(), serde_json::json!({"decimal": ".", "group": ""}));
        assert_eq!(NumberFormat::of(&b).group, None);
    }
}
