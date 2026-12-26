//! A script that reproduces a machine without Shall (#66, #67, II.94).
//!
//! **The commands are the ones a sync would run.** They come from
//! [`Installable::planned_installs`](crate::core::manager::Installable::planned_installs), which
//! is the same builder `install` runs through — not a second description of "how `apt` installs a
//! package". A second description is free to disagree with the first the moment a capability flag
//! moves, which is the finding of `#151` and `#162`; a script that disagrees with the tool is
//! worse than no script, because it looks authoritative.
//!
//! This module holds the artifact and its renderers, and no policy. What must not be in the
//! script, and what an export does when it cannot say something, is
//! [`II.94`](docs/spec/target-state.md) and lives in the verb.

/// One command, argv intact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShellCommand {
    pub program: String,
    pub args: Vec<String>,
}

/// The probe that decides whether a step has anything to do (`#300`).
///
/// `check` exits 0 when the packages are already in the state the step wants. For an install
/// that means *all present*, rendered as `if ! check; then install; fi`; for a removal
/// `unless` is true and means *any present*, rendered as `if check; then remove; fi`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Guard {
    pub check: ShellCommand,
    pub unless: bool,
}

/// One line of the artifact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// A command, argv intact, exactly as a sync would have run it. `origins` are the
    /// declarations that produced it (`file:line key`), rendered as comments above the line
    /// so the artifact can be audited back to the config (`#301`). `guard` is the probe the
    /// export says decided whether the command has work to do (`#300`).
    Command {
        program: String,
        args: Vec<String>,
        origins: Vec<String>,
        guard: Option<Guard>,
    },
}

/// A line the format could not carry, kept so the reader is told rather than left with a hole.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Omission {
    /// The declaration, as the config spells it: `file:line key`.
    pub line: String,
    /// Why this artifact cannot say it, in one sentence.
    pub why: String,
}

/// What an export produced, and what it could not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Script {
    pub steps: Vec<Step>,
    pub omitted: Vec<Omission>,
}

impl Script {
    /// Add a command, with escalation placed as the machine needs it.
    ///
    /// **`sudo`, not `sudo -n`.** The product adds `-n` because it primes credentials once per
    /// run (`S88`); a bootstrap script is run by somebody who has not primed anything, and the
    /// first escalated command there should be allowed to ask.
    pub fn command(&mut self, program: &str, args: Vec<String>, sudo: bool) {
        self.command_with(program, args, sudo, Vec::new(), None);
    }

    /// Add a command with its declaration origins and optional guard — what the exporter uses
    /// for every step it renders from a declara"tion (`#300`, `#301`).
    pub fn command_with(
        &mut self,
        program: &str,
        args: Vec<String>,
        sudo: bool,
        origins: Vec<String>,
        guard: Option<Guard>,
    ) {
        let (program, args) = if sudo {
            let mut prefixed = vec![program.to_string()];
            prefixed.extend(args);
            ("sudo".to_string(), prefixed)
        } else {
            (program.to_string(), args)
        };
        self.steps.push(Step::Command {
            program,
            args,
            origins,
            guard,
        });
    }

    /// Whether there is anything to run at all.
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// The artifact, in the format asked for.
    pub fn render(&self, format: Format, header: &str) -> String {
        match format {
            Format::Bash => self.to_bash(header),
            Format::Ansible => self.to_ansible(header),
            Format::Nix => self.to_nix(header),
        }
    }

    /// One step as shell text: origins as comments, the guard around the command. Shared by
    /// every format so they cannot drift about what a step means.
    fn step_shell(step: &Step) -> String {
        let Step::Command {
            program,
            args,
            origins,
            guard,
        } = step;
        let mut out = String::new();
        for origin in origins {
            out.push_str(&format!("# {}\n", origin));
        }
        let line = shell_line(program, args);
        if let Some(guard) = guard {
            let check = shell_line(&guard.check.program, &guard.check.args);
            if guard.unless {
                out.push_str(&format!("if {check} >/dev/null 2>&1; then\n  {line}\nfi\n"));
            } else {
                out.push_str(&format!(
                    "if ! {check} >/dev/null 2>&1; then\n  {line}\nfi\n"
                ));
            }
        } else {
            out.push_str(&line);
            out.push('\n');
        }
        out
    }

    fn omissions_shell(&self) -> String {
        if self.omitted.is_empty() {
            return String::new();
        }
        let mut out = String::from("\n# What this script does NOT do, and why:\n");
        for omission in &self.omitted {
            out.push_str(&format!("#   {} — {}\n", omission.line, omission.why));
        }
        out
    }

    fn to_bash(&self, header: &str) -> String {
        let mut out = String::from("#!/usr/bin/env bash\n");
        out.push_str(header);
        // No `-u`: a step may legitimately mention a variable the machine has not set, and
        // stopping halfway through a bootstrap leaves a machine in a state nobody planned.
        out.push_str("set -eo pipefail\n\n");
        for step in &self.steps {
            out.push_str(&Self::step_shell(step));
        }
        out.push_str(&self.omissions_shell());
        out
    }

