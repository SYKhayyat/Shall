use super::layout::{Layout, ModuleName};
use super::modules::ModuleLoader;
use super::profiles::{parse_active, ProfileLoader};
use crate::config::grammar::{
    placed_statements, statement, BackendNames, GrammarError, Origin, Placed, Result, Statement,
};
use crate::config::parser::HostFacts;
use std::path::PathBuf;

/// Where a line goes (SPEC II.8's `--into`).
///
/// Case decides, everywhere: `Editors` is a profile, `editors` is a module (II.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Target {
    Module(ModuleName),
    Profile(String),
}

impl Target {
    pub fn parse(name: &str, origin: &Origin) -> Result<Self> {
        match name.chars().next() {
            Some(c) if c.is_uppercase() => Ok(Target::Profile(name.to_string())),
            Some(c) if c.is_lowercase() => Ok(Target::Module(
                ModuleName::new(name).map_err(|e| GrammarError::new(origin.clone(), e))?,
            )),
            _ => Err(GrammarError::new(
                origin.clone(),
                format!("`{}` is neither a module nor a profile", name),
            )
            .with_hint("profiles are Capitalized, modules are lowercase.")),
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Target::Module(n) => n.as_str(),
            Target::Profile(n) => n,
        }
    }

    pub(crate) fn file(&self, layout: &Layout) -> PathBuf {
        match self {
            Target::Module(n) => layout.module_file(n),
            Target::Profile(n) => layout.profile_file(n),
        }
    }
}

/// The three landing modules, named for how the package arrived (II.8).
///
/// Provenance ends up in the filename, so `modules/hooks.txt` is exactly what got in behind
/// Shall's back. One `local.txt` mixed them and forgot which was which (V.40).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Landing {
    Imperative,
    Hooks,
    Adopted,
}

impl Landing {
    pub fn module(self) -> &'static str {
        match self {
            Landing::Imperative => "imperative",
            Landing::Hooks => "hooks",
            Landing::Adopted => "adopted",
        }
    }

    pub fn target(self) -> Target {
        Target::Module(ModuleName::literal(self.module()))
    }

    /// Why this file exists, written into it the first time Shall creates it.
    fn header(self) -> &'static str {
        match self {
            Landing::Imperative => {
                "# Packages that arrived via `shall apply`.\n\
                 #\n\
                 # This is an ordinary module: read it, edit it, delete a line to uninstall.\n\
                 # Shall writes here so an imperative command still ends up as a file you own.\n\n"
            }
            Landing::Hooks => {
                "# Packages that arrived behind Shall's back — `apt install`, caught by the hook.\n\
                 #\n\
                 # This is an ordinary module: read it, edit it, delete a line to uninstall.\n\n"
            }
            Landing::Adopted => {
                "# Packages that arrived via `shall adopt` — what was already on this machine.\n\
                 #\n\
                 # This is an ordinary module: read it, edit it, delete a line to uninstall.\n\n"
            }
        }
    }
}

/// One file Shall touched, for the sentence II.8 requires it to print.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Edit {
    pub file: PathBuf,
    /// The line written or removed.
    pub line: String,
    /// The profile that gained `use <module>`, if this write made the module reachable.
    pub wired_into: Option<String>,
}

impl Edit {
    /// `Added jq to modules/imperative.txt (used by profile Work)` — II.8: every command
    /// prints the file it touched.
    pub fn describe(&self, verb: &str) -> String {
        let mut s = format!("{} {} in {}", verb, self.line, self.file.display());
        if let Some(p) = &self.wired_into {
            s.push_str(&format!(
                "\n  Added `use {}` to profile {} — that module is now part \
                                 of this machine. It is a normal line you can read and delete.",
                self.module_name().unwrap_or_default(),
                p
            ));
        }
        s
    }

    fn module_name(&self) -> Option<String> {
        self.file
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
    }
}

