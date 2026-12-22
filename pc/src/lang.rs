//! Norwegian and English. Both texts stand side by side where they are used.

use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use windows::Win32::Globalization::GetUserDefaultUILanguage;

#[derive(Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Language {
    Norwegian,
    English,
}

/// Until the user chooses: the language of Windows.
impl Default for Language {
    fn default() -> Self {
        let primary = unsafe { GetUserDefaultUILanguage() } & 0x3ff;
        if primary == 0x14 { Self::Norwegian } else { Self::English }
    }
}

static ENGLISH: AtomicBool = AtomicBool::new(false);

pub fn set(language: Language) {
    ENGLISH.store(language == Language::English, Ordering::Relaxed);
}

pub fn english() -> bool {
    ENGLISH.load(Ordering::Relaxed)
}

pub fn tr(norwegian: &'static str, english: &'static str) -> &'static str {
    if self::english() { english } else { norwegian }
}

/// Like `tr`, with values as in `format!`.
macro_rules! trf {
    ($no:literal, $en:literal $(, $arg:expr)* $(,)?) => {
        if $crate::lang::english() { format!($en $(, $arg)*) } else { format!($no $(, $arg)*) }
    };
}
pub(crate) use trf;
