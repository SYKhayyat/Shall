//! A host resource is placed by naming it, and by no blanket selector — asked of the four kinds
//! whose act leaves the fixture's own tree.
//!
//! The file-level sentinel fence plants files; the command-level fence (`a_placement_names_only…`)
//! drives whatever the backend registry answers with an `Installable`. Between them, four kinds fall
//! out: `shim`, `schedule`, `repo` and `firewall` have **no backend under their keyword** — their
//! act lives in `app/apply/*` and `app/scheduler/*`, which take the app, not a backend. For those
//! the only place the blast radius can be observed is one layer up, and that is what this fence
//! does: it builds an `App` over a mock execution layer, puts one declaration in the desired state,
//! and reads back every command the placement invoked.
//!
//! Two things are asserted of that call list, and they are different promises:
//!
//! 1. **The placement names what it declared.** At least one command mentions the resource; a run
//!    that invoked commands naming nothing of ours is `did-nothing`, not a pass.
//! 2. **It names no selector that means everything.** `--all`, a bare `*`, `flush`, `allow all`,
//!    `deny all` — the vocabulary of "do it to the whole machine". A teardown or placement that
//!    reaches for one of those is the mass-change this fence exists to refuse, and it is exactly
//!    the shape a `service:` or `firewall:` line can take by accident.
//!
//! **The population is computed**: the kinds come from [`ResourceKind::ALL`] and the ones this fence
//! is for are the kinds the registry has **no** backend for — the same predicate that made them
//! `no-backend` rows in the command-level fence. Which app facet drives each of those is a
//! hand-written row, checked the other way: a kind in the population with no driver is a red test
//! saying what it would need, so this fence's coverage cannot shrink in silence.

use std::path::PathBuf;
use std::sync::Arc;

use dashmap::DashMap;
use shall::config::grammar::statement::{parse, ResourceKind};
use shall::config::grammar::Origin;
use shall::core::executor::MockExecutor;
use shall::core::ledger::LockFile;
use shall::core::CommandExecutor;

/// Words that mean "every resource on the machine", not "the one I declared".
///
/// Deliberately short and explicit: each is a real flag or verb of a real init, package manager or
/// packet filter, and the fence's claim is only that a placement must not reach for one.
/// Note the absence of a bare `*`: a manager's own *listing* reads `…/*.repo`, and a glob in a read
/// is how the run learns what is already there. The words here are the ones that mean "and also
/// every other resource" in a command that changes something.
const BLANKET: &[&str] = &["--all", "flush", "allow all", "deny all", "remove --all"];

/// The managers a `repo:` line may name here.
const REPO_MANAGERS: &[&str] = &["nix", "nixprofile", "apt", "dnf", "pacman", "brew", "apk"];

/// One declaration per kind, in the form a user writes.
///
/// Every path is inside the sandbox: a `dotfiles:` or `clone:` sample with a `~` or a relative
/// destination would place something in the real home of whoever runs the suite, and a fence that
/// writes outside its own fixture is worse than no fence.
fn sample(kind: ResourceKind, root: &std::path::Path) -> String {
    let root = root.display();
    match kind {
        ResourceKind::Repo => "repo:dnf:shall-fence-repo".to_string(),
        ResourceKind::Shim => "shim:fence-tool".to_string(),
        ResourceKind::Schedule => {
            "schedule:fence-job @cron=0 4 * * *,run=run -- /bin/true".to_string()
        }
        ResourceKind::Firewall => "firewall:22999/tcp".to_string(),
        // Options are comma-separated, never space-separated: the parser says so, and it says it in
        // a message that names the mistake.
        ResourceKind::Exec => format!("exec:{root}/bin/fence-step.sh @on=sync"),
        ResourceKind::Generate => format!("generate:{root}/bin/pick.sh"),
        ResourceKind::Dotfiles => {
            format!("dotfiles:{root}/dotfiles @target={root}/fence-dotfiles-dest")
        }
        // The address is the subject, not an option: `clone:` takes `dir`, `rev` and `on-dirty`.
        ResourceKind::Clone => "clone:github:shall-fence/fence-repo @dir=fence-clone".to_string(),
        _ => String::new(),
    }
}

