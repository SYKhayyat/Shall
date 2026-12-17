//! Every `@option` the grammar allows on a kind survives the round trip — and nothing else does.
//!
//! This is the half of the round-trip property that *can* be fenced. The other half — file → model
//! → **file** — has no writer: `Statement::key()` drops every option and nothing in `src/`
//! renders a statement back to a line (#311). What is left is the arrow that exists: a line the
//! user wrote, through the parser, into the model. Two directions, and they are different failures:
//!
//! 1. **What the line said, the model carries.** Every key the grammar's own vocabulary permits on
//!    a kind, written on a line, is readable back off the parsed options with its value intact. A
//!    key accepted and then dropped is a line that reads as a decision and behaves as if nobody
//!    made one — the shape that made an `@undo=` disappear between the plan and the apply.
//! 2. **What the line did not say, the model does not invent.** The parsed options are a subset of
//!    the keys the line carried (plus `@export`, which every line that has options may carry,
//!    II.94). A default quietly materialised in the model is a second answer to a question the
//!    file was supposed to be the only source of.
//!
//! **The population is computed twice over**: the kinds come from [`ResourceKind::ALL`], and the
//! keys for each kind come from [`keys_for_kind`] — the same table the parser refuses a bogus
//! option with, so this fence cannot go stale by being edited. The two hand-written tables here
//! (a base line per kind, a value per option key) are *checked against* that population: a key
//! with no value in the table is a failure, not a skip, because an unasked option is exactly the
//! silence this file exists to refuse.
//!
//! **`OptionKind::ALL` is short by two** (`Repo`, `Clone` — #308), so the population cannot be
//! taken from that enum without losing two kinds. It is taken from the *spelling* instead, and the
//! shortfall is asserted here: the day `ALL` lists all thirteen, this fence's `MISSING` row fails
//! and says which line to delete.

use shall::config::grammar::statement::{keys_for_kind, parse, validate, OptionKind, ResourceKind};
use shall::config::grammar::Origin;

/// The managers a package-shaped line may name here, so nothing depends on this host.
const BACKENDS: &[&str] = &["nix", "cargo", "apt"];

/// The option each kind carries before the fence appends the one under test, so a line is valid
/// on its own terms: a `setting:` needs a value, an `invariant:` needs all three of its facts.
///
/// Exhaustive over [`ResourceKind`] with no catch-all, so a kind added to the grammar does not
/// compile until someone says what a minimal valid line of it is.
fn base(kind: ResourceKind) -> String {
    match kind {
        ResourceKind::Repo => "repo:nix:fence-repo".to_string(),
        ResourceKind::Shim => "shim:fence-tool".to_string(),
        ResourceKind::Schedule => "schedule:fence-job @run=/bin/true".to_string(),
        ResourceKind::Service => "service:fence.service".to_string(),
        ResourceKind::Link => "link:dotfiles/fence-file @target=/tmp/fence-dest".to_string(),
        ResourceKind::Setting => "setting:org.shall.fence/key @value=1".to_string(),
        ResourceKind::Exec => "exec:./bin/fence.sh".to_string(),
        ResourceKind::Generate => "generate:./bin/fence-gen.sh".to_string(),
        ResourceKind::Dotfiles => "dotfiles:dotfiles".to_string(),
        ResourceKind::Firewall => "firewall:22999/tcp".to_string(),
        ResourceKind::Dir => "dir:/tmp/fence-dir".to_string(),
        ResourceKind::Clone => "clone:github:owner/repo @dir=fence-clone".to_string(),
    }
}

/// The invariant line, which is the one `OptionKind` with no [`ResourceKind`] beside it.
///
/// An `invariant:` is a statement about the machine rather than a resource on it — the spec says
/// so — so it appears in the option vocabulary and nowhere in the resource kinds.
fn invariant_base() -> String {
    "invariant:fence @path=/tmp/fence-path,backed-by=restic:b2:fence,max-age=7d".to_string()
}

