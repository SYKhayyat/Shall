//! Reading a manager's repositories out of the **files** it keeps them in.
//!
//! **`#214`, item 2.** `apt` and `dnf` have no verb that prints their repositories: a PPA lives
//! in `/etc/apt/sources.list` or a file under `sources.list.d/`, and a dnf repository is a
//! drop-in `.repo` stanza. `adopt` therefore could not see a PPA at all — the case `C40` was
//! written about — and for dnf it did something worse: it read `repolist --all`, whose second
//! column is the repository's *display name* (`Fedora 41 - x86_64`), and offered that as the
//! address.
//!
//! **The name is what removal takes back**, which is why each parser below says which of the
//! strings in the file is which.
//!
//! Two parsers and no I/O: the row reads the files with `sh -c cat …`, so the shape is a value
//! (`RepoListing`) and the reading is the row's, the way every other listing is.

use crate::backends::generic::RepoListing;

/// Read whatever `text` is, in the syntax `shape` names.
///
/// Returns `(name, source)`, which is the pair every refusing and offering sentence in `adopt`
/// is written about. An empty answer means the files held nothing — which the caller must not
/// confuse with "could not read them": that is the `cat` failing in a way `sh` reports.
pub fn parse(shape: &RepoListing, text: &str) -> Vec<(String, String)> {
    match shape {
        RepoListing::AptSources => apt_sources(text),
        RepoListing::DnfIniRepos => dnf_repos(text),
        RepoListing::Addresses => addresses(text),
        RepoListing::PipeColumns { name, source } => pipe_columns(text, *name, *source),
        RepoListing::PipeTable { name, source } => pipe_table(text, name, source),
        // The command shapes are read from the argv's own output, in `generic/search.rs`.
        _ => Vec::new(),
    }
}

/// apt's sources files, in both spellings apt accepts.
///
/// One line per repository:
///
/// ```text
/// deb [arch=amd64 signed-by=/usr/share/keyrings/x.gpg] https://ppa.example/ubuntu noble main
/// ```
///
/// …and the RFC822 form, a stanza per repository. The two spellings can name one repository,
/// which is why the answer is deduplicated by address.
///
/// ```text
/// Types: deb
/// URIs: https://ppa.example/ubuntu
/// Suites: noble
/// Components: main
/// ```
///
/// A `[options]` block may sit between the type and the address and contains spaces, which is
/// why the address is found by skipping it rather than by taking the third token.
fn apt_sources(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut stanza_uris: Vec<String> = Vec::new();
    // `Enabled: no` is a stanza that is present and not in force, and a repository nobody is
    // using is not one to offer as a declaration. Reset with the stanza, so it cannot leak.
    let mut stanza_disabled = false;

    let flush = |uris: &mut Vec<String>, out: &mut Vec<(String, String)>| {
        for uri in uris.drain(..) {
            if !out.iter().any(|(n, _)| n == &uri) {
                out.push((uri.clone(), uri));
            }
        }
    };

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() {
            if !stanza_disabled {
                flush(&mut stanza_uris, &mut out);
            }
            stanza_uris.clear();
            stanza_disabled = false;
            continue;
        }
        if line.starts_with('#') {
            continue;
        }

        // **The one-line form first.** `deb http://archive.ubuntu.com/ubuntu noble main` holds a
        // colon inside the address, so a `Key: value` test placed before this reads
        // `deb http` as a field name and drops every repository in the file — which is what the
        // first version of this parser did, and what the test beside it caught.
        let (kind, rest) = match line.split_once(char::is_whitespace) {
            Some(split) => split,
            None => continue,
        };
        if kind == "deb" || kind == "deb-src" {
            if let Some(uri) = address_in(rest.trim()) {
                if !out.iter().any(|(n, _)| n == uri) {
                    out.push((uri.to_string(), uri.to_string()));
                }
            }
            continue;
        }

        // The deb822 form: `Key: value`, one stanza per repository.
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        if key.eq_ignore_ascii_case("uris") {
            for uri in value.split_whitespace() {
                stanza_uris.push(uri.to_string());
            }
            continue;
        }
        if key.eq_ignore_ascii_case("enabled") {
            stanza_disabled = value.trim().eq_ignore_ascii_case("no");
            continue;
        }
        // `Types:`, `Suites:`, `Components:`, and any field this parser has no use for: a
        // repository is its address, so the rest of the stanza decides nothing here.
    }
    if !stanza_disabled {
        flush(&mut stanza_uris, &mut out);
    }
    out
}

/// The address after `deb`, skipping an `[options]` block when there is one.
///
/// An unterminated block answers `None` rather than a guess: half a line read as an address is a
/// repository declared somewhere nobody asked for.
fn address_in(rest: &str) -> Option<&str> {
    let mut rest = rest;
    if rest.starts_with('[') {
        let end = rest.find(']')?;
        rest = rest[end + 1..].trim();
    }
    let uri = rest.split_whitespace().next()?;
    (!uri.is_empty()).then_some(uri)
}

