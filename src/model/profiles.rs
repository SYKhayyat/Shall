use super::cycle::{self, Hop, Visit};
use super::layout::Layout;
use crate::config::grammar::{
    gated, parse_document, BackendNames, Gates, GrammarError, Origin, Reference, Result, Statement,
    Vocabulary,
};
use crate::config::parser::HostFacts;

/// What a profile resolved to: the modules it reaches, the lines it holds directly, and the
/// set math it applies to the result.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Resolved {
    /// Module names, in first-seen order, each with the `when` conditions that led to it.
    pub modules: Vec<UsedModule>,
    /// **A profile MAY hold package lines directly** (II.4). A cost accepted knowingly: a
    /// module can never reach them (the layering rule), so they are unshareable,
    /// permanently — and you find out the day you want to share them (V.3).
    pub direct: Vec<(Statement, Origin, Gates)>,
    /// II.4's set math, in the order written. Applied by the caller, which is the only
    /// thing that can turn a module name into the packages to intersect or subtract.
    pub ops: Vec<(SetOp, Origin)>,
}

/// Why a profile cannot hold `stmt`, and `None` when it may.
///
/// II.4: `absent:` does not exist in profiles. `-` does. `absent:` reaches outside what
/// Shall manages and deletes something you never declared (V.7); `-vim` only says this
/// profile does not want vim. The reader and `Editor::add` both ask here, so a writer cannot
/// put in a profile what the reader refuses to read.
pub fn a_profile_cannot_hold(stmt: &Statement, origin: Origin) -> Option<GrammarError> {
    match stmt {
        Statement::Absent(d) => Some(
            GrammarError::new(
                origin,
                format!(
                    "a profile cannot use `absent:{}{}`",
                    d.backend
                        .as_ref()
                        .map(|b| format!("{b}:"))
                        .unwrap_or_default(),
                    d.selector.as_str()
                ),
            )
            .with_hint(
                "write `-<package>` to leave it out of this profile, or put the \
                 `absent:` line in a module if you mean it must not exist at all.",
            ),
        ),
        _ => None,
    }
}

/// A module a profile reaches, and what had to be true to reach it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UsedModule {
    pub name: String,
    pub gates: Gates,
    /// The arguments the `use module(name=value)` passed (U32), empty for the plain form.
    pub args: Vec<(String, String)>,
    /// The `use` line that reached it, so two differing argument sets can name both lines.
    pub origin: Origin,
}

/// Whether two `use` argument lists bind the same values. Argument order is not part of the
/// binding, so `use m(a=1, b=2)` and `use m(b=2, a=1)` are the same arguments. Values are
/// compared after the same `$name` expansion `expand_args` performs, so a variable and its
/// literal are one binding.
pub fn same_use_args(
    a: &[(String, String)],
    a_origin: &Origin,
    b: &[(String, String)],
    b_origin: &Origin,
    facts: &HostFacts,
) -> Result<bool> {
    let canonical = |args: &[(String, String)], origin: &Origin| -> Result<Vec<(String, String)>> {
        let mut out: Vec<(String, String)> = Vec::with_capacity(args.len());
        for (k, v) in args {
            out.push((k.clone(), crate::model::vars::expand(v, facts, origin)?));
        }
        out.sort_unstable();
        Ok(out)
    };
    Ok(canonical(a, a_origin)? == canonical(b, b_origin)?)
}

/// What a `use` line binds for a module: every declared parameter's effective value, with the
/// default filling in what the line leaves out, expanded the way `expand_args` binds it — an
/// explicit argument must resolve, while a default that cannot keeps its text for the global
/// pass (it may hold a shell `$` or name another parameter).
fn effective_binding(
    defaults: &[(String, Option<String>)],
    args: &[(String, String)],
    facts: &HostFacts,
    origin: &Origin,
) -> Result<Vec<(String, String)>> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (name, default) in defaults {
        let value = match args.iter().find(|(k, _)| k == name) {
            Some((_, v)) => Some(crate::model::vars::expand(v, facts, origin)?),
            None => default.as_ref().map(|v| {
                crate::model::vars::expand(v, facts, origin).unwrap_or_else(|_| v.clone())
            }),
        };
        if let Some(v) = value {
            out.push((name.clone(), v));
        }
    }
    for (k, v) in args {
        if !defaults.iter().any(|(name, _)| name == k) {
            out.push((k.clone(), crate::model::vars::expand(v, facts, origin)?));
        }
    }
    out.sort();
    Ok(out)
}