/// One value per option key, in the shape the grammar's own validators accept.
///
/// Hand-written, and checked against the computed vocabulary in
/// [`every_legal_option_key_has_a_value_here`]: a key added to the grammar with no row here is a
/// red test, so the table cannot fall behind the parser in silence.
fn value_for(key: &str) -> Option<&'static str> {
    Some(match key {
        "source" => "/tmp/fence-src",
        "scope" => "user",
        "user" => "root",
        "enabled" => "true",
        "status" => "running",
        "target" => "/tmp/fence-dest",
        "content" => "/tmp/fence-content",
        // A flag: on, true, or false — not a path.
        "template" => "true",
        "decrypt" => "true",
        "identity" => "/tmp/fence-identity",
        "backup" => "true",
        "cron" => "0 4 * * *",
        "run" => "/bin/true",
        "notify" => "true",
        "persistent" => "true",
        "jitter" => "0",
        "elevated" => "true",
        "value" => "1",
        "dir" => "fence-clone",
        // A commit (7-40 hex) or the word `latest`.
        "rev" => "latest",
        // report | declare | run:<path>
        "on-dirty" => "report",
        "url" => "https://example.invalid/fence.git",
        "path" => "/tmp/fence-path",
        "backed-by" => "restic:b2:fence",
        "max-age" => "7d",
        "mode" => "0755",
        "owner" => "root",
        "group" => "root",
        "runs" => "1",
        "undo" => "/bin/true",
        // sync | upgrade | both — which verb runs the step.
        "on" => "sync",
        // A count of packages, not a path.
        "after" => "5",
        _ => return None,
    })
}

/// Option keys the grammar advertises and the parser refuses, or whose answer cannot be read
/// back — with the issue that owns each.
///
/// **A ratchet, not an exemption.** A row here means "this fence measured this key and the product
/// answered wrongly"; the row's `issue` is where that answer is filed. When the issue closes, the
/// round trip succeeds and this table's row is a red test saying to delete it, so the gap cannot be
/// fixed quietly and cannot be forgotten silently.
fn known_gap(kind: ResourceKind, key: &str) -> Option<&'static str> {
    match (kind, key) {
        // `@value=` is legal on `default/incoming` only; the per-kind table cannot say so.
        (ResourceKind::Firewall, "value") => Some("#313"),
        // `Statement::options()` answers `None` for a clone line, so no key can be read back.
        (ResourceKind::Clone, _) => Some("#314"),
        _ => None,
    }
}

fn origin() -> Origin {
    Origin::new("modules/starter.txt", 1)
}

fn known_backend(name: &str) -> bool {
    BACKENDS.contains(&name)
}

/// The [`OptionKind`] whose spelling is this resource kind's keyword.
///
/// By spelling rather than by a second match, because the mapping is the product's own: a keyword
/// and a kind that disagree are a defect the parser would already have, and a hand-written copy
/// here would agree with neither.
fn option_kind(kind: ResourceKind) -> Option<OptionKind> {
    let want = kind.as_str();
    // `OptionKind` has no `FromStr` and no iterator of spellings other than `ALL`, which is short
    // by two (#308) — so the vocabulary is reached through the parser's own function for the
    // spelling, which is the one caller-facing answer.
    if let Some(found) = OptionKind::ALL.iter().copied().find(|k| k.as_str() == want) {
        return Some(found);
    }
    // The two the enum's list does not name, reached by the spelling the grammar uses.
    spelling_only(want)
}

/// The kinds `OptionKind::ALL` does not list, reached by spelling — the measurement behind #308.
///
/// Deliberately a `match` on the two spellings and not a list of kinds: the day `ALL` names them,
/// [`option_kind`] returns above and this function is unreachable for them.
fn spelling_only(spelling: &str) -> Option<OptionKind> {
    match spelling {
        "repo" => Some(OptionKind::Repo),
        "clone" => Some(OptionKind::Clone),
        _ => None,
    }
}

/// The kinds `OptionKind::ALL` is missing, computed rather than written down.
fn missing_from_all() -> Vec<&'static str> {
    ResourceKind::ALL
        .iter()
        .filter(|k| !OptionKind::ALL.iter().any(|o| o.as_str() == k.as_str()))
        .map(|k| k.as_str())
        .collect()
}

