//! **How a program is found, and how it is launched.**
//!
//! Split out of `executor.rs` because it is the part with a security boundary in it, and a
//! boundary buried in the middle of a 3,425-line file is a boundary nobody re-reads. Every
//! function here answers one question — *given a name, what actually gets spawned?* — and the
//! answer is platform-shaped: on Windows a "program" is as likely to be a `.ps1` or a `.cmd`
//! shim as an executable, and the two need different launchers.
//!
//! **B-1 lived here.** The `.cmd` arm built `cmd /C <script> <args…>` by hand under a comment
//! saying `cmd` forwards arguments cleanly. It does not — it parses `&`, `>`, `<`, `|` and `^`
//! out of its own command line first — so a package name of `q&calc.exe&rem` reaching a `.cmd`
//! shim ran `calc.exe`. Meanwhile the validator's doc comment carried the safety argument for
//! the whole program: *"no package-manager command is ever a shell string — every one is
//! argv."* True everywhere except this file. The two facts never met, because nothing put them
//! in the same place.

use dashmap::DashMap;
use std::path::{Path, PathBuf};

/// Which round of answers is current. Bumped by every [`forget_path_lookups`].
///
/// **Clearing the map is not enough, because the scan is not what gets cleared.** A lookup in
/// flight when the forget runs has already started its PATH walk; when the walk ends it wants
/// to remember its answer, and an unguarded insert would land a PRE-install verdict in the
/// map the forget just emptied — `shall init` would install a manager and keep answering from
/// the lookup taken before the installer ran, exactly what the forget exists to stop. The
/// stamp goes in the answer, the way `installed.rs`'s listing memo does it: an entry carrying
/// anything but the current round is a leftover nobody trusts.
static LOOKUP_ROUND: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Where a program lives, answered once per name per process.
///
/// `is_available()` on nearly every backend is a PATH lookup, `registry.available()` calls it
/// for all ~45 of them, and `available()` itself is called at 20+ sites — six times in
/// `AppContext` alone. On Windows a *miss* walks every PATH entry × every `PATHEXT` extension,
/// and a miss is the common case, because most registered backends are not installed on any
/// given host. The same lookup runs again on every spawn to decide how to launch the program.
///
/// One backend had already cached its own probe and the other forty-four had not; a memo here
/// closes all of them at once and dedupes across backends that probe the same program (`krew`
/// probes `kubectl`; `yay`/`paru`/`pacman` overlap).
static PATH_LOOKUP: once_cell::sync::Lazy<DashMap<String, (u64, Option<PathBuf>)>> =
    once_cell::sync::Lazy::new(DashMap::new);

fn current_round() -> u64 {
    LOOKUP_ROUND.load(std::sync::atomic::Ordering::Acquire)
}

/// Resolve a program on PATH, from the memo.
///
/// Uses the `which` *crate* — an in-process PATH/PATHEXT search — rather than spawning the
/// external `which`/`where` program: minimal fedora/arch/alpine images do not ship `which`,
/// which made every backend read as OFFLINE there.
pub fn resolve_program(cmd: &str) -> Option<PathBuf> {
    let round = current_round();
    if let Some(hit) = PATH_LOOKUP.get(cmd) {
        if hit.0 == round {
            return hit.1.clone();
        }
        // A survivor of a round that was forgotten mid-scan: worthless, so fall through and
        // look again rather than answering from before the install.
    }
    let found = first_runnable(cmd);
    // Stamped with the round the *answer* was computed in. If a forget ran during the walk,
    // the round moved and this answer predates the install — it is not remembered, and the
    // next caller looks again.
    if current_round() == round {
        PATH_LOOKUP.insert(cmd.to_string(), (round, found.clone()));
    }
    found
}

/// The first candidate on PATH with bytes in it, falling back to the first candidate at all.
///
/// A Windows *app execution alias* — `%LOCALAPPDATA%\Microsoft\WindowsApps\python3.exe` — is a
/// zero-length reparse point. A configured one launches the real program; an unconfigured one
/// opens the Microsoft Store and runs nothing at all. **The two cannot be told apart by
/// inspection:** measured on this host, the *working* `python3.exe` alias is also zero bytes, and
/// it is what `which` returns first. So the rule is not "detect the dead alias" but "prefer a
/// candidate that is unambiguously a program" — which finds the real `python3` two PATH entries
/// later, and still leaves the alias in place for `winget`, which has no other form.
fn first_runnable(cmd: &str) -> Option<PathBuf> {
    let first = which::which(cmd).ok()?;
    if has_bytes(&first) {
        return Some(first);
    }
    which::which_all(cmd)
        .ok()
        .and_then(|mut all| all.find(|candidate| has_bytes(candidate)))
        .or(Some(first))
}

/// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a
/// test crate links the library without `cfg(test)`, so a private item is invisible there.
pub fn has_bytes(path: &Path) -> bool {
    std::fs::metadata(path)
        .map(|m| m.len() > 0)
        .unwrap_or(false)
}

pub fn program_exists(cmd: &str) -> bool {
    resolve_program(cmd).is_some()
}

/// Drop the memo, for the one case where PATH really does change mid-run: Shall has just
/// installed the program it is about to ask about.
///
/// Without this, `shall init` would install a manager and then keep answering from the
/// lookup it took before the installer ran.
pub fn forget_path_lookups() {
    // The bump is what actually invalidates — an in-flight scan stamps its answer with the
    // round it started in, so anything computed before this point cannot be remembered into
    // a later one. The clears free the memory.
    LOOKUP_ROUND.fetch_add(1, std::sync::atomic::Ordering::AcqRel);
    PATH_LOOKUP.clear();
    #[cfg(windows)]
    LAUNCH_PATH.clear();
}

/// Windows: the path a program is actually launched through, memoised.
///
/// Resolving it means a PATH scan *and* a `.ps1` stat beside the resolved shim, and it ran on
/// every single spawn — synchronously, inside an `async fn`, on the same task the planner's
/// `buffer_unordered` relies on to interleave.
///
/// Same shape as [`PATH_LOOKUP`]: answers carry their round, and only the current round is
/// trusted, for the same forget-mid-scan race.
#[cfg(windows)]
static LAUNCH_PATH: once_cell::sync::Lazy<DashMap<String, (u64, Option<PathBuf>)>> =
    once_cell::sync::Lazy::new(DashMap::new);

#[cfg(windows)]
fn launch_path(cmd: &str) -> Option<PathBuf> {
    let round = current_round();
    if let Some(hit) = LAUNCH_PATH.get(cmd) {
        if hit.0 == round {
            return hit.1.clone();
        }
    }
    let plan = resolve_program(cmd).map(|resolved| preferred_shim(&resolved));
    if current_round() == round {
        LAUNCH_PATH.insert(cmd.to_string(), (round, plan.clone()));
    }
    plan
}

