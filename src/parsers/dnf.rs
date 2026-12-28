use crate::core::Package;
use crate::parsers::{or_unrecognised, ParseResult};
use crate::utils::text::sanitize;

/// Standard RPM query parser used by DNF and Zypper.
/// Command: rpm -qa --queryformat '%{NAME}|%{VERSION}\n'
/// Expected input format: "package-name|1.2.3-r1"
pub fn parse_rpm_qa(output: &str, backend: &str) -> ParseResult {
    let clean = sanitize(output);
    let candidates = crate::parsers::data_lines(&clean);
    let found = candidates
        .iter()
        .filter_map(|l| {
            let (name, ver) = l.split_once('|')?;
            Some(Package::with_version(name.trim(), ver.trim(), backend))
        })
        .collect();
    or_unrecognised(backend, found, &candidates)
}

/// The architectures dnf appends to a name. Only these are stripped: taking everything
/// before the first `.` turned `python3.12.x86_64` into `python3`, and a resolver comparing
/// the parsed name against what you asked for then never matched.
const RPM_ARCHES: &[&str] = &[
    "x86_64",
    "i686",
    "i586",
    "i386",
    "noarch",
    "aarch64",
    "armv6hl",
    "armv7hl",
    "armv7hnl",
    "armhfp",
    "ppc64le",
    "ppc64",
    "s390",
    "s390x",
    "sparc64",
    "mips64el",
    "riscv64",
    "loongarch64",
    "src",
];

/// Parses the output of `dnf search`.
///
/// Two shapes, because dnf5 (Fedora 41+) rewrote the output and dnf4 is still what RHEL and
/// older Fedora run: `name.arch : summary` and `name.arch<TAB>summary`. Both are the same
/// three facts with a different separator, so one pass reads either — and a header line, which
/// has neither separator, is dropped by the same rule rather than by a list of known headers.
pub fn parse_dnf_search(output: &str) -> Vec<Package> {
    sanitize(output)
        .lines()
        .filter_map(|line| {
            let (name_part, desc) = line.split_once('\t').or_else(|| line.split_once(" : "))?;
            let name = strip_rpm_arch(name_part.trim());
            if name.is_empty() {
                return None;
            }
            let mut p = Package::new(name, "dnf");
            p.properties
                .insert("description".to_string(), desc.trim().to_string());
            Some(p)
        })
        .collect()
}

fn strip_rpm_arch(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((base, arch)) if RPM_ARCHES.contains(&arch) => base,
        _ => name,
    }
}

/// Parses the table-based output of 'zypper search'.
/// Zypper output includes status indicators like 'i+' for installed.
///
/// **This is the parser whose failure mode the whole `Unrecognised` type exists for**, and its
/// comment below has said so since the `skip_while` bug: it is zypper's *installed* lister as
/// well as its search, so an output it cannot read is a mass-removal input. It can now say it
/// could not read one.
pub fn parse_zypper_search(output: &str) -> ParseResult {
    let clean = sanitize(output);
    let mut found: Vec<Package> = Vec::new();
    let mut candidates: Vec<&str> = Vec::new();
    // **The header is known by its position, not its words.** It is the table line directly
    // ABOVE the dashed rule zypper draws under itself — in ANY language. The old guard
    // dropped a row whose name cell read `Name`, so on a localized box (`S | Nom | Résumé …`)
    // the header sailed through as a phantom installed package named `Nom`, minted fresh on
    // every run.
    let lines: Vec<&str> = clean.lines().collect();
    let next_meaningful_is_rule = |i: usize| -> bool {
        lines[i + 1..]
            .iter()
            .find(|l| !l.trim().is_empty())
            .is_some_and(|l| l.trim_start().starts_with("---"))
    };
    for (i, raw) in lines.iter().enumerate() {
        let trimmed = raw.trim_start();
        if trimmed.starts_with("---") || trimmed.trim().is_empty() {
            continue;
        }
        if crate::parsers::is_prose_line(raw) {
            continue;
        }
        // The header: whatever sits directly above the rule. The lexical guard below stays
        // for the rule-less shape, where position cannot answer.
        let is_header =
            next_meaningful_is_rule(i) || matches!(parts_name(raw), Some(n) if n == "Name");
        if is_header {
            continue;
        }
        candidates.push(raw);
        // Table format: S | Name | Summary | Type
        let Some(name) = parts_name(raw) else {
            continue;
        };
        let parts: Vec<&str> = raw.split('|').collect();
        if parts.len() < 3 || name.is_empty() {
            continue;
        }
        let status = parts[0].trim();
        let summary = parts[2].trim();

        let mut p = Package::new(name, "zypper");
        p.properties
            .insert("summary".to_string(), summary.to_string());
        p.properties
            .insert("status_raw".to_string(), status.to_string());

        // If status contains 'i', it's already installed
        if status.contains('i') {
            p.properties.insert("installed".to_string(), "true".into());
        }

        found.push(p);
    }
    or_unrecognised("zypper", found, &candidates)
}

