//! Reading a declared `@version=` against what a machine reports: SemVer first, then the
//! loose ordering for what SemVer cannot read — epochs, distro revisions, four-part numbers.

/// Whether an installed version meets a declared constraint.
///
/// One copy: the planner's "is this declaration missing" and the resolver's "does the machine
/// mismatch it" must answer alike, or a sync plans an install the resolver believes is already
/// met. A bare version is an exact pin — semver's own parser treats a comparator with no
/// operator as a caret range, which made `@version=1.2.3` admit `1.5.0`.
pub fn satisfies_constraint(version: &str, constraint: &str) -> bool {
    if constraint == "latest" || constraint == "*" || constraint.is_empty() {
        return true;
    }
    // A comma joins clauses that must all hold, as semver ranges read.
    constraint
        .split(',')
        .all(|clause| satisfies_clause(version, clause.trim()))
}

/// The operator in front of a declared version. Every operator the shared shape lists
/// ([`crate::backends::version`]) has a meaning here, or `check_shape` would admit a pin
/// nothing can answer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ConstraintOp {
    GreaterEq,
    LessEq,
    ExactTwo,
    NotEqual,
    CompatibleRelease,
    Greater,
    Less,
    Exact,
    Tilde,
    Caret,
    /// A bare version is an exact pin, never a caret range (semver's own reading of it).
    Bare,
}

fn split_constraint(clause: &str) -> (ConstraintOp, &str) {
    for (prefix, op) in [
        (">=", ConstraintOp::GreaterEq),
        ("<=", ConstraintOp::LessEq),
        ("==", ConstraintOp::ExactTwo),
        ("!=", ConstraintOp::NotEqual),
        ("~=", ConstraintOp::CompatibleRelease),
        (">", ConstraintOp::Greater),
        ("<", ConstraintOp::Less),
        ("=", ConstraintOp::Exact),
        ("~", ConstraintOp::Tilde),
        ("^", ConstraintOp::Caret),
    ] {
        if let Some(rest) = clause.strip_prefix(prefix) {
            return (op, rest);
        }
    }
    (ConstraintOp::Bare, clause)
}

/// A leading `v`/`V` before a digit is decoration (`v1.2.3`, `>=v2.0.0`), allowed by the shared
/// shape; leaving it in shifts every component of a loose comparison by one.
fn strip_version_decoration(v: &str) -> &str {
    match v.strip_prefix(['v', 'V']) {
        Some(rest) if rest.starts_with(|c: char| c.is_ascii_digit()) => rest,
        _ => v,
    }
}

fn satisfies_clause(version: &str, clause: &str) -> bool {
    if clause.is_empty() {
        return true;
    }
    let (op, operand) = split_constraint(clause);
    let operand = strip_version_decoration(operand);
    let version = strip_version_decoration(version);

    // SemVer answers what it can, with the `v` decoration already gone.
    let semver_prefix = match op {
        ConstraintOp::GreaterEq => Some(">="),
        ConstraintOp::LessEq => Some("<="),
        ConstraintOp::ExactTwo | ConstraintOp::Exact | ConstraintOp::Bare => Some("="),
        ConstraintOp::Greater => Some(">"),
        ConstraintOp::Less => Some("<"),
        ConstraintOp::Tilde => Some("~"),
        ConstraintOp::Caret => Some("^"),
        // `!=` has no semver comparator and `~=` is PEP 440's compatible release, whose
        // two-part bound means something semver's `~` does not.
        ConstraintOp::NotEqual | ConstraintOp::CompatibleRelease => None,
    };
    if let Some(prefix) = semver_prefix {
        if let Ok(req) = semver::VersionReq::parse(&format!("{prefix}{operand}")) {
            if let Ok(ver) = semver::Version::parse(version) {
                return req.matches(&ver);
            }
        }
    }

    if op == ConstraintOp::NotEqual {
        return loose_compare(version, operand) != std::cmp::Ordering::Equal;
    }
    match op {
        ConstraintOp::Greater => loose_compare(version, operand) == std::cmp::Ordering::Greater,
        ConstraintOp::GreaterEq => loose_compare(version, operand) != std::cmp::Ordering::Less,
        ConstraintOp::Less => loose_compare(version, operand) == std::cmp::Ordering::Less,
        ConstraintOp::LessEq => loose_compare(version, operand) != std::cmp::Ordering::Greater,
        ConstraintOp::Exact
        | ConstraintOp::ExactTwo
        | ConstraintOp::Bare
        | ConstraintOp::NotEqual => loose_compare(version, operand) == std::cmp::Ordering::Equal,
        ConstraintOp::CompatibleRelease | ConstraintOp::Tilde | ConstraintOp::Caret => {
            loose_compare(version, operand) != std::cmp::Ordering::Less
                && compatible_upper(operand, op)
                    .is_some_and(|upper| loose_compare(version, &upper) == std::cmp::Ordering::Less)
        }
    }
}

