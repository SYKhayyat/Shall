//! Reading the perimeter, as one file.
//!
//! **Split out of `adopt` on 2026-12-07, when the crawl reached two thousand lines.** One file
//! was holding two subjects: what a person installed, and what the machine's own stores say is in
//! force. The crawl kept the first; each store keeps its reading here, beside the adapter table it
//! drives (`backends/firewall.rs`), so "where does a `firewall:` line come from" is one file.

use super::{AdoptScope, Adopter, DeclaredOutside, Discovery, FirewallRule, Skipped, Unanswered};
use crate::core::Package;
use tracing::warn;

/// The perimeter this machine enforces, offered as `firewall:` lines (C39, II.99).
///
/// **The lockout check is not this half's job.** `adopt` writes the file; `would_close_session`
/// and the guard stand between a declaration and the machine. So a rule is offered for every
/// rule the firewall reports — and the one thing this will not do is invent a default policy
/// the firewall cannot state, because a default written from a guess is the single line that
/// makes a machine unreachable from the far end of the connection typing it.
pub(super) async fn discover(
    adopter: &Adopter,
    found: &mut Discovery,
    declared: &DeclaredOutside,
    scope: &AdoptScope,
) {
    use crate::backends::firewall as table;
    use crate::model::firewall::{Direction, Rule};

    let all = table::adapters(table::user_rows(&adopter.config));
    let present = |cmd: &str| adopter.executor.command_exists_sync(cmd);
    let Some(adapter) = table::detect(&all, &present) else {
        let known: Vec<&str> = all.iter().map(|a| a.name.as_str()).collect();
        found.skipped_backends.push((
            "firewall".to_string(),
            format!(
                "no firewall Shall knows is running on this machine (it looked for {}), so the \
                 perimeter is not reported — a firewall nobody found is not an open one",
                known.join(", ")
            ),
        ));
        return;
    };

    let list = adapter.list_command();
    let refs: Vec<&str> = list.iter().skip(1).map(String::as_str).collect();
    let output = match adopter.executor.run_output(&list[0], &refs, true).await {
        Ok(out) => out,
        // An unreadable perimeter is not an empty one, and reporting it as empty would let
        // a manifest claim the machine has no open ports the run simply could not see.
        Err(e) => {
            let reason = format!(
                "`{}` could not be read ({}), so no rule is offered — an unreadable \
                 perimeter is not an empty one",
                list.join(" "),
                e
            );
            warn!(
                "the firewall could not be read: {e} — its previous `firewall:` lines are kept \
                 unchanged"
            );
            found
                .skipped_backends
                .push(("firewall".to_string(), reason.clone()));
            found.unanswered.push(Unanswered {
                channel: "firewall".to_string(),
                reason,
            });
            return;
        }
    };

    let mut rules: Vec<FirewallRule> = adapter
        .parse_rules(&output)
        .into_iter()
        .map(|rule| FirewallRule {
            package: Package::new(rule.to_string(), "firewall"),
            options: Vec::new(),
        })
        .collect();

    // The firewall's own baseline, unless the run asked only for what was added to it.
    if !scope.added_only {
        for (direction, policy) in adapter.parse_defaults(&output) {
            if scope.inbound && direction == Direction::Outgoing {
                continue;
            }
            rules.push(FirewallRule {
                package: Package::new(Rule::Default { direction }.to_string(), "firewall"),
                options: vec![("value".to_string(), policy)],
            });
        }
    }

    found.firewall_source = Some(format!("{} — `{}`", adapter.name, list.join(" ")));

    for rule in rules {
        let already = crate::model::firewall::Rule::parse(&rule.package.name)
            .ok()
            .and_then(|r| declared.firewall.iter().find(|(d, _)| *d == r));
        if let Some((_, file)) = already {
            found.skipped.push(Skipped {
                reason: format!("you already declare it, in {}", file),
                package: rule.package,
            });
            continue;
        }
        let opts: Vec<(&str, &str)> = rule
            .options
            .iter()
            .map(|(k, v)| (k.as_str(), v.as_str()))
            .collect();
        // The same round trip every other name goes through: a rule no line can spell is
        // reported rather than written as something else.
        let spelled =
            crate::config::grammar::declared_as(Some("firewall"), &rule.package.name, &opts);
        let Some(line) = spelled.line() else {
            found.skipped.push(Skipped {
                reason: "no `firewall:` line can carry this rule".to_string(),
                package: rule.package,
            });
            continue;
        };
        if declared.manifest_says(line) {
            found.rewritten.firewall.push(rule);
        } else {
            found.firewall.push(rule);
        }
    }
    for rules in [&mut found.firewall, &mut found.rewritten.firewall] {
        rules.sort_by(|a, b| {
            (&a.package.backend, &a.package.name).cmp(&(&b.package.backend, &b.package.name))
        });
    }
}
