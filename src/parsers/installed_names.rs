//! **The installed names, read by a shell on a machine that does not have Shall.**
//!
//! `shall export` writes a script whose guards ask the manager what is installed. The readers in
//! this directory cannot go with it, so each listing a guard can use has a second, smaller reader
//! here: a pipeline stage that takes the listing on stdin and prints the installed names, one to
//! a line. The guard then compares whole lines.
//!
//! Comparing against the listing itself does not work. `vim` is a word of `vim-common`, and
//! dpkg's listing also names packages that have been removed (`config-files nano`), so a guard
//! that searched the text skipped packages that were not there (`#334`).
//!
//! **Two readers of one format must not disagree**, so
//! `tests/parsers/installed_names_tests.rs` runs each filter over the listing captured from its
//! manager and holds it to the names the Rust reader gives.
//!
//! Only POSIX `sed`, `awk` and `tr`, with no GNU extension: the script runs on busybox and on
//! the BSDs.

/// `name …`, first column, with the header words the listing readers drop.
const FIRST_COLUMN: &str =
    r#"awk 'NF && $1 !~ /^(NAME|Name|PLUGIN|Plugin|PACKAGE|Package)$/ { print $1 }'"#;

/// `name-1.2.3-r1`, split where `common::split_trailing_version` splits it: a revision is not a
/// version, so two trailing fields are tried before one.
const DASH_VERSION: &str = r#"awk 'NF { n = $1; if (!sub(/-[0-9][^-]*-[^-]*$/, "", n)) sub(/-[0-9][^-]*$/, "", n); print n }'"#;

/// `name-1.2.3   comment`, split at the last dash a digit follows.
const PKGSRC: &str = r#"sed -n 's/^\([^[:space:]]*[^[:space:]]\)-[0-9].*$/\1/p'"#;

/// The filter for the listing `reader` reads for `backend`, where there is one.
///
/// `None` is a listing that no short filter reads reliably, and what a guard does then is
/// `presence_guard`'s to say.
///
/// `emerge` is one on purpose: it lists `category/name` and a declaration may say only `name`.
pub fn filter(reader: &str, backend: &str) -> Option<&'static str> {
    Some(match (reader, backend) {
        (_, "emerge") => return None,
        // The three states `apt::parse_list` counts as installed. A row prints every name it
        // answers to — the package, its `name:arch`, and each virtual name `${Provides}`
        // carries — because that is the set `Package::satisfies_declared` matches a
        // declaration against.
        ("apt", _) => {
            r#"awk '$1 ~ /^(installed|triggers-awaited|triggers-pending)$/ { print $2; print $2 ":" $3; s = ""; for (i = 5; i <= NF; i++) s = s " " $i; n = split(s, a, ","); for (j = 1; j <= n; j++) { split(a[j], b, " "); if (b[1] != "" && substr(b[1], 1, 1) != "(") { print b[1]; print b[1] ":" $3 } } }'"#
        }
        ("pacman", _) => r#"awk 'NF >= 2 { print $1 }'"#,
        ("rpm_qa", _) => r#"sed -n 's/|.*//p'"#,
        ("dash_version_list", _) => DASH_VERSION,
        // `ii` is the one state `bsd::parse_xbps_list` counts as installed.
        ("xbps", _) => r#"awk '$1 == "ii" { n = $2; if (sub(/-[0-9][^-]*$/, "", n)) print n }'"#,
        // The header is the row above the rule, whatever language it is in.
        ("zypper", _) => {
            r#"awk -F '|' '/^ *---/ { row = ""; next } NF >= 3 { if (row != "") print row; row = $2; gsub(/^ +| +$/, "", row) } END { if (row != "") print row }'"#
        }
        ("pkg" | "pkg_add" | "pkgin", _) => PKGSRC,
        // One line per port: an inactive version sits beside the active one in `port installed`
        // and the listing reader reports the port once.
        ("macports", _) => r#"awk '/@/ && !seen[$1]++ { print $1 }'"#,
        ("simple_list" | "names_only" | "ws_name_version" | "eopkg", _) => FIRST_COLUMN,
        ("slackpkg", _) => r#"sed 's/-[^-]*-[^-]*-[^-]*$//'"#,
        ("language", "cargo") => r#"awk '/^[^ ].* v.*:$/ { print $1 }'"#,
        ("language", "gem") => r#"awk 'NF >= 2 && $1 !~ /^\*\*\*/ { print $1 }'"#,
        ("language", "pip") => r#"tr ',' '\n' | sed -n 's/.*"name": *"\([^"]*\)".*/\1/p'"#,
        ("language", "npm") => r#"sed -n 's/^    "\([^"]*\)": {$/\1/p'"#,
        ("language", "pnpm") => r#"sed -n 's/^      "\([^"]*\)": {$/\1/p'"#,
        _ => return None,
    })
}
