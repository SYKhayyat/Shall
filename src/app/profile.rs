use crate::app::vocab::Vocab;
use crate::app::Machinery;
use crate::config::grammar::Origin;
use crate::config::parser::HostFacts;
use crate::core::{Error, Result};
use crate::model::profiles::{
    activating_entry, blocks_in_active, describe_gate, parse_active, read_active,
    remove_from_active, ProfileLoader,
};
use crate::model::Layout;
use tracing::{info, instrument};

/// Turns profiles on and off (SPEC II.6).
///
/// **Only profiles can be activated**, and activating one edits exactly one file: `active`,
/// a plain list of profile names. Nothing is materialised, because a materialised copy is a
/// second place the same fact lives, and the day it disagrees with your files it wins
/// silently (P4). The resolver reads `active` on every run and composes from there.
pub struct ProfileManager {
    /// What it takes to converge: activating a profile is a full sync, and it spends the same
    /// ceilings — including the command's removal budget — as any other.
    m: Machinery,
    layout: Layout,
}

/// What `active` held before an `activate` or `deactivate` wrote it, so a converge the guard
/// refuses can put the file back exactly (C51).
pub enum ActiveSnapshot {
    /// There was no `active`: taking the write back means removing it again.
    Absent,
    /// The bytes as they were, including any BOM, line ending or comment the parse ignores.
    Bytes(Vec<u8>),
}

/// The line that declares this package, spelled by the grammar's own writer so a name that
/// needs quoting is written quoted and survives being read back as a profile. A name no line
/// can carry is reported and left out rather than written in a form that will not parse.
pub fn declaration_line(s: &crate::core::package::PackageSpec) -> Option<String> {
    let declared = crate::config::grammar::declared(Some(&s.backend), &s.name);
    let line = declared.line();
    if line.is_none() {
        tracing::warn!(
            "`{}:{}` cannot be declared and was left out of the profile.",
            s.backend,
            s.name
        );
    }
    line.map(str::to_owned)
}

impl ProfileManager {
    pub fn new(m: Machinery) -> Self {
        let layout = m.config.layout();
        Self { m, layout }
    }

    /// What this machine is, plus this run's variables — so a `when $role == travel` block
    /// in `active` is one these verbs can read rather than an unknown key (W8).
    async fn facts(&self) -> Result<HostFacts> {
        self.m.resolver().await.facts_for_host().await
    }

    async fn vocab(&self) -> Result<Vocab> {
        let priority = self.m.resolver().await.priority_for_host().await?;
        Ok(Vocab::new(&self.m.registry, &self.m.config, &priority))
    }

    /// `activate NAME…` — **`active` becomes exactly this list** (II.6).
    ///
    /// It is the set form, so it sets: `when` blocks in the file are overwritten with the
    /// rest. That is not an oversight and gets no extra refusal — a set form that quietly
    /// kept part of the old file would leave the machine in a state you did not type, and
    /// the file is in git (V.44).
    ///
    /// Returns whether `active` was written, which is when a converge is due. The converge is
    /// the caller's: it is `sync`'s own path, with its gates (#271).
    #[instrument(skip(self))]
    pub async fn activate(&self, names: &[String], add: bool) -> Result<bool> {
        // `shall activate $PROFILE` with `$PROFILE` unset would otherwise read as "turn
        // everything off" and be perfectly valid. The guard would catch the removals, but
        // the guard is for decisions you meant, and nobody means this one (V.44).
        if names.is_empty() {
            return Err(Error::Config(
                "activate needs a profile name. To turn everything off, edit `active` \
                 yourself."
                    .into(),
            ));
        }
        for name in names {
            self.must_exist(name).await?;
        }

        if add {
            return self.add_to_active(names).await;
        }

        // The set form sets, blocks included — but automatic and silent are different
        // things (S6), and only one of them is a decision you get to review afterwards.
        let file = self.layout.active_file();
        let old = tokio::fs::read_to_string(&file).await.unwrap_or_default();
        let dropped = blocks_in_active(&old);
        let facts = self.facts().await?;

        self.must_resolve(&active_body(names)).await?;
        if !self.write_active(names).await? {
            // No converge after a previewed write: it
            // would converge to the profile that is *still* active and
            // report a plan for the wrong question.
            crate::would!(
                "would set active to {} ({} block(s) would be dropped), then sync.",
                names.join(", "),
                dropped.len()
            );
            return Ok(false);
        }
        info!("active is now {}.", names.join(", "));
        for b in &dropped {
            info!(
                "Removed the {} block on line {}.",
                describe_gate(&b.predicate, &facts),
                b.line
            );
        }
        Ok(true)
    }