/// Windows only: some tools on PATH are not `.exe` files but shim scripts —
/// e.g. scoop ships as `scoop.ps1`. `where`/`which` find them (so availability checks
/// pass), but `CreateProcess` can't launch a `.ps1` directly, so a plain spawn fails with
/// "program not found". Given the resolved path, return the interpreter and argv to run it
/// through.
///
/// **A `.cmd`/`.bat` shim is returned as itself, and that is the security-relevant part.**
/// This arm used to build `cmd /C <script> <args…>` by hand, and `cmd` parses `&`, `>`, `<`,
/// `|` and `^` out of its own command line before the batch file sees anything — so a package
/// name of `q&calc.exe&rem` reaching a `.cmd` shim ran `calc.exe`. `std` spawns a batch file
/// through `cmd.exe /e:ON /v:OFF /d /c` with per-argument escaping of exactly those
/// characters, and returns an error rather than mis-escaping an argument it cannot express.
/// Handing it the resolved path is therefore both the fix and the deletion of a second
/// implementation: the escaping lives in one place and it is not this one.
///
/// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a
/// test crate links the library without `cfg(test)`, so a private item is invisible there.
#[cfg(windows)]
pub fn windows_shim_wrap(
    cmd: &str,
    resolved: &Path,
    args: &[String],
) -> Option<(String, Vec<String>)> {
    let ext = resolved.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "ps1" => {
            // PowerShell tools like scoop emit *objects*, which only render when PowerShell
            // formats them. `-File`, `& 'path'`, and a trailing `; exit` all cause the
            // buffered table to be dropped when stdout is captured. The form that reliably
            // yields text AND propagates the exit code: invoke through the call operator (so
            // the tool's own output formatting kicks in), pipe through Out-String into a
            // variable, emit it, then exit with the tool's last exit code.
            //
            // **The program name is escaped the same way the arguments are.** The claim here
            // used to be that a crafted package name could not break out of the string and so
            // there was no command-injection surface. That was true of the arguments and not
            // of `cmd`, which was concatenated in raw. Nothing user-authored reaches `cmd`
            // today — manager names come from the compiled registry and `managers.toml` — so
            // the invariant was held up by nobody having added a config key for a manager's
            // binary name. That is B-1's shape exactly: a safety argument written for the
            // whole program, true everywhere except this file.
            let esc = |s: &str| format!("'{}'", s.replace('\'', "''"));
            // `&` because a single-quoted string is a string until the call operator makes it
            // a command, and bare interpolation is what made escaping impossible here.
            let mut invocation = format!("& {}", esc(cmd));
            for a in args {
                invocation.push(' ');
                invocation.push_str(&esc(a));
            }
            // **`exit $LASTEXITCODE` alone reports a failure as a success.** That variable is
            // set by a *native* process. A failure at the PowerShell level — the command not
            // found, the `.ps1` missing, an exception thrown — leaves it `$null`, and `exit
            // $null` exits 0. `ensure_status` reads 0 as success, so a `scoop install` that
            // never ran was recorded as installed. That is the defect the `.cmd` arm was
            // rejected for, one arm over: it was measured returning 0 for a failed install and
            // this branch was chosen because it returns a real code — which it does, for
            // native failures only.
            //
            // So the terminating failures are caught and the catch is the exit code, while
            // `$LASTEXITCODE` still decides whenever the tool actually ran. **Deliberately no
            // `$ErrorActionPreference = 'Stop'`:** it would make the tool's own non-terminating
            // errors fatal, and scoop emits those on installs that succeed — a bound on the
            // wrapper must not rewrite the callee's error semantics. Measured against the
            // installed scoop: `scoop list` gives identical output and the same exit code as
            // the old form, `scoop install <missing>` still exits 1, and a missing command or
            // `.ps1` now exits 1 where it used to exit 0.
            let command = format!(
                "try {{ $o = ({} | Out-String -Width 4096); $native = $LASTEXITCODE; \
                 Write-Output $o }} catch {{ Write-Output $_; exit 1 }}; \
                 exit $(if ($null -ne $native) {{ $native }} else {{ 0 }})",
                invocation
            );
            Some((
                "powershell".to_string(),
                vec![
                    "-NoProfile".to_string(),
                    "-ExecutionPolicy".to_string(),
                    "Bypass".to_string(),
                    "-Command".to_string(),
                    command,
                ],
            ))
        }
        // Named rather than folded into the `_` arm: the resolved path is what must be
        // spawned, not the bare `cmd` name the caller passed. Resolution is how the preferred
        // shim gets picked when a manager ships more than one, and `std` keys its batch-file
        // handling off the extension of the program it is given.
        "cmd" | "bat" => Some((resolved.to_string_lossy().to_string(), args.to_vec())),
        _ => None,
    }
}

/// Resolve the actual (program, args) to spawn on Windows, wrapping shim scripts. Bare
/// `.exe`/native commands pass through unchanged.
#[cfg(windows)]
/// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a
/// test crate links the library without `cfg(test)`, so a private item is invisible there.
pub fn windows_effective_command(cmd: &str, args: &[String]) -> (String, Vec<String>) {
    if let Some(resolved) = launch_path(cmd) {
        if let Some(wrapped) = windows_shim_wrap(cmd, &resolved, args) {
            return wrapped;
        }
    }
    (cmd.to_string(), args.to_vec())
}

/// The shim to actually launch, when a manager ships more than one.
///
/// `which::which` honours `PATHEXT`, and the Windows default `PATHEXT` does not list `.PS1`.
/// scoop ships `scoop.cmd` and `scoop.ps1` side by side, so on a default box `which` returns
/// the `.cmd`, the `cmd /C` arm below runs it — and **`cmd /C` does not propagate the child's
/// exit code**. Measured on this host, the same failing install:
///
/// ```text
/// cmd /C ...\scoop.cmd install <bad>   -> exit 0
/// the `.ps1` branch                    -> exit 1
/// ```
///
/// So the careful PowerShell arm that already knew how to return `$LASTEXITCODE` was dead code
/// on every default installation, and every scoop verdict fell back to string-matching stdout —
/// one upstream wording change away from reporting a failed install as a success.
///
/// The choice is made on what is on disk, never on `PATHEXT`: a machine's `PATHEXT` is a user
/// setting, and a correctness property that depends on one is a property that holds on the
/// developer's box and not the user's.
#[cfg(windows)]
fn preferred_shim(resolved: &Path) -> std::path::PathBuf {
    let ext = resolved
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    if ext == "cmd" || ext == "bat" {
        let ps1 = resolved.with_extension("ps1");
        if ps1.is_file() {
            return ps1;
        }
    }
    resolved.to_path_buf()
}

