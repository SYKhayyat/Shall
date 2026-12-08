//! **A manager is declared the way the user said** (`C66`, `#215`).
//!
//! `adopt` used to have one answer for a shell framework or version manager: a `clone:` line if
//! the checkout was honest, and a sentence naming why not. The owner's ruling gives the person
//! three verbs in `[adopt]` and on the line — write it (`checkout`, `package:<backend>`,
//! `script:<path>`), leave it (`report`), or run a script they supplied and then write it
//! (`run:<path>`) — and this file pins the translation from a policy to the line the manifest
//! carries, because that translation is where a config key becomes a declaration.
//!
//! The clone itself (a pin, a move, a refusal) is driven against a real `git` in
//! `tests/app/apply/a_checkout_is_placed_and_refused_rather_than_deleted.rs`; what is tested here
//! is what the policy *says*, and that a value nobody can act on is refused when the file is
//! read rather than when `adopt` next runs.

use shall::app::adopt::policy::{
    decide, left_out_reason, line_for, resolve_script, DirtyPolicy, Inspected, ManagerPolicy, Step,
};

#[test]
fn a_checkout_line_carries_the_commit_it_was_found_at() {
    assert_eq!(
        line_for(
            &ManagerPolicy::Checkout,
            "github:ohmyzsh/ohmyzsh",
            ".oh-my-zsh",
            Some("abc1234def")
        ),
        Some("clone:github:ohmyzsh/ohmyzsh @dir=.oh-my-zsh,rev=abc1234def".to_string())
    );
}

/// **A pin is never implied.** A line written without one says `latest` out loud, so a manifest
/// that tracks upstream is readable as a decision rather than as an omission.
#[test]
fn a_checkout_line_with_no_commit_says_latest() {
    assert_eq!(
        line_for(&ManagerPolicy::Checkout, "github:nvm-sh/nvm", ".nvm", None),
        Some("clone:github:nvm-sh/nvm @dir=.nvm,rev=latest".to_string())
    );
}

#[test]
fn a_package_policy_names_the_backend_the_user_chose() {
    assert_eq!(
        line_for(
            &ManagerPolicy::Package {
                backend: "cargo".into()
            },
            "rustup",
            ".rustup",
            None
        ),
        Some("cargo:rustup".to_string())
    );
}

/// A manager with neither a checkout nor a package — `sdkman` — is a script in the config repo,
/// which is the only honest way to say "run this and the manager appears".
#[test]
fn a_script_policy_names_the_script_the_repo_carries() {
    assert_eq!(
        line_for(
            &ManagerPolicy::Script {
                path: "scripts/install-sdkman.sh".into()
            },
            "sdkman",
            ".sdkman",
            None
        ),
        Some("exec:scripts/install-sdkman.sh".to_string())
    );
}

#[test]
fn report_writes_nothing_and_says_why() {
    assert_eq!(
        line_for(&ManagerPolicy::Report, "sdkman", ".sdkman", None),
        None
    );
    assert!(left_out_reason(&ManagerPolicy::Report).contains("report"));
}

/// Every policy is spelled one way, and every other spelling is refused **by naming the four
/// that exist** — a misspelling that parsed as "default" would be a config line that reads as a
/// decision and behaves as if nobody made one.
#[test]
fn every_policy_parses_and_nothing_else_does() {
    assert_eq!(
        ManagerPolicy::parse("checkout").unwrap(),
        ManagerPolicy::Checkout
    );
    assert_eq!(
        ManagerPolicy::parse("report").unwrap(),
        ManagerPolicy::Report
    );
    assert_eq!(
        ManagerPolicy::parse("package:cargo").unwrap(),
        ManagerPolicy::Package {
            backend: "cargo".into()
        }
    );
    assert_eq!(
        ManagerPolicy::parse("script:scripts/x.sh").unwrap(),
        ManagerPolicy::Script {
            path: "scripts/x.sh".into()
        }
    );
    for bad in ["", "checkouts", "package", "package:", "script:", "run:x"] {
        let refused = ManagerPolicy::parse(bad).expect_err(bad);
        assert!(
            format!("{refused}").contains("checkout"),
            "the refusal lists what may be written, for `{bad}`: {refused}"
        );
    }
}

