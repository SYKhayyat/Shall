//! The one yes/no vocabulary every boolean option is read with.
//!
//! The grammar and the phases that consume an option ask this table, so a spelling the parser
//! accepts cannot mean "no" later. A word outside the table is refused where the line is read,
//! naming the spellings that are legal.

use super::error::{GrammarError, Origin, Result};
use super::options::Options;

pub const TRUE_WORDS: &[&str] = &["true", "yes", "on", "1"];
pub const FALSE_WORDS: &[&str] = &["false", "no", "off", "0"];

/// The legal spellings in the order every refusal lists them.
pub const WORDS: &[&str] = &["true", "yes", "on", "1", "false", "no", "off", "0"];

/// The one parser for a boolean option value. Case and surrounding space are not meaning.
pub fn parse(raw: &str) -> Option<bool> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "yes" | "on" | "1" => Some(true),
        "false" | "no" | "off" | "0" => Some(false),
        _ => None,
    }
}

/// Every legal spelling as one sentence fragment, for a refusal that has to list them.
pub fn listed() -> String {
    WORDS.join(", ")
}

/// The value for `key`, or a refusal naming the bad word and listing every legal spelling.
///
/// A typo that fell back to the default would be a line that reads as a decision and changes
/// nothing, which is the failure every option table exists to prevent.
pub fn require(origin: &Origin, key: &str, raw: &str) -> Result<bool> {
    parse(raw).ok_or_else(|| {
        GrammarError::new(
            origin.clone(),
            format!(
                "`@{key}={raw}` is not yes or no; the legal values are: {}",
                listed()
            ),
        )
        .with_hint(format!("write one of: {}.", listed()))
    })
}

/// The parsed value of `key` when it is present and legal.
pub fn of(options: &Options, key: &str) -> Option<bool> {
    options.one(key).and_then(parse)
}

/// Whether `key` is present and true.
pub fn is_on(options: &Options, key: &str) -> bool {
    of(options, key) == Some(true)
}
