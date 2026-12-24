//! **An exported script reads a listing the way Shall reads it (`#334`).**
//!
//! `parsers/installed_names.rs` is a second reader of formats this directory already reads, and
//! it is made of `sed` and `awk`, where no compiler and no unit test of the Rust reader looks.
//! So each filter is run by a real shell over the listing captured from its manager, and has to
//! print the names the Rust reader reports.
#![cfg(unix)]

use shall::parsers::{common, installed_names, named};
use std::collections::BTreeSet;
use std::io::Write;
use std::process::{Command, Stdio};

fn filtered(filter: &str, listing: &str) -> BTreeSet<String> {
    let mut child = Command::new("sh")
        .args(["-c", filter])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .expect("sh runs");
    let mut stdin = child.stdin.take().expect("piped");
    let listing = listing.to_string();
    let feed = std::thread::spawn(move || stdin.write_all(listing.as_bytes()));
    let out = child.wait_with_output().expect("sh finishes");
    feed.join().expect("fed").expect("the filter reads it all");
    assert!(out.status.success(), "`{filter}` failed: {out:?}");
    String::from_utf8(out.stdout)
        .expect("names are text")
        .lines()
        .map(str::to_string)
        .collect()
}

/// Every name a package answers to: its own, its `name:arch`, and the virtual names its
/// `provides` property carries with their architecture — the set `satisfies_declared` matches
/// a declaration against, and so the set the guard has to compare whole lines with.
fn aliases(p: &shall::core::Package) -> Vec<String> {
    let mut out = vec![p.name.clone()];
    if let Some(arch) = p.architecture() {
        out.push(format!("{}:{arch}", p.name));
        if let Some(provided) = p.properties.get("provides") {
            for entry in provided.split(',') {
                let entry = entry.trim();
                if entry.is_empty() {
                    continue;
                }
                out.push(entry.to_string());
                out.push(format!("{entry}:{arch}"));
            }
        }
    }
    out
}

fn agree(reader: &str, backend: &str, listing: &str) {
    let filter = installed_names::filter(reader, backend)
        .unwrap_or_else(|| panic!("{reader}/{backend} has no filter"));
    let read = named::installed(reader).expect("a reader of that name")(listing, backend)
        .unwrap_or_else(|e| panic!("{reader}/{backend}: {e}"));
    let names: BTreeSet<String> = read.iter().flat_map(aliases).collect();
    assert!(!names.is_empty(), "{reader}/{backend}: nothing to compare");
    assert_eq!(filtered(filter, listing), names, "{reader}/{backend}");
}

#[test]
fn every_filter_prints_the_names_the_reader_reads_from_captured_output() {
    agree(
        "apt",
        "apt",
        include_str!("../fixtures/apt/dpkg-query-installed.txt"),
    );
    // The captured listing carries no `${Provides}` field; this one does, and a declared
    // virtual package (or an architecture-qualified one) is what the guard exists to match.
    agree(
        "apt",
        "apt",
        "installed libc6 amd64 2.39-0ubuntu8.7\n\
         installed libc6-dev amd64 2.39-0ubuntu8.7 libc-dev, libc6 (= 2.39)\n\
         installed tzdata all 2024a-2ubuntu1\n\
         config-files nano amd64 7.2-1\n",
    );
    agree(
        "pacman",
        "pacman",
        include_str!("../fixtures/pacman/pacman-q-installed.txt"),
    );
    agree(
        "rpm_qa",
        "dnf",
        include_str!("../fixtures/dnf/rpm-qa-installed.txt"),
    );
    agree(
        "dash_version_list",
        "apk",
        include_str!("../fixtures/apk/info-v-installed.txt"),
    );
    agree(
        "zypper",
        "zypper",
        include_str!("../fixtures/zypper/search-installed.txt"),
    );
    agree(
        "names_only",
        "opam",
        include_str!("../fixtures/opam/list-installed-short.txt"),
    );
    agree(
        "ws_name_version",
        "helm",
        include_str!("../fixtures/helm/plugin-list.txt"),
    );
    agree(
        "language",
        "cargo",
        include_str!("../fixtures/cargo/install-list.txt"),
    );
    agree(
        "language",
        "npm",
        include_str!("../fixtures/npm/ls-global-json.txt"),
    );
    agree(
        "language",
        "pnpm",
        include_str!("../fixtures/pnpm/ls-global-json.txt"),
    );
}

/// The formats this repository has no capture of. The rows are the ones their Rust readers'
/// own tests and documentation use, so this holds the two readers together and says nothing
/// about the managers.
#[test]
fn the_filters_without_a_capture_agree_with_their_reader_too() {
    agree(
        "xbps",
        "xbps",
        "ii bash-5.2.15_2 The GNU shell\nii xbps-triggers-0.128_1 Triggers\nuu nano-7.2_1 Editor\n",
    );
    for backend in ["pkg", "pkg_add", "pkgin"] {
        agree(
            backend,
            backend,
            "py39-setuptools-63.1.0  Python packages installer\ngit-2.40.0,1  Version control\n",
        );
    }
    agree(
        "macports",
        "macports",
        "The following ports are currently installed:\n  git @2.39.0_0 (active)\n  zlib @1.2.13_0 (active)\n",
    );
    agree(
        "slackpkg",
        "slackpkg",
        "bash-5.2.015-x86_64-1\nca-certificates-20230506-noarch-1\n",
    );
    agree(
        "eopkg",
        "eopkg",
        "nano - Small text editor\nvim - Vi IMproved\n",
    );
    agree(
        "language",
        "gem",
        "*** LOCAL GEMS ***\n\nbundler (default: 4.0.10)\nrake (13.0.6, 13.0.3)\n",
    );
    agree(
        "language",
        "pip",
        r#"[{"name": "pip", "version": "24.0"}, {"name": "ruamel.yaml", "version": "0.18"}]"#,
    );
    assert_eq!(
        common::parse_simple_list("jq 1.7\n", "brew").unwrap().len(),
        1
    );
    agree("simple_list", "brew", "jq 1.7\ngit 2.44.0 2.43.0\n");
}

/// Portage reports `category/name` for a declaration that may say `name`, so an exact comparison
/// would never match and every removal would be skipped.
#[test]
fn a_manager_whose_names_a_declaration_may_shorten_has_no_filter() {
    assert_eq!(installed_names::filter("names_only", "emerge"), None);
}
