//! The language of the messages people see: errors, sync and import status, notices.
//!
//! English is the source. Every message is written in English in the code, and each language module
//! maps that exact English text to its translation. The language is process-wide: each app calls
//! `set_language` with the resolved language code at startup and whenever it changes.
//!
//! Plural forms in `{count|...}` (`#` stands for the number):
//! - 1 form: Japanese, Korean, Simplified Chinese, Traditional Chinese (`{count|#件}`)
//! - 2 forms: English, Spanish, German, Italian, Turkish (1 -> one, else other);
//!            French, Brazilian Portuguese (0 or 1 -> one, else other)
//! - 4 forms: Polish, Russian (`{count|one|few|many|other}`)
//! - 6 forms: Arabic (`{count|zero|one|two|few|many|other}`)
mod arabic;
mod chinese_hans;
mod chinese_hant;
mod french;
mod german;
mod italian;
mod japanese;
mod korean;
mod polish;
mod portuguese_br;
mod russian;
mod spanish;
mod turkish;
#[cfg(test)]
mod tests;

use std::collections::HashMap;
use std::fmt::Display;
use std::sync::atomic::{AtomicU8, Ordering};
use std::sync::OnceLock;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Language {
    English = 0,
    Arabic = 1,
    Spanish = 2,
    German = 3,
    French = 4,
    PortugueseBr = 5,
    Japanese = 6,
    Korean = 7,
    Italian = 8,
    Turkish = 9,
    Polish = 10,
    Russian = 11,
    ChineseHant = 12,
    ChineseHans = 13,
}

impl Language {
    pub const ALL_TRANSLATED: [Language; 13] = [
        Language::Arabic,
        Language::Spanish,
        Language::German,
        Language::French,
        Language::PortugueseBr,
        Language::Japanese,
        Language::Korean,
        Language::Italian,
        Language::Turkish,
        Language::Polish,
        Language::Russian,
        Language::ChineseHant,
        Language::ChineseHans,
    ];

    pub fn code(self) -> &'static str {
        match self {
            Language::English => "en",
            Language::Arabic => "ar",
            Language::Spanish => "es",
            Language::German => "de",
            Language::French => "fr",
            Language::PortugueseBr => "pt-BR",
            Language::Japanese => "ja",
            Language::Korean => "ko",
            Language::Italian => "it",
            Language::Turkish => "tr",
            Language::Polish => "pl",
            Language::Russian => "ru",
            Language::ChineseHant => "zh-Hant",
            Language::ChineseHans => "zh-Hans",
        }
    }

    pub fn from_code(code: &str) -> Self {
        let lower = code.trim().to_ascii_lowercase().replace('_', "-");
        let mut parts = lower.split('-');
        let primary = parts.next().unwrap_or("");
        match primary {
            "ar" => Language::Arabic,
            "es" => Language::Spanish,
            "de" => Language::German,
            "fr" => Language::French,
            "pt" => Language::PortugueseBr,
            "ja" => Language::Japanese,
            "ko" => Language::Korean,
            "it" => Language::Italian,
            "tr" => Language::Turkish,
            "pl" => Language::Polish,
            "ru" => Language::Russian,
            "zh" => {
                let mut hant = false;
                let mut hans = false;
                for p in parts {
                    match p {
                        "hans" => hans = true,
                        "hant" | "tw" | "hk" | "mo" => hant = true,
                        _ => {}
                    }
                }
                if hant && !hans {
                    Language::ChineseHant
                } else {
                    Language::ChineseHans
                }
            }
            _ => Language::English,
        }
    }

    fn from_u8(v: u8) -> Self {
        match v {
            1 => Language::Arabic,
            2 => Language::Spanish,
            3 => Language::German,
            4 => Language::French,
            5 => Language::PortugueseBr,
            6 => Language::Japanese,
            7 => Language::Korean,
            8 => Language::Italian,
            9 => Language::Turkish,
            10 => Language::Polish,
            11 => Language::Russian,
            12 => Language::ChineseHant,
            13 => Language::ChineseHans,
            _ => Language::English,
        }
    }
}

static LANGUAGE: AtomicU8 = AtomicU8::new(0);

/// Selects the engine's language; anything unsupported selects English.
pub fn set_language(code: &str) {
    LANGUAGE.store(Language::from_code(code) as u8, Ordering::Relaxed);
}

pub fn language() -> Language {
    SCOPED.with(|s| s.get()).unwrap_or_else(|| Language::from_u8(LANGUAGE.load(Ordering::Relaxed)))
}