    /// An Ansible playbook of command tasks (`#167` route 2: the artifact is a command
    /// sequence, not an Ansible module inventory). Each task calls the same bash line a sync
    /// would run, guard and origin comments included, so a playbook cannot silently disagree
    /// with the bash script.
    fn to_ansible(&self, header: &str) -> String {
        let mut out = String::from("---\n");
        out.push_str(header);
        out.push_str("- name: Reproduce this machine with Shall's export\n");
        out.push_str("  hosts: all\n  gather_facts: false\n");
        if self.steps.is_empty() {
            out.push_str("  tasks: []\n");
        } else {
            out.push_str("  tasks:\n");
            for (i, step) in self.steps.iter().enumerate() {
                out.push_str(&format!(
                    "    - name: step {}\n      ansible.builtin.shell:\n        cmd: |\n",
                    i + 1
                ));
                for line in Self::step_shell(step).lines() {
                    out.push_str(&format!("          {line}\n"));
                }
                out.push_str("        executable: /bin/bash\n");
            }
        }
        out.push_str(&self.omissions_shell());
        out
    }

    /// A Nix expression whose value is an activation script (`#167` route 2: a script, not a
    /// NixOS module). The expression parses without evaluating; the caller's header comments
    /// stay comments, and the shell body is one escaped Nix string.
    fn to_nix(&self, header: &str) -> String {
        let mut shell = String::from("set -eo pipefail\n\n");
        for step in &self.steps {
            shell.push_str(&Self::step_shell(step));
        }
        shell.push_str(&self.omissions_shell());
        let mut out = header.to_string();
        out.push_str("{ pkgs ? import <nixpkgs> {} }:\n");
        out.push_str(&format!(
            "pkgs.writeShellScript \"shall-bootstrap\" {}\n",
            nix_string(&shell)
        ));
        out
    }
}

fn shell_line(program: &str, args: &[String]) -> String {
    let mut line = quoted(program);
    for arg in args {
        line.push(' ');
        line.push_str(&quoted(arg));
    }
    line
}

/// A Nix double-quoted string literal carrying `body` verbatim. Escapes the backslash, quote,
/// newline and `${` interpolation opener so shell text is never evaluated by Nix.
fn nix_string(body: &str) -> String {
    let mut out = String::from("\"");
    let mut chars = body.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '$' if chars.peek() == Some(&'{') => {
                out.push_str("\\$");
                out.push('{');
                chars.next();
            }
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// One argument, safe to paste into a `bash` script.
///
/// **Deliberately not a shell-words library.** The set of characters that may go bare is small
/// and written down here, so everything else — a space, a `$`, a quote, a newline in a path —
/// takes the single-quote form, whose only escaping rule is `'\''`. A generous rule is what
/// breaks a script on the one machine whose home directory has a space in it.
pub(crate) fn quoted(arg: &str) -> String {
    let plain = !arg.is_empty()
        && arg.chars().all(|c| {
            c.is_ascii_alphanumeric()
                || matches!(c, '@' | '%' | '_' | '+' | '=' | ':' | ',' | '.' | '/' | '-')
        });
    if plain {
        return arg.to_string();
    }
    format!("'{}'", arg.replace('\'', r"'\''"))
}

/// The artifact formats `shall export` can produce (II.94).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Bash,
    Ansible,
    Nix,
}

impl Format {
    /// Every word `--format` takes for an artifact.
    ///
    /// The words `brew`, `pip`, `npm` and `apt` are the *other* export — a native manifest for
    /// one ecosystem, built from the state — and are parsed by [`crate::app::export::Format`].
    /// An export that writes a manager's own file and an export that writes a script *calling*
    /// that manager are two answers, so they are two parsers and one is never guessed from the
    /// other.
    pub const WORDS: &'static [&'static str] = &["bash", "ansible", "nix"];

    pub fn parse(word: &str) -> Option<Self> {
        match word.to_ascii_lowercase().as_str() {
            "bash" => Some(Self::Bash),
            "ansible" => Some(Self::Ansible),
            "nix" | "nixos" => Some(Self::Nix),
            _ => None,
        }
    }

    /// The word this format answers to.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bash => "bash",
            Self::Ansible => "ansible",
            Self::Nix => "nix",
        }
    }

    /// The file this artifact is written to.
    pub fn filename(self) -> &'static str {
        match self {
            Self::Bash => "bootstrap.sh",
            Self::Ansible => "playbook.yml",
            Self::Nix => "bootstrap.nix",
        }
    }
}

/// Where an artifact's truth comes from (#67, #66).
///
/// **Two sources, not two flags for one thing.** `Declarations` is what the machine is meant to
/// be and `Scan` is what it is; they disagree on most machines — twenty installed packages
/// nothing declares, and every `absent:` line invisible to a scan by construction — so a default
/// would answer one question while looking like the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Declarations,
    Scan,
}