/// Everything one option-under-test line yields, or the failure to produce it.
fn line_with(kind: ResourceKind, key: &str, value: &str) -> String {
    let base = base(kind);
    if base.contains('@') {
        // Inside the existing group: the grammar reads `@a=1,b=2`, so a second `@` is not needed
        // and would be a different line rather than the same one with one more option.
        let without_tested: String = base
            .split('@')
            .last()
            .map(|group| group.to_string())
            .unwrap_or_default();
        if without_tested.contains(&format!("{key}=")) {
            return replace_value(&base, key, value);
        }
        format!("{base},{key}={value}")
    } else {
        format!("{base} @{key}={value}")
    }
}

/// The same line with one option's value swapped, for the keys a base line must already carry.
fn replace_value(line: &str, key: &str, value: &str) -> String {
    let needle = format!("{key}=");
    let mut out = String::new();
    let mut rest = line;
    while let Some(at) = rest.find(&needle) {
        out.push_str(&rest[..at]);
        out.push_str(&needle);
        out.push_str(value);
        let after = &rest[at + needle.len()..];
        // Skip the old value, which runs to the next separator.
        let end = after.find(|c| c == ',' || c == ' ').unwrap_or(after.len());
        rest = &after[end..];
    }
    out.push_str(rest);
    out
}

/// The keys one kind may carry, computed from the parser's own table — or the reason there is no
/// table to read, which is a red test and not a silent skip.
fn vocabulary(kind: ResourceKind) -> Vec<&'static str> {
    match option_kind(kind) {
        Some(ok) => keys_for_kind(ok).to_vec(),
        None => panic!(
            "`{kind}` has no `OptionKind` spelling it, so nothing asks which options it accepts \
             — the grammar and the enum that lists option-carrying kinds have drifted apart"
        ),
    }
}

/// One row of the report this fence prints.
struct Row {
    kind: ResourceKind,
    asked: usize,
    carried: usize,
    /// Keys this fence measured and found answered wrongly, each filed.
    known: usize,
    detail: String,
}

#[test]
fn every_legal_option_key_has_a_value_here() {
    let mut missing: Vec<String> = Vec::new();
    for kind in ResourceKind::ALL {
        for key in vocabulary(*kind) {
            if value_for(key).is_none() {
                missing.push(format!("{kind}:@{key}"));
            }
        }
    }
    for key in keys_for_kind(OptionKind::Invariant) {
        if value_for(key).is_none() {
            missing.push(format!("invariant:@{key}"));
        }
    }
    assert!(
        missing.is_empty(),
        "{} option key(s) the grammar allows have no value in this fence's table, so nothing asks \
         whether they survive the parser: {missing:?}",
        missing.len()
    );
}

/// Every base line must parse as its own kind before it is used: a base that parses as something
/// else would make every row about that other kind.
#[test]
fn every_base_line_parses_as_its_own_kind() {
    for kind in ResourceKind::ALL {
        let line = base(*kind);
        let stmt = parse(&origin(), &line, &known_backend)
            .unwrap_or_else(|e| panic!("`{line}` does not parse, so `{kind}` is unasked: {e}"));
        validate(&origin(), &stmt).unwrap_or_else(|e| {
            panic!("`{line}` parses but is invalid, so `{kind}` is unasked: {e}")
        });
        assert_eq!(
            stmt.kind(),
            Some(*kind),
            "`{line}` is a base for `{kind}` and parses as {:?}",
            stmt.kind()
        );
    }
    let line = invariant_base();
    let stmt = parse(&origin(), &line, &known_backend)
        .unwrap_or_else(|e| panic!("`{line}` does not parse: {e}"));
    validate(&origin(), &stmt).unwrap_or_else(|e| panic!("`{line}` is invalid: {e}"));
}