thread_local! {
    static SCOPED: std::cell::Cell<Option<Language>> = const { std::cell::Cell::new(None) };
}

/// Runs `f` with `language` as this thread's language, leaving the process language and every
/// other thread alone (Search builds Learn and answers in the request's language this way).
pub fn with_language<T>(language: Language, f: impl FnOnce() -> T) -> T {
    struct Restore(Option<Language>);
    impl Drop for Restore {
        fn drop(&mut self) {
            SCOPED.with(|s| s.set(self.0));
        }
    }
    let _restore = Restore(SCOPED.with(|s| s.replace(Some(language))));
    f()
}

fn table_for(lang: Language) -> Option<&'static HashMap<&'static str, &'static str>> {
    fn build(messages: &'static [(&'static str, &'static str)], server: &'static [(&'static str, &'static str)]) -> HashMap<&'static str, &'static str> {
        messages.iter().chain(server).copied().collect()
    }
    match lang {
        Language::English => None,
        Language::Arabic => { static T: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new(); Some(T.get_or_init(|| build(arabic::MESSAGES, arabic::SERVER))) }
        Language::Spanish => { static T: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new(); Some(T.get_or_init(|| build(spanish::MESSAGES, spanish::SERVER))) }
        Language::German => { static T: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new(); Some(T.get_or_init(|| build(german::MESSAGES, german::SERVER))) }
        Language::French => { static T: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new(); Some(T.get_or_init(|| build(french::MESSAGES, french::SERVER))) }
        Language::PortugueseBr => { static T: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new(); Some(T.get_or_init(|| build(portuguese_br::MESSAGES, portuguese_br::SERVER))) }
        Language::Japanese => { static T: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new(); Some(T.get_or_init(|| build(japanese::MESSAGES, japanese::SERVER))) }
        Language::Korean => { static T: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new(); Some(T.get_or_init(|| build(korean::MESSAGES, korean::SERVER))) }
        Language::Italian => { static T: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new(); Some(T.get_or_init(|| build(italian::MESSAGES, italian::SERVER))) }
        Language::Turkish => { static T: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new(); Some(T.get_or_init(|| build(turkish::MESSAGES, turkish::SERVER))) }
        Language::Polish => { static T: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new(); Some(T.get_or_init(|| build(polish::MESSAGES, polish::SERVER))) }
        Language::Russian => { static T: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new(); Some(T.get_or_init(|| build(russian::MESSAGES, russian::SERVER))) }
        Language::ChineseHant => { static T: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new(); Some(T.get_or_init(|| build(chinese_hant::MESSAGES, chinese_hant::SERVER))) }
        Language::ChineseHans => { static T: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new(); Some(T.get_or_init(|| build(chinese_hans::MESSAGES, chinese_hans::SERVER))) }
    }
}

/// Text that arrived in English from elsewhere, such as urbudget.app's error messages, in the
/// current language when the table has it (`SERVER`), and as it came otherwise.
pub fn translate(english: &str) -> String {
    translated(language(), english).unwrap_or(english).to_owned()
}

/// The translation of an English message in `lang`, if there is one.
pub fn translated(lang: Language, english: &str) -> Option<&'static str> {
    table_for(lang)?.get(english).copied()
}

/// Whether `text` is one of the messages here in the current language, its values filled in, and
/// not text from elsewhere (an internal error, a server's English).
pub fn is_message(text: &str) -> bool {
    let lang = language();
    // English has no table: it is what every other one is keyed by.
    table_for(if lang == Language::English { Language::Arabic } else { lang })
        .into_iter()
        .flatten()
        .any(|(english, translation)| fits(if lang == Language::English { english } else { translation }, text))
}

/// Whether `text` is `message` with something in place of each `{value}`. A message that is
/// nearly all values fits anything, so it counts for nothing.
fn fits(message: &str, text: &str) -> bool {
    if message == text {
        return true;
    }
    let mut parts = message.split('{').enumerate().map(|(n, part)| match (n, part.split_once('}')) {
        (0, _) | (_, None) => part,
        (_, Some((_, after))) => after,
    }).collect::<Vec<_>>();
    if parts.len() < 2 || parts.iter().flat_map(|part| part.chars()).filter(|c| c.is_alphabetic()).count() < 4 {
        return false;
    }
    let (first, last) = (parts.remove(0), parts.pop().unwrap_or_default());
    let Some(mut rest) = text.strip_prefix(first).and_then(|rest| rest.strip_suffix(last)) else { return false };
    parts.into_iter().all(|part| rest.find(part).map(|at| rest = &rest[at + part.len()..]).is_some())
}