/// The cell between the first and second `|` of a zypper table row, trimmed.
fn parts_name(line: &str) -> Option<&str> {
    let parts: Vec<&str> = line.split('|').collect();
    if parts.len() < 2 {
        return None;
    }
    Some(parts[1].trim())
}

/// `dnf check-update -q` (`Q44`).
///
/// Two shapes, because dnf5 (Fedora 41+) rewrote the table and dnf4 is still what RHEL and
/// older Fedora run:
///
/// ```text
/// Upgrades
/// audit-libs.x86_64                  4.2.1-1.fc44     updates
/// coreutils.x86_64                   9.10-5.fc44      updates
/// ```
///
/// dnf5 prints the architecture as its own column:
///
/// ```text
/// Name          Arch   Version        Repository  Size
/// bash          x86_64 5.2.37-1.fc41  updates     1.6 MiB
/// python3.12    x86_64 3.12.5-1.fc41  updates     1.2 MiB
/// ```
///
/// **The arch is stripped, because the installed listing strips it** — a row reported as
/// `audit-libs.x86_64` matches nothing the caller holds, so it would silently report zero
/// updates on a machine that has them — and it is never read as the version: the second
/// column is the architecture exactly when it names a known RPM arch.
///
/// `dnf check-update` exits **100** when it finds updates. That is an answer, not a fault, and
/// it is why this is read through a reader that tolerates a non-zero exit that still spoke.
pub fn parse_dnf_outdated(output: &str) -> Vec<Package> {
    sanitize(output)
        .lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            // A section banner ("Upgrades", "Obsoleting Packages") has no second field.
            if fields.len() < 3 {
                return None;
            }
            let (name, version) = if RPM_ARCHES.contains(&fields[1]) {
                // dnf5: name arch version repo [size]
                (strip_rpm_arch(fields[0]), fields[2])
            } else {
                // dnf4: name.arch version repo. dnf wraps a long name onto its own line; the
                // continuation has no dot-arch and reads as a package with the version of
                // whatever followed it.
                if !fields[0].contains('.') {
                    return None;
                }
                (strip_rpm_arch(fields[0]), fields[1])
            };
            if name.is_empty() || version.is_empty() {
                return None;
            }
            Some(Package::with_version(name, version, "dnf"))
        })
        .collect()
}

/// `zypper --non-interactive list-updates` (`Q44`).
///
/// ```text
/// S  | Repository | Name         | Current Version | Available Version | Arch
/// ---+------------+--------------+-----------------+-------------------+-------
/// v  | repo-oss   | curl         | 8.17.0-1.1      | 8.18.0-1.1        | x86_64
/// ```
///
/// Six pipe-separated columns, and the one wanted is *Available*, not *Current*. Both are
/// versions and they sit next to each other, which is exactly the shape that gets read off by
/// one column and reports every package as already up to date.
///
/// **The header is the line above the dashed rule**, not one whose name cell reads `Name`:
/// zypper translates its column names, and a localized header is a row of non-empty cells like
/// any other.
pub fn parse_zypper_outdated(output: &str) -> Vec<Package> {
    let clean = sanitize(output);
    let lines: Vec<&str> = clean.lines().collect();
    let next_meaningful_is_rule = |i: usize| -> bool {
        lines[i + 1..]
            .iter()
            .find(|l| !l.trim().is_empty())
            .is_some_and(|l| l.trim_start().starts_with("---"))
    };
    lines
        .iter()
        .enumerate()
        .filter(|(i, l)| {
            !l.trim_start().starts_with("---")
                && !crate::parsers::is_prose_line(l)
                && !next_meaningful_is_rule(*i)
        })
        .filter_map(|(_, line)| {
            let parts: Vec<&str> = line.split('|').collect();
            if parts.len() < 5 {
                return None;
            }
            let name = parts[2].trim();
            let available = parts[4].trim();
            if name.is_empty() || name == "Name" || available.is_empty() {
                return None;
            }
            Some(Package::with_version(name, available, "zypper"))
        })
        .collect()
}