/// The filename extensions a Windows PATH entry is searched for, in order.
///
/// Not `PATHEXT`: a machine's `PATHEXT` is a user setting, and the launch rule must not
/// depend on one. `.ps1` is here because scoop ships `scoop.ps1` beside `scoop.cmd` and the
/// default `PATHEXT` omits it.
pub const WINDOWS_PROGRAM_EXTENSIONS: [&str; 5] = [".exe", ".cmd", ".bat", ".com", ".ps1"];

/// The (program, argv) to spawn for a program PATH search already resolved to a concrete
/// file. On Windows a resolved `.ps1` still needs the PowerShell wrapper; `.cmd`/`.bat` is
/// handed to `std` as itself so its batch escaping applies; anything else is spawned
/// directly. Arguments stay `OsString` except through PowerShell's script string, which
/// cannot carry non-UTF-8.
pub fn resolved_launch(
    program: &std::ffi::OsStr,
    args: &[std::ffi::OsString],
) -> (std::ffi::OsString, Vec<std::ffi::OsString>) {
    #[cfg(windows)]
    {
        let path = Path::new(program);
        let is_ps1 = path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("ps1"));
        if is_ps1 {
            let lossy: Vec<String> = args
                .iter()
                .map(|a| a.to_string_lossy().into_owned())
                .collect();
            if let Some((prog, argv)) = windows_shim_wrap(&program.to_string_lossy(), path, &lossy)
            {
                return (
                    prog.into(),
                    argv.into_iter().map(std::ffi::OsString::from).collect(),
                );
            }
        }
    }
    (program.to_os_string(), args.to_vec())
}

/// The launch for a program that bypasses a shell but still has to resolve Windows shims.
///
/// A bare `.exe` or native command is left as the caller wrote it; a `.cmd`/`.bat`/`.ps1`
/// resolved on PATH is handed over as its path (or through PowerShell), because
/// `CreateProcess` alone appends `.exe` and cannot run npm's `tsc.cmd` or a scoop `.ps1`.
pub(crate) fn resolve_unconfined_launch(
    cmd: &str,
    args: &[std::ffi::OsString],
) -> (std::ffi::OsString, Vec<std::ffi::OsString>) {
    #[cfg(windows)]
    {
        if let Some(resolved) = launch_path(cmd) {
            let ext = resolved
                .extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase());
            if matches!(ext.as_deref(), Some("cmd" | "bat" | "ps1")) {
                return resolved_launch(resolved.as_os_str(), args);
            }
        }
    }
    (cmd.into(), args.to_vec())
}

/// How Shall actually launches `cmd` on this platform.
///
/// On Windows a manager is usually a `.cmd`/`.ps1` shim that `Command::new` cannot execute at
/// all, so the real launch goes through an interpreter. Anything that runs a manager the way
/// Shall runs it must come through here — including the argv-drift gate, which asks each
/// manager about its own subcommands and was skipping every shimmed one on this platform as
/// "its help could not be read". A gate that launches programs differently from the product is
/// testing a different program from the one that ships.
pub fn effective_command(cmd: &str, args: &[String]) -> (String, Vec<String>) {
    #[cfg(windows)]
    {
        windows_effective_command(cmd, args)
    }
    #[cfg(not(windows))]
    {
        (cmd.to_string(), args.to_vec())
    }
}

/// Name a spawned command well enough to find it again, in one line.
///
/// `powershell` alone does not identify a hang on a host running six of them; the argv is what
/// says which. Truncated from the right because the discriminating part is the front — the
/// cmdlet, the subcommand, the package name.
/// **`pub` for the tests' sake.** Its own tests moved to the folder that owns them, and a
/// test crate links the library without `cfg(test)`, so a private item is invisible there.
pub fn describe(cmd: &str, args: &[String]) -> String {
    const CAP: usize = 160;
    let mut s = String::from(cmd);
    for a in args {
        s.push(' ');
        s.push_str(a);
        if s.len() >= CAP {
            break;
        }
    }
    if s.chars().count() > CAP {
        s = s.chars().take(CAP).collect::<String>() + "…";
    }
    s
}