/// The Arabic for an English message, if there is one.
pub fn arabic(english: &str) -> Option<&'static str> {
    translated(Language::Arabic, english)
}

/// A message without placeholders, in the current language.
pub fn tr(english: &'static str) -> &'static str {
    tr_in(language(), english)
}

/// A message without placeholders, in the given language.
pub fn tr_in(language: Language, english: &'static str) -> &'static str {
    match language {
        Language::English => english,
        lang => translated(lang, english).unwrap_or(english),
    }
}

/// A message with named `{placeholders}`, in the current language. Use `t!` rather than
/// calling this directly.
pub fn format(english: &'static str, args: &[(&str, &dyn Display)]) -> String {
    format_in(language(), english, args)
}

/// A message with named `{placeholders}`, in the given language.
pub fn format_in(language: Language, english: &'static str, args: &[(&str, &dyn Display)]) -> String {
    match language {
        Language::English => fill_in(Language::English, english, args),
        lang => match translated(lang, english) {
            Some(text) => fill_in(lang, text, args),
            None => fill_in(Language::English, english, args),
        },
    }
}

/// What separates the items of a list within a sentence.
pub fn list_separator() -> &'static str {
    match language() {
        Language::Arabic => "؛ ",
        Language::Japanese | Language::ChineseHans | Language::ChineseHant => "、",
        _ => "; ",
    }
}

/// A comma between items.
pub fn comma() -> &'static str {
    match language() {
        Language::Arabic => "، ",
        Language::Japanese | Language::ChineseHans | Language::ChineseHant => "、",
        _ => ", ",
    }
}

const ARABIC_MONTHS: [&str; 12] = ["يناير", "فبراير", "مارس", "أبريل", "مايو", "يونيو", "يوليو", "أغسطس", "سبتمبر", "أكتوبر", "نوفمبر", "ديسمبر"];
const SPANISH_MONTHS: [&str; 12] = ["enero", "febrero", "marzo", "abril", "mayo", "junio", "julio", "agosto", "septiembre", "octubre", "noviembre", "diciembre"];
const SPANISH_SHORT: [&str; 12] = ["ene", "feb", "mar", "abr", "may", "jun", "jul", "ago", "sept", "oct", "nov", "dic"];
const GERMAN_MONTHS: [&str; 12] = ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"];
const GERMAN_SHORT: [&str; 12] = ["Jan", "Feb", "Mär", "Apr", "Mai", "Jun", "Jul", "Aug", "Sep", "Okt", "Nov", "Dez"];
const FRENCH_MONTHS: [&str; 12] = ["janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août", "septembre", "octobre", "novembre", "décembre"];
const FRENCH_SHORT: [&str; 12] = ["janv.", "févr.", "mars", "avr.", "mai", "juin", "juil.", "août", "sept.", "oct.", "nov.", "déc."];
const PORTUGUESE_MONTHS: [&str; 12] = ["janeiro", "fevereiro", "março", "abril", "maio", "junho", "julho", "agosto", "setembro", "outubro", "novembro", "dezembro"];
const PORTUGUESE_SHORT: [&str; 12] = ["jan", "fev", "mar", "abr", "mai", "jun", "jul", "ago", "set", "out", "nov", "dez"];
const ITALIAN_MONTHS: [&str; 12] = ["gennaio", "febbraio", "marzo", "aprile", "maggio", "giugno", "luglio", "agosto", "settembre", "ottobre", "novembre", "dicembre"];
const ITALIAN_SHORT: [&str; 12] = ["gen", "feb", "mar", "apr", "mag", "giu", "lug", "ago", "set", "ott", "nov", "dic"];
const TURKISH_MONTHS: [&str; 12] = ["Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim", "Kasım", "Aralık"];
const TURKISH_SHORT: [&str; 12] = ["Oca", "Şub", "Mar", "Nis", "May", "Haz", "Tem", "Ağu", "Eyl", "Eki", "Kas", "Ara"];
const POLISH_MONTHS: [&str; 12] = ["styczeń", "luty", "marzec", "kwiecień", "maj", "czerwiec", "lipiec", "sierpień", "wrzesień", "październik", "listopad", "grudzień"];
const POLISH_SHORT: [&str; 12] = ["sty", "lut", "mar", "kwi", "maj", "cze", "lip", "sie", "wrz", "paź", "lis", "gru"];
const RUSSIAN_MONTHS: [&str; 12] = ["январь", "февраль", "март", "апрель", "май", "июнь", "июль", "август", "сентябрь", "октябрь", "ноябрь", "декабрь"];
const RUSSIAN_SHORT: [&str; 12] = ["янв", "фев", "мар", "апр", "май", "июн", "июл", "авг", "сен", "окт", "ноя", "дек"];

