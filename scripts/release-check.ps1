# release-check.ps1 - the single "am I ready to ship?" gate for Windows.
#
# Runs the hermetic gates then the native Windows integration sweep and prints one go/no-go:
#   1. cargo clippy -D warnings   (HARD)
#      cargo test --release --no-fail-fast   (HARD)
#      cargo build --release       (HARD)
#      cargo fmt -- --check        (HARD - CI fails the build on it, so this must too)
#   1b. scripts/decision-count.sh --check (HARD) - every documented count matches the register
#      (release-check.sh has run this since it was added; this script did not, so the two could
#      disagree about what "ready to ship" means)
#   2. scripts/integration-windows.sh - real install/list/remove for every backend installable
#      on this host (scoop + any bootstrapped ecosystem managers + winget/choco if present),
#      full feature coverage, and the self-checking coverage audit.
#
# Usage (from the repo root, in PowerShell):
#   ./scripts/release-check.ps1
#   ./scripts/release-check.ps1 -Backend scoop -Package jq        # choose the primary backend
#   ./scripts/release-check.ps1 -SkipIntegration                  # hermetic gates only
#
# The integration step needs Git-Bash (bash), which ships with Git for Windows. Run elevated to
# exercise choco/winget mutation; scoop alone needs no admin.
#
# NOTE: a bare `bash` on PATH is often scoop's *busybox* shim, whose bash cannot run this POSIX
# script (it fails with "Could not create process"). We therefore locate the real Git-for-Windows
# bash explicitly and only fall back to a PATH `bash` that is NOT busybox.
param(
    [string]$Backend = "scoop",
    [string]$Package = "jq",
    [string]$Package2 = "less",
    [switch]$SkipIntegration
)
$ErrorActionPreference = "Continue"
$RepoRoot = Split-Path -Parent $PSScriptRoot
Set-Location $RepoRoot

$results = @()
$hardFail = $false
function Pass($m) { Write-Host "[PASS] $m" -ForegroundColor Green; $script:results += "  PASS  $m" }
function Fail($m) { Write-Host "[FAIL] $m" -ForegroundColor Red;   $script:results += "  FAIL  $m"; $script:hardFail = $true }
function Info($m) { Write-Host "[INFO] $m" -ForegroundColor Yellow; $script:results += "  INFO  $m" }
function Step($m) { Write-Host "`n############### $m ###############" }

# Find a REAL bash (Git for Windows), never scoop's busybox shim.
function Find-Bash {
    $candidates = @(
        "$env:ProgramFiles\Git\bin\bash.exe",
        "${env:ProgramFiles(x86)}\Git\bin\bash.exe",
        "$env:LOCALAPPDATA\Programs\Git\bin\bash.exe",
        "$HOME\scoop\apps\git\current\bin\bash.exe",
        "$HOME\scoop\apps\git\current\usr\bin\bash.exe"
    )
    foreach ($c in $candidates) { if (Test-Path $c) { return $c } }
    # Derive it from git.exe's location (…\Git\cmd\git.exe -> …\Git\bin\bash.exe).
    $git = Get-Command git -ErrorAction SilentlyContinue
    if ($git) {
        $gitRoot = Split-Path (Split-Path $git.Source -Parent) -Parent
        $b = Join-Path $gitRoot "bin\bash.exe"
        if (Test-Path $b) { return $b }
    }
    # Last resort: a PATH bash that is NOT the busybox shim.
    $g = Get-Command bash -ErrorAction SilentlyContinue
    if ($g -and $g.Source -notmatch 'busybox') { return $g.Source }
    return $null
}

# ------------------------------------------------------------------ 1. hermetic
Step "1. HERMETIC GATES (cargo clippy / test / build / fmt)"

Write-Host "-> cargo fmt -- --check"
cargo fmt -- --check *> $null
if ($LASTEXITCODE -eq 0) { Pass "cargo fmt -- --check (formatting clean)" } else { Fail "cargo fmt -- --check reports diffs - run ``cargo fmt``" }

Write-Host "-> cargo clippy --all-targets --all-features --locked -- -D warnings"
cargo clippy --all-targets --all-features --locked -- -D warnings
if ($LASTEXITCODE -eq 0) { Pass "clippy: no warnings" } else { Fail "clippy reported warnings/errors" }

Write-Host "-> cargo test --release --no-fail-fast"
# --no-fail-fast because CI does: without it cargo stops at the first failing test TARGET and
# the rest of the suite goes unmeasured (G-4).
cargo test --release --no-fail-fast
if ($LASTEXITCODE -eq 0) { Pass "cargo test: all tests pass" } else { Fail "cargo test: failures" }