    /// `activate -a NAME…` — add to the list, leaving the rest of the file alone.
    async fn add_to_active(&self, names: &[String]) -> Result<bool> {
        let file = self.layout.active_file();
        let body = crate::utils::file::text_to_edit_async(&file).await?;
        let facts = self.facts().await?;
        let entries = read_active(&file, &body, &facts)?;

        let mut added: Vec<String> = Vec::new();
        for name in names {
            match activating_entry(&entries, name) {
                // Not an error: the end state is what was asked for (II.6).
                Some(e) => match &e.gate {
                    Some(pred) => info!(
                        "{} is already listed, inside {} on line {}.",
                        name,
                        describe_gate(pred, &facts),
                        e.line
                    ),
                    None => info!("{} is already active.", name),
                },
                None => added.push(name.clone()),
            }
        }
        if added.is_empty() {
            return Ok(false);
        }

        // Appended at the top level, never inside a `when` block: a block is something you
        // wrote, and Shall does not edit it (II.6).
        let eol = crate::config::line_ending_of(&body);
        let mut body = body;
        if !body.is_empty() && !body.ends_with('\n') {
            body.push_str(eol);
        }
        for name in &added {
            body.push_str(name);
            body.push_str(eol);
        }
        self.must_resolve(&body).await?;
        if !crate::utils::file::persist_off_the_runtime(&file, &body).await? {
            crate::would!("would add {} to active.", added.join(", "));
            return Ok(false);
        }

        let now = self.active_profiles().await?;
        info!(
            "Added {}. active is now {}.",
            added.join(", "),
            now.join(", ")
        );
        Ok(true)
    }

    /// `deactivate NAME…` — take names out of the list, then converge.
    ///
    /// "Deactivate" has to mean it: the name goes from the top level **and** from every
    /// `when` block that applies to this host (II.6). A block that does not apply here is
    /// activating nothing, so it is left alone and said so — `active` is committed and
    /// shared, and reaching into another host's arm changes a machine nobody is sitting at.
    #[instrument(skip(self))]
    pub async fn deactivate(&self, names: &[String]) -> Result<bool> {
        let file = self.layout.active_file();
        let body = tokio::fs::read_to_string(&file).await.unwrap_or_default();
        let facts = self.facts().await?;
        let edit = remove_from_active(&file, &body, names, &facts)?;

        // The preview answers with the sentence the run would earn, and it is built from the
        // same edit the run would apply — so a preview cannot describe a different change from
        // the one the command performs. Returning here rather than falling through to
        // `persist_off_the_runtime`, whose refusal is generic ("would write <path>") and says
        // nothing about which profiles or blocks would go.
        // Before the preview, so a preview cannot approve what the run refuses. Only when
        // something changes: taking a broken profile out is how a broken `active` is mended.
        if edit.changed() {
            self.must_resolve(&edit.body).await?;
        }
        if crate::core::dry_run::active() {
            self.preview_deactivation(&file, &edit, names, &facts);
            return Ok(false);
        }

        for r in &edit.removed {
            match &r.gate {
                Some(pred) => info!(
                    "Removed {} from the {} block on line {}.",
                    r.name,
                    describe_gate(pred, &facts),
                    r.line
                ),
                None => info!("Removed {}.", r.name),
            }
        }
        for b in &edit.emptied {
            info!(
                "Removed the now-empty {} block on line {}.",
                describe_gate(&b.predicate, &facts),
                b.line
            );
        }
        for e in &edit.elsewhere {
            info!(
                "{} is not active on this host. `active` line {} activates it {} — edit \
                 that by hand if you meant every machine.",
                e.name,
                e.line,
                describe_gate(&e.predicate, &facts)
            );
        }
        // Not an error: the end state is what was asked for (II.6).
        for name in &edit.absent {
            info!("{} was not active.", name);
        }

        if !edit.changed() {
            return Ok(false);
        }

        crate::utils::file::persist_off_the_runtime(&file, &edit.body).await?;

        let now = self.active_profiles().await?;
        info!(
            "active is now {}.",
            if now.is_empty() {
                "empty".to_string()
            } else {
                now.join(", ")
            }
        );
        Ok(true)
    }