/// A month with its year in words: "October 2026", "أكتوبر 2026", "2026年10月"…
pub fn month_year(date: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    let m = date.month0() as usize;
    match language() {
        Language::English => date.format("%B %Y").to_string(),
        Language::Arabic => format!("{} {}", ARABIC_MONTHS[m], date.year()),
        Language::Spanish => format!("{} de {}", SPANISH_MONTHS[m], date.year()),
        Language::German => format!("{} {}", GERMAN_MONTHS[m], date.year()),
        Language::French => format!("{} {}", FRENCH_MONTHS[m], date.year()),
        Language::PortugueseBr => format!("{} de {}", PORTUGUESE_MONTHS[m], date.year()),
        Language::Japanese | Language::ChineseHans | Language::ChineseHant => format!("{}年{}月", date.year(), date.month()),
        Language::Korean => format!("{}년 {}월", date.year(), date.month()),
        Language::Italian => format!("{} {}", ITALIAN_MONTHS[m], date.year()),
        Language::Turkish => format!("{} {}", TURKISH_MONTHS[m], date.year()),
        Language::Polish => format!("{} {}", POLISH_MONTHS[m], date.year()),
        Language::Russian => format!("{} {}", RUSSIAN_MONTHS[m], date.year()),
    }
}

/// A month with its year, short.
pub fn short_month_year(date: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    let m = date.month0() as usize;
    match language() {
        Language::English => date.format("%b %Y").to_string(),
        Language::Arabic | Language::Japanese | Language::ChineseHans | Language::ChineseHant | Language::Korean => month_year(date),
        Language::Spanish => format!("{} {}", SPANISH_SHORT[m], date.year()),
        Language::German => format!("{} {}", GERMAN_SHORT[m], date.year()),
        Language::French => format!("{} {}", FRENCH_SHORT[m], date.year()),
        Language::PortugueseBr => format!("{} {}", PORTUGUESE_SHORT[m], date.year()),
        Language::Italian => format!("{} {}", ITALIAN_SHORT[m], date.year()),
        Language::Turkish => format!("{} {}", TURKISH_SHORT[m], date.year()),
        Language::Polish => format!("{} {}", POLISH_SHORT[m], date.year()),
        Language::Russian => format!("{} {}", RUSSIAN_SHORT[m], date.year()),
    }
}

/// A day with its month, short.
pub fn day_month(date: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    let m = date.month0() as usize;
    match language() {
        Language::English => date.format("%b %-d").to_string(),
        Language::Arabic => format!("{} {}", date.day(), ARABIC_MONTHS[m]),
        Language::Spanish => format!("{} {}", date.day(), SPANISH_SHORT[m]),
        Language::German => format!("{}. {}", date.day(), GERMAN_SHORT[m]),
        Language::French => format!("{} {}", date.day(), FRENCH_SHORT[m]),
        Language::PortugueseBr => format!("{} {}", date.day(), PORTUGUESE_SHORT[m]),
        Language::Japanese | Language::ChineseHans | Language::ChineseHant => format!("{}月{}日", date.month(), date.day()),
        Language::Korean => format!("{}월 {}일", date.month(), date.day()),
        Language::Italian => format!("{} {}", date.day(), ITALIAN_SHORT[m]),
        Language::Turkish => format!("{} {}", date.day(), TURKISH_SHORT[m]),
        Language::Polish => format!("{} {}", date.day(), POLISH_SHORT[m]),
        Language::Russian => format!("{} {}", date.day(), RUSSIAN_SHORT[m]),
    }
}

/// A full date, short.
pub fn day_month_year(date: chrono::NaiveDate) -> String {
    use chrono::Datelike;
    match language() {
        Language::English => date.format("%b %-d, %Y").to_string(),
        Language::Japanese | Language::ChineseHans | Language::ChineseHant => format!("{}年{}月{}日", date.year(), date.month(), date.day()),
        Language::Korean => format!("{}년 {}월 {}일", date.year(), date.month(), date.day()),
        _ => format!("{} {}", day_month(date), date.year()),
    }
}

