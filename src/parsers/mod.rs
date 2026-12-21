pub mod apt;
pub mod bsd;
pub mod common;
pub mod conda;
pub mod dnf;
pub mod dotnet;
pub mod ecosystem;
pub mod installed_names;
pub mod language;
pub mod macos;
pub mod named;
pub mod pacman;
pub mod pkgsrc;
pub mod utils;
pub mod windows;

use crate::core::Package;

/// A parser read a manager's output and recognised nothing in it.
///
/// **This is not the same fact as an empty list, and the planner acts on the two in opposite
/// directions.** `Ok(vec![])` is the manager reporting an empty machine: every declaration
/// becomes an install and every drift removal is silently dropped. `Err` is the manager
/// answering in a shape this parser does not know — which is what a format change looks like
/// from in here — and the safe reading of that is *stop*, not *the machine is bare*.
///
/// `4d4a890` fixed this chain at four layers and named the fifth in its own diagnosis:
/// *"`Ok("")` → a parser finding nothing → `list_installed` answering `Ok(vec![])`. Nothing in
/// the chain believed anything had failed."* The parser was the link that could not be fixed
/// without changing a type. This is the type.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unrecognised {
    /// The manager whose output this was.
    pub backend: String,
    /// How many lines carried something the parser had treated as a candidate — not blank, not
    /// a separator, not a header it knows. This count is what makes the answer an error rather
    /// than an empty machine, and every parser already computed the set in order to skip it.
    pub data_lines: usize,
    /// The first such line, so a failure names the bytes nobody recognised instead of asking
    /// the reader to reproduce them.
    pub sample: String,
}

impl std::fmt::Display for Unrecognised {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "`{}` answered with {} line(s) this parser does not recognise, the first being \
             `{}`. Its output format has probably changed. This is not read as an empty \
             machine: that reading would plan every declared package as a fresh install and \
             drop every removal.",
            self.backend, self.data_lines, self.sample
        )
    }
}

/// What a parser answers: the packages, or the admission that it did not understand the bytes.
pub type ParseResult = std::result::Result<Vec<Package>, Unrecognised>;

/// A line of the manager's *prose* rather than of its data.
///
/// Two shapes, and both matter to the judgement above rather than to the packages. A heading
/// that introduces the list — *"The following ports are currently installed:"* — and a manager
/// saying it has none — *"No ports are installed."*, *"Nothing to list."* A package listing is
/// tokens; it does not end in a colon and it is not a sentence.
///
/// Getting this wrong is expensive in the direction nobody would notice: without it, every Mac
/// with MacPorts and no ports installed reads its own *"No ports are installed."* as one data
/// line yielding no package, and the parser calls a correct answer a format change.
pub fn is_prose_line(line: &str) -> bool {
    let t = line.trim();
    if t.ends_with(':') {
        return true;
    }
    if !t.ends_with('.') || t.split_whitespace().count() <= 2 {
        return false;
    }
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("no ") || lower.starts_with("nothing ") {
        return true;
    }
    // `choco list` ends with a count, and on a machine with nothing installed that count is
    // `0 packages installed.` — a sentence, and the correct answer. A package line never opens
    // with a bare number, because a number is not a name.
    t.split_whitespace()
        .next()
        .is_some_and(|w| !w.is_empty() && w.chars().all(|c| c.is_ascii_digit()))
}

/// The JSON document inside a manager's output, which is not always the whole of it.
///
/// **A `--json` flag buys the shape of the answer, not sole possession of the stream.**
/// composer prints `Changed current directory to /root/.composer` ahead of every global
/// command whenever a global config dir exists, which is every machine that has ever run
/// `composer global`. Parsed from byte zero that is a syntax error, and a reader that answers
/// `unwrap_or_default()` to a syntax error reports an empty machine — install everything, own
/// nothing. The same shape reaches pip behind a proxy warning, yarn behind node's deprecation
/// notice, and conda behind its own.
///
/// Reading stops at the end of the first value, so a manager that prints a summary line *after*
/// its document is read the same way: trailing bytes are not the reader's business.
///
/// **First value, unless it is merely a notice.** Some managers print a small JSON object
/// ahead of their answer — `{"warning": …}`, `{"message": …}` — and answering with the FIRST
/// value handed the reader a notice to search for packages in, which is one refusal per run
/// on exactly the machines that had something to say. So the stream is read value by value
/// and the first PAYLOAD-shaped one wins: an array, or an object that carries more than one
/// key or nests anything. A lone `{}` or a bare scalar still answers when there is nothing
/// else — the fallback is the old behaviour, not silence.
pub fn json_document(output: &str) -> Option<serde_json::Value> {
    fn parse_from(text: &str) -> Option<serde_json::Value> {
        let mut first: Option<serde_json::Value> = None;
        for value in serde_json::Deserializer::from_str(text).into_iter::<serde_json::Value>() {
            let Ok(value) = value else {
                break;
            };
            let payload = match &value {
                serde_json::Value::Array(_) => true,
                serde_json::Value::Object(map) => {
                    map.len() > 1 || map.values().any(|v| v.is_array() || v.is_object())
                }
                _ => false,
            };
            if payload {
                return Some(value);
            }
            if first.is_none() {
                first = Some(value);
            }
        }
        first
    }
    // The first bracket byte, which is where the document starts on every real banner seen so
    // far. Only if that fails does the first bracket-opening *line* get a turn: a later bracket
    // byte inside a failed document would parse as some sub-object and answer confidently with
    // the wrong half of the tree, so the second attempt is anchored to a line start, not to the
    // next brace along.
    if let Some(start) = output.find(['{', '[']) {
        if let Some(v) = parse_from(&output[start..]) {
            return Some(v);
        }
    }
    let mut offset = 0;
    for line in output.split_inclusive('\n') {
        if line.starts_with(['{', '[']) {
            if let Some(v) = parse_from(&output[offset..]) {
                return Some(v);
            }
        }
        offset += line.len();
    }
    None
}