Write-Host "-> cargo build --release"
cargo build --release
if ($LASTEXITCODE -eq 0) { Pass "release build succeeds" } else { Fail "release build FAILED" }

# **The other platform, and on Windows it is the one that matters.** Every gate above this line
# compiles one OS, which leaves 45 cfg-gated blocks across 17 source files unread here - how a
# private associated const named across a module boundary took every Apple, Linux and MSRV job
# red, took the container harness offline with them, and sat for 26 commits.
#
# Soft, like cargo-deny below: it needs a reachable Docker daemon, and a release script that
# refuses to run without one stops being run.
Write-Host "-> scripts/unix-check.sh"
if (Get-Command wsl -ErrorAction SilentlyContinue) {
    wsl -- bash ./scripts/unix-check.sh --lib
    if ($LASTEXITCODE -eq 0) { Pass "unix-check: the tree compiles for Linux" }
    else { Info "unix-check did not pass - the cfg(unix) blocks are unverified on this run" }
} else {
    Info "no wsl on this host, so the cfg(unix) blocks are unverified; CI compiles them regardless"
}

# The third gap is behaviour rather than types, and on THIS host it is not a cross-check: the
# Windows half is what the gates above compiled and ran natively, which is the thing
# `scripts/windows-check.sh` imitates on a Linux host by cross-compiling it and running the suite
# under wine. Naming it here keeps the pair honest - the predicate asks that a gate which runs on
# one host is not silently absent on the other, and the two release scripts drifting is how
# `unix-check` came to be the only step that read the other platform at all.
Write-Host "-> scripts/windows-check.sh"
Info "windows-check: this host IS the Windows half, so it is the gates above; the script cross-compiles it from Linux"

# The activation leg is not a cross-check in either direction: it boots a NixOS VM, which needs nix
# and a hypervisor, and a release script that refuses to run without either stops being run. Named
# here so the pair does not drift - the shell side runs it, and the predicate asks that a gate on
# one host is not silently absent on the other.
Write-Host "-> scripts/nixos-activation.sh"
Info "nixos-activation: needs nix and a NixOS VM, so this host says so instead of running it"
Write-Host "-> scripts/nixos-switch-vm.sh"
Info "nixos-switch: needs nix and /dev/kvm to boot a NixOS VM that switches, so this host says so instead of running it"
Write-Host "-> scripts/nixos-flake-vm.sh"
Info "nixos-flake-switch: needs nix and /dev/kvm to boot a flake-built NixOS VM that switches, so this host says so instead of running it"

# The `rust-mutation` CI job, over the smallest of the four files it covers. One file, not four:
# the nightly mutates guard.rs, exit.rs, datalock.rs and transaction.rs against the whole suite,
# which is hours - guard.rs alone is 125 mutants. A release script that takes an afternoon is one
# nobody runs, and the parity predicate asks that a developer can find out locally, not that they
# repeat CI. **`--lib` was wrong here and measured nothing**: src/core/exit.rs has had no
# #[cfg(test)] module since b2e9466f moved every test into the folder that owns it, so `--lib`
# compiled zero tests and reported five survivors on a correct tree. Measured: `-- --lib` gives
# "5 mutants tested: 5 missed"; `-- --test suite core::exit` gives "5 caught" in five minutes.
Write-Host "-> cargo mutants over src/core/exit.rs"
if (Get-Command cargo-mutants -ErrorAction SilentlyContinue) {
    cargo mutants --no-shuffle --file src/core/exit.rs -- --test suite core::exit
    if ($LASTEXITCODE -eq 0) { Pass "mutation: the exit codes and their meanings are guarded" }
    else { Fail "mutation: a mutant of src/core/exit.rs survived - see mutants.out/" }
} else {
    Info "cargo-mutants not installed (cargo install cargo-mutants --locked); the nightly job runs the full four regardless"
}

# The `supply-chain` and `msrv` CI jobs, run locally. A CI job nothing local drives is a gate a
# developer finds out about from a red push, which is what grade6_gate_parity asserts against.
# Both are soft here and hard in CI: cargo-deny and a pinned toolchain are installs a contributor
# may not have, and a release script that refuses to run without them stops being run.
# Twin of the same block in release-check.sh - change one, change the other.
Write-Host "-> cargo deny check (advisories, bans, licences, sources)"
if (Get-Command cargo-deny -ErrorAction SilentlyContinue) {
    cargo deny check advisories bans licenses sources
    if ($LASTEXITCODE -eq 0) { Pass "cargo deny: clean" } else { Fail "cargo deny: findings - see above" }
} else {
    Info "cargo-deny not installed (cargo install cargo-deny --locked); CI runs it regardless"
}