/// The first release past a compatible range: `~=2.31` ends before 3.0, `~=2.31.0` before
/// 2.32.0, `~1.2` before 1.3, and `^0.2.3` before 0.3.
fn compatible_upper(operand: &str, op: ConstraintOp) -> Option<String> {
    let (epoch, rest) = split_epoch(operand);
    let (upstream, _) = split_revision(rest);
    let mut numbers: Vec<u64> = Vec::new();
    for segment in upstream.split('.') {
        if segment.is_empty() || !segment.chars().all(|c| c.is_ascii_digit()) {
            break;
        }
        numbers.push(segment.parse().ok()?);
    }
    if numbers.is_empty() {
        return None;
    }
    let (index, keep) = match op {
        ConstraintOp::CompatibleRelease => {
            if numbers.len() == 1 {
                (0, 1)
            } else {
                (numbers.len() - 2, numbers.len() - 1)
            }
        }
        ConstraintOp::Tilde => {
            if numbers.len() == 1 {
                (0, 1)
            } else {
                (1, 2)
            }
        }
        ConstraintOp::Caret => match numbers.iter().position(|n| *n != 0) {
            Some(i) if i < numbers.len() => (i, i + 1),
            _ => (numbers.len() - 1, numbers.len()),
        },
        _ => return None,
    };
    let bounded = numbers.get_mut(index)?;
    *bounded = bounded.checked_add(1)?;
    numbers.truncate(keep);
    let mut upper = String::new();
    if epoch != 0 {
        upper.push_str(&format!("{epoch}:"));
    }
    let parts: Vec<String> = numbers.iter().map(u64::to_string).collect();
    upper.push_str(&parts.join("."));
    Some(upper)
}

/// A `<digits>:` prefix is an epoch, not the major release number; one that is absent is 0.
fn split_epoch(v: &str) -> (u64, &str) {
    if let Some((prefix, rest)) = v.split_once(':') {
        if !prefix.is_empty() && prefix.chars().all(|c| c.is_ascii_digit()) {
            return (prefix.parse().unwrap_or(u64::MAX), rest);
        }
    }
    (0, v)
}

/// Debian's `upstream-revision`: the revision is everything after the last `-`.
fn split_revision(v: &str) -> (&str, Option<&str>) {
    match v.rsplit_once('-') {
        Some((upstream, revision)) => (upstream, Some(revision)),
        None => (v, None),
    }
}

/// The loose tier: for what SemVer cannot read — epochs, distro revisions, four-part
/// numbers. The epoch is the outermost field; then upstream and revision are each compared as
/// runs of digits and non-digits, so a textual suffix ranks above the plain numeric prefix it
/// extends (`1.0-1ubuntu1` > `1.0-1`) instead of vanishing.
fn loose_compare(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let (ea, ra) = split_epoch(a);
    let (eb, rb) = split_epoch(b);
    match ea.cmp(&eb) {
        Ordering::Equal => {}
        ord => return ord,
    }
    let (ua, reva) = split_revision(ra);
    let (ub, revb) = split_revision(rb);
    match loose_segment_cmp(ua, ub) {
        Ordering::Equal => loose_segment_cmp(reva.unwrap_or("0"), revb.unwrap_or("0")),
        ord => ord,
    }
}

fn loose_segment_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let a_tokens = loose_tokens(a);
    let b_tokens = loose_tokens(b);
    let mut ai = 0;
    let mut bi = 0;
    loop {
        match (a_tokens.get(ai), b_tokens.get(bi)) {
            (Some(x), Some(y)) => match compare_tokens(x, y) {
                Ordering::Equal => {
                    ai += 1;
                    bi += 1;
                }
                ord => return ord,
            },
            (Some(_), None) => match tail_rank(&a_tokens[ai..]) {
                Ordering::Equal => return Ordering::Equal,
                ord => return ord,
            },
            (None, Some(_)) => match tail_rank(&b_tokens[bi..]) {
                Ordering::Equal => return Ordering::Equal,
                ord => return ord.reverse(),
            },
            (None, None) => return Ordering::Equal,
        }
    }
}

/// What an unmatched tail says about its side: an all-zero tail is the other side's implicit
/// zeroes, anything else ranks above an absent component.
fn tail_rank(tokens: &[(bool, &str)]) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    for (numeric, text) in tokens {
        if *numeric && text.chars().all(|c| c == '0') {
            continue;
        }
        return Ordering::Greater;
    }
    Ordering::Equal
}

fn loose_tokens(v: &str) -> Vec<(bool, &str)> {
    let mut tokens = Vec::new();
    let bytes = v.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        let numeric = bytes[i].is_ascii_digit();
        let start = i;
        while i < bytes.len() && bytes[i].is_ascii_digit() == numeric {
            i += 1;
        }
        tokens.push((numeric, &v[start..i]));
    }
    tokens
}

fn compare_tokens(a: &(bool, &str), b: &(bool, &str)) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    match (a.0, b.0) {
        (true, true) => {
            let a = a.1.trim_start_matches('0');
            let b = b.1.trim_start_matches('0');
            a.len().cmp(&b.len()).then_with(|| a.cmp(b))
        }
        (false, false) => a.1.cmp(b.1),
        // Letters sort before digits, as Debian and GNU version ordering have it.
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
    }
}