/// The lines of a manager's output that could carry a package — the default candidate set.
///
/// Blank lines and the manager's own prose are excluded, because neither is evidence that
/// anything went unread.
pub fn data_lines(clean: &str) -> Vec<&str> {
    clean
        .lines()
        .filter(|l| !l.trim().is_empty() && !is_prose_line(l))
        .collect()
}

/// The judgement `LX-1` is about, made in one place so sixty parsers make it the same way.
///
/// `candidates` is the set of lines the parser was willing to read a package out of, *before*
/// it tried. Finding none of them parseable is the failure; having none to try is an empty
/// machine, and a machine with nothing installed is a real and common answer.
///
/// Passing an empty `candidates` therefore always succeeds, which is deliberate: a manager that
/// prints only a header when it has nothing has told the truth, and a parser that called that
/// drift would refuse to run on a clean box.
///
/// **This is for text listings. A `--json` reader must use [`or_unrecognised_json`]** — counting
/// lines of a structured answer asks the wrong question, and the arm that used to paper over
/// that here made the answer *unconditionally* `Ok` for anything that parsed as JSON, which
/// disabled the check for the five backends that reached it.
pub fn or_unrecognised(backend: &str, found: Vec<Package>, candidates: &[&str]) -> ParseResult {
    if !found.is_empty() || candidates.is_empty() {
        return Ok(found);
    }
    Err(Unrecognised {
        backend: backend.to_string(),
        data_lines: candidates.len(),
        sample: candidates[0].trim().chars().take(120).collect(),
    })
}

/// The same judgement for a structured answer, where the question is the container and not the
/// lines.
///
/// `container` is how many entries the document offered this reader — `Some(n)` when the shape
/// was found, `None` when it was not there at all. The three answers it separates:
///
/// - **`Some(0)`** — the manager says the machine has none. `pipx list --json` on an empty box
///   prints `{"pipx_spec_version": "0.1", "venvs": {}}`, and that is a true and common answer.
/// - **`Some(n)` with nothing read** — `n` entries the reader could not get a name out of. That
///   is a schema change: npm renaming `dependencies`, pip capitalising `name`. Refuse.
/// - **`None`** — the document did not have the shape at all, which includes not being a
///   document. Refuse. This is the case a length alone cannot express, and the one that made
///   `Some(0)` too tempting to write as `0`.
///
/// **Reading an unrecognised shape as an empty machine installs everything and owns nothing**:
/// every declaration becomes an install, every removal is dropped, and nothing in the run
/// believes anything failed.
pub fn or_unrecognised_json(
    backend: &str,
    found: Vec<Package>,
    container: Option<usize>,
    what: &str,
    output: &str,
) -> ParseResult {
    if !found.is_empty() || container == Some(0) {
        return Ok(found);
    }
    Err(Unrecognised {
        backend: backend.to_string(),
        // A shape that was never found has no entry count, so fall back to the size of the
        // answer — a refusal that says "0 lines" about a screenful of output reads as a bug in
        // the refusal.
        data_lines: container
            .unwrap_or_else(|| output.lines().filter(|l| !l.trim().is_empty()).count()),
        sample: format!(
            "{what}: {}",
            output.trim().chars().take(100).collect::<String>()
        ),
    })
}

pub trait OutputParser: Send + Sync {
    /// What this manager reports as installed.
    ///
    /// Fallible on purpose — see [`Unrecognised`]. `parse_search` below is deliberately **not**,
    /// and the asymmetry is the point rather than an oversight: a search that returns nothing is
    /// a fact the user asked for and can see, while an installed listing that returns nothing is
    /// a fact the *planner* acts on, invisibly, in the direction of installing everything and
    /// removing nothing.
    fn parse_installed(&self, output: &str) -> ParseResult;