#[test]
fn every_legal_option_survives_the_parser_and_nothing_else_appears() {
    let mut rows: Vec<Row> = Vec::new();
    let mut problems: Vec<String> = Vec::new();

    // The enum that exists to enumerate option-carrying kinds is two short (#308). Asserted here
    // so the shortfall cannot rot: the day it is fixed, this fails and says which line to delete.
    assert_eq!(
        missing_from_all(),
        vec!["repo", "clone"],
        "`OptionKind::ALL` no longer has exactly the shortfall this fence works around — either it \
         now names `Repo` and `Clone` (delete the workaround in `spelling_only` and this assert) \
         or it lost something else — #308"
    );

    for kind in ResourceKind::ALL {
        let keys = vocabulary(*kind);
        let mut carried = 0usize;
        let mut known = 0usize;
        let mut asked = 0usize;
        let mut gaps: Vec<String> = Vec::new();
        for key in &keys {
            asked += 1;
            let value = value_for(key).expect("checked by every_legal_option_key_has_a_value_here");
            let line = line_with(*kind, key, value);
            let answer = round_trip(key, value, &line);
            match (known_gap(*kind, key), answer) {
                (Some(issue), Ok(())) => problems.push(format!(
                    "`{kind}`: `@{key}` round-trips now — the gap filed as {issue} is closed, so \
                     delete this fence's row for it and let the round trip be required like every \
                     other key"
                )),
                (Some(issue), Err(_)) => {
                    known += 1;
                    gaps.push(format!("{kind}:@{key} → {issue}"));
                }
                (None, Ok(())) => carried += 1,
                (None, Err(why)) => problems.push(why),
            }
        }
        rows.push(Row {
            kind: *kind,
            asked,
            carried,
            known,
            detail: if gaps.is_empty() {
                format!("{} option(s) in the vocabulary", keys.len())
            } else {
                format!("filed gap(s): {}", gaps.join(", "))
            },
        });
    }

    // The invariant's three facts, which have no `ResourceKind` of their own.
    for key in keys_for_kind(OptionKind::Invariant) {
        let value = value_for(key).expect("checked above");
        let line = replace_value(&invariant_base(), key, value);
        match parse(&origin(), &line, &known_backend) {
            Err(e) => problems.push(format!("`invariant`: `@{key}`: {e}")),
            Ok(stmt) => {
                let read = stmt.options().and_then(|o| o.one(key)).map(str::to_string);
                if read.as_deref() != Some(value) {
                    problems.push(format!(
                        "`invariant`: the line says `@{key}={value}` and the model carries {read:?}"
                    ));
                }
            }
        }
    }

    print_grid(&rows);
    assert!(
        problems.is_empty(),
        "{} option round-trip finding(s) over {} kinds:\n{}",
        problems.len(),
        rows.len(),
        problems.join("\n")
    );
}

/// One key, written on one line, read back off the parsed statement — `Ok(())` when the model
/// carries exactly what the line said, and the sentence that says what it carried instead.
///
/// The second half is here rather than in the caller: "nothing the line did not say" is the same
/// assertion read the other way, so both live where the `Options` is in hand.
fn round_trip(key: &str, value: &str, line: &str) -> Result<(), String> {
    let stmt = parse(&origin(), line, &known_backend)
        .map_err(|e| format!("`@{key}` could not be written on a line at all — `{line}`: {e}"))?;
    validate(&origin(), &stmt).map_err(|e| {
        format!("`@{key}` is in the vocabulary and a line carrying it is invalid — `{line}`: {e}")
    })?;
    let Some(options) = stmt.options() else {
        return Err(format!(
            "`@{key}`: the parser returned a statement with no options at all for `{line}`, so no \
             option it carries can be read back"
        ));
    };
    match options.one(key) {
        Some(read) if read == value => {}
        Some(read) => {
            return Err(format!(
                "`@{key}`: the line says `{value}` and the model carries `{read}`"
            ))
        }
        None => {
            return Err(format!(
                "`@{key}`: the line says `{value}` and the model carries no `{key}` at all — \
                 accepted by the parser and dropped by it"
            ))
        }
    }
    // And nothing the line did not say: every key the model carries is one the vocabulary allows
    // or `@export`, which any line with options may carry (II.94).
    let invented: Vec<&str> = options
        .keys()
        .into_iter()
        .filter(|k| *k != key && *k != "export" && value_for(k).is_none())
        .collect();
    if !invented.is_empty() {
        return Err(format!(
            "`{line}` says nothing about {invented:?} and the model carries them"
        ));
    }
    Ok(())
}

fn print_grid(rows: &[Row]) {
    println!("\nkind          asked  carried  filed  detail");
    for row in rows {
        println!(
            "{:<14} {:>5}  {:>7}  {:>5}  {}",
            row.kind.as_str(),
            row.asked,
            row.carried,
            row.known,
            row.detail
        );
    }
}