    /// Take back the module a withdrawal emptied, and the `use` line that named it.
    ///
    /// **A refused command must not leave the machine changed.** `on-miss` and `apply` write their
    /// line, plan from it, and ask; a refusal runs the withdrawal, which deletes the line and
    /// says *nothing is left behind*. Measured on 2026-12-07, three files had changed and one line
    /// of them was taken back: `modules/imperative.txt` was left holding nothing but its own
    /// header, and `profiles/Main` still ended with `use imperative`. The sentence was true about
    /// lines and false about the machine.
    ///
    /// **Only the module Shall writes.** `imperative.txt` holds commands that already ran (`P1`),
    /// so an emptied one is Shall's to remove. A hand-written module that happens to declare
    /// nothing is somebody's placeholder, and a `use` line of theirs is an intention rather than
    /// an accident — nothing here touches a file it did not write.
    ///
    /// The `use` line goes first: a profile naming a module with no file is a config that refuses,
    /// so the reference leaves before the file does.
    #[instrument(skip(self))]
    pub async fn withdraw_an_emptied_module(&self, file: &std::path::Path) -> Result<bool> {
        let module = crate::model::edit::Landing::Imperative.module();
        if file.file_name().and_then(|n| n.to_str()) != Some(format!("{module}.txt").as_str()) {
            return Ok(false);
        }
        let Ok(body) = tokio::fs::read_to_string(file).await else {
            return Ok(false);
        };
        // Comments and blank lines are not declarations: `imperative.txt` is written with a header
        // explaining what it is, so "empty" has to mean "nothing a sync would act on".
        let declares = body.lines().any(|line| {
            !crate::config::grammar::strip_comment(crate::config::without_bom(line))
                .trim()
                .is_empty()
        });
        if declares {
            return Ok(false);
        }

        let rewired = self.without_use_of_every_profile(module).await?;
        if crate::core::dry_run::active() {
            crate::would!(
                "would take {} back out of every profile and remove the module the line was in.",
                module
            );
            return Ok(true);
        }
        crate::utils::file::force_remove(file)?;
        info!(
            "Removed {} — it declared nothing, and {rewired}",
            file.display()
        );
        Ok(true)
    }

    /// Drop `use <module>` from every profile that names it, and say what was dropped.
    ///
    /// Every profile, not the active one: `use` is a line in a profile file, and the module was
    /// wired into whichever profile the command ran under — which is not necessarily the one on
    /// this host, and `active` is committed and shared (II.6), so leaving a `use` behind in
    /// another profile would leave the same leftover for the next machine to meet.
    async fn without_use_of_every_profile(&self, module: &str) -> Result<String> {
        // **The walk is off the runtime** (II.52). `read_dir` plus one read per profile on a
        // worker thread is what `a_blocking_wait_is_off_the_runtime_tests` refuses, and this
        // command runs inside `sync`, whose fan-outs Shall deliberately multiplexes onto one
        // task — so a directory of profiles read synchronously here stalls every other one.
        let dir = self.layout.profiles_dir();
        let bodies = crate::core::blocking::off_the_runtime(move || {
            let mut out: Vec<(std::path::PathBuf, String)> = Vec::new();
            let Ok(entries) = std::fs::read_dir(&dir) else {
                return out;
            };
            for entry in entries.flatten() {
                let file = entry.path();
                if let Ok(body) = std::fs::read_to_string(&file) {
                    out.push((file, body));
                }
            }
            out
        })
        .await?;
        let mut edited: Vec<String> = Vec::new();
        for (file, body) in bodies {
            let Some(out) = without_the_use_of(&body, module) else {
                continue;
            };
            if !crate::core::dry_run::active() {
                crate::utils::file::persist_off_the_runtime(&file, &out).await?;
            }
            edited.push(
                file.file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default(),
            );
        }
        edited.sort();
        Ok(match edited.is_empty() {
            true => "no profile names it".to_string(),
            false => format!("`use {module}` came out of {}", edited.join(", ")),
        })
    }

