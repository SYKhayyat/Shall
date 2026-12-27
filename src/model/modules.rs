use super::cycle::{self, Hop, Visit};
use super::layout::{Layout, ModuleName};
use crate::config::grammar::{
    parse_document, BackendNames, Document, Gates, GrammarError, Origin, Reference, Result,
    Statement,
};
use crate::config::parser::HostFacts;
use std::collections::HashMap;

/// Names the set operation if `stmt` is one, and `None` if a module may hold it.
///
/// II.3: a module is a list. `-` subtraction does not exist in one; `absent:` does. Choosing
/// is the profile's job (II.4, V.2), and set math is choosing.
pub fn set_math_in_a_module(stmt: &Statement) -> Option<&'static str> {
    match stmt {
        Statement::Exclude(_) => Some("exclude"),
        Statement::Intersect(_) => Some("intersect"),
        Statement::Subtract(_) => Some("`-` subtraction"),
        Statement::Expr(_) => Some("a set expression"),
        _ => None,
    }
}

/// Loads modules on demand (SPEC II.3).
///
/// **Shall only parses what the active profiles reach.** Not an optimisation: the old
/// resolver seeded every `.txt` in the folder unconditionally, which is why `group:editors`
/// was already a no-op before anyone deleted it — the file was loaded before you named it,
/// so it looked like opt-in and was not (V.4). Nothing is active unless a profile names it.
pub struct ModuleLoader<'a> {
    layout: &'a Layout,
    backends: &'a dyn BackendNames,
    cache: HashMap<String, Document>,
}

impl<'a> ModuleLoader<'a> {
    pub fn new(layout: &'a Layout, backends: &'a dyn BackendNames) -> Self {
        Self {
            layout,
            backends,
            cache: HashMap::new(),
        }
    }

    /// Load a module by name, parsing it the first time it is reached.
    pub fn load(&mut self, name: &str, asked_by: &Origin) -> Result<&Document> {
        let key = name.to_lowercase();
        if !self.cache.contains_key(&key) {
            let doc = self.read(&key, asked_by)?;
            self.cache.insert(key.clone(), doc);
        }
        Ok(&self.cache[&key])
    }

    fn read(&self, name: &str, asked_by: &Origin) -> Result<Document> {
        let module = ModuleName::new(name).map_err(|e| GrammarError::new(asked_by.clone(), e))?;
        let path = self.layout.module_file(&module);
        let body = match std::fs::read_to_string(&path) {
            Ok(body) => body,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return Err(GrammarError::new(
                    asked_by.clone(),
                    format!("no module named `{}`", name),
                )
                .with_hint(self.suggest(name)));
            }
            Err(e) => {
                return Err(GrammarError::new(
                    Origin::new(&path, 0),
                    format!("the module cannot be read: {e}"),
                )
                .with_hint(
                    "Shall does not guess at what an unreadable file would have said. Fix \
                     the file or its permissions and run again.",
                ));
            }
        };
        let doc = parse_document(&path, &body, self.backends)?;
        self.reject_profile_references(&doc)?;
        Ok(doc)
    }

    /// **A module can `use` other modules. A module can NEVER reference a profile** (II.3).
    ///
    /// The layering rule. Without it, "what does `editors` contain?" has a different answer
    /// depending on what you activated — the library cannot depend on the app (V.2).
    ///
    /// The per-statement half is [`set_math_in_a_module`], shared with the editor: what may
    /// not be read out of a module file may not be written into one either, and two copies of
    /// that rule is how a writer comes to produce files the reader refuses.
    fn reject_profile_references(&self, doc: &Document) -> Result<()> {
        for (stmt, origin) in flatten(doc) {
            if let Statement::Use(Reference::Profile(p), _) = stmt {
                return Err(GrammarError::new(
                    origin.clone(),
                    format!("a module cannot `use` the profile `{}`", p),
                )
                .with_hint(
                    "profiles choose; modules hold. If a module could name a profile, what a \
                     module contains would depend on what you activated.",
                ));
            }
            if let Some(what) = set_math_in_a_module(stmt) {
                return Err(GrammarError::new(
                    origin.clone(),
                    format!("a module cannot use {}", what),
                )
                .with_hint(
                    "a module is a list of what it holds; set math is how a profile chooses \
                     between them. To say something must NOT exist, write `absent:apt:foo`.",
                ));
            }
        }
        Ok(())
    }

    /// II.5's error: it must teach the rule, not just say no.
    fn suggest(&self, missing: &str) -> String {
        let mut names = self.available();
        names.sort();
        if let Some(hit) = names.iter().find(|n| n.eq_ignore_ascii_case(missing)) {
            return format!(
                "did you mean the module `{}`? Profiles are Capitalized, modules are lowercase.",
                hit
            );
        }
        if names.is_empty() {
            return format!(
                "`modules/{}.txt` does not exist, and `modules/` holds no modules yet.",
                missing
            );
        }
        format!(
            "`modules/{}.txt` does not exist. Modules on this machine: {}.",
            missing,
            names.join(", ")
        )
    }

    /// Every module the folder holds. **`modules/*.txt`. The folder decides** — anything
    /// else is silently ignored, so a `README.md` costs nothing (II.3).
    pub fn available(&self) -> Vec<String> {
        let Ok(rd) = std::fs::read_dir(self.layout.modules_dir()) else {
            return Vec::new();
        };
        let mut out: Vec<String> = rd
            .filter_map(|e| e.ok())
            .filter(|e| e.file_type().map(|t| t.is_file()).unwrap_or(false))
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                name.strip_suffix(".txt").map(str::to_lowercase)
            })
            .collect();
        out.sort();
        out
    }
}