/// Whether writes reach the disk.
///
/// Not a flag each verb remembers to check. `--dry-run uninstall` deleted the declaration for
/// real because the flag was consulted per-verb and this verb did not consult it, so the
/// decision now lives once, at the only place that opens a file for writing. Every [`Edit`] is
/// returned either way: a preview that reports nothing is as useless as one that writes.
///
/// **`bundle.rs` had a second one of these**, spelled `ToDisk | Preview`, with the same
/// `for_run(dry_run)` constructor and the same job — Q15, where `--dry-run bundle` wrote all
/// nine files and reported them in the past tense. Two enums for one question is two answers to
/// it: the next `--dry-run` verb would have had to pick a side, and a reader comparing them
/// would have had to work out whether `Preview` and `Planned` meant the same thing. They did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Writes {
    ToDisk,
    Planned,
}

/// How the verb a refusal is reported to can answer "which profile owns this?".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProfileChoice {
    /// `apply`/`declare` take `--into <Profile>`.
    Into,
    /// `adopt` takes no `--into`, so the remedy is a `use` line in a profile or one active profile.
    HandEdit,
}

impl Writes {
    /// The one place `--dry-run` becomes an editing mode, so no caller can decide it twice.
    pub fn for_run(dry_run: bool) -> Self {
        if dry_run {
            Writes::Planned
        } else {
            Writes::ToDisk
        }
    }

    pub fn previewing(self) -> bool {
        self == Writes::Planned
    }

    /// The three filesystem effects a preview must not have. They live on the type rather than
    /// beside each caller so that a write added later inherits the check by calling the same
    /// thing everything else calls — which is the whole argument of the paragraph above.
    pub async fn mkdir(self, p: &std::path::Path) -> crate::core::Result<()> {
        if self.previewing() {
            return Ok(());
        }
        crate::utils::file::ensure_dir_async(p).await
    }

    pub async fn write(self, p: &std::path::Path, contents: &str) -> crate::core::Result<()> {
        if self.previewing() {
            return Ok(());
        }
        // Through the one durable write
        // (`a_writer_that_reaches_the_disk_goes_through_one`), which is temp+rename
        // with the fsync this module used to hand-roll and got wrong by having no fsync
        // at all: a crash mid-write left a truncated module every later command parses.
        // This writer's own preview policy has already answered above; `persist`'s
        // global dry-run gate behind it is a second lock on the same door.
        crate::utils::file::persist_off_the_runtime(p, contents)
            .await
            .map(|_| ())
    }

    pub async fn copy(
        self,
        from: &std::path::Path,
        to: &std::path::Path,
    ) -> crate::core::Result<()> {
        if self.previewing() {
            return Ok(());
        }
        crate::utils::file::copy_over(from, to).await
    }
}

/// Edits your files: the other half of P1, where every imperative command is a shortcut for
/// editing a file and syncing.
pub struct Editor<'a> {
    layout: &'a Layout,
    backends: &'a dyn BackendNames,
    /// **Must carry this run's variables.** An editor reads `active` to find out which files
    /// its write has to reach, and a `when $role == travel` block read against no variables
    /// is an unknown key, not a block that does not match (W8).
    facts: HostFacts,
    writes: Writes,
}

impl<'a> Editor<'a> {
    pub fn new(
        layout: &'a Layout,
        backends: &'a dyn BackendNames,
        facts: HostFacts,
        writes: Writes,
    ) -> Self {
        Self {
            layout,
            backends,
            facts,
            writes,
        }
    }