/// Whether two `use` lines bind the same values once each parameter's default fills in what a
/// line leaves out: `use editors` and `use editors(theme=dark)` are one binding when `dark` is
/// the default.
pub fn same_binding(
    defaults: &[(String, Option<String>)],
    a: &[(String, String)],
    a_origin: &Origin,
    b: &[(String, String)],
    b_origin: &Origin,
    facts: &HostFacts,
) -> Result<bool> {
    Ok(effective_binding(defaults, a, facts, a_origin)?
        == effective_binding(defaults, b, facts, b_origin)?)
}

/// One module, two `use` lines, two different sets of arguments: the second binding would be
/// dropped, so the config is refused and both lines are named.
pub fn differing_use_args(module: &str, first: &Origin, second: &Origin) -> GrammarError {
    GrammarError::new(
        second.clone(),
        format!("module `{module}` is used with different arguments at {first} and at {second}"),
    )
    .with_hint(
        "a module is used with one set of arguments; give both `use` lines the same arguments.",
    )
}

/// One set operation from a profile (II.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SetOp {
    /// `exclude heavy` — take that module's or profile's packages out.
    Exclude(Reference),
    /// `intersect security` — keep only what is also in it.
    Intersect(Reference),
    /// `-vim` — take one package out.
    Subtract(String),
    /// `(Work | gaming) & security`.
    Expr(String),
}

impl Resolved {
    /// Whether this profile does set math at all.
    ///
    /// It decides the shape of the answer: without it a profile names modules and each
    /// package keeps its module's name, with it the profile resolves to packages and there
    /// is no module to name (V.46).
    pub fn does_set_math(&self) -> bool {
        !self.ops.is_empty()
    }

    /// Record a module this profile reaches.
    ///
    /// A module named twice keeps the **shortest** gate chain, not the first: reached once
    /// inside `when $role == travel` and once outside it, the truth is that it is here
    /// unconditionally, and an explanation that names the condition anyway is a wrong answer.
    /// Two reaches with different argument sets are refused rather than silently keeping the
    /// first one's bindings.
    fn reach(
        &mut self,
        name: String,
        gates: Gates,
        args: Vec<(String, String)>,
        origin: Origin,
        defaults: &[(String, Option<String>)],
        facts: &HostFacts,
    ) -> Result<()> {
        match self.modules.iter_mut().find(|m| m.name == name) {
            Some(existing) => {
                let same = same_use_args(&existing.args, &existing.origin, &args, &origin, facts)?
                    || same_binding(
                        defaults,
                        &existing.args,
                        &existing.origin,
                        &args,
                        &origin,
                        facts,
                    )?;
                if !same {
                    return Err(differing_use_args(&name, &existing.origin, &origin));
                }
                if gates.len() < existing.gates.len() {
                    existing.gates = gates;
                    existing.origin = origin;
                }
                Ok(())
            }
            None => {
                self.modules.push(UsedModule {
                    name,
                    gates,
                    args,
                    origin,
                });
                Ok(())
            }
        }
    }
}

/// Loads and composes profiles (SPEC II.4).
///
/// **Only profiles can be activated.** Set math over modules and profiles: `|` union, `&`
/// intersect, `\` difference, parentheses — resolved at read time, with no
/// `_active_profiles.txt` and no materialization.
pub struct ProfileLoader<'a> {
    layout: &'a Layout,
    backends: &'a dyn BackendNames,
}

impl<'a> ProfileLoader<'a> {
    pub fn new(layout: &'a Layout, backends: &'a dyn BackendNames) -> Self {
        Self { layout, backends }
    }