/// Every statement in a document, ignoring `when` (which needs host facts). Used for the
/// structural checks that must hold regardless of which host reads the file — a module
/// referencing a profile is wrong on every machine, not just this one.
pub fn flatten(doc: &Document) -> Vec<(&Statement, &Origin)> {
    fn walk<'a>(
        items: &'a [crate::config::grammar::Item],
        out: &mut Vec<(&'a Statement, &'a Origin)>,
    ) {
        use crate::config::grammar::{Block, Item};
        for item in items {
            match item {
                Item::Statement(s, o) => out.push((s, o)),
                Item::Block(Block::Module(_, body), _) | Item::Block(Block::When(_, body), _) => {
                    walk(body, out)
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(&doc.items, &mut out);
    out
}

/// The statements a module contributes on this host, following `use` into other modules.
///
/// Cycles are stopped by `seen`: `a` using `b` using `a` is a mistake, not a reason to hang.
///
/// `inherited` is what already gated the reader's way in — the `active` block that turned the
/// profile on, the profile's `when` around its `use`. A module's own blocks append to it, so a
/// statement carries the whole chain that admitted it and not just its last link (W11).
pub fn expand<'a>(
    loader: &mut ModuleLoader<'a>,
    name: &str,
    asked_by: &Origin,
    facts: &HostFacts,
    walk: &mut Walk<'_>,
) -> Result<Vec<(Statement, Origin, Gates)>> {
    expand_args(loader, name, asked_by, facts, walk, &[])
}

/// How an expansion got here: the modules on the path, and the gates that admitted the reader.
///
/// **One value because they are answered together.** `seen` is what stops `a` using `b` using
/// `a`, and the path it holds is also what names the loop in the error; `inherited` is the chain
/// of `when`s a statement carries (W11). A nested `use` extends both, and keeping them apart is
/// how a recursion would carry one and forget the other.
pub struct Walk<'a> {
    /// Modules currently being expanded, outermost first.
    pub seen: &'a mut Vec<Visit>,
    /// The gates already around the reader — a module's own blocks append to it.
    pub inherited: &'a Gates,
}

/// [`expand`], with call-site arguments binding this module's `param`s (U32).
///
/// The ordinary `use editors` reaches this with `args` empty and behaves exactly as before — no
/// params, no substitution, nothing to bind. `use workstation(user=shaul)` reaches it with the
/// bindings, which become a scope every statement's `$param` references are substituted against,
/// **leaving unknown `$refs` intact** so the later global `vars` pass still resolves them (and
/// still errors on a real typo). A required `param` the call omits is a loud error naming the
/// module and the parameter (V.78) — never a silent empty string.
pub fn expand_args<'a>(
    loader: &mut ModuleLoader<'a>,
    name: &str,
    asked_by: &Origin,
    facts: &HostFacts,
    walk: &mut Walk<'_>,
    args: &[(String, String)],
) -> Result<Vec<(Statement, Origin, Gates)>> {
    let key = name.to_lowercase();
    let entered = Hop::new(asked_by.clone(), format!("use {}", name));
    if let Some(start) = walk.seen.iter().position(|v| v.key == key) {
        // The loop only — what led *into* it is not part of it.
        let mut hops: Vec<Hop> = walk.seen[start + 1..]
            .iter()
            .map(|v| v.entered.clone())
            .collect();
        hops.push(entered);
        return Err(GrammarError::new(
            asked_by.clone(),
            cycle::describe("modules use each other in a loop", &hops, &key),
        )
        .with_hint("a module cannot use itself, directly or through another."));
    }
    walk.seen.push(Visit {
        key: key.clone(),
        entered,
    });

    // Bind params from the *raw* document (ungated), then flatten with the params merged into
    // the facts — so a `when $gpu == nvidia` inside the module sees the bound parameter, not just
    // a `link:` value does (XIII.29). Both are done while the doc is borrowed; `stmts` and
    // `scope` are owned so the borrow ends before the recursive `expand_args` below.
    let (scope, stmts) = {
        let doc = loader.load(&key, asked_by)?;
        let raw_scope = bind_params(doc, args, &key, asked_by)?;
        let scope = resolve_params(&raw_scope, args, facts, &key, asked_by)?;
        let mut augmented = facts.clone();
        for (k, v) in &scope {
            augmented
                .vars
                .insert(k.clone(), crate::model::vars::Value::parse_literal(v));
        }
        let stmts = doc.statements_with_gating(&augmented)?;
        (scope, stmts)
    };

    let mut out = Vec::new();
    for (stmt, origin, own) in stmts {
        let mut gates = walk.inherited.clone();
        gates.extend(own);
        match stmt {
            // A `param` is consumed here: it declared what this module takes, and binding it is
            // this function's job. It never reaches the resolved statement stream.
            Statement::Param { .. } => continue,
            Statement::Use(Reference::Module(m), child_args) => {
                // A nested `use inner(x=$user)` may reference this module's own parameters, so
                // its argument values are substituted before the inner module binds them.
                let child_args = substitute_args(&child_args, &scope);
                out.extend(expand_args(
                    loader,
                    &m,
                    &origin,
                    facts,
                    &mut Walk {
                        seen: &mut *walk.seen,
                        inherited: &gates,
                    },
                    &child_args,
                )?);
            }
            // Rejected at load time; unreachable, but not worth an unwrap.
            Statement::Use(Reference::Profile(_), _) => continue,
            mut other => {
                if !scope.is_empty() {
                    substitute_in_statement(&mut other, &scope);
                }
                out.push((other, origin, gates));
            }
        }
    }
    walk.seen.pop();
    Ok(out)
}

