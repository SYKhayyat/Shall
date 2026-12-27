//! Reading the settings somebody changed, as one file.
//!
//! **Split out of `adopt` on 2026-12-07, when the crawl reached two thousand lines.** One file
//! was holding two subjects: what a person installed, and what the machine's own stores say is in
//! force. The crawl kept the first; each store keeps its reading here, beside the adapter table it
//! drives (`backends/setting.rs`), so "where does a `setting:` line come from" is one file.

use super::{
    AdoptScope, Adopter, ChannelKind, DeclaredOutside, Discovery, SettingLine, Skipped, Unanswered,
};
use crate::core::Package;

/// The settings somebody changed, offered as `setting:` lines (C43).
///
/// **The question is not "what does this store hold" but "which of its keys are
/// decisions"**, and only one of those has an honest answer. dconf stores a value only when
/// it differs from the schema's own default, so its dump is the list of changes; a store
/// that can only list every key (`windows-registry`) has no baseline to compare against and
/// is reported instead of enumerated — a default nobody changed is not a declaration.
///
/// A value that cannot be written into `@value=` without changing what it means is not
/// offered: `@` starts an option, `,` separates two, and a space is refused by the grammar
/// outright, so `'Cantarell 11'` and a fresh-file list both arrive as their own reason
/// rather than as a line that would set something else.
pub(super) async fn discover(
    adopter: &Adopter,
    found: &mut Discovery,
    declared: &DeclaredOutside,
    scope: &AdoptScope,
) {
    use crate::backends::setting as table;

    let all = table::adapters(table::user_adapters(&adopter.config));
    let present = |cmd: &str| adopter.executor.command_exists_sync(cmd);
    let usable: Vec<&table::SettingAdapter> = all
        .iter()
        .filter(|a| {
            a.os.as_deref().is_none_or(|os| os == std::env::consts::OS) && present(&a.detect)
        })
        .collect();

    if usable.is_empty() {
        let known: Vec<&str> = all.iter().map(|a| a.name.as_str()).collect();
        found.skipped_backends.push((
            "setting".to_string(),
            format!(
                "no settings store Shall knows is on this machine (it looked for {}), so no \
                 setting is reported — a store nobody found holds nothing to leave alone",
                known.join(", ")
            ),
        ));
        return;
    }

    let mut offered = 0usize;
    for adapter in usable {
        let commands = adapter.changed_commands();
        if commands.is_empty() {
            // The store is here but cannot say which of its keys a person chose. That is an
            // answer about the store, so it is reported once rather than per key.
            found.skipped_backends.push((
                adapter.name.clone(),
                "cannot say which of its keys somebody changed, so none is offered — \
                 every key a store holds is not a list of decisions"
                    .to_string(),
            ));
            continue;
        }

        // One command for a store that answers for the whole machine, one per domain for a
        // store that reads a domain at a time (`defaults`, #213). Both dialects arrive here as
        // `(schema, key)` pairs, so what follows does not care which was asked.
        let mut changed: Vec<(String, String)> = Vec::new();
        let mut containers: Vec<(String, String)> = Vec::new();
        let mut unreadable: Vec<String> = Vec::new();
        for (domain, argv) in &commands {
            let Some((program, args)) = argv.split_first() else {
                continue;
            };
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            let output = match adopter.executor.run_output(program, &refs, false).await {
                Ok(out) => out,
                Err(e) => {
                    // Said per domain and then carried on: one domain this account never wrote
                    // is not a reason to stop reading the rest.
                    unreadable.push(format!(
                        "`{}` could not be read ({}), so no setting is offered from that \
                         domain — a domain that could not be read is not an empty one",
                        argv.join(" "),
                        e
                    ));
                    continue;
                }
            };
            match adapter.changed_shape {
                table::ChangedShape::DconfKeyfile => changed.extend(table::changed_keys(&output)),
                table::ChangedShape::Plist => {
                    let domain = domain.as_deref().unwrap_or_default();
                    let (kept, refused) = table::plist_changed_keys(domain, &output);
                    changed.extend(kept);
                    // Kept with their domain: the printout names a key without repeating which
                    // domain it came from, and both the refusal's name and its withhold check
                    // need the pair.
                    containers.extend(refused.into_iter().map(|key| (domain.to_string(), key)));
                }
            }
        }

        for reason in unreadable {
            found
                .skipped_backends
                .push((adapter.name.clone(), reason.clone()));
            found.unanswered.push(Unanswered {
                channel: "setting".to_string(),
                kind: ChannelKind::Setting,
                reason,
            });
        }

        if found.settings_source.is_none() {
            // A store that answers for the whole machine quotes one command; one that reads a
            // domain at a time names the domains, because `defaults read {schema}` is not what
            // was run and a reader checking the manifest would find no such command.
            let over = if adapter.domains.is_empty() {
                String::new()
            } else {
                format!(" over {}", adapter.domains.join(", "))
            };
            found.settings_source = Some(format!(
                "{} — `{}`{}",
                adapter.name,
                adapter.changed.join(" "),
                over
            ));
        }

        // A value the dialect could not carry is named rather than dropped: a dock's list of
        // applications is a real preference that no `setting:` line can state, and a reader
        // that simply omitted it would leave somebody hunting for a key that is there.
        for (schema, key) in containers {
            let name = SettingLine {
                schema: schema.clone(),
                key: key.clone(),
                value: String::new(),
            }
            .name();
            // Privacy first: a key whose *name* is a path or an account is private whatever its
            // value is, and the word is the reason a reader can act on. The shape of the value
            // is the weaker claim, so it is only reached when nothing is withheld.
            let reason = match adapter.withheld_by(&schema, &key) {
                Some(word) => format!(
                    "its name carries `{}`, which is a path or an account rather than a \
                     preference — a value like that does not survive the next machine",
                    word
                ),
                None => "its value is a list or a dictionary rather than one value, so no \
                         `setting:` line can carry it — the key is read from the store and \
                         left as it is"
                    .to_string(),
            };
            found.skipped.push(Skipped {
                reason,
                package: Package::new(name, "setting"),
                declared_package: false,
            });
        }

        for (schema, key) in changed {
            if !scope.schemas.is_empty()
                && !scope
                    .schemas
                    .iter()
                    .any(|s| schema == *s || schema.starts_with(&format!("{}.", s)))
            {
                continue;
            }
            let line = SettingLine {
                schema: schema.clone(),
                key: key.clone(),
                value: String::new(),
            };
            if let Some((_, file)) = declared.settings.iter().find(|(n, _)| *n == line.name()) {
                found.skipped.push(Skipped {
                    reason: format!("you already declare it, in {}", file),
                    package: Package::new(line.name(), "setting"),
                    declared_package: false,
                });
                continue;
            }
            if let Some(word) = adapter.withheld_by(&schema, &key) {
                found.skipped.push(Skipped {
                    reason: format!(
                        "its name carries `{}`, which is a path or an account rather than a \
                         preference — a value like that does not survive the next machine",
                        word
                    ),
                    package: Package::new(line.name(), "setting"),
                    declared_package: false,
                });
                continue;
            }

            // The value is read back rather than lifted out of the dump: the store's own read
            // command is what `setting:` writes through, so the spelling offered here is the
            // spelling a sync would compare against.
            let (prog, read_args) =
                adapter.read_command(crate::model::scope::Scope::User, &schema, &key);
            let refs: Vec<&str> = read_args.iter().map(String::as_str).collect();
            let value = match adopter.executor.run_output(&prog, &refs, false).await {
                Ok(v) => v.trim().to_string(),
                Err(e) => {
                    found.skipped.push(Skipped {
                        reason: format!("`{}` could not read it ({})", prog, e),
                        package: Package::new(line.name(), "setting"),
                        declared_package: false,
                    });
                    continue;
                }
            };
            if value.is_empty() {
                continue;
            }
            // The grammar decides, not this loop: a value that does not come back out of
            // `declared_as` exactly as it went in has no line, and one is never invented for
            // it — a `setting:` line that sets something else is worse than a missing line.
            let spelled = crate::config::grammar::declared_as(
                Some("setting"),
                &line.name(),
                &[("value", value.as_str())],
            );
            let Some(text) = spelled.line() else {
                found.skipped.push(Skipped {
                    reason: format!(
                        "no `setting:` line can carry its value — it holds {}, so writing it \
                         as a line would set something else",
                        what_the_value_holds(&value)
                    ),
                    package: Package::new(line.name(), "setting"),
                    declared_package: false,
                });
                continue;
            };
            // Before the limit, and the limit does not end the loop: the manifest is rewritten
            // whole, so a line it already holds that this run stopped short of would be deleted.
            if declared.manifest_says(text) {
                found.rewritten.settings.push(SettingLine { value, ..line });
                continue;
            }
            if offered >= super::MAX_SETTINGS {
                found.settings_truncated = true;
                continue;
            }
            offered += 1;
            found.settings.push(SettingLine { value, ..line });
        }
    }

    found.settings.sort_by_key(|s| s.name());
    found.rewritten.settings.sort_by_key(|s| s.name());
}

/// What a value the line could not carry is holding, named for the manifest (C43).
///
/// **This describes; it does not decide.** Whether a value survives the line is answered by the
/// grammar's own round trip (`declared_as`), because the option rules are subtle in exactly the
/// way a second implementation gets wrong: a space is legal inside a value (`'Cantarell 11'` is
/// a real GNOME font), a comma is not, and ` x@hold` is read as a spliced option while
/// `'User@example.com'` is a value. A hand-written gate here rejected every font setting until
/// the round trip was put in charge, which is the family this repo keeps meeting.
fn what_the_value_holds(value: &str) -> String {
    if value.contains(',') {
        "a comma — the next option begins inside the value".to_string()
    } else if value.contains(" #") || value.starts_with('#') {
        "a `#` — the rest of the line is read as a comment".to_string()
    } else if value.contains(" @") {
        "a space before an `@` — the tail is read as another option".to_string()
    } else {
        "characters the option grammar cannot carry".to_string()
    }
}