    /// Every profile the folder holds. Capitalized names (II.5).
    pub fn available(&self) -> Vec<String> {
        let Ok(rd) = std::fs::read_dir(self.layout.profiles_dir()) else {
            return Vec::new();
        };
        let mut out: Vec<String> = rd
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.chars().next().is_some_and(char::is_uppercase))
            .collect();
        out.sort();
        out
    }

    pub fn exists(&self, name: &str) -> bool {
        self.layout.profile_file(name).is_file()
    }

    /// Resolve a profile to the modules it reaches and the lines it holds.
    pub fn resolve(
        &self,
        name: &str,
        asked_by: &Origin,
        facts: &HostFacts,
        seen: &mut Vec<Visit>,
        inherited: &Gates,
    ) -> Result<Resolved> {
        let entered = Hop::new(asked_by.clone(), format!("use {}", name));
        if let Some(start) = seen.iter().position(|v| v.key == name) {
            let mut hops: Vec<Hop> = seen[start + 1..]
                .iter()
                .map(|v| v.entered.clone())
                .collect();
            hops.push(entered);
            return Err(GrammarError::new(
                asked_by.clone(),
                cycle::describe("profiles reference each other in a loop", &hops, name),
            ));
        }
        seen.push(Visit {
            key: name.to_string(),
            entered,
        });

        let path = self.layout.profile_file(name);
        let body = match std::fs::read_to_string(&path) {
            Ok(body) => body,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(self.missing(name, asked_by));
            }
            Err(e) => {
                return Err(GrammarError::new(
                    Origin::new(&path, 0),
                    format!("the profile cannot be read: {e}"),
                )
                .with_hint(
                    "Shall does not guess at what an unreadable file would have said. Fix \
                     the file or its permissions and run again.",
                ));
            }
        };
        let doc = parse_document(&path, &body, self.backends)?;

        let mut out = Resolved::default();
        for (stmt, origin, own) in doc.statements_with_gating(facts)? {
            if let Some(refusal) = a_profile_cannot_hold(&stmt, origin.clone()) {
                return Err(refusal);
            }
            let mut gates = inherited.to_vec();
            gates.extend(own);
            match stmt {
                Statement::Use(Reference::Module(m), args) => {
                    let defaults = self.declared_params(&m);
                    out.reach(m, gates, args, origin, &defaults, facts)?
                }
                // Profiles may reference profiles; modules may not (II.7 step 2).
                Statement::Use(Reference::Profile(p), _) => {
                    let inner = self.resolve(&p, &origin, facts, seen, &gates)?;
                    for m in inner.modules {
                        let defaults = self.declared_params(&m.name);
                        out.reach(m.name, m.gates, m.args, m.origin, &defaults, facts)?;
                    }
                    out.direct.extend(inner.direct);
                    // A profile's set math travels with it: `use Work` where Work excludes
                    // heavy means you asked for Work, and Work is Work-without-heavy.
                    out.ops.extend(inner.ops);
                }

                Statement::Exclude(r) => out.ops.push((SetOp::Exclude(r), origin)),
                Statement::Intersect(r) => out.ops.push((SetOp::Intersect(r), origin)),
                Statement::Subtract(p) => out.ops.push((SetOp::Subtract(p), origin)),
                Statement::Expr(e) => out.ops.push((SetOp::Expr(e), origin)),

                other => out.direct.push((other, origin, gates)),
            }
        }

        seen.pop();
        Ok(out)
    }

    /// The defaults a module's parameters carry, or none when its file cannot be read or
    /// parsed — that error is reported where the module is loaded, not while comparing uses.
    fn declared_params(&self, module: &str) -> Vec<(String, Option<String>)> {
        crate::model::modules::declared_params(self.layout, self.backends, module)
            .unwrap_or_default()
    }

    /// II.5's error must teach the rule, not just say no.
    fn missing(&self, name: &str, asked_by: &Origin) -> GrammarError {
        let modules_dir = self.layout.modules_dir();
        let lower = name.to_lowercase();
        if modules_dir.join(format!("{}.txt", lower)).is_file() {
            return GrammarError::new(asked_by.clone(), format!("no profile named `{}`", name))
                .with_hint(format!(
                "did you mean the module `{}`? Profiles are Capitalized, modules are lowercase.",
                lower
            ));
        }
        let available = self.available();
        let hint = if available.is_empty() {
            "`profiles/` holds no profiles yet.".to_string()
        } else {
            format!("Profiles on this machine: {}.", available.join(", "))
        };
        GrammarError::new(asked_by.clone(), format!("no profile named `{}`", name)).with_hint(hint)
    }
}

/// The `active` file: a plain list of profile names, unioned (SPEC II.6).
///
/// Answers exactly one question — *what is this machine set to right now?* Nothing else
/// goes in it.
///
/// **`facts` must carry this run's variables.** There is deliberately no form that detects
/// its own: a `when $role == travel` block read against the empty set is not a block that
/// fails to match, it is an unknown key, and every caller that took the convenient form
/// refused a correct file (W8).
pub fn parse_active(file: &std::path::Path, body: &str, facts: &HostFacts) -> Result<Vec<String>> {
    Ok(read_active(file, body, facts)?
        .into_iter()
        .filter(|e| e.on)
        .map(|e| e.name)
        .collect())
}

