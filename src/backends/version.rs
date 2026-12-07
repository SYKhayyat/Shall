//! What a `@version=` value is allowed to be, asked by every phase that reads one (C61).
//!
//! Three questions, each with exactly one answer here: is the text shaped like a version at
//! all ([`check_shape`], read time), does it ask for something rather than nothing
//! ([`concrete_version`], install time), and does it name one release and only one
//! ([`exact_version`], `pinned_only`). A second copy of any of them is how `pinned_only` came to
//! accept `>=1.0` while the installer spliced it into `name==>=1.0` (#273).

/// Range operators a manager may accept in front of a version. Longest first: `>=` must not be
/// read as `>` followed by a version starting with `=`.
const OPERATORS: &[&str] = &[">=", "<=", "==", "!=", "~=", ">", "<", "=", "~", "^"];

/// The shape every manager shares: one argv token that cannot be read as a flag, and an
/// operator, when there is one, followed by a version rather than a word. Tags (`next`,
/// `lts`) pass — whether a manager knows them is its own `version_pattern`'s question.
pub fn check_shape(v: &str) -> Result<(), String> {
    if v.is_empty() {
        return Err("is empty".into());
    }
    if v.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(format!(
            "`{}` holds a space or control character, and a version is one word",
            v.escape_debug()
        ));
    }
    if v.starts_with('-') {
        return Err(format!(
            "`{v}` starts with `-`, which the manager would read as a flag"
        ));
    }
    if let Some(op) = OPERATORS.iter().find(|op| v.starts_with(**op)) {
        let rest = &v[op.len()..];
        if !starts_with_number(rest) {
            return Err(format!(
                "`{v}`: `{op}` must be followed by a version number, not `{rest}`"
            ));
        }
    }
    Ok(())
}

/// True when a version asks for something: not empty, `latest` or `*`, which are the absence
/// of a pin written out loud.
pub fn concrete_version(v: &str) -> bool {
    !v.is_empty() && v != "latest" && v != "*"
}

/// True when a version names one release: a number, with no operator, wildcard or range. What
/// `pinned_only` accepts — a rule that exists so two machines install the same thing cannot be
/// met by `>=1.0`, `1.x` or `next`, each of which installs whatever is newest on the day.
pub fn exact_version(v: &str) -> bool {
    starts_with_number(v)
        && !v
            .chars()
            .any(|c| c.is_whitespace() || "<>=~^*!,|".contains(c))
        && !v.split('.').any(|seg| seg.eq_ignore_ascii_case("x"))
}

/// `1…` or `v1…` — the form every manager prints a release in.
fn starts_with_number(v: &str) -> bool {
    v.strip_prefix(['v', 'V'])
        .unwrap_or(v)
        .starts_with(|c: char| c.is_ascii_digit())
}
