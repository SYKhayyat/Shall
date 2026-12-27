use crate::core::Package;
use crate::parsers::{or_unrecognised, ParseResult};
use crate::utils::text::sanitize;

/// Parses the output from the 'mas list' command.
/// 'mas' (Mac App Store CLI) output format: "identifier Name (Version)"
/// Example: "497799835 Xcode (14.3.1)"
pub fn parse_mas_list(output: &str) -> ParseResult {
    let clean = sanitize(output);
    let candidates = crate::parsers::data_lines(&clean);
    let found = candidates
        .iter()
        .filter_map(|line| {
            let (id_name, ver_part) = line.rsplit_once(' ')?;
            let (id, name) = id_name.split_once(' ')?;

            // The bracket rule is `parsers::utils`'s, not a second copy of it.
            let bracketed = crate::parsers::utils::extract_version_bracketed(ver_part);
            // **The no-parentheses fallback records only what looks like a version.** The
            // bare tail used to be taken whole, so `497799835 Xcode Free` reported the
            // version `Free` — and a wrong version is permanent pin-mismatch drift, every
            // sync after it reinstalling to chase a number nobody printed. A tail that does
            // not open with a digit is part of the name; the package reports version-less
            // instead of wrong.
            let version = match bracketed {
                Some(v) => Some(v),
                None => ver_part
                    .trim()
                    .chars()
                    .next()
                    .is_some_and(|c| c.is_ascii_digit())
                    .then(|| ver_part.trim().to_string()),
            };
            let mut p = match &version {
                Some(v) => Package::with_version(id.trim(), v, "mas"),
                None => Package::new(id.trim(), "mas"),
            };

            // Store the human-readable name in properties as 'mas' packages
            // are primary identified by their numeric ID.
            p.properties
                .insert("human_name".to_string(), name.trim().to_string());
            Some(p)
        })
        .collect();
    or_unrecognised("mas", found, &candidates)
}

/// Parses the output from the 'mas search' command.
/// Expected format: "identifier Name"
pub fn parse_mas_search(output: &str) -> Vec<Package> {
    sanitize(output)
        .lines()
        .filter_map(|line| {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() < 2 {
                return None;
            }

            let id = parts[0];
            let name = parts[1..].join(" ");

            let mut p = Package::new(id, "mas");
            p.properties.insert("human_name".to_string(), name);
            Some(p)
        })
        .collect()
}

/// Parses the output of `port installed` (MacPorts).
/// Format:
///   The following ports are currently installed:
///     git @2.39.0_0+doc (active)
///     wget @1.21.3_0
/// The leading `@` marks the version; a trailing `+variant` and `(active)` tag are
/// dropped so the version is clean (e.g. "2.39.0_0").
pub fn parse_macports_installed(output: &str) -> ParseResult {
    let clean = sanitize(output);
    // `The following ports are currently installed:` is a heading and `No ports are installed.`
    // is the answer on a clean Mac — both are prose, and neither is evidence of a format change.
    let candidates = crate::parsers::data_lines(&clean);
    // MacPorts keeps an upgraded port's previous version in `port installed` as an inactive
    // row: two lines with the same name, and only the `(active)` one is the version in use.
    // Emitting both gave `info` whichever row came first.
    let mut order: Vec<String> = Vec::new();
    let mut chosen: std::collections::HashMap<String, (String, bool)> =
        std::collections::HashMap::new();
    for line in &candidates {
        let line = line.trim();
        // Any line that doesn't carry a "@version" token.
        if !line.contains('@') {
            continue;
        }
        let mut parts = line.split_whitespace();
        let Some(name) = parts.next() else {
            continue;
        };
        let Some(ver_token) = parts.next().filter(|t| t.starts_with('@')) else {
            continue;
        };
        let version = clean_macports_version(ver_token);
        let active = parts.any(|t| t == "(active)");
        let entry = chosen.entry(name.to_string()).or_insert_with(|| {
            order.push(name.to_string());
            (version.clone(), active)
        });
        if active && !entry.1 {
            entry.0 = version;
            entry.1 = true;
        }
    }
    let found: Vec<Package> = order
        .iter()
        .filter_map(|name| {
            chosen
                .get(name)
                .map(|(version, _)| Package::with_version(name, version, "macports"))
        })
        .collect();
    or_unrecognised("macports", found, &candidates)
}

/// Parses the output of `port search <query>` (MacPorts).
/// Format: "git @2.39.0 (devel, net): Distributed version control system".
pub fn parse_macports_search(output: &str) -> Vec<Package> {
    sanitize(output)
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            // Result rows contain a " @version"; the trailing "Found N ports." does not.
            if !line.contains(" @") {
                return None;
            }
            let mut parts = line.split_whitespace();
            let name = parts.next()?;
            let ver_token = parts.find(|t| t.starts_with('@'))?;
            let version = clean_macports_version(ver_token);
            let mut p = Package::with_version(name, &version, "macports");
            if let Some((_, desc)) = line.split_once("): ") {
                let desc = desc.trim();
                if !desc.is_empty() {
                    p.properties
                        .insert("description".to_string(), desc.to_string());
                }
            }
            Some(p)
        })
        .collect()
}

/// Strips MacPorts decoration from a `@version` token: drops the leading `@` and any
/// `+variant` suffix, leaving the bare version (e.g. "@2.39.0_0+doc" -> "2.39.0_0").
fn clean_macports_version(token: &str) -> String {
    let no_at = token.trim_start_matches('@');
    match no_at.find('+') {
        Some(idx) => no_at[..idx].to_string(),
        None => no_at.to_string(),
    }
}