#[test]
fn every_dirty_policy_parses_and_nothing_else_does() {
    assert_eq!(DirtyPolicy::parse("report").unwrap(), DirtyPolicy::Report);
    assert_eq!(DirtyPolicy::parse("declare").unwrap(), DirtyPolicy::Declare);
    assert_eq!(
        DirtyPolicy::parse("run:scripts/clean.sh").unwrap(),
        DirtyPolicy::Run {
            path: "scripts/clean.sh".into()
        }
    );
    for bad in ["", "declared", "run", "run:", "checkout"] {
        let refused = DirtyPolicy::parse(bad).expect_err(bad);
        assert!(
            format!("{refused}").contains("declare"),
            "the refusal lists the three verbs, for `{bad}`: {refused}"
        );
    }
}

/// **A policy nobody can act on is refused when the file is read.** The three values are read
/// through `AdoptSettings`, which is where the config places the table, so this asserts the
/// table's own parse rather than a second copy of it.
#[test]
fn the_settings_table_reads_a_policy_and_refuses_a_bad_one() {
    use shall::config::declaration::AdoptSettings;

    let settings: AdoptSettings = toml::from_str(
        r#"
        managers = "checkout"
        dirty_checkout = "declare"

        [manager]
        rustup = "package:cargo"
        sdkman = "script:scripts/install-sdkman.sh"
        "#,
    )
    .expect("a well-formed [adopt] table");

    assert_eq!(
        settings.manager_policy("rustup").unwrap(),
        ManagerPolicy::Package {
            backend: "cargo".into()
        }
    );
    assert_eq!(
        settings.manager_policy("sdkman").unwrap(),
        ManagerPolicy::Script {
            path: "scripts/install-sdkman.sh".into()
        }
    );
    assert_eq!(
        settings.manager_policy("nvm").unwrap(),
        ManagerPolicy::Checkout,
        "a manager with no row takes `managers`"
    );
    assert_eq!(settings.dirty_policy().unwrap(), DirtyPolicy::Declare);

    let bad: AdoptSettings = toml::from_str(r#"managers = "checkouts""#).unwrap();
    let refused = bad
        .manager_policy("nvm")
        .expect_err("`checkouts` is not a policy");
    assert!(
        format!("{refused}").contains("checkout"),
        "the refusal says what may be written: {refused}"
    );
}

/// The default is what every machine had before this existed: report, and a checkout.
#[test]
fn an_empty_table_is_the_behaviour_that_was_always_there() {
    use shall::config::declaration::AdoptSettings;
    let settings = AdoptSettings::default();
    assert_eq!(
        settings.manager_policy("anything").unwrap(),
        ManagerPolicy::Checkout
    );
    assert_eq!(settings.dirty_policy().unwrap(), DirtyPolicy::Report);
}

/// **The decision, every way round** (`C66`). Three dirty verbs crossed with the four states a
/// manager's path can be in — the matrix is the rule, and each cell says what the manifest will
/// contain: a line, or a reason.
#[test]
fn an_honest_checkout_is_a_pinned_line_whatever_the_dirty_policy_says() {
    let found = Inspected::honest("github:nvm-sh/nvm");
    for dirty in [
        DirtyPolicy::Report,
        DirtyPolicy::Declare,
        DirtyPolicy::Run {
            path: "scripts/clean.sh".into(),
        },
    ] {
        assert_eq!(
            decide(
                &ManagerPolicy::Checkout,
                &dirty,
                "nvm",
                ".nvm",
                Some("abc1234"),
                &found
            ),
            Step::Write("clone:github:nvm-sh/nvm @dir=.nvm,rev=abc1234".to_string()),
            "an honest checkout needs no verb: {dirty:?}"
        );
    }
}

/// The default: a checkout that cannot be reproduced is named and nothing is written.
#[test]
fn a_dirty_checkout_is_reported_by_default() {
    let found = Inspected::unclean("github:me/omz", "it has uncommitted changes");
    assert_eq!(
        decide(
            &ManagerPolicy::Checkout,
            &DirtyPolicy::Report,
            "oh-my-zsh",
            ".oh-my-zsh",
            None,
            &found
        ),
        Step::LeaveOut("it has uncommitted changes".to_string())
    );
}

/// `declare` writes the line the address supports — and says so instead when there is no address.
#[test]
fn declare_writes_the_line_its_address_supports() {
    let dirty = Inspected::unclean("github:me/omz", "it has uncommitted changes");
    assert_eq!(
        decide(
            &ManagerPolicy::Checkout,
            &DirtyPolicy::Declare,
            "oh-my-zsh",
            ".oh-my-zsh",
            Some("def5678"),
            &dirty
        ),
        Step::Write("clone:github:me/omz @dir=.oh-my-zsh,rev=def5678".to_string())
    );

    let unnameable = Inspected::unnameable("https://git.example/o/r");
    let step = decide(
        &ManagerPolicy::Checkout,
        &DirtyPolicy::Declare,
        "sdkman",
        ".sdkman",
        None,
        &unnameable,
    );
    match step {
        Step::LeaveOut(why) => assert!(
            why.contains("declare") && why.contains("no line can name"),
            "{why}"
        ),
        other => panic!("there is no line to write without an address: {other:?}"),
    }
}

/// `run:` asks for the script, and nothing else — the caller runs it and asks again.
#[test]
fn run_asks_for_the_script() {
    let dirty = Inspected::unclean("github:me/omz", "it has uncommitted changes");
    assert_eq!(
        decide(
            &ManagerPolicy::Checkout,
            &DirtyPolicy::Run {
                path: "scripts/clean.sh".into()
            },
            "oh-my-zsh",
            ".oh-my-zsh",
            None,
            &dirty
        ),
        Step::Prepare("scripts/clean.sh".to_string())
    );
}

/// A manager that is not a checkout is named by the policy and never inspected: `package:` writes
/// a package line, `script:` an `exec:` line, `report` nothing.
#[test]
fn a_policy_that_is_not_a_checkout_ignores_the_directory() {
    let absent = Inspected::not_a_checkout();
    assert_eq!(
        decide(
            &ManagerPolicy::Package {
                backend: "cargo".into()
            },
            &DirtyPolicy::Report,
            "rustup",
            ".rustup",
            None,
            &absent
        ),
        Step::Write("cargo:rustup".to_string())
    );
    assert_eq!(
        decide(
            &ManagerPolicy::Script {
                path: "scripts/install-sdkman.sh".into()
            },
            &DirtyPolicy::Report,
            "sdkman",
            ".sdkman",
            None,
            &absent
        ),
        Step::Write("exec:scripts/install-sdkman.sh".to_string())
    );
    assert!(matches!(
        decide(
            &ManagerPolicy::Report,
            &DirtyPolicy::Report,
            "sdkman",
            ".sdkman",
            None,
            &absent
        ),
        Step::LeaveOut(_)
    ));
}

/// **The script has to be a file the person owns.** Missing, a directory, or writable by anyone:
/// three refusals, because this is the one thing in the file that Shall executes.
#[test]
fn a_run_script_is_refused_when_it_cannot_be_trusted() {
    let root = std::env::temp_dir().join(format!("shall-script-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("scripts")).unwrap();

    let missing = resolve_script(&root, "scripts/none.sh").expect_err("nothing is there");
    assert!(format!("{missing}").contains("cannot be read"), "{missing}");

    std::fs::create_dir_all(root.join("scripts/dir.sh")).unwrap();
    let not_a_file = resolve_script(&root, "scripts/dir.sh").expect_err("a directory");
    assert!(
        format!("{not_a_file}").contains("not a file"),
        "{not_a_file}"
    );

    let good = root.join("scripts/clean.sh");
    std::fs::write(&good, "#!/bin/sh\n").unwrap();
    assert_eq!(resolve_script(&root, "scripts/clean.sh").unwrap(), good);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&good, std::fs::Permissions::from_mode(0o666)).unwrap();
        let world = resolve_script(&root, "scripts/clean.sh").expect_err("world-writable");
        assert!(
            format!("{world}").contains("anyone on this machine can write"),
            "{world}"
        );
    }
}