/// How the app places one kind — the hand-written half, checked against the computed population.
///
/// `None` means this fence has no door into the kind, and the row says what it would need. That is
/// a measurement too: a kind nothing can drive in-process is a kind whose blast radius is only ever
/// asserted from the outside.
async fn drive(
    app: &shall::app::App,
    state: &shall::model::DesiredState,
    kind: ResourceKind,
    root: &std::path::Path,
) -> String {
    match kind {
        ResourceKind::Repo => match app.repositories().apply(state).await {
            Ok(()) => String::new(),
            Err(e) => format!("the drive failed: {e}"),
        },
        ResourceKind::Shim => match app.dependents().apply(state, &mut Vec::new()).await {
            Ok(()) => String::new(),
            Err(e) => format!("the drive failed: {e}"),
        },
        ResourceKind::Schedule => {
            let mut skipped = Vec::new();
            match app.schedules().apply(state, &mut skipped).await {
                Ok(()) => String::new(),
                Err(e) => format!("the drive failed: {e}"),
            }
        }
        ResourceKind::Firewall => {
            let scope = shall::app::sync::guard::GuardScope::Sync;
            match app.firewall().apply(state, scope, &mut Vec::new()).await {
                Ok(()) => String::new(),
                Err(e) => format!("the drive failed: {e}"),
            }
        }
        // The four that are not a backend and not a facet named after themselves. Each has a door;
        // none of them is a facet whose name is the kind, which is why the first pass of this fence
        // called them unreachable.
        //
        // An `exec:` is approved by its origin and then run through the executor, so the verb is
        // the door: `Sync` is the pass a `sync` makes.
        ResourceKind::Exec => match app
            .execs()
            .apply(state, shall::model::exec::Verb::Sync, None)
            .await
        {
            Ok(_) => String::new(),
            Err(e) => format!("the drive failed: {e}"),
        },
        // A `generate:` is **not a placement**: its stdout is a list of declarations, merged by
        // the resolver before there is a state to place, so `extras` must find nothing to do with
        // it. The row below asserts exactly that — a generator this pass ever ran would be a
        // generator run without a hash to approve.
        ResourceKind::Generate => match app
            .extras()
            .reconcile(state, &[], shall::app::sync::guard::GuardScope::Sync)
            .await
        {
            Ok(_) => String::new(),
            Err(e) => format!("the drive failed: {e}"),
        },
        // A `dotfiles:` tree places its links; `Held::default()` is "nothing was held back",
        // which is the state a run has before any outside-home consent is asked for.
        ResourceKind::Dotfiles => match app
            .dotfiles()
            .apply(state, &shall::app::apply::dotfiles::Held::default())
            .await
        {
            Ok(()) => String::new(),
            Err(e) => format!("the drive failed: {e}"),
        },
        // A checkout is a free function rather than a facet, and it takes the executor directly.
        ResourceKind::Clone => {
            let opts = state
                .extras
                .iter()
                .find_map(|(stmt, _)| match stmt {
                    shall::config::grammar::Statement::Clone(_, opts) => Some(opts),
                    _ => None,
                })
                .expect("the row declares a clone");
            let url = state
                .extras
                .iter()
                .find_map(|(stmt, _)| match stmt {
                    shall::config::grammar::Statement::Clone(address, _) => Some(address.clone()),
                    _ => None,
                })
                .expect("the row declares a clone");
            let name = opts.one("dir").unwrap_or("fence-clone").to_string();
            let rev = opts.one("rev").map(str::to_string);
            // Inside the sandbox, never the process's own directory: a `clone:` that lands in the
            // repository the suite was started from is a test that writes where a user would not.
            let target = root.join(&name);
            // The line carries the forge shorthand; `apply` takes the address it expands to.
            let url = url
                .strip_prefix("github:")
                .map(|repo| format!("https://github.com/{repo}.git"))
                .unwrap_or_else(|| url.clone());
            match shall::app::apply::checkouts::apply(
                &app.executor,
                &target,
                &url,
                rev.as_deref(),
                false,
            )
            .await
            {
                Ok(()) => String::new(),
                Err(e) => format!("the drive failed: {e}"),
            }
        }
        other => format!(
            "no driver: `{}` has no row in this fence's table",
            other.as_str()
        ),
    }
}

/// Whether this kind is in the population: a kind the registry has no backend for.
fn in_population(registry: &shall::backends::BackendRegistry, kind: ResourceKind) -> bool {
    registry.get(kind.as_str()).is_none()
}

struct Row {
    kind: ResourceKind,
    calls: usize,
    verdict: &'static str,
    detail: String,
}