/// Call-site arguments for a module walked as a root rather than `use`d — `check config`
/// parses every module whether or not a profile reaches it. A required `param` gets a
/// placeholder so its body can be walked; a `use` that omits one still errors in `bind_params`.
pub fn root_args(doc: &Document) -> Vec<(String, String)> {
    doc.every_statement()
        .into_iter()
        .filter_map(|(s, _, _)| match s {
            Statement::Param {
                name,
                default: None,
            } => Some((name.clone(), String::new())),
            _ => None,
        })
        .collect()
}

/// The `param`s a document declares, with their defaults.
fn params_of(doc: &Document) -> Vec<(String, Option<String>)> {
    params_with_origins(doc)
        .into_iter()
        .map(|(name, default, _)| (name, default))
        .collect()
}

/// The `param`s a document declares, each with the line that declared it.
fn params_with_origins(doc: &Document) -> Vec<(String, Option<String>, Origin)> {
    doc.every_statement()
        .into_iter()
        .filter_map(|(s, o, _)| match s {
            Statement::Param { name, default } => Some((name.clone(), default.clone(), o.clone())),
            _ => None,
        })
        .collect()
}

/// The `param` defaults a module declares, read from its file.
///
/// `None` when the module cannot be read or parsed, so comparing two `use` lines never turns
/// into the error a missing or broken module reports on its own.
pub fn declared_params(
    layout: &Layout,
    backends: &dyn BackendNames,
    module: &str,
) -> Option<Vec<(String, Option<String>)>> {
    let module = ModuleName::new(module).ok()?;
    let path = layout.module_file(&module);
    let body = std::fs::read_to_string(&path).ok()?;
    let doc = parse_document(&path, &body, backends).ok()?;
    Some(params_of(&doc))
}

