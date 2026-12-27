//! Making a command's output safe to read, once, where it is read.
//!
//! **Why this is not in `parsers/`.** It lived there, and half the family never called it: all
//! sixteen table-driven backends sanitized, while the parsers hand-rolled inside
//! `src/backends/` mostly did not — `brew`, `nix`, `cargo`, `go`, `yarn` and `storage` parsed
//! raw output, with `flatpak` and `snap` the two exceptions that remembered. That is not a bug
//! anyone had hit, because these managers do not colour a pipe; it is thirty backends and one
//! rule with no single place to state it (`CLAUDE.md`).
//!
//! So it moved down a layer and moved to the boundary. `CommandExecutor::run_output` and
//! `search_output` are where every backend's stdout becomes a `String`, and they sanitize now,
//! which means a backend written tomorrow inherits it by reading output the way everything else
//! does. This is the shape `dry_run` already argued for in its own module: *"the check moves to
//! where the write happens. A verb added tomorrow inherits it by calling the writer everything
//! else calls, rather than by remembering a convention."*
//!
//! **What is deliberately not sanitized: file contents.** `git show HEAD:path` returns a file,
//! not a report. Trimming it changes the file, and stripping escapes from it corrupts any file
//! that legitimately contains them. The rule is about output a human or a parser reads as
//! *text*, and a file is neither.

use once_cell::sync::Lazy;
use regex::Regex;

static ANSI_REGEX: Lazy<Regex> = Lazy::new(|| {
    Regex::new(r"[\u001b\u009b]\[[()#;?]*(?:[0-9]{1,4}(?:;[0-9]{0,4})*)?[0-9A-ORZcf-nqry=><]")
        .unwrap()
});

/// Strip ANSI escapes, collapse CRLF, and trim.
///
/// Collapses CRLF only; a lone `\r` (winget's progress spinner) survives and must be
/// handled by the caller.
///
/// Runs on every command's output. The common case on Linux is text with no escapes and no
/// CRLF, where this still allocated three `String`s — one for `replace_all`, one for
/// `replace`, one for `trim().to_string()`. That case allocates one now, and only because the
/// signature promises an owned value.
/// Decode a console program's output bytes without losing non-ASCII text.
///
/// Windows console programs write one byte per character in the console OEM code page when
/// piped, and some (`schtasks /Query /XML`) write UTF-16 when redirected. Decoding the bytes
/// as UTF-8 first turned every non-ASCII character into U+FFFD, and UTF-16 into NULs the
/// parser could not find `<Task` in. The decision is made from the bytes, not a header.
pub fn decode_console(bytes: &[u8]) -> String {
    let utf16 =
        bytes.starts_with(&[0xFF, 0xFE]) || (bytes.len() >= 4 && bytes[1] == 0 && bytes[3] == 0);
    if utf16 {
        let body = bytes.strip_prefix(&[0xFF, 0xFE][..]).unwrap_or(bytes);
        // `as_chunks` rather than `chunks_exact(2)`: the pair arrives as `[u8; 2]`, so the two
        // indexes that could panic stop existing. A trailing odd byte is a truncated code unit
        // and is dropped either way.
        let (pairs, _odd_trailing_byte) = body.as_chunks::<2>();
        let units: Vec<u16> = pairs.iter().copied().map(u16::from_le_bytes).collect();
        return String::from_utf16_lossy(&units);
    }
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_string();
    }
    decode_oem(bytes)
}

#[cfg(windows)]
fn decode_oem(bytes: &[u8]) -> String {
    use winapi::um::stringapiset::MultiByteToWideChar;
    use winapi::um::winnls::CP_OEMCP;
    if bytes.is_empty() {
        return String::new();
    }
    let Ok(len) = i32::try_from(bytes.len()) else {
        return String::from_utf8_lossy(bytes).into_owned();
    };
    let needed = unsafe {
        MultiByteToWideChar(
            CP_OEMCP,
            0,
            bytes.as_ptr() as *const i8,
            len,
            std::ptr::null_mut(),
            0,
        )
    };
    if needed <= 0 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    let mut wide = vec![0u16; needed as usize];
    let written = unsafe {
        MultiByteToWideChar(
            CP_OEMCP,
            0,
            bytes.as_ptr() as *const i8,
            len,
            wide.as_mut_ptr(),
            needed,
        )
    };
    if written <= 0 {
        return String::from_utf8_lossy(bytes).into_owned();
    }
    wide.truncate(written as usize);
    String::from_utf16_lossy(&wide)
}

#[cfg(not(windows))]
fn decode_oem(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

pub fn sanitize(input: &str) -> String {
    let cleaned = ANSI_REGEX.replace_all(input, "");
    match cleaned {
        std::borrow::Cow::Borrowed(s) if !s.contains("\r\n") => s.trim().to_string(),
        other => other.replace("\r\n", "\n").trim().to_string(),
    }
}

/// One argument, safe to paste into a POSIX shell script (`sh`, `bash`, `zsh`).
///
/// The bare set is deliberately small: anything else — a space, a `$`, a quote, a newline in
/// a path — takes the single-quote form, whose only escaping rule is `'\''`.
pub fn shell_quote(arg: &str) -> String {
    let plain = !arg.is_empty()
        && arg.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '@' | '%' | '_' | '+' | '=' | ':' | ',' | '.' | '/' | '-')
        });
    if plain {
        return arg.to_string();
    }
    format!("'{}'", arg.replace('\'', r"'\''"))
}

/// One argument, safe to paste into a fish script. Fish single quotes escape only `\'` and
/// `\`, so the POSIX `'\''` form is not valid there.
pub fn fish_quote(arg: &str) -> String {
    let plain = !arg.is_empty()
        && arg.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '@' | '%' | '_' | '+' | '=' | ':' | ',' | '.' | '/' | '-')
        });
    if plain {
        return arg.to_string();
    }
    format!("'{}'", arg.replace('\\', "\\\\").replace('\'', r"\'"))
}