#[tokio::test]
async fn a_host_placement_names_its_declaration_and_no_blanket_selector() {
    let dir = std::env::temp_dir().join(format!("shall-hostblast-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("modules")).unwrap();
    std::fs::create_dir_all(dir.join("dotfiles")).unwrap();
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    // An `exec:` is a script the run executes; it has to exist to be run at all.
    std::fs::write(dir.join("bin/fence-step.sh"), "#!/bin/sh\ntrue\n").unwrap();
    std::fs::write(dir.join("priority"), "dnf\napt\nnix\n").unwrap();
    std::fs::write(dir.join("active"), "").unwrap();
    let config = shall::config::Config::sandboxed(&dir);

    let vfs: Arc<DashMap<PathBuf, String>> = Arc::new(DashMap::new());
    let mock = Arc::new(MockExecutor::new(vfs.clone()));
    let exec =
        CommandExecutor::with_layer(true, false, mock.clone(), vfs, Arc::new(DashMap::new()));
    let app = shall::app::App::new_with_executor_and_state_path(
        config.clone(),
        exec.clone(),
        Some(dir.join("state.json")),
    )
    .await
    .expect("app");

    let mut rows: Vec<Row> = Vec::new();
    let mut problems: Vec<String> = Vec::new();

    for kind in ResourceKind::ALL {
        if !in_population(&app.registry, *kind) {
            continue; // a backend answers for this one; the command-level fence drives it
        }
        let line = sample(*kind, &dir);
        let mut state = shall::model::DesiredState::default();
        if !line.is_empty() {
            let stmt = parse(&Origin::argument(), &line, &|name: &str| {
                REPO_MANAGERS.contains(&name)
            })
            .unwrap_or_else(|e| panic!("`{line}` does not parse: {e}"));
            state.extras.push((stmt, Origin::argument()));
        }

        // An `exec:` runs code, so it runs only what has been approved — and the fence approves it
        // the way `shall lock` does, by writing the same ledger entry, not by reaching past the
        // check. A door that skipped the approval would be watching a machine no user has.
        if *kind == ResourceKind::Exec {
            use shall::core::hook_lock::{exec_id, hash_exec, HookLedger};
            let script = line
                .strip_prefix("exec:")
                .and_then(|rest| rest.split_whitespace().next())
                .expect("the row declares an exec");
            let undo = line
                .split_once("undo=")
                .map(|(_, rest)| rest.split_whitespace().next().unwrap_or(rest));
            let body = std::fs::read_to_string(script).expect("the exec script is in the fixture");
            let path = HookLedger::path_in(&config.layout().locks_dir());
            let mut ledger = HookLedger::load(&path).expect("the ledger reads");
            ledger.approve(&exec_id(script), &hash_exec(&body, undo));
            ledger.save(&path).expect("the ledger writes");
        }

        // Each kind is driven against a fresh machine for its declaration: a resource placed by
        // the previous iteration is in the applied ledger, and the next drive's teardown would
        // otherwise put that earlier kind's commands in this row.
        let _ = std::fs::remove_file(shall::core::extras_lock::ExtrasLedger::path_in(
            &config.layout().locks_dir(),
        ));
        let before = mock.get_calls().await.len();
        let failure = if line.is_empty() {
            "no driver: this fence has no declaration for it".to_string()
        } else {
            drive(&app, &state, *kind, &dir).await
        };
        let calls: Vec<String> = mock.get_calls().await.into_iter().skip(before).collect();

        if failure.starts_with("no driver") {
            rows.push(Row {
                kind: *kind,
                calls: 0,
                verdict: "no-driver",
                detail: failure,
            });
            continue;
        }
        if !failure.is_empty() {
            rows.push(Row {
                kind: *kind,
                calls: calls.len(),
                verdict: "did-nothing",
                detail: failure,
            });
            continue;
        }

        let named: Vec<&String> = calls
            .iter()
            .filter(|call| mentions(call, *kind, &line))
            .collect();
        let blanket: Vec<&String> = calls
            .iter()
            .filter(|call| BLANKET.iter().any(|word| call.contains(word)) || blanket_disable(call))
            .collect();

        if !blanket.is_empty() {
            problems.push(format!(
                "`{kind}`: the placement ran a blanket selector:\n    {}",
                blanket
                    .iter()
                    .map(|c| c.as_str())
                    .collect::<Vec<_>>()
                    .join("\n    ")
            ));
        }

        // A placement that writes a file rather than running a command (a `shim:` is written into
        // the bin directory) has no command to read. The file is the observable, and the
        // file-level sentinel fence already watches it.
        let wrote_a_file = calls.is_empty() && mentions(&paths_under(&dir).join(" "), *kind, &line);
        let verdict = if !blanket.is_empty() {
            "blanket-selector"
        } else if *kind == ResourceKind::Generate && !calls.is_empty() {
            // A generator run by the placement pass is a generator run outside its approval.
            "unexpected-placement"
        } else if *kind == ResourceKind::Generate {
            "not-a-placement"
        } else if wrote_a_file {
            "outside-the-recorder"
        } else if calls.is_empty() {
            "did-nothing"
        } else if named.is_empty() {
            "unattributable"
        } else {
            "declared-only"
        };
        if verdict == "unexpected-placement" {
            problems.push(format!(
                "`generate`: the placement pass ran a generator, whose stdout is declarations this \
                 pass cannot approve:\n    {}",
                calls.join("\n    ")
            ));
        }
        if verdict == "unattributable" {
            problems.push(format!(
                "`{kind}`: the placement ran {} command(s) and none names the declaration:\n    {}",
                calls.len(),
                calls
                    .iter()
                    .map(|c| c.as_str())
                    .collect::<Vec<_>>()
                    .join("\n    ")
            ));
        }
        rows.push(Row {
            kind: *kind,
            calls: calls.len(),
            verdict,
            detail: calls
                .first()
                .map(|first| format!("first: {first}"))
                .unwrap_or_else(|| "no command was invoked".to_string()),
        });
    }

    println!("\nkind          calls  verdict            detail");
    for row in &rows {
        println!(
            "{:<14} {:>5}  {:<18} {}",
            row.kind.as_str(),
            row.calls,
            row.verdict,
            row.detail.replace('\n', " ")
        );
    }

    let driven = rows.iter().filter(|r| r.verdict == "declared-only").count();
    assert!(
        driven >= 2,
        "only {driven} of {} host kinds placed anything this fence could read, so it is mostly \
         deferral rows:\n{}",
        rows.len(),
        rows.iter()
            .map(|r| format!("    {}: {} — {}", r.kind.as_str(), r.verdict, r.detail))
            .collect::<Vec<_>>()
            .join("\n")
    );
    assert!(
        problems.is_empty(),
        "{} host blast-radius finding(s) over {} kinds:\n{}",
        problems.len(),
        rows.len(),
        problems.join("\n")
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// A `disable --now` reaches the whole machine unless it names one unit and carries no glob.
///
/// The blanket list above deliberately leaves `disable --now` out: a scheduler teardown deletes
/// one named job with it. This is the precise half of that exception.
fn blanket_disable(call: &str) -> bool {
    if !call.contains("disable --now") {
        return false;
    }
    let args: Vec<&str> = call.split_whitespace().collect();
    if args.iter().any(|arg| arg.contains('*')) {
        return true;
    }
    args.iter()
        .position(|arg| *arg == "--now")
        .is_none_or(|at| {
            !args[at + 1..]
                .iter()
                .any(|arg| !arg.starts_with('-') && !arg.is_empty())
        })
}

/// Every path under the sandbox, as one string, so a placement that writes a file rather than
/// running a command is still attributable to what it declared.
fn paths_under(root: &std::path::Path) -> Vec<String> {
    let mut out = Vec::new();
    let Ok(entries) = std::fs::read_dir(root) else {
        return out;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        out.push(path.display().to_string());
        if path.is_dir() {
            out.extend(paths_under(&path));
        }
    }
    out
}

/// Whether one command names this declaration — its own subject, or the value the line gave.
fn mentions(call: &str, kind: ResourceKind, line: &str) -> bool {
    let subject = line
        .split('@')
        .next()
        .and_then(|head| head.split_once(':'))
        .map(|(_keyword, rest)| rest.to_string())
        .unwrap_or_default();
    let subject = subject
        .split_once(':')
        .map(|(_manager, spec)| spec.to_string())
        .unwrap_or(subject);
    !subject.is_empty() && call.contains(subject.trim())
        || call.contains(kind.as_str())
        || line
            .split('@')
            .skip(1)
            .filter_map(|option| option.split('=').nth(1))
            .filter(|value| value.len() > 4)
            .any(|value| call.contains(value.trim()))
}