    /// The only place this module opens a file for writing, so [`Writes::Planned`] is the only
    /// thing a preview has to get right.
    ///
    /// A failed write is an error that names the file. "Permission denied" with no path is a
    /// message nobody can act on.
    /// Reassemble lines with the line ending the file already used.
    ///
    /// **The grammar goes out of its way to accept a BOM because that is what Notepad writes,
    /// and then every rewrite converted the file to LF, which is the other thing Notepad
    /// writes.** `str::lines()` drops the carriage return along with the newline, so rejoining
    /// with a bare newline turns a CRLF module into an LF one in full: one `shall apply`
    /// becomes a whole-file diff, and every later `git blame` points at the run that touched
    /// the line endings instead of at the change. Two halves of one courtesy, one delivered.
    ///
    /// Decided by what the file actually contains rather than by the platform: a CRLF file on
    /// Linux and an LF file on Windows are both ordinary, and the answer is the same either
    /// way - leave it as it was found. A file with no newline at all takes the platform's.
    fn rejoin(original: &str, lines: &[String]) -> String {
        let eol = if !original.contains('\n') && cfg!(windows) {
            "\r\n"
        } else {
            crate::config::line_ending_of(original)
        };
        let mut body = lines.join(eol);
        body.push_str(eol);
        crate::config::with_bom_of(original, body)
    }

    fn read(path: &std::path::Path) -> Result<String> {
        crate::utils::file::text_to_edit(path).map_err(|e| {
            GrammarError::new(
                Origin::new(path, 0),
                format!(
                    "this file {}",
                    crate::utils::file::why_it_was_not_edited(&e)
                ),
            )
        })
    }

    /// The profile that gains `use <target>`, and its body with that line added in the line
    /// ending the profile already uses.
    fn use_line_for(
        &self,
        profile: Option<&str>,
        target: &Target,
    ) -> Result<Option<(PathBuf, String)>> {
        let Some(profile) = profile else {
            return Ok(None);
        };
        let file = self.layout.profile_file(profile);
        let mut body = Self::read(&file)?;
        let eol = crate::config::line_ending_of(&body);
        if !body.is_empty() && !body.ends_with('\n') {
            body.push_str(eol);
        }
        body.push_str(&format!("use {}{}", target.name(), eol));
        Ok(Some((file, body)))
    }