/// One name in `active`, and whether this machine gets it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActiveEntry {
    pub name: String,
    /// 1-based, as an editor counts.
    pub line: usize,
    /// Inside a `when` block, and if so which — so `deactivate` can say *"it is still
    /// activated by the `when` block on line 4"* rather than silently doing nothing.
    pub gate: Option<String>,
    /// Whether it applies to this host. A name inside a `when` that does not match is in
    /// the file and not in force.
    pub on: bool,
}

/// Read `active` with its `when` blocks intact.
///
/// `when` gates it like any other file — one rule, everywhere (II.2). `active` used to be
/// the exception: it rejected any line with more than one word, so the `when host == laptop
/// {` in II.6's own example was a hard error.
pub fn read_active(
    file: &std::path::Path,
    body: &str,
    facts: &HostFacts,
) -> Result<Vec<ActiveEntry>> {
    // The block structure is the shared one (`grammar::gated`) — `priority` reads the same
    // shape, and two copies of it had already drifted. What is left here is the one rule
    // that belongs to this file: a line names a profile, and profiles are Capitalized.
    let vocab = Vocabulary {
        noun: "profile name",
        holds: "`active` is a list of profile names, one per line, and `when` blocks. It \
                answers one question: what is this machine set to right now?",
        nesting: "`active` nests one level: name the condition once.",
        // A profile name answers one question and has nothing to configure.
        body: None,
    };

    let mut out: Vec<ActiveEntry> = Vec::new();
    for entry in gated::read(file, body, facts, &vocab)? {
        if !entry.text.chars().next().is_some_and(char::is_uppercase) {
            return Err(GrammarError::new(
                Origin::new(file, entry.line),
                format!("`{}` is not a profile name", entry.text),
            )
            .with_hint(
                "profiles are Capitalized, modules are lowercase. Only profiles can be \
                 activated.",
            ));
        }
        if let Some(existing) = out.iter_mut().find(|e| e.name == entry.text) {
            // The occurrence in force wins: a name inside a `when` block that does not apply
            // here activates nothing and must not shadow an unconditional line below it.
            if entry.on && !existing.on {
                *existing = ActiveEntry {
                    name: entry.text,
                    line: entry.line,
                    gate: entry.gate,
                    on: entry.on,
                };
            }
            continue;
        }
        out.push(ActiveEntry {
            name: entry.text,
            line: entry.line,
            gate: entry.gate,
            on: entry.on,
        });
    }
    Ok(out)
}

/// The entry that already activates `name` on this host, if there is one. A name inside a
/// `when` block that does not apply here is not activating anything, so `activate -a` must
/// append a top-level line rather than report it as already listed.
pub fn activating_entry<'a>(entries: &'a [ActiveEntry], name: &str) -> Option<&'a ActiveEntry> {
    entries.iter().find(|e| e.name == name && e.on)
}

/// A `when` block as a message names it: the condition, and what its variables are on this
/// machine right now.
///
/// A message naming a block without its variables' values points the reader at a file that
/// does not contain the answer — `active` says `when $role == travel`, and what `$role` is
/// was decided in `vars`, or by a program (W8).
pub fn describe_gate(predicate: &str, facts: &HostFacts) -> String {
    let values: Vec<String> = crate::model::vars::referenced_names(predicate)
        .into_iter()
        .map(|n| match facts.vars.get(&n) {
            Some(v) => format!("${} is {}", n, v),
            None => format!("${} is undefined", n),
        })
        .collect();
    if values.is_empty() {
        return format!("`when {}`", predicate);
    }
    format!("`when {}` ({})", predicate, values.join(", "))
}

/// A name `deactivate` took out, and the `when` block it came from if it was in one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removal {
    pub name: String,
    pub line: usize,
    pub gate: Option<String>,
}

/// A `when` block that went with the last name in it, or that `activate` replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockDrop {
    pub predicate: String,
    pub line: usize,
}

/// A name found only inside a `when` block that does not apply here. `active` is committed
/// and shared, so this host does not edit the arm another host runs on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotHere {
    pub name: String,
    pub predicate: String,
    pub line: usize,
}

/// The result of taking names out of an `active` body: the new text, and everything the
/// command has to be able to say about it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ActiveEdit {
    pub body: String,
    pub removed: Vec<Removal>,
    pub emptied: Vec<BlockDrop>,
    pub elsewhere: Vec<NotHere>,
    pub absent: Vec<String>,
}

impl ActiveEdit {
    pub fn changed(&self) -> bool {
        !self.removed.is_empty()
    }
}