/// Bind a module's declared `param`s against the call-site `args` (U32). A `param` with a
/// default falls back to it; a required `param` the call omits is an error, and an argument that
/// names no `param` is an error too — a closed vocabulary names its typos rather than binding
/// them to nothing (VIII.2).
fn bind_params(
    doc: &Document,
    args: &[(String, String)],
    module: &str,
    asked_by: &Origin,
) -> Result<std::collections::HashMap<String, String>> {
    // Ungated, so a `param` is found regardless of any `when` around it — and a param must be
    // bound before `when` is evaluated, since a param may be what a `when` tests.
    let params = params_with_origins(doc);

    // A parameter declared twice would silently shadow: the scope is a map, so only the last
    // default would bind every `$name` in the module.
    let mut declared_at: std::collections::HashMap<&str, &Origin> =
        std::collections::HashMap::new();
    for (name, _, origin) in &params {
        if let Some(first) = declared_at.insert(name.as_str(), origin) {
            return Err(GrammarError::new(
                origin.clone(),
                format!(
                    "module `{}` declares parameter `{}` twice: once at {}, again here",
                    module, name, first
                ),
            )
            .with_hint(
                "a module takes each parameter once — delete the duplicate line; which of the \
                 two defaults wins is not something to guess.",
            ));
        }
    }

    // An argument that names no parameter is a typo, caught rather than dropped.
    for (k, _) in args {
        if !params.iter().any(|(name, _, _)| name == k) {
            return Err(GrammarError::new(
                asked_by.clone(),
                format!("module `{}` has no parameter `{}`", module, k),
            )
            .with_hint(if params.is_empty() {
                format!("`{}` declares no parameters.", module)
            } else {
                format!(
                    "`{}` takes: {}.",
                    module,
                    params
                        .iter()
                        .map(|(n, _, _)| n.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                )
            }));
        }
    }

    let mut scope = std::collections::HashMap::new();
    for (name, default, _) in params {
        let value = args
            .iter()
            .find(|(k, _)| k == &name)
            .map(|(_, v)| v.clone())
            .or_else(|| default.clone());
        match value {
            Some(v) => {
                scope.insert(name, v);
            }
            None => {
                return Err(GrammarError::new(
                    asked_by.clone(),
                    format!("module `{}` requires parameter `{}`", module, name),
                )
                .with_hint(format!(
                    "pass it: `use {}({}=…)`, or give the parameter a default: `param {} = …`.",
                    module, name, name
                )));
            }
        }
    }
    Ok(scope)
}

/// Resolve a module's bound parameter values in dependency order.
///
/// A default may name another parameter of the same module (`param base = /opt`, `param dir =
/// $base/app`), so a value is only resolved once every parameter it references is. A call-site
/// argument written as `$role` is expanded strictly — an unknown name there is the caller's
/// typo — and a default leniently, because an unknown `$ref` there may be for the global vars
/// pass that runs later.
fn resolve_params(
    raw: &HashMap<String, String>,
    args: &[(String, String)],
    facts: &HostFacts,
    module: &str,
    asked_by: &Origin,
) -> Result<HashMap<String, String>> {
    let mut scope: HashMap<String, String> = HashMap::new();
    while scope.len() < raw.len() {
        let mut progressed = false;
        for (name, written) in raw {
            if scope.contains_key(name) {
                continue;
            }
            if param_references(written, raw)
                .iter()
                .any(|r| !scope.contains_key(r))
            {
                continue;
            }
            let substituted = substitute_params(written, &scope);
            let resolved = if args.iter().any(|(arg, _)| arg == name) {
                expand_keeping_escape(&substituted, facts, asked_by)?
            } else {
                expand_keeping_escape(&substituted, facts, asked_by)
                    .unwrap_or_else(|_| substituted.clone())
            };
            scope.insert(name.clone(), resolved);
            progressed = true;
        }
        if !progressed {
            let mut stuck: Vec<&str> = raw
                .keys()
                .filter(|k| !scope.contains_key(*k))
                .map(String::as_str)
                .collect();
            stuck.sort_unstable();
            return Err(GrammarError::new(
                asked_by.clone(),
                format!(
                    "module `{}` has a parameter cycle: {}",
                    module,
                    stuck.join(", ")
                ),
            )
            .with_hint(
                "a default may name another parameter of the same module, but not itself, \
                 directly or through another.",
            ));
        }
    }
    Ok(scope)
}

/// [`crate::model::vars::expand`] except that `$$` is left for the one global pass that turns
/// it into a literal `$`: expanding it here would hand that pass a single `$` to read as a
/// variable reference.
fn expand_keeping_escape(value: &str, facts: &HostFacts, origin: &Origin) -> Result<String> {
    if !value.contains("$$") {
        return crate::model::vars::expand(value, facts, origin);
    }
    let mut out = String::with_capacity(value.len());
    for (i, piece) in value.split("$$").enumerate() {
        if i > 0 {
            out.push_str("$$");
        }
        out.push_str(&crate::model::vars::expand(piece, facts, origin)?);
    }
    Ok(out)
}

/// The parameters of this module that a value references.
fn param_references(value: &str, raw: &HashMap<String, String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = value;
    while let Some(at) = rest.find('$') {
        let after = &rest[at + 1..];
        if let Some(tail) = after.strip_prefix('$') {
            rest = tail;
            continue;
        }
        let (referenced, remainder) = crate::model::vars::split_reference(after);
        match referenced {
            Some(name) => {
                if raw.contains_key(name) && !out.iter().any(|n| n == name) {
                    out.push(name.to_string());
                }
                rest = remainder;
            }
            None => rest = after,
        }
    }
    out
}

/// Replace `$param` in a value for every `param` in `scope`, leaving any other `$ref` verbatim.
///
/// This is deliberately *not* `vars::expand`: params are an inner scope resolved before the
/// global one, so an unknown `$ref` here is not an error — it is a global variable the later pass
/// will resolve (or a real typo the later pass will name). `$$` passes through untouched for
/// that pass to turn into a literal `$`.
fn substitute_params(value: &str, scope: &std::collections::HashMap<String, String>) -> String {
    if scope.is_empty() || !value.contains('$') {
        return value.to_string();
    }
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(at) = rest.find('$') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        // `$$` stays `$$`: the one global pass on the statement turns it into a literal `$`.
        // Collapsing it here exposed a single `$` that pass then read as a variable reference.
        if let Some(tail) = after.strip_prefix('$') {
            out.push_str("$$");
            rest = tail;
            continue;
        }
        let (referenced, remainder) = crate::model::vars::split_reference(after);
        match referenced {
            Some(name) if scope.contains_key(name) => {
                out.push_str(&scope[name]);
                rest = remainder;
            }
            // Not a param (unknown, or `$` not followed by a reference): leave it for the
            // global vars pass, verbatim.
            _ => {
                out.push('$');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Substitute params into the values of a nested `use`'s arguments (`use inner(x=$user)`).
fn substitute_args(
    args: &[(String, String)],
    scope: &std::collections::HashMap<String, String>,
) -> Vec<(String, String)> {
    args.iter()
        .map(|(k, v)| (k.clone(), substitute_params(v, scope)))
        .collect()
}

/// Substitute params into every interpolatable field of a statement — the same fields the global
/// `vars` pass touches, so the two scopes reach exactly the same places (V.62).
fn substitute_in_statement(
    stmt: &mut Statement,
    scope: &std::collections::HashMap<String, String>,
) {
    let sub = |s: &mut String| *s = substitute_params(s, scope);
    match stmt {
        Statement::Package(d) | Statement::Absent(d) => {
            for value in d.options.values_mut() {
                sub(value);
            }
        }
        Statement::Shim(name, opts)
        | Statement::Service(name, opts)
        | Statement::Link(name, opts)
        | Statement::Dir(name, opts)
        | Statement::Clone(name, opts)
        | Statement::Setting(name, opts)
        | Statement::Exec(name, opts)
        | Statement::Generate(name, opts)
        | Statement::Dotfiles(name, opts)
        | Statement::Firewall(name, opts)
        | Statement::Invariant(name, opts) => {
            sub(name);
            for value in opts.values_mut() {
                sub(value);
            }
        }
        Statement::Repo { spec, options, .. } => {
            sub(spec);
            for value in options.values_mut() {
                sub(value);
            }
        }
        // A schedule's `run` is a shell command where `$` is the shell's; set math and `use`
        // name files, not values; a param never reaches here.
        Statement::Schedule(..)
        | Statement::Use(..)
        | Statement::Param { .. }
        | Statement::Exclude(_)
        | Statement::Intersect(_)
        | Statement::Subtract(_)
        | Statement::Expr(_)
        | Statement::Var { .. } => {}
    }
}