    fn write(&self, path: &std::path::Path, body: &str) -> Result<()> {
        if self.writes == Writes::Planned {
            return Ok(());
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| io_error(path, &e))?;
        }
        // Through the one durable write, same as the async twin above. Its global
        // dry-run gate is a second lock on a door this method has already answered.
        crate::utils::file::persist(path, body)
            .map(|_| ())
            .map_err(|e| io_error(path, &e))
    }

    /// Write `line` into `target`, and make sure something reaches it.
    ///
    /// A line in a module nothing activates is a line that does nothing, so this refuses
    /// rather than write one: `install` that quietly installs nothing is the disease.
    pub fn add(&self, target: &Target, line: &str) -> Result<Edit> {
        // Before anything is written, and here rather than in each caller. A line the grammar
        // cannot read wedges every later command — they all parse the model — and the file it
        // wedges is one Shall generated, so nobody sees it until the next command dies. The
        // pm-hook path reaches this with whatever was on a real `choco install` command line
        // (`choco:Google Chrome`), and `adopt` reached it with `winget list`'s
        // `ARP\Machine\X64\Android Studio`.
        let stmt = statement::parse(&Origin::argument(), line, self.backends)?;
        if let Target::Module(_) = target {
            if let Some(what) = super::modules::set_math_in_a_module(&stmt) {
                // Parsing is not enough: `winget:ARP\Machine\X64\Android Studio` parses — as
                // a set expression — and only the module-file context refuses it. Sharing
                // that rule with the reader is what keeps a written file readable.
                return Err(GrammarError::new(
                    Origin::argument(),
                    format!("a module cannot use {}", what),
                )
                .with_hint(
                    "a module is a list of what it holds; set math is how a profile chooses \
                     between them.",
                ));
            }
        }
        if let Target::Profile(_) = target {
            if let Some(refusal) = super::profiles::a_profile_cannot_hold(&stmt, Origin::argument())
            {
                // The reader's rule, asked before the write: a line the profile reader refuses
                // would wedge the whole model, and no later command could withdraw it.
                return Err(refusal);
            }
        }

        // Decided before writing. Writing the line and then failing to wire it leaves the
        // file changed and the machine not converging, which is the worst of both.
        let wired_into = match target {
            Target::Module(m) => self.reachable_via(m, ProfileChoice::Into)?,
            // A profile is reached by `active`, not by a `use` line somewhere else.
            Target::Profile(_) => None,
        };

        // Both files are read before either is written: a profile that cannot be read, found
        // after the module was written, is the half-done edit the paragraph above rules out.
        let path = target.file(self.layout);
        let existing = Self::read(&path)?;
        let wiring = self.use_line_for(wired_into.as_deref(), target)?;
        let created = existing.is_empty();
        let body = self.replace_or_append(&existing, line, created, target);

        self.write(&path, &body)?;
        if let Some((pf, b)) = &wiring {
            self.write(pf, b)?;
        }

        Ok(Edit {
            file: path,
            line: line.to_string(),
            wired_into,
        })
    }

    /// Replace a module's whole contents with generated text, and make sure something
    /// reaches it.
    ///
    /// For a module Shall writes rather than edits — `adopted`, which II.9 says is **one**
    /// file. A timestamped file per run would make the second `adopt` declare everything
    /// twice, and two declarations of one package is a conflict the resolver then refuses
    /// (II.7 rule 5). Overwriting is also what makes it re-runnable: `adopt` again and the
    /// answer is the machine as it is now, not the machine plus history.
    pub fn write_module(&self, target: &Target, body: &str) -> Result<Edit> {
        let wired_into = match target {
            // `adopt` has no `--into`, so its refusal must name a remedy the verb offers.
            Target::Module(m) => self.reachable_via(m, ProfileChoice::HandEdit)?,
            Target::Profile(_) => None,
        };

        let path = target.file(self.layout);
        let wiring = self.use_line_for(wired_into.as_deref(), target)?;
        self.write(&path, body)?;
        if let Some((pf, b)) = &wiring {
            self.write(pf, b)?;
        }

        Ok(Edit {
            file: path,
            line: format!("{} line(s)", body.lines().count()),
            wired_into,
        })
    }

    /// A second declaration of the same package would be a conflict the resolver then
    /// refuses (II.7 rule 5), so `install jq@version=2` must replace the `jq` line rather
    /// than sit next to it.
    fn replace_or_append(
        &self,
        existing: &str,
        line: &str,
        created: bool,
        target: &Target,
    ) -> String {
        let key = self.key_of(line);
        let hits: Vec<Placed> = match &key {
            Some(_) => placed_statements(existing, self.backends)
                .into_iter()
                .filter(|p| identity(&p.statement) == key)
                .collect(),
            None => Vec::new(),
        };
        let replaced = !hits.is_empty();
        let mut out: Vec<String> = Vec::new();

        for (idx, raw) in existing.lines().enumerate() {
            match hits.iter().position(|p| (p.first..=p.last).contains(&idx)) {
                Some(0) if idx == hits[0].first => out.push(format!("{}{}", indent_of(raw), line)),
                Some(_) => {}
                None => out.push(raw.to_string()),
            }
        }

        if !replaced {
            if created {
                if let Target::Module(m) = target {
                    if let Some(l) = landing_of(m) {
                        out.push(l.header().trim_end().to_string());
                        out.push(String::new());
                    }
                }
            }
            out.push(line.to_string());
        }

        Self::rejoin(existing, &out)
    }

    /// What `line` declares, as something an existing declaration can be compared with.
    ///
    /// Parsed, never split on `:`. A parser that trusts the prefix reads the backend half of
    /// `apt:jq` as a name, which is how removing a package called `apt` came to delete every
    /// `apt:*` line (S9).
    fn key_of(&self, line: &str) -> Option<String> {
        // The grammar's own rule, not a bare `find('#')`: a `#` glued inside a value
        // (`@content=#!/bin/sh`) is DATA, and only one after whitespace opens a comment.
        let line = crate::config::grammar::strip_comment(line).trim();
        if line.is_empty() {
            return None;
        }
        let stmt = statement::parse(&Origin::argument(), line, self.backends).ok()?;
        identity(&stmt)
    }

    /// Which profile must gain `use <module>` for this write to mean anything.
    ///
    /// `None` = already reached, nothing to do. `Some(p)` = add it to `p` and say so
    /// (II.8: a normal line you can read and delete — never implicit).
    fn reachable_via(&self, module: &ModuleName, choice: ProfileChoice) -> Result<Option<String>> {
        let active_file = self.layout.active_file();
        let body = std::fs::read_to_string(&active_file).unwrap_or_default();
        let active = parse_active(&active_file, &body, &self.facts)?;

        if self.reaches(&active, module) {
            return Ok(None);
        }

        match active.as_slice() {
            // One active profile: no question which of your identities owns this.
            [only] => Ok(Some(only.clone())),

            // Nothing is active, so there is nowhere for this to be reached from. Writing
            // the line anyway would report success and change nothing.
            [] => Err(GrammarError::new(
                Origin::new(&active_file, 0),
                "nothing is active, so there is nowhere to put this.",
            )
            .with_hint(match choice {
                ProfileChoice::Into => {
                    "activate a profile first (`shall activate Main`), or name one with \
                     `--into <Profile>`. A module no profile reaches is a module Shall never reads."
                }
                ProfileChoice::HandEdit => {
                    "activate a profile first (`shall activate Main`). A module no profile \
                     reaches is a module Shall never reads."
                }
            })),

            // Several: `--into` is how II.8 already asks this question, so ask it rather
            // than pick one of your identities at random and never mention it.
            many => Err(GrammarError::new(
                Origin::new(&active_file, 0),
                format!(
                    "{} profiles are active ({}), so which one should own `{}`?",
                    many.len(),
                    many.join(", "),
                    module
                ),
            )
            .with_hint(match choice {
                ProfileChoice::Into => format!(
                    "say where it goes: `--into {}` puts it in that profile, `--into <module>` \
                     in a module. Only needed once — after that the `use {}` line is there.",
                    many[0], module
                ),
                ProfileChoice::HandEdit => format!(
                    "add `use {}` to the profile that should own it, or leave one profile \
                     active (`shall activate {}`). Only needed once — after that the `use {}` \
                     line is there.",
                    module, many[0], module
                ),
            })),
        }
    }

    /// Whether any active profile already reaches this module.
    fn reaches(&self, active: &[String], module: &ModuleName) -> bool {
        let profiles = ProfileLoader::new(self.layout, self.backends);
        let mut loader = ModuleLoader::new(self.layout, self.backends);
        let asked = Origin::new(self.layout.active_file(), 0);

        for name in active {
            let Ok(r) = profiles.resolve(name, &asked, &self.facts, &mut Vec::new(), &Vec::new())
            else {
                continue;
            };
            for m in &r.modules {
                if m.name.eq_ignore_ascii_case(module.as_str()) {
                    return true;
                }
                // A module reached through another module is reached. The profile's real
                // arguments bind its params, or a required `param` would read as unreached.
                if let Ok(stmts) = super::modules::expand_args(
                    &mut loader,
                    &m.name,
                    &asked,
                    &self.facts,
                    &mut super::modules::Walk {
                        seen: &mut Vec::new(),
                        inherited: &Vec::new(),
                    },
                    &m.args,
                ) {
                    let want = self.layout.module_file(module);
                    if stmts.iter().any(|(_, o, _)| o.file == want) {
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Whether any of `files` declares `target_pkg`.
    pub fn declares_in(&self, files: &[PathBuf], target_pkg: &str) -> bool {
        let wanted = self.match_key(target_pkg);
        files.iter().any(|f| {
            std::fs::read_to_string(f)
                .map(|b| !self.found(&b, &wanted).is_empty())
                .unwrap_or(false)
        })
    }

    /// Where `body` declares what was asked for: each declaration whole, a `{ }` block from
    /// its header to its closing brace.
    fn found(&self, body: &str, wanted: &Match) -> Vec<Placed> {
        placed_statements(body, self.backends)
            .into_iter()
            .filter(|p| wanted.is(&p.statement))
            .collect()
    }

    /// Remove every declaration of `target_pkg` from `files`, returning what was removed.
    ///
    /// The match is on the package, never on the raw prefix: `apply --delete apt` must remove a
    /// package named `apt`, not every line whose backend is apt (S9).
    pub fn remove_from(&self, files: &[PathBuf], target_pkg: &str) -> Result<Vec<Edit>> {
        let wanted = self.match_key(target_pkg);
        let mut edits = Vec::new();

        for file in files {
            let Ok(body) = std::fs::read_to_string(file) else {
                continue;
            };
            let found = self.found(&body, &wanted);
            if found.is_empty() {
                continue;
            }
            let mut out: Vec<String> = Vec::new();
            let mut hit: Vec<String> = Vec::new();

            for (idx, raw) in body.lines().enumerate() {
                match found.iter().find(|p| (p.first..=p.last).contains(&idx)) {
                    Some(p) if idx == p.first => hit.push(as_written(raw)),
                    Some(_) => {}
                    None => out.push(raw.to_string()),
                }
            }
            let new_body = Self::rejoin(&body, &out);
            self.write(file, &new_body)?;
            for line in hit {
                edits.push(Edit {
                    file: file.clone(),
                    line,
                    wired_into: None,
                });
            }
        }
        Ok(edits)
    }

    /// Move a declared package to another manager (II.8's `teleport`): rewrite each line that
    /// declares `target_pkg` so its backend prefix is `new_backend`, in the module where it
    /// already lives. Options and trailing comments are kept — only the prefix changes.
    ///
    /// The sync that follows installs from the new manager and, because the old declaration is
    /// gone, removes the old copy as drift. So this is edit-the-line-then-sync like every other
    /// command; it adds no removal path of its own.
    pub fn retarget_backend(
        &self,
        files: &[PathBuf],
        target_pkg: &str,
        new_backend: &str,
    ) -> Result<Vec<Edit>> {
        let wanted = self.match_key(target_pkg);
        let mut edits = Vec::new();
        // Only a package has a manager to move between. On any other line the prefix is the
        // keyword, and overwriting it with a backend name turns `service:nginx` into a package.
        if !matches!(wanted, Match::Package { .. }) {
            return Ok(edits);
        }

        for file in files {
            let Ok(body) = std::fs::read_to_string(file) else {
                continue;
            };
            let found = self.found(&body, &wanted);
            if found.is_empty() {
                continue;
            }
            let mut out: Vec<String> = Vec::new();

            for (idx, raw) in body.lines().enumerate() {
                // The prefix is on the first line of a declaration; a block's body is options.
                if found.iter().any(|p| p.first == idx) {
                    let rewritten = rewrite_backend_prefix(raw, new_backend);
                    edits.push(Edit {
                        file: file.clone(),
                        line: as_written(&rewritten),
                        wired_into: None,
                    });
                    out.push(rewritten);
                } else {
                    out.push(raw.to_string());
                }
            }
            let new_body = Self::rejoin(&body, &out);
            self.write(file, &new_body)?;
        }
        Ok(edits)
    }

    /// What the user typed, as something to match against.
    pub(crate) fn match_key(&self, target: &str) -> Match {
        match statement::parse(&Origin::argument(), target, self.backends) {
            Ok(Statement::Package(d)) => Match::Package {
                backend: d.backend,
                name: d.selector.as_str().to_string(),
            },
            Ok(Statement::Absent(d)) => Match::Absent {
                backend: d.backend,
                name: d.selector.as_str().to_string(),
            },
            Ok(other) => match other_key(&other) {
                Some(k) => Match::Other(k),
                None => Match::Other(target.to_string()),
            },
            Err(_) => Match::Other(target.to_string()),
        }
    }
}

/// What `apply --delete`/`disable` was asked to find.
///
/// A package is matched on backend and name, because a bare name means "under whatever
/// backend has it". Everything else is matched whole: `service:nginx` names one thing.
pub(crate) enum Match {
    Package {
        backend: Option<String>,
        name: String,
    },
    /// An `absent:` line, asked for as one. Its own case because it is the opposite
    /// declaration about the same name: as a package target, `absent:apt:jq` would find the
    /// line that *wants* jq.
    Absent {
        backend: Option<String>,
        name: String,
    },
    Other(String),
}

impl Match {
    fn is(&self, stmt: &Statement) -> bool {
        match (self, stmt) {
            // **An `absent:` line is a KEEP-OFF guard, not a declaration of presence** — so a
            // plain package target never matches one. It used to: `uninstall jq` deleted a
            // standing `absent:cargo:jq`, silently lifting exactly the protection the user
            // had written against the package coming back.
            (Match::Package { backend, name }, Statement::Package(d)) => {
                if d.selector.as_str() != name {
                    return false;
                }
                match (backend, &d.backend) {
                    (Some(want), Some(got)) => want == got,
                    // A bare target names the package whatever backend holds it.
                    (None, _) => true,
                    (Some(_), None) => false,
                }
            }
            (Match::Absent { backend, name }, Statement::Absent(d)) => {
                d.selector.as_str() == name && &d.backend == backend
            }
            (Match::Other(k), other) => other_key(other).as_ref() == Some(k),
            _ => false,
        }
    }
}

/// What makes two declarations the same one, so that writing the second replaces the first.
///
/// An `absent:` line has one too, apart from the package's: two of them for one name that
/// differ in `@until` are a conflict the resolver refuses, exactly as two package lines are.
fn identity(stmt: &Statement) -> Option<String> {
    match stmt {
        Statement::Package(d) => Some(format!(
            "{}:{}",
            d.backend.clone().unwrap_or_default(),
            d.selector.as_str()
        )),
        Statement::Absent(_) => Some(format!("absent:{}", stmt.key())),
        // `use` is not an identity to replace: a module may use many.
        Statement::Use(..) => None,
        other => other_key(other),
    }
}

/// A line's leading whitespace, which a line written in its place keeps.
fn indent_of(raw: &str) -> &str {
    let raw = crate::config::without_bom(raw);
    &raw[..raw.len() - raw.trim_start().len()]
}

/// The first line of a declaration as the file had it, for the sentence that reports the edit.
/// A block is named by its header, with the body it carried elided.
fn as_written(raw: &str) -> String {
    let line = crate::config::without_bom(raw).trim();
    match crate::config::grammar::block_header(crate::config::grammar::strip_comment(line)) {
        Some(header) => format!("{} {{ … }}", header),
        None => line.to_string(),
    }
}

/// `service:nginx`, `shim:jq` — the identity of a non-package statement, for matching a line
/// `edit` was asked to add or remove.
///
/// The statement's own [`Statement::key`], narrowed: set math is an operation rather than a
/// thing with a name to look up, and a variable is not something `edit` adds or removes —
/// the `vars` file is hand-written. Packages are matched by [`Match::Package`], which knows
/// that a bare name means "under whatever backend has it".
fn other_key(stmt: &Statement) -> Option<String> {
    match stmt {
        Statement::Use(..) => Some(stmt.key()),
        _ if stmt.kind().is_some() => Some(stmt.key()),
        _ => None,
    }
}

/// Replace a declaration line's backend prefix with `new_backend`, keeping the package name,
/// its options, the original indentation, and any trailing comment. A bare-name line (no
/// prefix) gains one; a prefixed or chain line has its head replaced.
/// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a test
/// crate links the library without `cfg(test)`, so a private item is invisible there.
pub fn rewrite_backend_prefix(raw: &str, new_backend: &str) -> String {
    let raw = crate::config::without_bom(raw);
    let indent = indent_of(raw);
    // Where the comment starts is the grammar's ruling, not the first `#` byte: a value may
    // carry a bare `#` (`@content=#!/bin/sh`), and splitting on it mangled both halves.
    let stripped = crate::config::grammar::strip_comment(raw);
    let comment = &raw[stripped.len()..];
    // Where the prefix ends is the grammar's ruling too: a name may carry a `:` or an `@` of
    // its own (`apt:libc6:i386`, a quoted `"Halo: Reach"`), so neither byte marks the boundary.
    let tail = statement::after_backend_prefix(stripped.trim());
    let mut line = format!("{}{}:{}", indent, new_backend, tail);
    if !comment.is_empty() {
        line.push(' ');
        line.push_str(comment);
    }
    line
}

fn io_error(path: &std::path::Path, e: impl std::fmt::Display) -> GrammarError {
    GrammarError::new(
        Origin::new(path, 0),
        format!("could not write this file: {}", e),
    )
}

fn landing_of(module: &ModuleName) -> Option<Landing> {
    match module.as_str() {
        "imperative" => Some(Landing::Imperative),
        "hooks" => Some(Landing::Hooks),
        "adopted" => Some(Landing::Adopted),
        _ => None,
    }
}

/// Every module file the active profiles reach — what `apply --delete` edits (II.8).
pub fn active_module_files(
    layout: &Layout,
    backends: &dyn BackendNames,
    facts: &HostFacts,
) -> Vec<PathBuf> {
    let active_file = layout.active_file();
    let body = std::fs::read_to_string(&active_file).unwrap_or_default();
    let Ok(active) = parse_active(&active_file, &body, facts) else {
        return Vec::new();
    };

    let profiles = ProfileLoader::new(layout, backends);
    let mut loader = ModuleLoader::new(layout, backends);
    let asked = Origin::new(&active_file, 0);
    let mut out: Vec<PathBuf> = Vec::new();

    for name in &active {
        let Ok(r) = profiles.resolve(name, &asked, facts, &mut Vec::new(), &Vec::new()) else {
            continue;
        };
        // A profile may hold package lines directly (II.4), so it is a file `apply --delete`
        // must edit too.
        let pf = layout.profile_file(name);
        if !out.contains(&pf) {
            out.push(pf);
        }
        // A profile reached through another profile (`use Work`) holds its own direct
        // lines, and they are as editable as the top-level profile's.
        for (_, o, _) in &r.direct {
            if !out.contains(&o.file) {
                out.push(o.file.clone());
            }
        }
        for m in &r.modules {
            let Ok(stmts) = super::modules::expand_args(
                &mut loader,
                &m.name,
                &asked,
                facts,
                &mut super::modules::Walk {
                    seen: &mut Vec::new(),
                    inherited: &Vec::new(),
                },
                &m.args,
            ) else {
                continue;
            };
            for (_, o, _) in stmts {
                if !out.contains(&o.file) {
                    out.push(o.file);
                }
            }
        }
    }
    out
}

/// Modules that declare `target_pkg` but that no active profile reaches (II.8).
///
/// What `apply --delete` warns about: *"jq is still declared in module `gaming`, which isn't
/// active. It will come back if you activate Gaming."* Deleting the line you can see, while
/// an identical line waits in a module you forgot about, is a package that returns from the
/// dead the next time you switch profiles — and nothing said so.
pub fn inactive_declarations(
    layout: &Layout,
    backends: &dyn BackendNames,
    facts: &HostFacts,
    target_pkg: &str,
) -> Vec<String> {
    let reached = active_module_files(layout, backends, facts);
    // Reads only: it asks which inactive modules declare a package and writes nothing.
    let editor = Editor::new(layout, backends, facts.clone(), Writes::Planned);
    let wanted = editor.match_key(target_pkg);

    let mut out: Vec<String> = Vec::new();
    let loader = ModuleLoader::new(layout, backends);
    for name in loader.available() {
        let Ok(module) = ModuleName::new(&name) else {
            continue;
        };
        let path = layout.module_file(&module);
        if reached.contains(&path) {
            continue;
        }
        let Ok(body) = std::fs::read_to_string(&path) else {
            continue;
        };
        if !editor.found(&body, &wanted).is_empty() {
            out.push(name);
        }
    }
    out.sort();
    out
}