    /// What `--dry-run deactivate` says: the answer, at the default verbosity.
    ///
    /// Three outcomes, and all three are answers: something would leave, something would leave
    /// that this host does not run, or nothing would change because the name was not active. The
    /// last one is the case the harness exercises and the case that used to print nothing — an
    /// `info!` below the default level, so a preview was indistinguishable from a no-op (#153).
    fn preview_deactivation(
        &self,
        file: &std::path::Path,
        edit: &crate::model::profiles::ActiveEdit,
        names: &[String],
        facts: &crate::config::parser::HostFacts,
    ) {
        if !edit.changed() {
            for name in &edit.absent {
                crate::would!(
                    "would deactivate nothing: {} was not active in {}.",
                    name,
                    file.display()
                );
            }
            for e in &edit.elsewhere {
                crate::would!(
                    "would leave {} to the block on line {} that activates it {} — `active` is \
                     shared, so this host does not edit another host's arm.",
                    e.name,
                    e.line,
                    describe_gate(&e.predicate, facts)
                );
            }
            if edit.absent.is_empty() && edit.elsewhere.is_empty() {
                crate::would!(
                    "would deactivate nothing: {} are not in {}.",
                    names.join(", "),
                    file.display()
                );
            }
            return;
        }

        let leaving: Vec<String> = edit
            .removed
            .iter()
            .map(|r| match &r.gate {
                Some(pred) => format!(
                    "{} (in the {} block on line {})",
                    r.name,
                    describe_gate(pred, facts),
                    r.line
                ),
                None => r.name.clone(),
            })
            .collect();
        crate::would!(
            "would deactivate {}: {} would leave {}, then sync.",
            names.join(", "),
            leaving.join(", "),
            file.display()
        );
        for b in &edit.emptied {
            crate::would!(
                "  the now-empty {} block on line {} would go with it.",
                describe_gate(&b.predicate, facts),
                b.line
            );
        }
    }

    pub async fn list_profiles(&self) -> Result<Vec<String>> {
        let vocab = self.vocab().await?;
        Ok(ProfileLoader::new(&self.layout, &vocab).available())
    }

    /// The currently-active profiles, in the order `active` lists them.
    pub async fn active_profiles(&self) -> Result<Vec<String>> {
        let file = self.layout.active_file();
        let body = tokio::fs::read_to_string(&file).await.unwrap_or_default();
        Ok(parse_active(&file, &body, &self.facts().await?)?)
    }

    /// What a profile expands to, as `backend:name` lines.
    ///
    /// Resolved by the same code that resolves a sync, so what this prints and what a sync
    /// does cannot drift apart. It reports the profile as if it alone were active.
    ///
    /// **"As if" is now literal, and it used to be a pair of writes.** This wrote the profile's
    /// name into the machine's real `active` file, resolved, and wrote the old contents back —
    /// a read-only command changing what the machine is set to, for the length of a resolve
    /// that reads every profile and module and probes bare names over the network. A `^C` in
    /// that window, a panic, or a second write that failed left `active` pointing at a profile
    /// the user had asked only to look at, and the next `sync` converged to it. Nothing in the
    /// output would have said so.
    ///
    /// `as_if_active` is the whole fix: the resolver takes the body it would have read.
    pub async fn show(&self, name: &str) -> Result<Vec<String>> {
        self.must_exist(name).await?;

        let mut out: Vec<String> = self
            .m
            .resolver()
            .await
            .as_if_active(active_body(&[name.to_string()]))
            .resolve_desired_state()
            .await?
            .values()
            .flatten()
            .filter(|s| s.present)
            .filter_map(declaration_line)
            .collect();
        out.sort();
        out.dedup();
        Ok(out)
    }