    fn parse_search(&self, output: &str) -> Vec<Package>;

    /// Parses a manager's listing of packages the OS itself treats as essential — the
    /// ones removal must never touch, whatever a manifest says. Default: the manager
    /// exposes no such concept, so it reports none.
    fn parse_essential(&self, _output: &str) -> Vec<String> {
        Vec::new()
    }

    /// The pipeline stage that reads the installed names out of this listing on a machine
    /// without Shall — see [`installed_names`]. `None`: this listing has none.
    fn installed_names_filter(&self) -> Option<&'static str> {
        None
    }
}

/// Parses a listing of bare package names, one per line — the shape every manager that
/// can report its *explicit* set emits (`apt-mark showmanual`, `dnf repoquery
/// --userinstalled`, `xbps-query --list-manual-pkgs`, apk's `/etc/apk/world`). Versions
/// are absent by design; callers needing one reconcile against `list_installed`.
///
/// A trailing version constraint (`busybox>=1.36`) and a repository tag (`nodejs@edge`)
/// are stripped — apk's world file carries both. `!name` entries are conflict markers,
/// not installs, and are dropped.
///
/// An architecture qualifier is also stripped: `apt-mark showmanual` prints `libc6:i386`
/// on a multi-arch host, while `dpkg-query -W -f='${Package}'` prints the bare `libc6`.
/// Keeping the suffix would record a managed package whose name matches nothing the
/// installed-listing ever reports — permanent phantom drift, and a removal candidate that
/// can never be satisfied.
pub fn parse_bare_names(output: &str, backend: &str) -> ParseResult {
    let clean = crate::utils::text::sanitize(output);
    let candidates: Vec<&str> = clean
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with('!'))
        .collect();
    let found = candidates
        .iter()
        .filter_map(|l| {
            let name = l.split(['>', '<', '=', '~', '@', ':', ' ']).next()?.trim();
            (!name.is_empty()).then(|| Package::new(name, backend))
        })
        .collect();
    or_unrecognised(backend, found, &candidates)
}

/// A Functional Strategy Parser that allows injecting functions as data.
/// Used in backends/registry.rs to configure GenericManagers without
/// creating dozens of boilerplate structs.
pub struct LambdaParser {
    installed_fn: fn(&str) -> ParseResult,
    search_fn: fn(&str) -> Vec<Package>,
    /// See [`OutputParser::installed_names_filter`].
    names_filter: Option<&'static str>,
}

impl LambdaParser {
    /// A lambda parser with no installed-names filter. The optional filter is added with
    /// [`Self::with_names_filter`] rather than written as a `None` in every row that has no
    /// use for it — a new optional family is one method away, not one line per manager.
    pub fn new(installed_fn: fn(&str) -> ParseResult, search_fn: fn(&str) -> Vec<Package>) -> Self {
        Self {
            installed_fn,
            search_fn,
            names_filter: None,
        }
    }

    /// The shell filter that reads the installed names out of this parser's listing, if it has
    /// one ([`OutputParser::installed_names_filter`]).
    pub fn with_names_filter(mut self, filter: Option<&'static str>) -> Self {
        self.names_filter = filter;
        self
    }
}

/// The parser for a manager that has no listing verb at all.
///
/// `stack` is the one: it installs and cannot enumerate. Before this existed the row read
/// `installed_fn: |_| vec![]` — character for character the most dangerous return in the
/// registry, because *"this machine has nothing"* is a fact the planner acts on and it was
/// standing in for *"this question cannot be asked"*. Naming the case is what stops the two
/// sharing a spelling; no compiler can help while both are a literal empty vector.
///
/// Inert today, since a manager with no listing gets no `Queryable`. Written down anyway,
/// because the next such manager will be added by someone reading that row.
pub struct CannotList(pub &'static str);

impl OutputParser for CannotList {
    fn parse_installed(&self, _output: &str) -> ParseResult {
        Err(Unrecognised {
            backend: self.0.to_string(),
            data_lines: 0,
            sample: "this manager has no listing verb".into(),
        })
    }

    fn parse_search(&self, _output: &str) -> Vec<Package> {
        Vec::new()
    }
}

impl OutputParser for LambdaParser {
    fn parse_installed(&self, output: &str) -> ParseResult {
        (self.installed_fn)(output)
    }
    fn parse_search(&self, output: &str) -> Vec<Package> {
        (self.search_fn)(output)
    }
    fn installed_names_filter(&self) -> Option<&'static str> {
        self.names_filter
    }
}