const ISOLATE: char = '\u{2068}';
const POP_ISOLATE: char = '\u{2069}';

#[cfg(test)]
fn fill(text: &str, args: &[(&str, &dyn Display)], isolate: bool) -> String {
    let lang = if isolate { Language::Arabic } else { Language::English };
    fill_in(lang, text, args)
}

fn fill_in(lang: Language, text: &str, args: &[(&str, &dyn Display)]) -> String {
    let isolate = lang == Language::Arabic;
    let mut out = String::with_capacity(text.len() + 32);
    let mut rest = text;
    while let Some(i) = rest.find(['{', '}']) {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        if tail.starts_with("{{") || tail.starts_with("}}") {
            out.push_str(&tail[..1]);
            rest = &tail[2..];
            continue;
        }
        let end = match (tail.starts_with('{'), tail.find('}')) {
            (true, Some(end)) => end,
            _ => {
                out.push_str(&tail[..1]);
                rest = &tail[1..];
                continue;
            }
        };
        let inner = &tail[1..end];
        let (name, forms) = match inner.split_once('|') {
            Some((name, forms)) => (name, Some(forms)),
            None => (inner, None),
        };
        match args.iter().find(|(n, _)| *n == name) {
            Some((_, value)) => {
                let value = value.to_string();
                match forms {
                    Some(forms) => out.push_str(&plural(lang, &value, forms)),
                    None if isolate => {
                        out.push(ISOLATE);
                        out.push_str(&value);
                        out.push(POP_ISOLATE);
                    }
                    None => out.push_str(&value),
                }
            }
            None => {
                debug_assert!(false, "no value for {{{name}}} in {text:?}");
                out.push_str(&tail[..=end]);
            }
        }
        rest = &tail[end + 1..];
        if out.ends_with('.') && rest.starts_with('.') && !rest.starts_with("..") {
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

/// Arabic's plural categories (CLDR): 0, 1, 2, 3–10, 11–99, other.
fn arabic_plural(n: u64) -> usize {
    match (n, n % 100) {
        (0, _) => 0,
        (1, _) => 1,
        (2, _) => 2,
        (_, 3..=10) => 3,
        (_, 11..=99) => 4,
        _ => 5,
    }
}

/// Polish's plural categories (CLDR): one (1), few (2–4 except 12–14), many (0, 5+), other (decimals).
fn polish_plural(n: u64) -> usize {
    if n == 1 {
        0
    } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
        1
    } else {
        2
    }
}

/// Russian's plural categories (CLDR): one (*1 except *11), few (*2–*4 except *12–*14), many (0, *5–*9, *11–*14), other.
fn russian_plural(n: u64) -> usize {
    if n % 10 == 1 && n % 100 != 11 {
        0
    } else if (2..=4).contains(&(n % 10)) && !(12..=14).contains(&(n % 100)) {
        1
    } else {
        2
    }
}

fn plural(lang: Language, value: &str, forms: &str) -> String {
    let forms: Vec<&str> = forms.split('|').collect();
    let n = value.trim_start_matches('-').parse::<u64>().ok();
    let index = match (forms.len(), lang, n) {
        (1, _, _) => 0,
        (2, Language::French | Language::PortugueseBr, Some(0 | 1)) => 0,
        (2, Language::French | Language::PortugueseBr, _) => 1,
        (2, _, Some(1)) => 0,
        (2, _, _) => 1,
        (4, Language::Polish, Some(n)) => polish_plural(n),
        (4, Language::Russian, Some(n)) => russian_plural(n),
        (4, _, None) => 3,
        (_, _, Some(n)) => arabic_plural(n),
        (_, _, None) => forms.len().saturating_sub(1),
    };
    let form = forms.get(index).or(forms.last()).copied().unwrap_or("#");
    form.replace('#', value)
}

#[macro_export]
macro_rules! t {
    ($text:literal $(,)?) => {
        $crate::i18n::tr($text).to_owned()
    };
    ($text:literal, $($name:ident $(= $value:expr)?),+ $(,)?) => {
        $crate::i18n::format(
            $text,
            &[$((stringify!($name), &$crate::__t_value!($name $(, $value)?) as &dyn ::std::fmt::Display)),+],
        )
    };
}

#[doc(hidden)]
#[macro_export]
macro_rules! __t_value {
    ($name:ident) => {
        $name
    };
    ($name:ident, $value:expr) => {
        $value
    };
}