    /// Scaffold an empty profile.
    ///
    /// `force` is the explicit acknowledgement that an existing profile file may be replaced by
    /// the empty scaffold; without it the refusal names both routes that work (edit it, or pass
    /// `--force`).
    pub async fn create(&self, name: &str, force: bool) -> Result<()> {
        self.check_name(name)?;
        let path = self.layout.profile_file(name);
        if !force && tokio::fs::try_exists(&path).await.unwrap_or(false) {
            return Err(Error::Refused(format!(
                "Profile '{}' already exists at {}. Delete it first, edit it, or pass `--force` \
                 to overwrite it with an empty scaffold.",
                name,
                path.display()
            )));
        }
        if crate::core::dry_run::active() {
            crate::would!("would create profile '{}' at {}.", name, path.display());
            return Ok(());
        }
        tokio::fs::create_dir_all(self.layout.profiles_dir())
            .await
            .ok();
        crate::utils::file::persist_off_the_runtime(&path, PROFILE_TEMPLATE).await?;
        info!("Created profile '{}' at {}.", name, path.display());
        Ok(())
    }

    /// Snapshot what this machine currently wants into a new profile.
    pub async fn save_current_as(&self, name: &str) -> Result<()> {
        self.check_name(name)?;
        let desired = self.m.resolver().await.resolve_desired_state().await?;

        let mut lines: Vec<String> = desired
            .values()
            .flatten()
            .filter(|s| s.present)
            .filter_map(declaration_line)
            .collect();
        lines.sort();
        lines.dedup();

        if !crate::core::dry_run::active() {
            tokio::fs::create_dir_all(self.layout.profiles_dir())
                .await
                .ok();
        }
        let path = self.layout.profile_file(name);
        let body = format!(
            "# Profile '{name}' — what this machine wanted when it was saved.\n\
             #\n\
             # These are package lines held directly by the profile, so no module can reach\n\
             # them. Move them into a module to share them between profiles.\n\n{}\n",
            lines.join("\n")
        );
        if !crate::utils::file::persist_off_the_runtime(&path, &body).await? {
            crate::would!(
                "would save profile '{}' with {} package(s) to {}.",
                name,
                lines.len(),
                path.display()
            );
            return Ok(());
        }
        info!(
            "Saved profile '{}' with {} package(s) to {}.",
            name,
            lines.len(),
            path.display()
        );
        Ok(())
    }

    /// II.5: profiles are Capitalized. A lowercase name would mint a module.
    fn check_name(&self, name: &str) -> Result<()> {
        if name.chars().next().is_some_and(char::is_uppercase) {
            return Ok(());
        }
        Err(Error::Config(format!(
            "`{}` is not a profile name — profiles are Capitalized, modules are lowercase.\n  \
             Did you mean `{}`? Only profiles can be activated.",
            name,
            capitalize(name)
        )))
    }

    async fn must_exist(&self, name: &str) -> Result<()> {
        self.check_name(name)?;
        let vocab = self.vocab().await?;
        let loader = ProfileLoader::new(&self.layout, &vocab);
        if loader.exists(name) {
            return Ok(());
        }
        // II.5's error teaches the rule rather than just saying no.
        match loader.resolve(
            name,
            &Origin::argument(),
            &self.facts().await?,
            &mut Vec::new(),
            &Vec::new(),
        ) {
            Err(err) => Err(err.into()),
            Ok(_) => Err(Error::Config(format!(
                "profile `{name}` could not be found even though resolution produced no error"
            ))),
        }
    }