/// `dnf repoquery --requires --resolve --queryformat %{name} <pkg>` — one bare package name per
/// line, and nothing else.
///
/// **A different shape from a labelled report, and so a different function.** `generic.rs`'s
/// labelled parser reads `Depends:`/`Requires:` rows and would answer this output with an empty
/// list, because there is no label on any line. One parser made lenient enough for both is one
/// parser that reads a malformed answer in either shape as a valid answer in the other — the
/// same rule `MachineListing` states for its own reader.
pub fn parse_bare_dependency_names(output: &str) -> Vec<String> {
    crate::utils::text::sanitize(output)
        .lines()
        .map(str::trim)
        // dnf prints its metadata-refresh notice to stdout ahead of the names ("Last metadata
        // expiration check: ..."). A `%{name}` answer is one token: prose with spaces or a
        // colon is metadata, never a package.
        .filter(|l| !l.is_empty() && !l.chars().any(char::is_whitespace) && !l.contains(':'))
        .map(str::to_string)
        .collect()
}

/// Which package owns a file: `rpm -qf <path>` answers with one **fully qualified** name —
/// `openssh-server-9.9p1-8.fc41.x86_64` — so the version has to come off before it can be
/// compared with anything else on this machine. `rpm -qf --qf '%{NAME}'` would answer the bare
/// name and is what a caller should ask for; this reader takes what it is given rather than
/// trusting the row that built the argv, because the two disagreeing is exactly the sort of thing
/// that has bitten this tree before.
///
/// The version is removed only by the right-hand NEVRA shape (`name-version-release.arch`),
/// never by a dash followed by a digit inside the name: `dotnet-sdk-8.0` and
/// `java-11-openjdk` are bare `%{NAME}` answers, and cutting at their first `-<digit>` would
/// name a package that is not the owner.
pub fn parse_rpm_owner(output: &str) -> Vec<String> {
    crate::utils::text::sanitize(output)
        .lines()
        .filter_map(|line| {
            let line = line.trim();
            if line.is_empty() {
                return None;
            }
            // A refusal is a sentence in the system language — `file /path is not owned by any
            // package` in English, and a translation everywhere else. Only a package answer
            // is one word; matching the English words read every translation as a package.
            if line.split_whitespace().count() != 1 {
                return None;
            }
            let name = nevra_name(line).unwrap_or(line);
            (!name.is_empty()).then(|| name.to_string())
        })
        .collect()
}

/// One package name out of a dnf package-identification token.
///
/// The version and release are the two hyphen-separated rightmost segments that start with a
/// digit, which keeps hyphens inside the name (`python3-pip`, `libfoo-2-devel`) intact.
fn nevra_name(head: &str) -> Option<&str> {
    let head = head.trim();
    if head.is_empty() || head.contains(|c: char| c.is_whitespace()) {
        return None;
    }
    let no_arch = strip_rpm_arch(head);
    let mut rest = no_arch;
    let mut removed = 0;
    while removed < 2 {
        let Some((left, right)) = rest.rsplit_once('-') else {
            break;
        };
        if !right.chars().next().is_some_and(|c| c.is_ascii_digit()) {
            break;
        }
        rest = left;
        removed += 1;
    }
    // Both the version and the release must be there: a bare `%{NAME}` token with one
    // digit-leading tail (`dotnet-sdk-8.0`) is a name, not a NEVRA with its release missing.
    (removed == 2).then_some(rest)
}

/// Which packages provide a file, from `dnf provides '*/bin/<program>'`.
///
/// dnf4 prints each match as a block whose first line is `name-version-release.arch : summary`
/// followed by `Repo`, `Matched from:` and `Filename` rows. dnf5 with `--quiet` can print the
/// bare identification token. Both are read by taking the head before ` : ` and accepting only
/// what has a real `<name>-<version>-<release>` shape, which drops the labelled rows and the
/// metadata notice ahead of the answer.
pub fn parse_dnf_provides(output: &str) -> Vec<String> {
    let mut out = Vec::new();
    for raw in crate::utils::text::sanitize(output).lines() {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let head = line
            .split_once(" : ")
            .map(|(h, _)| h.trim())
            .unwrap_or(line);
        if let Some(name) = nevra_name(head).filter(|name| !name.is_empty()) {
            out.push(name.to_string());
        }
    }
    out.sort();
    out.dedup();
    out
}