/// `deactivate NAME…` (II.6): take each name out of the top level **and out of every `when`
/// block that applies to this host**, dropping a block the removal empties.
///
/// Removing the top-level line and leaving the name switched on by a block two lines down
/// would report a state the machine did not reach — the verb has to mean what it says. A
/// block that does not apply here is not activating anything, so there is nothing in it to
/// deactivate and it is left alone.
pub fn remove_from_active(
    file: &std::path::Path,
    body: &str,
    names: &[String],
    facts: &HostFacts,
) -> Result<ActiveEdit> {
    // Parse first: a malformed `active` must fail before anything is rewritten.
    read_active(file, body, facts)?;

    // Read past the mark as `read_active` does, or a name on line one is a name nobody typed.
    let bare = |raw: &str| -> String {
        crate::config::grammar::strip_comment(crate::config::without_bom(raw))
            .trim()
            .to_string()
    };

    struct Open {
        header: String,
        line: usize,
        predicate: String,
        on: bool,
        kept: Vec<String>,
        had_names: bool,
        keeps_a_name: bool,
    }

    let mut edit = ActiveEdit::default();
    let mut out: Vec<String> = Vec::new();
    let mut open: Option<Open> = None;

    for (idx, raw) in body.lines().enumerate() {
        let line_no = idx + 1;
        let text = bare(raw);

        if let Some(header) = crate::config::grammar::block_header(&text) {
            // A header that is not a `when` reaches this writer only from a file `gated::read`
            // has already refused, so an empty predicate here is the absent one, not a false
            // gate hiding what the block holds.
            let predicate = crate::config::grammar::when_predicate(header).unwrap_or("");
            open = Some(Open {
                header: raw.to_string(),
                line: line_no,
                predicate: predicate.to_string(),
                on: crate::config::parser::eval_when(predicate, facts).unwrap_or(false),
                kept: Vec::new(),
                had_names: false,
                keeps_a_name: false,
            });
            continue;
        }

        if text == "}" {
            let Some(b) = open.take() else { continue };
            // A block whose last name just left is not left behind empty — an empty `when`
            // is a rule about nothing.
            if b.had_names && !b.keeps_a_name {
                edit.emptied.push(BlockDrop {
                    predicate: b.predicate,
                    line: b.line,
                });
                continue;
            }
            out.push(b.header);
            out.extend(b.kept);
            out.push(raw.to_string());
            continue;
        }

        let is_name = !text.is_empty();
        let targeted = names.iter().any(|n| n == &text);

        match &mut open {
            Some(b) => {
                if is_name {
                    b.had_names = true;
                }
                if targeted && b.on {
                    edit.removed.push(Removal {
                        name: text,
                        line: line_no,
                        gate: Some(b.predicate.clone()),
                    });
                    continue;
                }
                if targeted {
                    edit.elsewhere.push(NotHere {
                        name: text,
                        predicate: b.predicate.clone(),
                        line: line_no,
                    });
                }
                if is_name {
                    b.keeps_a_name = true;
                }
                b.kept.push(raw.to_string());
            }
            None => {
                if targeted {
                    edit.removed.push(Removal {
                        name: text,
                        line: line_no,
                        gate: None,
                    });
                    continue;
                }
                out.push(raw.to_string());
            }
        }
    }

    for name in names {
        let seen = edit.removed.iter().any(|r| &r.name == name)
            || edit.elsewhere.iter().any(|e| &e.name == name);
        if !seen {
            edit.absent.push(name.clone());
        }
    }

    // Rejoin with the line ending the file already used: `str::lines()` dropped the CR, and a
    // bare `\n` here turned every CRLF `active` into an LF one in full — the whole-file diff
    // `edit.rs::rejoin` exists to prevent.
    let eol = crate::config::line_ending_of(body);
    edit.body = out.join(eol);
    if !edit.body.is_empty() {
        edit.body.push_str(eol);
    }
    edit.body = crate::config::with_bom_of(body, edit.body);
    Ok(edit)
}

/// Every `when` block in an `active` body, for `activate` to name as it overwrites them.
///
/// The set form sets, blocks included (II.6) — but automatic and silent are different things,
/// so it has to be able to say which blocks went.
pub fn blocks_in_active(body: &str) -> Vec<BlockDrop> {
    let mut out = Vec::new();
    for (idx, raw) in crate::config::without_bom(body).lines().enumerate() {
        let text = crate::config::grammar::strip_comment(raw).trim();
        if let Some(header) = crate::config::grammar::block_header(text) {
            if let Some(pred) = crate::config::grammar::when_predicate(header) {
                out.push(BlockDrop {
                    predicate: pred.to_string(),
                    line: idx + 1,
                });
            }
        }
    }
    out
}