# The `shell` CI job, run locally where the tool exists. Twin of the same block in
# release-check.sh - change one, change the other.
Write-Host "-> shellcheck (scripts/*.sh, docker/**/*.sh)"
if (Get-Command shellcheck -ErrorAction SilentlyContinue) {
    $shellScripts = @(Get-ChildItem -Path 'scripts' -Filter '*.sh' -File) +
                    @(Get-ChildItem -Path 'docker' -Filter '*.sh' -File -Recurse)
    shellcheck -S warning @($shellScripts.FullName)
    if ($LASTEXITCODE -eq 0) { Pass "shellcheck: clean" } else { Fail "shellcheck: findings - see above" }
} else {
    Info "shellcheck not installed (scoop install shellcheck); CI runs it regardless"
}

Write-Host "-> cargo check on the declared MSRV"
$msrvLine = Select-String -Path "Cargo.toml" -Pattern '^rust-version' | Select-Object -First 1
$msrv = if ($null -ne $msrvLine) { ($msrvLine.Line -split '"')[1] } else { $null }
if ($null -eq $msrv) {
    Fail "Cargo.toml declares no rust-version - the MSRV job has nothing to pin to"
} elseif ((rustup toolchain list) -match "^$msrv") {
    cargo "+$msrv" check --all-targets --locked
    if ($LASTEXITCODE -eq 0) { Pass "builds on the declared MSRV ($msrv)" }
    else { Fail "does NOT build on rust-version = $msrv - raise it deliberately or fix the use" }
} else {
    Info "toolchain $msrv not installed (rustup toolchain install $msrv); CI runs it regardless"
}

# The decision register is a gate on Linux and was not one here, so the two scripts could
# disagree about what "ready" means: a documented count that no longer matches the register is
# exactly what this check exists to catch, and `release-check.sh` already refuses to pass it.
Write-Host "-> scripts/decision-count.sh --check"
$bashForDecisions = Find-Bash
if ($null -eq $bashForDecisions) {
    Fail "no real bash found (install Git for Windows): cannot check the decision register"
} else {
    & $bashForDecisions "scripts/decision-count.sh" "--check"
    if ($LASTEXITCODE -eq 0) { Pass "decision register" } else { Fail "decision register FAILED" }
}

# CI runs this on every push and this gate did not run it at all, so the one check that asks
# whether the harnesses' own predicates work could fail in CI after a local GO.
Write-Host "-> scripts/harness-logic-test.sh"
$bashForPredicates = Find-Bash
if ($null -eq $bashForPredicates) {
    Fail "no real bash found (install Git for Windows): cannot run the harness predicates"
} else {
    $env:SHALL_BIN = "$RepoRoot/target/release/shall.exe"
    & $bashForPredicates "scripts/harness-logic-test.sh"
    if ($LASTEXITCODE -eq 0) { Pass "harness predicates" } else { Fail "harness predicates FAILED" }
}

# The same asymmetry one gate over: CI runs the mutation gate on every push and neither release
# script ran it. A harness is trustworthy because its checks can go red, not because they are
# green, and this is the only thing that measures that.
Write-Host "-> scripts/harness-mutation-test.sh --check"
$bashForMutation = Find-Bash
if ($null -eq $bashForMutation) {
    Fail "no real bash found (install Git for Windows): cannot run the mutation gate"
} else {
    & $bashForMutation "scripts/harness-mutation-test.sh" "--check"
    if ($LASTEXITCODE -eq 0) { Pass "harness mutation budget" } else { Fail "harness mutation budget EXCEEDED - checks that examine nothing" }

    # And the OTHER harness (G-4). CI mutation-tests both; this script tested one, and the
    # parity gate reported ok because it compared basenames. The four-distro
    # harness runs on every push against 136 checks and was measured in exactly one place.
    #
    # Run INSIDE the container when one is reachable (through WSL, which this script already
    # uses for unix-check). The mutation budgets for this harness are the runner's numbers; a
    # host-side run aborts the harness at the first unguarded container-only variable
    # (f48567e5, issue #50) and, once that is fixed, measures a genuinely different machine,
    # so the runner's floor does not fit it. The host-side invocation is the fallback when no
    # Linux container is reachable.
    $dockerCmd = Get-Command wsl -ErrorAction SilentlyContinue
    $imageReady = $false
    if ($null -ne $dockerCmd) {
        wsl -- docker image inspect shall-it-ubuntu *> $null
        $imageReady = ($LASTEXITCODE -eq 0)
    }
    if ($imageReady) {
        Write-Host "-> scripts/harness-mutation-test.sh docker/integration/run-in-container.sh --check (in shall-it-ubuntu)"
        wsl -- docker run --rm --entrypoint sh `
            -v "$RepoRoot/docker/integration/run-in-container.sh:/src/docker/integration/run-in-container.sh:ro" `
            -v "$RepoRoot/scripts/lifecycle-floor.txt:/src/scripts/lifecycle-floor.txt:ro" `
            -v "$RepoRoot/scripts/harness-mutation-test.sh:/src/scripts/harness-mutation-test.sh:ro" `
            shall-it-ubuntu -c "cd /src && bash scripts/harness-mutation-test.sh docker/integration/run-in-container.sh --check apt jq"
        if ($LASTEXITCODE -eq 0) { Pass "container harness mutation budget" } else { Fail "container harness mutation budget EXCEEDED - checks that examine nothing" }
    } else {
        Write-Host "-> scripts/harness-mutation-test.sh docker/integration/run-in-container.sh --check (host, no shall-it-ubuntu)"
        & $bashForMutation "scripts/harness-mutation-test.sh" "docker/integration/run-in-container.sh" "--check" "apt" "jq"
        if ($LASTEXITCODE -eq 0) { Pass "container harness mutation budget" } else { Fail "container harness mutation budget EXCEEDED - checks that examine nothing" }
    }
}

