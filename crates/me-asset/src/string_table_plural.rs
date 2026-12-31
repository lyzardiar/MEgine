//! CLDR cardinal plural categories and lookup rules for string table entries.

use rkyv::{Archive, Deserialize as RkyvDeserialize, Serialize as RkyvSerialize};
use serde::{Deserialize, Serialize};

/// CLDR cardinal plural category serialized as lowercase strings.
#[derive(
    Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash,
    Serialize, Deserialize, Archive, RkyvSerialize, RkyvDeserialize,
)]
#[serde(rename_all = "lowercase")]
#[rkyv(compare(PartialEq), derive(Debug, PartialEq, Eq, PartialOrd, Ord))]
pub enum PluralCategory {
    Zero,
    One,
    Two,
    Few,
    Many,
    Other,
}

impl PluralCategory {
    /// All CLDR cardinal categories in canonical order.
    pub const ALL: [Self; 6] = [
        Self::Zero,
        Self::One,
        Self::Two,
        Self::Few,
        Self::Many,
        Self::Other,
    ];

    /// Canonical lowercase category name matching serde representation.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Zero => "zero",
            Self::One => "one",
            Self::Two => "two",
            Self::Few => "few",
            Self::Many => "many",
            Self::Other => "other",
        }
    }

    /// Parse a lowercase or mixed-case CLDR category name.
    pub fn parse(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "zero" => Some(Self::Zero),
            "one" => Some(Self::One),
            "two" => Some(Self::Two),
            "few" => Some(Self::Few),
            "many" => Some(Self::Many),
            "other" => Some(Self::Other),
            _ => None,
        }
    }
}

/// Return the CLDR cardinal plural category for an integer count in `locale`.
///
/// Uses the primary BCP-47 language subtag (case-insensitive, accepts `_` or `-`).
/// Negative counts use `count.unsigned_abs()` so `i64::MIN` cannot overflow.
pub fn cldr_cardinal_category(locale: &str, count: i64) -> PluralCategory {
    use PluralCategory::{Few, Many, One, Other, Two, Zero};
    let n = count.unsigned_abs();
    let lang = locale
        .trim()
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    match lang.as_str() {
        "zh" | "ja" | "ko" | "vi" | "th" | "id" | "ms" => Other,
        "en" | "de" | "es" | "it" | "pt" | "nl" | "sv" | "da" | "nb" | "fi" | "el" | "tr" => {
            if n == 1 { One } else { Other }
        }
        "fr" => {
            if n == 0 || n == 1 { One } else { Other }
        }
        "ru" | "uk" | "sr" | "hr" | "bs" => {
            let mod10 = n % 10;
            let mod100 = n % 100;
            if mod10 == 1 && mod100 != 11 {
                One
            } else if (2..=4).contains(&mod10) && !(12..=14).contains(&mod100) {
                Few
            } else {
                Many
            }
        }
        "pl" => {
            let mod10 = n % 10;
            let mod100 = n % 100;
            if n == 1 {
                One
            } else if (2..=4).contains(&mod10) && !(12..=14).contains(&mod100) {
                Few
            } else {
                Many
            }
        }
        "ar" => {
            let mod100 = n % 100;
            if n == 0 {
                Zero
            } else if n == 1 {
                One
            } else if n == 2 {
                Two
            } else if (3..=10).contains(&mod100) {
                Few
            } else if (11..=99).contains(&mod100) {
                Many
            } else {
                Other
            }
        }
        _ => {
            if n == 1 { One } else { Other }
        }
    }
}
