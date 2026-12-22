//! The Learn source (plan section 5, "App and Learn"): every lesson, glossary term, page tour,
//! form tour and practice task of a platform's Learn catalog (`guide::content::learn`), keyed by
//! kind and id, in the request's language. Built once per platform and language, without a
//! budget, and without switching the process language (`i18n::with_language` scopes it to the
//! building thread).
use super::contract::Platform;
use super::normalize;
use crate::guide::content;
use crate::i18n::{self, Language};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum LearnKind {
    Lesson,
    Term,
    Tour,
    Form,
    Task,
}
impl LearnKind {
    pub fn code(self) -> &'static str {
        match self {
            Self::Lesson => "lesson",
            Self::Term => "term",
            Self::Tour => "tour",
            Self::Form => "form",
            Self::Task => "task",
        }
    }
}

#[derive(Clone, Debug)]
pub struct LearnEntry {
    pub kind: LearnKind,
    pub id: &'static str,
    pub title: &'static str,
    pub folded_title: String,
    /// Summary, card text and question for a lesson; the definition for a term; stops for a
    /// tour; hint for a task. Never a quiz's answers or which one is right.
    pub folded_text: String,
    /// The lesson a term or task explains it in; a lesson's track.
    pub lesson: Option<&'static str>,
    /// One line to show under the title (a lesson's summary, a term's text).
    pub excerpt: &'static str,
}

pub struct LearnIndex {
    pub platform: Platform,
    pub language: Language,
    pub entries: Vec<LearnEntry>,
}

impl LearnIndex {
    pub fn get(&self, kind: LearnKind, id: &str) -> Option<&LearnEntry> {
        self.entries.iter().find(|e| e.kind == kind && e.id == id)
    }
}

fn build(platform: Platform, language: Language) -> LearnIndex {
    let learn = i18n::with_language(language, || content::learn(platform.learn()));
    let mut entries = vec![];
    let entry = |kind, id, title: &'static str, text: String, lesson, excerpt| LearnEntry {
        kind,
        id,
        title,
        folded_title: normalize::discovery(title),
        folded_text: normalize::discovery(&text),
        lesson,
        excerpt,
    };
    for track in &learn.tracks {
        for l in &track.lessons {
            let mut words = vec![l.summary.to_owned()];
            for c in &l.cards {
                words.push(c.title.to_owned());
                words.push(c.text.to_owned());
            }
            if let Some(q) = &l.question {
                words.push(q.text.to_owned());
            }
            entries.push(entry(LearnKind::Lesson, l.id, l.title, words.join(" "), Some(track.id), l.summary));
        }
    }
    for t in &learn.glossary {
        entries.push(entry(LearnKind::Term, t.id, t.term, t.text.to_owned(), t.lesson, t.text));
    }
    for t in &learn.tours {
        let stops: Vec<&str> = t.stops.iter().map(|s| s.text).collect();
        entries.push(entry(LearnKind::Tour, t.page, t.title, stops.join(" "), None, ""));
    }
    for t in &learn.forms {
        let stops: Vec<&str> = t.stops.iter().map(|s| s.text).collect();
        entries.push(entry(LearnKind::Form, t.page, t.title, stops.join(" "), None, ""));
    }
    for t in &learn.tasks {
        // The lesson whose Try it starts this task.
        let lesson = learn.tracks.iter().flat_map(|tr| &tr.lessons).find(|l| l.task == Some(t.id)).map(|l| l.id);
        entries.push(entry(LearnKind::Task, t.id, t.title, t.hint.to_owned(), lesson, t.hint));
    }
    LearnIndex { platform, language, entries }
}

/// The Learn index of a platform in a language, built once and shared.
pub fn index(platform: Platform, language: Language) -> Arc<LearnIndex> {
    static CACHE: OnceLock<Mutex<HashMap<(Platform, &'static str), Arc<LearnIndex>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(found) = cache.lock().unwrap_or_else(|e| e.into_inner()).get(&(platform, language.code())) {
        return found.clone();
    }
    let built = Arc::new(build(platform, language));
    cache.lock().unwrap_or_else(|e| e.into_inner()).entry((platform, language.code())).or_insert(built).clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_platform_lists_lessons_terms_tours_and_tasks_by_kind_and_id() {
        for platform in Platform::ALL {
            let l = index(platform, Language::English);
            assert!(l.get(LearnKind::Lesson, "unassigned").is_some());
            assert!(l.get(LearnKind::Term, "unassigned").is_some(), "a term and a lesson may share an id");
            assert!(l.get(LearnKind::Tour, "reports").is_some());
            assert!(l.get(LearnKind::Form, "transaction").is_some());
            assert!(l.get(LearnKind::Task, "cardPay").is_some());
            // Bank texts are Android's alone.
            assert_eq!(l.get(LearnKind::Lesson, "texts").is_some(), platform == Platform::Android);
        }
    }

    #[test]
    fn a_language_is_built_without_changing_the_process_language() {
        let before = i18n::language();
        let arabic = index(Platform::Ios, Language::Arabic);
        let english = index(Platform::Ios, Language::English);
        assert_eq!(i18n::language(), before);
        let a = arabic.get(LearnKind::Lesson, "unassigned").unwrap().title;
        let e = english.get(LearnKind::Lesson, "unassigned").unwrap().title;
        assert_ne!(a, e, "the Arabic catalog has its own lesson titles");
        // Quiz answers never enter the searchable text.
        let lesson = content::learn(content::Platform::Iphone).tracks.into_iter().flat_map(|t| t.lessons).find(|l| l.question.is_some()).unwrap();
        let q = lesson.question.unwrap();
        let entry = english.get(LearnKind::Lesson, lesson.id).unwrap();
        let why = normalize::discovery(q.why);
        assert!(!entry.folded_text.contains(&why));
    }
}
