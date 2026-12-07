//! `#266`: the fixtures that came in with `shall-slim` (merge `284547ff`) each carry an
//! `expected-reader.txt` — what the reader returns for them — and no test read any of them, so
//! the directory claimed coverage nothing checked. Here each is read by the function its README
//! (`anacron/README.md`, `launchd/README.md`, `schtasks/README.md`) names and compared line for
//! line; the binary's half of each is `e2e::adopt_reads_the_scheduler_fixtures_through_the_binary`.
//!
//! The format is the README's: `== <heading>`, then `found   <name> | cron=… | run=… | user=…`
//! for each job stated and `refused <name> | <reason>` for each one turned away.

use dashmap::DashMap;
use shall::app::schedulers::{anacron, launchd, schtasks, Reading};
use shall::core::executor::{DryRunOutput, MockExecutor};
use shall::core::CommandExecutor;
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn fixtures(dir: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(dir)
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn render(out: &mut String, reading: &Reading) {
    for f in &reading.found {
        out.push_str(&format!(
            "found   {} | cron={} | run={} | user={}\n",
            f.name,
            f.cron,
            f.command,
            f.user.as_deref().unwrap_or("-")
        ));
    }
    for (name, reason) in &reading.refused {
        out.push_str(&format!("refused {} | {}\n", name, reason));
    }
}

/// Line for line, so a failure names the first line that moved rather than dumping two pages.
fn same(actual: &str, expected_file: &Path) {
    let expected = read(expected_file);
    for (i, (a, e)) in actual.lines().zip(expected.lines()).enumerate() {
        assert_eq!(a, e, "{}:{} differs", expected_file.display(), i + 1);
    }
    assert_eq!(
        actual.lines().count(),
        expected.lines().count(),
        "{}: line count differs\n{actual}",
        expected_file.display()
    );
}

#[test]
fn an_anacrontab_is_refused_job_by_job_with_its_line() {
    let reading = anacron::table_jobs(&read(&fixtures("anacron/anacrontab")), "/etc/anacrontab");
    assert!(
        reading.found.is_empty(),
        "an anacron job has no time of day: {:?}",
        reading.found
    );
    let mut out = String::from("== anacrontab\n");
    render(&mut out, &reading);
    same(&out, &fixtures("anacron/expected-reader.txt"));
}

#[test]
fn a_task_scheduler_listing_reads_for_every_account_and_for_the_user() {
    let listing = read(&fixtures("schtasks/listing.xml"));
    let invoker = schtasks::invoker_names(&read(&fixtures("schtasks/whoami.csv")));
    assert!(!invoker.is_empty(), "whoami.csv names the invoking account");
    let mut out = String::new();
    for (heading, user_only) in [("every account", false), ("--user", true)] {
        out.push_str(&format!("== listing.xml ({heading})\n"));
        render(
            &mut out,
            &schtasks::listing_jobs(&listing, &invoker, user_only),
        );
    }
    same(&out, &fixtures("schtasks/expected-reader.txt"));
}

/// The plists the README describes, thirteen and two. A plist added beside them is a case
/// `expected-reader.txt` does not account for, so the listing is checked before the reading.
const PLISTS: [&str; 15] = [
    "launchd/LaunchAgents/com.example.backup.plist",
    "launchd/LaunchAgents/com.example.bare-prolog.plist",
    "launchd/LaunchAgents/com.example.binary.plist",
    "launchd/LaunchAgents/com.example.both.plist",
    "launchd/LaunchAgents/com.example.disabled.plist",
    "launchd/LaunchAgents/com.example.keepalive.plist",
    "launchd/LaunchAgents/com.example.mixed.plist",
    "launchd/LaunchAgents/com.example.nocommand.plist",
    "launchd/LaunchAgents/com.example.poll.plist",
    "launchd/LaunchAgents/com.example.reports.plist",
    "launchd/LaunchAgents/com.example.truncated.plist",
    "launchd/LaunchAgents/com.example.yearly.plist",
    "launchd/LaunchAgents/com.shall.nightly.plist",
    "launchd/LaunchDaemons/com.example.rotate.plist",
    "launchd/LaunchDaemons/com.example.www.plist",
];

#[tokio::test]
async fn a_launchd_directory_reads_plist_by_plist_daemons_included() {
    let dir = fixtures("launchd");
    let mut listed = Vec::new();
    for sub in ["LaunchAgents", "LaunchDaemons"] {
        for entry in std::fs::read_dir(dir.join(sub)).unwrap() {
            let name = entry.unwrap().file_name().to_string_lossy().into_owned();
            listed.push(format!("launchd/{sub}/{name}"));
        }
    }
    listed.sort();
    assert_eq!(listed, PLISTS, "the plists the fixture holds");
    let vfs = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    // `com.example.binary.plist` is a binary plist, which the reader hands to `plutil`. There
    // is no `plutil` off a Mac, so the mock answers for it with the XML that plist decodes to
    // (Python's `plistlib` reads it as Label, ProgramArguments and Weekday 5 / Hour 17 /
    // Minute 45); the plist the reader is given is still the binary one on disk.
    //
    // The path is taken from `read_dir` rather than written out, so the stub's key and the
    // reader's argv are the same string by construction. They were not: `join("LaunchAgents/…")`
    // keeps the separators as typed, so on Windows the key read `…\LaunchAgents/com.example…`
    // where the reader emitted `…\LaunchAgents\com.example…`. The stub never matched, the
    // empty-success default answered with nothing, and the binary plist came back as a `refused`
    // line instead of the `found` line the fixture records — a red Windows suite for a test that
    // had passed on macOS by separator luck (#282).
    let binary = std::fs::read_dir(dir.join("LaunchAgents"))
        .expect("the LaunchAgents fixture is readable")
        .map(|entry| entry.expect("the directory lists").path())
        .find(|path| {
            path.file_name()
                .is_some_and(|name| name == "com.example.binary.plist")
        })
        .expect("the LaunchAgents fixture holds the binary plist");
    let mut converted: std::process::Output = DryRunOutput::new().into();
    converted.stdout = br#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>com.example.binary</string>
	<key>ProgramArguments</key>
	<array>
		<string>/usr/local/bin/from-binary</string>
	</array>
	<key>StartCalendarInterval</key>
	<dict>
		<key>Hour</key>
		<integer>17</integer>
		<key>Minute</key>
		<integer>45</integer>
		<key>Weekday</key>
		<integer>5</integer>
	</dict>
</dict>
</plist>
"#
    .to_vec();
    // `to_string_lossy` exactly as the reader spells the argument, not `display` — same text
    // today, but the key has to be the reader's spelling, so it is written the reader's way.
    mock.set_response(
        &format!("plutil -convert xml1 -o - {}", binary.to_string_lossy()),
        Ok(converted),
    );
    let exec =
        CommandExecutor::with_layer(true, false, mock.clone(), vfs, Arc::new(DashMap::new()));

    let shown = dir.display().to_string();
    let mut out = String::new();
    for (sub, prefix, daemon) in [
        ("LaunchAgents", "launchd-user", false),
        ("LaunchDaemons", "launchd-daemon", true),
        ("Absent", "launchd-user", false),
    ] {
        out.push_str(&format!("== {sub} (daemon: {daemon})\n"));
        let store = launchd::Store {
            dir: dir.join(sub),
            prefix,
            daemon,
        };
        match launchd::read_store(&exec, &store).await.expect("listable") {
            None => out.push_str("not there\n"),
            Some((reading, unreadable)) => {
                assert!(unreadable.is_empty(), "{unreadable:?}");
                let mut block = String::new();
                render(&mut block, &reading);
                // `<fixtures>` replaces the directory the run was given, and the rest of each
                // path is then stated in the separator the fixture file is written in. Without
                // the second replacement a Windows run reads `<fixtures>\LaunchAgents\…` against
                // the fixture's `<fixtures>/LaunchAgents/…`, and every refusal line differs for a
                // reason that has nothing to do with launchd.
                out.push_str(&block.replace(&shown, "<fixtures>").replace('\\', "/"));
            }
        }
    }
    // Named before the comparison, so a stub the product did not call fails as an argv mismatch
    // naming the argv, rather than as a shifted line three-quarters of the way down a fixture.
    mock.assert_every_registration_was_used();
    same(&out, &fixtures("launchd/expected-reader.txt"));
}
