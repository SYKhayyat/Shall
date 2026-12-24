pub mod declaration;
pub mod grammar;
pub mod parser;
pub mod preferences;
pub mod settings;
pub mod sync;

pub use declaration::{
    AuditUnavailable, CliOverrides, Config, ExecSettings, ExecTrust, GuardSettings,
    JournalSettings, ProtectionAnswer, QuerySettings, ReceiptSettings, VarsSettings,
    PREFERENCES_FILE_NAME,
};
pub use settings::{resolve_root, ResolvedRoot, RootSource, Settings};
pub use sync::{ContinueKind, SyncSettings};

/// A config file's text without the byte-order mark a Windows editor puts in front of it (Q22).
///
/// Notepad writes UTF-8 **with** a BOM by default, and so does PowerShell 5.1's `Set-Content
/// -Encoding utf8`. The three bytes are an encoding artefact, not content, and no editor shows
/// them — so before this they became part of the first name on the first line, and the refusal
/// named two strings that render identically (`` `cargo` is not a backend Shall uses — add
/// `cargo` to your `priority` file ``).
///
/// **Only the mark, and only at the start.** A U+FEFF anywhere else is a zero-width character
/// nothing but a paste puts there, and the validator still refuses it by name. Stripping every
/// occurrence would be the silent-repair habit this codebase is a reaction to.
///
/// Applied where text enters a *parser* rather than where a file is read: `model/edit.rs` reads
/// the same files in order to rewrite them, and II.16 says Shall must not rewrite your files —
/// including their encoding.
pub fn without_bom(body: &str) -> &str {
    body.strip_prefix(BOM).unwrap_or(body)
}

const BOM: char = '\u{feff}';

/// `rewritten`, carrying the mark `original` opened with.
///
/// The other half of [`without_bom`], for whatever rewrites a file line by line: the mark is
/// part of line one, so an editor that matches lines has to read past it, and one that replaces
/// or removes line one has to put it back.
pub fn with_bom_of(original: &str, mut rewritten: String) -> String {
    if original.starts_with(BOM) && !rewritten.is_empty() && !rewritten.starts_with(BOM) {
        rewritten.insert(0, BOM);
    }
    rewritten
}

/// The line ending `body` already uses, for whatever adds lines to it or joins its lines again.
///
/// Decided by what the file holds and not by the platform: a CRLF file on Linux and an LF file
/// on Windows are both ordinary, and a line written in the other ending makes the file a mixed
/// one that every later diff shows.
pub fn line_ending_of(body: &str) -> &'static str {
    if body.contains("\r\n") {
        "\r\n"
    } else {
        "\n"
    }
}

/// Module-level constants for configuration defaults
pub const DEFAULT_BACKEND: &str = "apt";
pub const CONFIG_DIR: &str = ".config/shall";
