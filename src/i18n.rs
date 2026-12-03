//! Arabic or English for messages the window and the helper show.
//! The command line stays English (the language is only switched on by the window/helper).

use std::sync::atomic::{AtomicBool, Ordering};

static ARABIC: AtomicBool = AtomicBool::new(false);

pub fn set_arabic(on: bool) {
    ARABIC.store(on, Ordering::Relaxed);
}

pub fn arabic() -> bool {
    ARABIC.load(Ordering::Relaxed)
}

/// Picks the English or Arabic text.
pub fn tr(en: impl Into<String>, ar: impl Into<String>) -> String {
    if arabic() { ar.into() } else { en.into() }
}

/// `tr!("Saved {g}", "انحفظ {g}")` — both sides are format strings.
#[macro_export]
macro_rules! tr {
    ($en:literal, $ar:literal $(, $arg:expr)* $(,)?) => {
        if $crate::i18n::arabic() { format!($ar $(, $arg)*) } else { format!($en $(, $arg)*) }
    };
}