/// dnf's `/etc/yum.repos.d/*.repo` drop-ins.
///
/// ```text
/// [fedora]
/// name=Fedora 41 - x86_64
/// baseurl=https://mirror.example/fedora/$releasever/Everything/x86_64/
/// enabled=1
/// ```
///
/// **The id is the name, because that is what removal deletes**: dnf's removal takes the stanza
/// whose `[id]` is `{name_component}` out of the drop-in that holds it, so `{name_component}` has
/// to be the id. It never is the file name — `--add-repo` decides that from the URL, and one
/// drop-in can define several ids. The address is `baseurl` when the stanza has one and
/// `mirrorlist` otherwise — a repository kept as a list of mirrors still comes from somewhere,
/// and a line with no address at all could not be re-added.
///
/// `[main]` and the other global sections are not repositories, and are skipped by the same rule
/// that reads the others: a section with neither `baseurl` nor `mirrorlist` is not a repository.
fn dnf_repos(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    let mut id: Option<String> = None;
    let mut baseurl = String::new();
    let mut mirrorlist = String::new();

    let flush = |id: &mut Option<String>,
                 baseurl: &mut String,
                 mirrorlist: &mut String,
                 out: &mut Vec<(String, String)>| {
        let Some(name) = id.take() else {
            baseurl.clear();
            mirrorlist.clear();
            return;
        };
        // `baseurl` first: it is the address the repository is defined at, and `mirrorlist` is a
        // redirect that would put a URL to a list of URLs on somebody's line.
        let source = if !baseurl.is_empty() {
            baseurl.clone()
        } else {
            mirrorlist.clone()
        };
        if !source.is_empty() && !out.iter().any(|(n, _)| n == &name) {
            out.push((name, source));
        }
        baseurl.clear();
        mirrorlist.clear();
    };

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(section) = line.strip_prefix('[').and_then(|s| s.strip_suffix(']')) {
            flush(&mut id, &mut baseurl, &mut mirrorlist, &mut out);
            id = Some(section.trim().to_string());
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        match key.trim().to_ascii_lowercase().as_str() {
            // A stanza may list several addresses; the first is the one a `repo:` line can
            // carry, and the rest are the same repository from elsewhere.
            "baseurl" if baseurl.is_empty() => baseurl = value.trim().to_string(),
            "mirrorlist" if mirrorlist.is_empty() => mirrorlist = value.trim().to_string(),
            _ => {}
        }
    }
    flush(&mut id, &mut baseurl, &mut mirrorlist, &mut out);
    out
}

/// One address per line: `gem sources`, `/etc/apk/repositories`.
///
/// A line is an address when it is one token that names a place — a scheme (`https://…`) or an
/// absolute path (apk's local repositories are directories). Everything else is the tool talking
/// about the list rather than listing: gem's `*** CURRENT SOURCES ***` banner, a comment, apk's
/// `@tag https://…` pinned repository (two tokens, and the tag is not an address — it is skipped
/// rather than half-read, because a tagged repository re-added untagged is a different one).
pub fn addresses(text: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut tokens = line.split_whitespace();
        let (Some(addr), None) = (tokens.next(), tokens.next()) else {
            continue;
        };
        if !(addr.contains("://") || addr.starts_with('/')) {
            continue;
        }
        if !out.iter().any(|(n, _)| n == addr) {
            out.push((addr.to_string(), addr.to_string()));
        }
    }
    out
}

/// A `|` table with no header row: fields read by position, blank cells skipped.
fn pipe_columns(text: &str, name: usize, source: usize) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for raw in text.lines() {
        let row = raw.trim();
        if !row.contains('|') {
            continue;
        }
        let cells: Vec<&str> = row.split('|').map(str::trim).collect();
        let (Some(n), Some(s)) = (cells.get(name), cells.get(source)) else {
            continue;
        };
        if n.is_empty() || s.is_empty() {
            continue;
        }
        if !out.iter().any(|(existing, _)| existing == n) {
            out.push((n.to_string(), s.to_string()));
        }
    }
    out
}

/// A `|` table whose header row names its columns: zypper's `repos --uri`.
///
/// ```text
/// #  | Alias    | Name               | Enabled | GPG Check | Refresh | URI
/// ---+----------+--------------------+---------+-----------+---------+-----------------------
///  1 | repo-oss | Main Repository    | Yes     | (r ) Yes  | Yes     | http://download.example/oss
/// ```
///
/// The columns are found by their header, not by position: zypper adds and reorders columns
/// between releases and with flags, and a position that moved would read the display name as the
/// address — the exact defect dnf's `repolist` had. No header naming both columns is no answer.
pub fn pipe_table(text: &str, name_col: &str, source_col: &str) -> Vec<(String, String)> {
    let cells = |l: &str| -> Vec<String> { l.split('|').map(|c| c.trim().to_string()).collect() };
    let mut cols: Option<(usize, usize)> = None;
    let mut out: Vec<(String, String)> = Vec::new();
    for raw in text.lines() {
        if !raw.contains('|') {
            continue;
        }
        let row = cells(raw);
        let Some((n, s)) = cols else {
            let find = |want: &str| row.iter().position(|c| c.eq_ignore_ascii_case(want));
            if let (Some(n), Some(s)) = (find(name_col), find(source_col)) {
                cols = Some((n, s));
            }
            continue;
        };
        let (Some(name), Some(source)) = (row.get(n), row.get(s)) else {
            continue;
        };
        if name.is_empty() || source.is_empty() || name.chars().all(|c| c == '-' || c == '+') {
            continue;
        }
        if !out.iter().any(|(existing, _)| existing == name) {
            out.push((name.clone(), source.clone()));
        }
    }
    out
}