    /// Read `active` as it is on disk, before a verb writes it, so a refused converge can put
    /// it back byte for byte — or remove it again when it was not there (C51).
    pub async fn snapshot_active(&self) -> Result<ActiveSnapshot> {
        let file = self.layout.active_file();
        match tokio::fs::read(&file).await {
            Ok(bytes) => Ok(ActiveSnapshot::Bytes(bytes)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(ActiveSnapshot::Absent),
            Err(e) => Err(Error::Io(format!("{}: {e}", file.display()))),
        }
    }

    /// Put `active` back the way [`snapshot_active`](Self::snapshot_active) found it. The bytes
    /// go straight back, not through a re-parse, so the file is the same file it was.
    pub async fn restore_active(&self, snapshot: &ActiveSnapshot) -> Result<()> {
        let file = self.layout.active_file();
        match snapshot {
            ActiveSnapshot::Bytes(bytes) => tokio::fs::write(&file, bytes)
                .await
                .map_err(|e| Error::Io(format!("{}: {e}", file.display()))),
            ActiveSnapshot::Absent => match tokio::fs::remove_file(&file).await {
                Ok(()) => Ok(()),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
                Err(e) => Err(Error::Io(format!("{}: {e}", file.display()))),
            },
        }
    }

    /// Every write to `active` asks this first. `active` is what every converge reads, so a
    /// body that cannot resolve, once written, makes `plan`, `sync` and every narrow verb
    /// refuse until someone works out which file to fix (#258). Asked of the whole new body,
    /// not of each name: a profile that exists can still `use` a module that does not.
    async fn must_resolve(&self, body: &str) -> Result<()> {
        self.m
            .resolver()
            .await
            .as_if_active(body.to_string())
            .read_reach()
            .await
            .map_err(|e| {
                Error::Config(format!(
                    "{e}\n\n`active` was not changed: the profiles it would name do not resolve."
                ))
            })
    }

    /// `active` is a plain list of profile names and nothing else goes in it (II.6).
    /// The one write behind `activate`, `activate -a` and `deactivate`.
    ///
    /// It goes through `persist` rather than `tokio::fs::write` because `active` decides
    /// which modules are in the model, and therefore what the next `sync` installs and removes.
    /// A preview of "what would switching to Work do" that leaves you on Work has answered a
    /// question nobody asked, and until 2026-07-28 it did so without printing a line.
    async fn write_active(&self, active: &[String]) -> Result<bool> {
        if !crate::core::dry_run::active() {
            tokio::fs::create_dir_all(self.layout.config_root())
                .await
                .ok();
        }
        crate::utils::file::persist_off_the_runtime(
            &self.layout.active_file(),
            &active_body(active),
        )
        .await
    }
}

pub fn capitalize(name: &str) -> String {
    let mut c = name.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => String::new(),
    }
}

/// `body` without its `use <module>` line, in the spelling the file was written with.
///
/// `None` when no line names the module, so a profile that does not mention it is never
/// rewritten. Rejoined with the file's own line ending and mark, or removing one line shows
/// as a whole-file diff and a BOM stops being the one Notepad put there (II.35).
pub fn without_the_use_of(body: &str, module: &str) -> Option<String> {
    let kept: Vec<&str> = body
        .lines()
        .filter(|line| !names_the_module(line, module))
        .collect();
    if kept.len() == body.lines().count() {
        return None;
    }
    let eol = crate::config::line_ending_of(body);
    let mut out = kept.join(eol);
    if !kept.is_empty() && body.ends_with('\n') {
        out.push_str(eol);
    }
    Some(crate::config::with_bom_of(body, out))
}

/// Whether a profile line is `use <module>`, in any spelling the grammar accepts.
///
/// The grammar reads `use` followed by any run of whitespace (`use  dev`, `use\tdev`); a
/// byte-for-byte comparison against `use dev` would leave those behind after the module
/// file they name is gone.
pub fn names_the_module(line: &str, module: &str) -> bool {
    let line = crate::config::grammar::strip_comment(crate::config::without_bom(line)).trim();
    let Some(rest) = line.strip_prefix("use") else {
        return false;
    };
    if !rest.starts_with(|c: char| c.is_whitespace()) {
        return false;
    }
    let rest = rest.trim_start();
    let name = match rest.split_once('(') {
        Some((name, _)) => name,
        None => rest,
    };
    name.trim() == module
}

const PROFILE_TEMPLATE: &str = "\
# A profile chooses; modules hold. Bring a module in with `use`:
#
#   use editors
#   use Work            (a profile — profiles are Capitalized, modules are lowercase)
#
# You can write packages here directly, but no module can reach them:
#
#   apt:curl
#   ripgrep             (no backend named — Shall asks each one in `priority` order)
#
# Set math, if you need it:
#
#   exclude heavy       (drop that module's packages)
#   intersect approved  (keep only what is also in there)
#   -steam              (drop one package)
#   (Work | gaming) & security
#
# Gather, then narrow, then subtract — subtraction always wins.
";

/// `active`'s body for a set of profile names: one per line, and empty when the set is.
fn active_body(active: &[String]) -> String {
    if active.is_empty() {
        String::new()
    } else {
        format!("{}\n", active.join("\n"))
    }
}
