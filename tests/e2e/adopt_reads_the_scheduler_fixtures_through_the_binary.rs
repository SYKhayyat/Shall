//! `#266`: the scheduler fixtures each come with a README (`schtasks/README.md`,
//! `launchd/README.md`, `two-domains/README.md`) that says what the built binary writes
//! for them, a shell recipe that reproduces it, and the words "no such test exists in this
//! checkout". These are those recipes. Every tool the binary asks is a script under the fixture's
//! `bin/` put first on `PATH`, so each runs on a machine with no Task Scheduler, launchd or
//! systemd; a host's own jobs can still reach `schedules`, so only the blocks a fixture answers
//! for are compared.

use std::path::{Path, PathBuf};
use std::process::Command;

fn fixtures() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures")
}

/// The directory of the stand-ins named, each checked to be there: a missing one is not an
/// error the binary reports, because the host's own tool of that name answers instead.
fn stand_ins(tools: &[&str]) -> PathBuf {
    for t in tools {
        assert!(fixtures().join(t).is_file(), "{t} is missing");
    }
    fixtures().join(Path::new(tools[0]).parent().unwrap())
}

fn scratch(name: &str) -> PathBuf {
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("home")).unwrap();
    root
}

/// `bins` go before the inherited `PATH`, which still supplies `sh` and `cat` to the fakes.
fn shall(root: &Path, bins: &[PathBuf], env: &[(&str, &Path)], args: &[&str]) {
    let mut path: Vec<PathBuf> = bins.to_vec();
    path.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_shall"));
    cmd.args(args)
        .current_dir(root)
        .env("PATH", std::env::join_paths(path).unwrap())
        .env("HOME", root.join("home"))
        .env("SHALL_CONFIG_DIR", root.join("cfg"))
        .env("SHALL_DATA_DIR", root.join("data"))
        .env("XDG_CONFIG_HOME", root.join("xdg-config"))
        .env("XDG_DATA_HOME", root.join("xdg-data"))
        .env_remove("SCHTASKS_FIXTURE_LISTING")
        .stdin(std::process::Stdio::null());
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd.output().expect("the binary runs");
    assert!(
        out.status.success(),
        "shall {args:?} exited {:?}\n{}{}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

/// The `schedule:` blocks whose names start with one of `prefixes`, each from its header line to
/// its closing brace and nothing between them (the README's `awk '/^schedule:(…)-/,/^}/'`).
fn blocks(schedules: &str, prefixes: &[&str]) -> String {
    let mut out = String::new();
    let mut inside = false;
    for line in schedules.lines() {
        if !inside {
            inside = prefixes
                .iter()
                .any(|p| line.starts_with(&format!("schedule:{p}")));
        }
        if inside {
            out.push_str(line);
            out.push('\n');
            inside = line != "}";
        }
    }
    out
}

/// A manifest line refusing one of the fixture's jobs, with the home directory written `~`.
fn left_alone(root: &Path, prefix: &str) -> String {
    let home = root.join("home").display().to_string();
    read(&root.join("cfg/modules/adopted.txt"))
        .lines()
        .filter(|l| l.starts_with(&format!("#   schedule:{prefix}")))
        .map(|l| format!("{}\n", l.replace(&home, "~")))
        .collect()
}

/// `same` without blank lines, which separate blocks in `schedules` and are not in what the
/// fixtures that use `awk` recorded.
fn same(actual: &str, expected_file: &Path) {
    let keep = |t: &str| -> Vec<String> {
        t.lines()
            .filter(|l| !l.trim().is_empty())
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(
        keep(actual),
        keep(&read(expected_file)),
        "{} differs",
        expected_file.display()
    );
}

#[test]
fn adopt_user_states_and_refuses_a_task_scheduler_listing_task_by_task() {
    if no_sh() {
        return;
    }
    let root = scratch("fixture-schtasks");
    let bins = [stand_ins(&["schtasks/bin/schtasks", "schtasks/bin/whoami"])];
    shall(&root, &bins, &[], &["init", "-y"]);
    shall(&root, &bins, &[], &["adopt", "--user", "-y"]);
    same(
        &blocks(&read(&root.join("cfg/schedules")), &["schtasks-"]),
        &fixtures().join("schtasks/expected-schedules.txt"),
    );
    same(
        &left_alone(&root, "schtasks"),
        &fixtures().join("schtasks/expected-left-alone.txt"),
    );
}

/// `one-disabled.xml`: the line adopt writes carries no "held", so a disabled task written as one
/// would be armed by the next sync. It is named and left alone instead.
#[test]
fn a_disabled_task_is_left_alone_by_name_and_its_armed_sibling_is_written() {
    if no_sh() {
        return;
    }
    let root = scratch("fixture-schtasks-one-disabled");
    let bins = [stand_ins(&["schtasks/bin/schtasks", "schtasks/bin/whoami"])];
    let listing = fixtures().join("schtasks/one-disabled.xml");
    let env = [("SCHTASKS_FIXTURE_LISTING", listing.as_path())];
    shall(&root, &bins, &env, &["init", "-y"]);
    shall(&root, &bins, &env, &["adopt", "--user", "-y"]);
    let written = blocks(&read(&root.join("cfg/schedules")), &["schtasks-"]);
    assert!(
        written.contains("schedule:schtasks-Backup-Nightly-1 {")
            && written.contains("cron = 30 3 * * *"),
        "{written}"
    );
    assert!(!written.contains("Paused"), "{written}");
    let refused = left_alone(&root, "schtasks");
    assert!(
        refused.starts_with("#   schedule:schtasks-Paused — ") && refused.lines().count() == 1,
        "{refused}"
    );
}

/// The account's own jobs, and with `--user` nothing of the system's; without it the system's
/// arrive as lines carrying `user =`.
#[test]
fn adopt_keeps_the_accounts_jobs_and_the_systems_apart() {
    if no_sh() {
        return;
    }
    let f = fixtures();
    let bins = [
        stand_ins(&["two-domains/bin/crontab", "two-domains/bin/systemctl"]),
        stand_ins(&["schtasks/bin/schtasks", "schtasks/bin/whoami"]),
    ];
    let listing = f.join("two-domains/listing.xml");
    let env = [("SCHTASKS_FIXTURE_LISTING", listing.as_path())];
    for (run, args) in [
        ("user", &["adopt", "--user", "-y"][..]),
        ("all", &["adopt", "-y"][..]),
    ] {
        let root = scratch(&format!("fixture-two-domains-{run}"));
        shall(&root, &bins, &env, &["init", "-y"]);
        shall(&root, &bins, &env, args);
        same(
            &blocks(
                &read(&root.join("cfg/schedules")),
                &["cron-user", "schtasks-", "timer-"],
            ),
            &f.join(match run {
                "user" => "two-domains/expected-user.txt",
                _ => "two-domains/expected-all.txt",
            }),
        );
    }
}

/// `com.example.binary.plist` is binary, which the reader hands to `plutil`. Off a Mac there is
/// none, so a stand-in answers for that one file with what it decodes to; on a Mac it shadows the
/// real one with the same answer.
const PLUTIL: &str = r#"#!/bin/sh
case "$*" in
  "-convert xml1 -o - "*/com.example.binary.plist) cat <<'EOF'
<?xml version="1.0" encoding="UTF-8"?>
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
EOF
  ;;
  *) echo "fixture plutil: not answered: $*" >&2; exit 1 ;;
esac
"#;

fn fake_plutil(root: &Path) -> PathBuf {
    let bin = root.join("fake-bin");
    std::fs::create_dir_all(&bin).unwrap();
    let p = bin.join("plutil");
    std::fs::write(&p, PLUTIL).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    bin
}

/// Every stand-in is an `sh` script, and a Windows runner has no `sh` to run one with; the
/// reader half of each fixture is checked there by `each_store_reads_as_its_fixture_says`.
fn no_sh() -> bool {
    if cfg!(windows) {
        eprintln!("skipped: the fixture's stand-in tools are sh scripts");
    }
    cfg!(windows)
}

#[test]
fn adopt_user_reads_the_accounts_launch_agents_plist_by_plist() {
    if no_sh() {
        return;
    }
    let f = fixtures().join("launchd");
    let root = scratch("fixture-launchd");
    let agents = root.join("home/Library/LaunchAgents");
    std::fs::create_dir_all(&agents).unwrap();
    for entry in std::fs::read_dir(f.join("LaunchAgents")).unwrap() {
        let p = entry.unwrap().path();
        std::fs::copy(&p, agents.join(p.file_name().unwrap())).unwrap();
    }
    let bins = [fake_plutil(&root)];
    shall(&root, &bins, &[], &["init", "-y"]);
    shall(&root, &bins, &[], &["adopt", "--user", "-y"]);
    same(
        &blocks(&read(&root.join("cfg/schedules")), &["launchd-"]),
        &fixtures().join("launchd/expected-schedules.txt"),
    );
    same(
        &left_alone(&root, "launchd"),
        &fixtures().join("launchd/expected-left-alone.txt"),
    );
}
