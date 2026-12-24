//! Session UI messages. Japanese is the source language and message fallback.
use std::{collections::HashMap, sync::OnceLock};

pub const CATALOG: &str = include_str!("messages.en.tsv");

fn english(locale: &str) -> bool {
    matches!(
        locale.split(['_', '-', '.', '@']).next(),
        Some("en" | "C" | "POSIX")
    )
}

pub fn language() -> &'static str {
    static LANGUAGE: OnceLock<&str> = OnceLock::new();
    LANGUAGE.get_or_init(|| {
        let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
            .into_iter()
            .filter_map(|key| std::env::var(key).ok())
            .find(|value| !value.is_empty());
        if locale.as_deref().is_some_and(english) {
            "en"
        } else {
            "ja"
        }
    })
}

fn translate<'a>(message: &'a str, language: &str) -> &'a str {
    static ENGLISH: OnceLock<HashMap<&str, &str>> = OnceLock::new();
    if language != "en" {
        return message;
    }
    ENGLISH
        .get_or_init(|| {
            CATALOG
                .lines()
                .filter_map(|line| line.split_once('\t'))
                .collect()
        })
        .get(message)
        .copied()
        .unwrap_or(message)
}

pub fn settings_catalog() -> &'static str {
    if language() == "en" {
        CATALOG
    } else {
        ""
    }
}

pub fn tr(message: &str) -> &str {
    translate(message, language())
}

#[test]
fn locale_selection_and_fallback() {
    assert!(english("en_GB.UTF-8") && english("en-US") && english("C.UTF-8"));
    assert!(!english("ja_JP.UTF-8") && !english("de_DE"));
    assert_eq!(translate("画面をロック", "en"), "Lock Screen");
    assert_eq!(translate("画面をロック", "ja"), "画面をロック");
    assert_eq!(translate("未翻訳", "en"), "未翻訳");
    let mut keys = std::collections::HashSet::new();
    for line in CATALOG.lines() {
        let (source, translated) = line.split_once('\t').unwrap();
        assert!(!source.is_empty() && !translated.is_empty());
        assert!(keys.insert(source), "Duplicate translation: {source}");
    }
}