# ------------------------------------------------------------------ 2. integration
if ($SkipIntegration) {
    Info "-SkipIntegration: skipped the native Windows sweep (hermetic gates only)"
} else {
    Step "2. NATIVE WINDOWS INTEGRATION SWEEP (real backends via shall)"
    $bashExe = Find-Bash
    if ($null -eq $bashExe) {
        Fail "no real bash found (install Git for Windows): cannot run the integration sweep"
    } else {
        Write-Host "Using bash: $bashExe"
        $env:SHALL = "$RepoRoot/target/release/shall.exe"
        & $bashExe "scripts/integration-windows.sh" $Backend $Package $Package2
        if ($LASTEXITCODE -eq 0) { Pass "native Windows integration sweep PASS" } else { Fail "native Windows integration sweep FAILED" }
    }

    # **install.ps1, run the way the README tells a stranger to run it.** The twin of the
    # `install.sh` gate in `release-check.sh`, and it needs its own because none of that one's
    # evidence carries: a different download path, a different `--root` rule, and
    # `$ErrorActionPreference = 'Stop'`, which has already turned an optional command into a
    # terminating error here.
    #
    # `SHALL_BIN_DIR` is set on purpose — it is the one variable with no counterpart in the
    # Unix twin, so a run without it leaves the interesting half untested. `SHALL_NO_ADOPT`
    # because the script otherwise waits at a `Read-Host` and a gate that hangs is a gate
    # that gets skipped.
    #
    # The exit code is deliberately not the assertion: install.ps1's last act is
    # `shall check health`, and a read-only command that finds work exits 2 by design (U21,
    # H2). The artifact is the assertion — a binary at the path the user asked for, that runs.
    Step "2b. THE INSTALL SCRIPT (install.ps1), RUN FOR REAL"
    $canary = Join-Path $env:TEMP 'shall-install-canary'
    Remove-Item -Recurse -Force $canary -ErrorAction SilentlyContinue
    $env:SHALL_BIN_DIR = $canary
    $env:SHALL_NO_ADOPT = "1"
    & ./scripts/install.ps1
    $installed = Join-Path $canary 'shall.exe'
    if (Test-Path $installed) {
        & $installed --version | Out-Null
        if ($LASTEXITCODE -eq 0) { Pass "install.ps1 left a working shall.exe in SHALL_BIN_DIR" }
        else { Fail "install.ps1 left a shall.exe that does not run" }
    } else {
        Fail "install.ps1 left no shall.exe in SHALL_BIN_DIR"
    }
    Remove-Item -Env:SHALL_BIN_DIR -ErrorAction SilentlyContinue
    Remove-Item -Env:SHALL_NO_ADOPT -ErrorAction SilentlyContinue
}

# ------------------------------------------------------------------ verdict
Step "RELEASE VERDICT"
$results | ForEach-Object { Write-Host $_ }
Write-Host ""
if (-not $hardFail) {
    Write-Host "=====> GO: every hard gate passed. Ready to release." -ForegroundColor Green
    exit 0
} else {
    Write-Host "=====> NO-GO: at least one hard gate failed (see above)." -ForegroundColor Red
    exit 1
}
