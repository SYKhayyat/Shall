#!/usr/bin/env bash
# ============================================================================
# The integration harnesses' own predicates, tested.
#
# The harnesses run nightly and in containers, so a wrong verdict inside one of
# them is found a day late and by whoever reads the log — which is how `go` was
# reported as leaving a binary behind on a removal that had worked, and how a
# macOS sweep in which nothing executed at all reported passes.
#
# Both faults were in two-line predicates. This runs those predicates against the
# cases that got them wrong, in a second, on every push.
#
# The function bodies are LIFTED from the harnesses rather than copied, so this
# cannot drift from what CI actually runs.
#
#   scripts/harness-logic-test.sh [harness.sh ...]
# ============================================================================
set -u

SOURCES="$*"
if [ -z "$SOURCES" ]; then
    _here="$(cd "$(dirname "$0")/.." && pwd)"
    SOURCES="$_here/docker/integration/run-in-container.sh $_here/scripts/integration-windows.sh"
fi

TOTAL=0; BAD=0
HERE="$(cd "$(dirname "$0")/.." && pwd)"

# ---- a harness may not call a function before the line that defines it ----------------------
#
# Bash resolves a name when the call executes, so a helper defined below the section that calls
# it is `command not found` at runtime — and the harness's own error handling turns that into a
# verdict about Shall. On the 2026-11-24 Windows nightly (`45171335650`) it read:
#
#     scripts/integration-windows.sh: line 1121: removal_leaves_binary: command not found
#       FAIL  nimjson binary gone after uninstall (it is still there)
#
# `removal_leaves_binary` was defined at line 1646. Its whole purpose was to score that nimble
# leftover as *named, therefore fine* (`#136`, C11), so the fix was in the tree and had never
# run once. This is the same shape as the predicate bugs this file already tests — a wrong
# verdict in a live harness — and it is the one class lift-and-`eval` cannot see, because
# lifting a single function throws away the file order the bug lives in.
for _src in $SOURCES; do
    TOTAL=$((TOTAL + 1))
    if _order_out="$(python3 "$HERE/scripts/harness-order-check.py" "$_src" 2>&1)"; then
        echo "  ok    $(basename "$_src") defines every function before the line that can call it"
    else
        echo "  BAD   $(basename "$_src") calls a function before the line that defines it"
        printf '%s\n' "$_order_out" | sed 's/^/        /'
        BAD=$((BAD + 1))
    fi
done

# The check has to be able to fail, and it has to stay quiet on the ordering that is sound: a
# helper defined below a *caller* whose own first invocation is later than the definition is
# fine, and `canary` in the Windows harness is exactly that shape. Three cases, because a gate
# with only the failing case cannot tell a fix from a check that reports everything.
_order_case() { # what want body
    _oc_dir="$(mktemp -d)"
    # The fixture is written with `%b`, so it stays one physical line here: this script is itself
    # read by the check, and a fixture pasted across four lines is four definitions at column 0
    # — the check then reports its own test data, which is a false positive it cannot tell from
    # a real one.
    printf '%b\n' "$3" > "$_oc_dir/case.sh"
    if python3 "$HERE/scripts/harness-order-check.py" "$_oc_dir/case.sh" >/dev/null 2>&1; then
        _oc_got=clean
    else
        _oc_got=caught
    fi
    rm -rf "$_oc_dir"
    TOTAL=$((TOTAL + 1))
    if [ "$_oc_got" = "$2" ]; then
        echo "  ok    order check: $1 -> $_oc_got"
    else
        echo "  BAD   order check: $1 -> $_oc_got, wanted $2"; BAD=$((BAD + 1))
    fi
}
_order_case "a helper called above the line that defines it" caught 'runner() { helper2; }\nrunner\nhelper2() { echo hi; }'
_order_case "a helper defined below the caller, invoked after both" clean 'runner() { helper3; }\nlater() { runner; }\nhelper3() { echo hi; }\nlater'
_order_case "a function that calls itself" clean 'f() { f; }\nf'
_order_case "a quoted zero-argument substitution above its definition" caught '_x="$(helper_q)"\nhelper_q() { echo hi; }'
_order_case "a bare zero-argument substitution above its definition" caught '_x=$(helper_b)\nhelper_b() { echo hi; }'
_order_case "an indented definition below the line that calls it" caught 'top7() { helper_i; }\ntop7\nif true; then\n    helper_i() { echo hi; }\nfi'
_order_case "a case branch calling a helper defined below it" caught 'case x in x) helper_c ;; esac\nhelper_c() { echo hi; }'

# Pull one function's definition out of a harness, so this file tests what CI runs rather
# than a copy of it. Handles both the one-line `f() { …; }` form and the braces-on-their-
# own-line form, and refuses anything implausibly long: a range that runs off the end of a
# function swallows the rest of the script, and `eval` would then RUN it — which is how a
# first attempt at this printed the harness's banner and died on an unset variable.
lift() {
    _name="$1"; _file="$2"
    awk -v fn="$_name" '
        $0 ~ "^" fn "\\(\\) \\{" { inside = 1 }
        inside { print; n++ }
        inside && /\}[[:space:]]*$/ && (n > 1 || /\{.*\}/) { exit }
        n > 60 { exit 1 }
    ' "$_file"
}
# The cap is a runaway guard — a malformed function must not slurp the rest of the file — and
# not a size limit on harness functions. It was 40, and `classify_install` grew to 43 when it
# stopped re-deriving transience by retrying and started reading `shall-failure-class:`. A
# truncated lift is a `syntax error: unexpected end of file` and then `CLASS: unbound variable`,
# which reads as the harness being broken rather than this file's awk being short: worth
# knowing, because the first instinct was to shrink the function to fit the test measuring it.

outcome() { # label want cmd...
    _olabel="$1"; _owant="$2"; shift 2
    TOTAL=$((TOTAL + 1))
    _op0=$PASS; _of0=$FAILC; _os0=$SOFTC
    "$@" >/dev/null 2>&1
    if   [ "$PASS"  -gt "$_op0" ]; then _ogot=pass
    elif [ "$FAILC" -gt "$_of0" ]; then _ogot=fail
    elif [ "$SOFTC" -gt "$_os0" ]; then _ogot=soft
    else _ogot=none; fi
    if [ "$_ogot" = "$_owant" ]; then
        echo "  ok    $_olabel -> $_ogot"
    else
        echo "  BAD   $_olabel -> $_ogot (wanted $_owant)"; BAD=$((BAD + 1))
    fi
}

run_against() {
    SRC="$1"
    echo "== $SRC"
    [ -f "$SRC" ] || { echo "  FATAL: no such harness"; BAD=$((BAD + 1)); return 1; }

    PASS=0; FAILC=0; SOFTC=0; FAILED_NAMES=""
    soft() { SOFTC=$((SOFTC + 1)); }

    FAKE=""; FAKE_NAME="hello"
    path_of() {
        case "$1" in
            "$FAKE_NAME") echo "$FAKE" ;;
            # Everything else still answers for real, because `on_path` is now built on
            # `path_of` and the case below has to keep finding `sh`.
            *) sh -c 'command -v "$1" 2>/dev/null' _ "$1" || true ;;
        esac
    }

    for _fn in removal_leaves_binary never_ran assert_binary_gone on_path named_bin_dir off_path_copy binary_present assert_binary_reachable clear_own_leftover conflicts_reported; do
        _body="$(lift "$_fn" "$SRC")"
        # `clear_own_leftover` belongs to the sweep that installs onto the host it runs on. The
        # container sweep installs into a throwaway image and leaves nothing behind to clean, so
        # the function is absent there by design and its cases are skipped below.
        [ "$_fn" = clear_own_leftover ] && [ -z "$_body" ] && continue
        if [ -z "$_body" ]; then
            echo "  FATAL: could not lift $_fn() from this harness"
            TOTAL=$((TOTAL + 1)); BAD=$((BAD + 1)); return 1
        fi
        eval "$_body"
    done
    command -v assert_binary_gone >/dev/null || { echo "  FATAL: could not lift assert_binary_gone"; BAD=$((BAD + 1)); return 1; }
    command -v never_ran >/dev/null || { echo "  FATAL: could not lift never_ran"; BAD=$((BAD + 1)); return 1; }

    check() { # check <label> <pass|fail|soft>
        _label="$1"; _want="$2"
        TOTAL=$((TOTAL + 1))
        _p0=$PASS; _f0=$FAILC; _s0=$SOFTC
        assert_binary_gone "$_be" "$_bin" "$_was" >/dev/null 2>&1
        if   [ "$PASS"  -gt "$_p0" ]; then _got=pass
        elif [ "$FAILC" -gt "$_f0" ]; then _got=fail
        elif [ "$SOFTC" -gt "$_s0" ]; then _got=soft
        else _got=none; fi
        if [ "$_got" = "$_want" ]; then
            echo "  ok    $_label -> $_got"
        else
            echo "  BAD   $_label -> $_got (wanted $_want)"; BAD=$((BAD + 1))
        fi
    }

    # The regression: cabal's canary binary is `hello` and cabal has no uninstall verb,
    # so its copy is there before go installs its own and still there after go removes
    # it. Asking PATH scored another manager's deliberate leftover as go's failure.
    _be=go; _bin=hello; _was="/root/.cabal/bin/hello"; FAKE="/root/.cabal/bin/hello"
    check "another manager's copy predates and outlives the install" pass

    # The defect the check exists to catch, which must still be caught.
    _be=go; _bin=hello; _was=""; FAKE="/root/go/bin/hello"
    check "removal left its own binary behind" fail

    _be=go; _bin=hello; _was=""; FAKE=""
    check "clean removal" pass

    # **A documented leftover is the expected leftover now, and the removal owes the sentence**
    # (`#136`, C11). The entry used to soften the check to a `soft`, which recorded the leftover
    # and left the name answering with nobody told. Named in the removal's own output -> pass;
    # the file there and the removal silent -> fail, which is what the old case could not say.
    # The two harnesses keep that output under different names, so both are written.
    _be=bun; _bin=hello; _was=""; FAKE="/root/.bun/bin/hello"
    printf 'bun removed hello, but left /root/.bun/bin/hello behind\n' > /tmp/itw-remove.out
    cp /tmp/itw-remove.out /tmp/it-remove.out
    check "documented leftover the removal named" pass
    : > /tmp/itw-remove.out
    : > /tmp/it-remove.out
    check "documented leftover the removal did not name" fail
    _be=bun; _bin=hello; _was=""; FAKE=""
    check "documented quirk that did not happen still passes strictly" pass

    # The table itself, per harness, because the two managers' cleanup differs by platform.
    # nimble on Windows leaves the `.cmd` launcher its install wrote; on Linux the same
    # uninstall takes the binary away. A named entry is a claim about the manager, so it is
    # asserted where the run measured it and refused where it was not measured.
    TOTAL=$((TOTAL + 1))
    if [ -n "$(removal_leaves_binary bun)" ]; then
        echo "  ok    bun's launcher is named in $SRC"
    else
        echo "  BAD   bun's launcher is not named in $SRC"; BAD=$((BAD + 1))
    fi
    TOTAL=$((TOTAL + 1))
    case "$SRC" in
        *integration-windows.sh)
            if [ -n "$(removal_leaves_binary nimble)" ]; then
                echo "  ok    nimble's Windows launcher is named in $SRC"
            else
                echo "  BAD   nimble's Windows launcher is not named in $SRC"; BAD=$((BAD + 1))
            fi ;;
        *)
            if [ -z "$(removal_leaves_binary nimble)" ]; then
                echo "  ok    nimble is not excused where its uninstall cleans up ($SRC)"
            else
                echo "  BAD   nimble is excused where its uninstall cleans up ($SRC)"; BAD=$((BAD + 1))
            fi ;;
    esac
    TOTAL=$((TOTAL + 1))
    if [ -z "$(removal_leaves_binary apt)" ]; then
        echo "  ok    a manager that cleans up is not excused"
    else
        echo "  BAD   a manager that cleans up was excused"; BAD=$((BAD + 1))
    fi

    # Resolution that MOVED to this backend's own directory is its leftover, not
    # the pre-existing copy.
    _be=go; _bin=hello; _was="/root/.cabal/bin/hello"; FAKE="/root/go/bin/hello"
    check "resolution moved to this backend's own dir" fail

    # A command that could not run is not a refusal.
    for rc in 127 126 124; do
        TOTAL=$((TOTAL + 1))
        if never_ran "$rc"; then echo "  ok    rc=$rc counts as never-ran"
        else echo "  BAD   rc=$rc must count as never-ran"; BAD=$((BAD + 1)); fi
    done
    for rc in 0 1 2 3; do
        TOTAL=$((TOTAL + 1))
        if never_ran "$rc"; then echo "  BAD   rc=$rc must be a real verdict"; BAD=$((BAD + 1))
        else echo "  ok    rc=$rc is a real verdict"; fi
    done

    # A predicate answers yes or no. `command -v` says "not found" with 1 under bash and
    # 127 under dash and busybox ash — and 127 is what `nok` must read as "never ran", so
    # an unnormalised on_path made three container jobs fail on a name that was correctly
    # absent. This case only bites where /bin/sh is dash: ubuntu's runner, which is where
    # this file runs.
    TOTAL=$((TOTAL + 1))
    on_path shall-no-such-binary-zzz; _rc=$?
    if [ "$_rc" = 1 ]; then
        echo "  ok    on_path says no with 1, not with the shell's not-found code"
    else
        echo "  BAD   on_path answered 'no' with rc=$_rc — nok cannot tell that from 'never ran'"
        BAD=$((BAD + 1))
    fi
    TOTAL=$((TOTAL + 1))
    if on_path sh; then echo "  ok    on_path still finds a name that is there"
    else echo "  BAD   on_path could not find sh"; BAD=$((BAD + 1)); fi

    # ---- E6c/W4: "the binary is reachable" is a claim about the PRODUCT ------
    #
    # `on_path` alone asks the HOST. On a clean runner ~/go/bin, ~/.local/bin and yarn's
    # global directory are on nobody's PATH, so the old check failed three backends that
    # had done nothing wrong — and it would have passed all three had the machine happened
    # to be wired, which is the half that matters: an install that says NOTHING about an
    # unreachable binary is the defect (github and yarn, measured 2026-07-29).
    _rd="${TMPDIR:-/tmp}/shall-reach-$$"
    rm -rf "$_rd"; mkdir -p "$_rd"
    _rbin=shall-reach-zzz
    _rlog="$_rd/install.log"
    printf '%s\n' "  WARN shall::verbs::sync: \`go\` installs its executables into $_rd, which is not on your PATH — so what it just installed will answer \"command not found\"." > "$_rlog"

    # The defect this check exists for: installed, unreachable, and nothing said so.
    outcome "unreachable and unexplained" fail assert_binary_reachable go "$_rbin" "$_rd/no-such.log"

    # Shall warned and the file is where it said: the product kept its promise, and the
    # host's PATH is not the product's to fix.
    : > "$_rd/$_rbin"
    outcome "unreachable, explained, and there" pass assert_binary_reachable go "$_rbin" "$_rlog"

    # Warned about a directory the binary is NOT in — the install claimed something untrue.
    rm -f "$_rd/$_rbin"
    outcome "explained and not there" fail assert_binary_reachable go "$_rbin" "$_rlog"

    # A Windows install writes cowsay.cmd, not cowsay. Looking only for the bare name reports
    # an installed program as missing.
    : > "$_rd/$_rbin.cmd"
    outcome "the platform's extension counts" pass assert_binary_reachable go "$_rbin" "$_rlog"
    rm -f "$_rd/$_rbin.cmd"

    # G-3, the reachability half of the collision `assert_binary_gone` has handled since
    # 2026-07-29. Measured on the tools image (CI 30566924407): `PASS go: hello is on PATH`
    # scored against /root/.cabal/bin/hello, which cabal installed four lifecycles earlier and
    # cannot uninstall. The check would have passed if the go install had done nothing at all.
    FAKE="/root/.cabal/bin/hello"
    outcome "the name resolves to the manager that already owned it" fail \
        assert_binary_reachable go hello "$_rd/no-such.log" "/root/.cabal/bin/hello"

    # Same collision, but this backend did install its own copy and said where it went. The
    # other manager holding the PATH entry is not this install's failure.
    : > "$_rd/hello"
    outcome "a collision the backend's own copy answers for" pass \
        assert_binary_reachable go hello "$_rlog" "/root/.cabal/bin/hello"
    rm -f "$_rd/hello"

    # The control, and it is the whole reason the comparison is against the PRIOR value rather
    # than against a list of known collisions: a name that resolves somewhere it did not before
    # is this install's doing, and must still pass with nothing else to go on.
    FAKE="/root/go/bin/hello"
    outcome "a resolution that changed is this install's" pass \
        assert_binary_reachable go hello "$_rd/no-such.log" "/root/.cabal/bin/hello"
    # The lifted bodies assign to globals — there are no locals in a POSIX shell — so the three
    # cases above left `$_rbin` reading `hello`. Restored, because the checks below share it.
    FAKE=""; _rbin=shall-reach-zzz

    # ---- #197: the sweep cleans up what its own section installed -------------
    #
    # `removal_leaves_binary` lets a section pass when its manager keeps its shim, and the file
    # stays. The NEXT section then installs the same canary, finds the name resolving where it
    # resolved before, and - because Shall warns only about directories that are OFF PATH - has
    # no evidence left. Measured on one Windows host in two consecutive runs, pipx then nimble.
    #
    # The cleanup's only authority is this section's own bookkeeping: the resolution read before
    # the install. Empty means the file is this section's; non-empty means it is not.
    if ! command -v clear_own_leftover >/dev/null 2>&1; then
        echo "  ..    this harness installs into a throwaway image: nothing to clean"
    else
    _cl_dir="${TMPDIR:-/tmp}/shall-clear-$$"
    rm -rf "$_cl_dir"; mkdir -p "$_cl_dir"
    : > "$_cl_dir/leftover-bin"
    FAKE="$_cl_dir/leftover-bin"; FAKE_NAME="$FAKE_NAME"
    TOTAL=$((TOTAL + 1))
    clear_own_leftover "$FAKE_NAME" "" >/dev/null 2>&1
    if [ ! -e "$FAKE" ]; then
        echo "  ok    clear_own_leftover removes a file this run's own install made"
    else
        echo "  BAD   clear_own_leftover left the file this run made at $FAKE"; BAD=$((BAD + 1))
    fi

    : > "$_cl_dir/somebody-elses"
    FAKE="$_cl_dir/somebody-elses"
    TOTAL=$((TOTAL + 1))
    clear_own_leftover "$FAKE_NAME" "/root/.cabal/bin/hello" >/dev/null 2>&1
    if [ -e "$FAKE" ]; then
        echo "  ok    a name that resolved before this install is somebody else's and is left alone"
    else
        echo "  BAD   clear_own_leftover removed a file that predated this section"; BAD=$((BAD + 1))
    fi

    FAKE=""
    TOTAL=$((TOTAL + 1))
    if clear_own_leftover "$FAKE_NAME" "" >/dev/null 2>&1; then
        echo "  ok    nothing resolving is nothing to clean"
    else
        echo "  BAD   clear_own_leftover failed when there was nothing to clean"; BAD=$((BAD + 1))
    fi
    rm -rf "$_cl_dir"
    fi

    # The warning belongs to the backend that printed it. One sync can warn about two
    # managers, and handing yarn's directory to go would answer for the wrong install.
    TOTAL=$((TOTAL + 1))
    if [ -z "$(named_bin_dir yarn "$_rlog")" ]; then
        echo "  ok    a directory is read only for the backend that named it"
    else
        echo "  BAD   named_bin_dir handed go's directory to yarn"; BAD=$((BAD + 1))
    fi

    # And the removal half. A binary that was never on PATH is "gone" by PATH before the
    # removal runs, so the old three-argument check passed while the file was still there.
    : > "$_rd/$_rbin"
    _be=go; _bin="$_rbin"; _was=""; FAKE=""
    TOTAL=$((TOTAL + 1))
    _p0=$PASS; _f0=$FAILC
    assert_binary_gone go "$_rbin" "" "$_rlog" >/dev/null 2>&1
    if [ "$FAILC" -gt "$_f0" ]; then
        echo "  ok    a leftover off PATH is still a leftover -> fail"
    else
        echo "  BAD   a leftover in the directory the install named passed as removed"; BAD=$((BAD + 1))
    fi
    rm -f "$_rd/$_rbin"
    TOTAL=$((TOTAL + 1))
    _f0=$FAILC
    assert_binary_gone go "$_rbin" "" "$_rlog" >/dev/null 2>&1
    if [ "$FAILC" -eq "$_f0" ]; then
        echo "  ok    a removal that really removed it still passes"
    else
        echo "  BAD   a clean removal was scored as a leftover"; BAD=$((BAD + 1))
    fi
    # ---- `check conflicts` is a report, not a silence -------------------------
    #
    # U21: rc=2 is the designed answer when a collision exists. The Windows twin used to
    # require the canary's name inside the row, so a used host whose only conflict was another
    # package's failed the nimble sweep (#54); the container twin never did. One predicate now,
    # lifted from both files.
    _cf="$_rd/conflicts.out"
    printf 'Cross-backend conflicts (1):\n  [MULTIPLE PROVIDERS] jq — provided by: choco, scoop\n' > "$_cf"
    TOTAL=$((TOTAL + 1))
    if conflicts_reported 2 "$_cf"; then
        echo "  ok    rc=2 with a report that does not name the canary"
    else
        echo "  BAD   a real conflict was read as silence"; BAD=$((BAD + 1))
    fi
    TOTAL=$((TOTAL + 1))
    if conflicts_reported 0 "$_cf"; then
        echo "  ok    rc=0 (no conflicts) is accepted"
    else
        echo "  BAD   rc=0 must be accepted"; BAD=$((BAD + 1))
    fi
    : > "$_cf"
    TOTAL=$((TOTAL + 1))
    if conflicts_reported 2 "$_cf"; then
        echo "  BAD   rc=2 with no report must fail"; BAD=$((BAD + 1))
    else
        echo "  ok    rc=2 with no report is not accepted"
    fi
    TOTAL=$((TOTAL + 1))
    if conflicts_reported 1 "$_cf"; then
        echo "  BAD   rc=1 must not be accepted"; BAD=$((BAD + 1))
    else
        echo "  ok    rc=1 is a failure, not a report"
    fi

    rm -rf "$_rd"
}

for src in $SOURCES; do run_against "$src"; done

# ---------------------------------------------------------------------------
# A name Windows can run is on Windows' PATH, whatever git-bash's `command -v` says.
#
# The regression, measured on the 2026-11-04 nightly: `nimble install nimjson` succeeded,
# `list` showed it, and the sweep failed "nimjson is not on PATH and nothing said where it
# went" — because nimble writes a `nimjson.cmd` stub on the directory the workflow already put
# on PATH, and a POSIX shell resolves neither that suffix nor the extensionless bash stub
# beside it. The check asks a Windows question, so it has to accept Windows' answers.
#
# Lifted from the harness, like everything above: a copy of `path_of` would be the second
# place to fix it.
WIN_HARNESS="$(cd "$(dirname "$0")/../scripts" && pwd)/integration-windows.sh"
_sfx_dir="$(mktemp -d "${TMPDIR:-/tmp}/shall-exe-suffix.XXXXXX")"
# Deliberately NOT executable and not a shebang script: that is exactly what nimble writes for
# the bash stub beside the `.cmd`, and the point of the case is that the suffix has to be what
# decides.
: > "$_sfx_dir/shall-suffix-canary.cmd"
if [ -z "$(lift path_of "$WIN_HARNESS")" ] || [ -z "$(lift path_of_suffix "$WIN_HARNESS")" ]; then
    echo "  FATAL: could not lift path_of()/path_of_suffix() for the suffix cases"
    TOTAL=$((TOTAL + 1)); BAD=$((BAD + 1))
else
    eval "$(lift path_of "$WIN_HARNESS")"
    eval "$(lift path_of_suffix "$WIN_HARNESS")"
    _saved_path="$PATH"; PATH="$_sfx_dir:$PATH"
    _sfx_want() { # label found|absent suffixes name
        TOTAL=$((TOTAL + 1))
        # Only the lifted `path_of` reads this, which shellcheck cannot see.
        # shellcheck disable=SC2034
        EXE_SUFFIXES="$3"
        _sfx_got="$(path_of "$4")"
        if [ "$2" = "found" ] && [ -n "$_sfx_got" ]; then
            echo "  ok    $4 resolves with suffixes '$3' -> $_sfx_got"
        elif [ "$2" = "absent" ] && [ -z "$_sfx_got" ]; then
            echo "  ok    $4 does not resolve with suffixes '$3'"
        else
            echo "  BAD   $4 resolved to '$_sfx_got' with suffixes '$3'"; BAD=$((BAD + 1))
        fi
    }
    _sfx_want "a .cmd stub is what Windows resolves" found  ".exe .cmd .bat .ps1" shall-suffix-canary
    _sfx_want "the same file is not a program on a Unix host" absent ""                    shall-suffix-canary
    _sfx_want "no suffix means no"                    absent ".exe .cmd .bat .ps1" shall-suffix-canary-zzz
    _sfx_want "a real name still resolves"            found  ".exe .cmd .bat .ps1" sh
    PATH="$_saved_path"
fi
rm -rf "$_sfx_dir"

# ---------------------------------------------------------------------------
# Every `gone_ok` tag must be recorded by a `witness`, in the same harness.
#
# **`gone_ok` refuses to score an absence for a subject nothing was ever seen leaving behind** —
# that is the control, and it is the whole reason the instrument works. The cost of a control is
# that its own absence is a failure, and that failure reads exactly like a defect in the product
# under test. Which is what happened: `gone_ok "the dir is gone from disk" dir-dst` had no
# `witness dir-dst` anywhere, so the check could never be scored, and **eight distro legs went
# red with `the declared dir is on disk` and `the declared dir has its mode` both PASSING.** The
# harness was reporting a missing line of itself in the vocabulary of a broken product, which is
# the worst of both faults at once.
#
# So this is a scan over the harness **as text**, with a floor: a scan that matched nothing would
# pass, and a gate that cannot fail is what II.23 is about. The floor is the tag count, and the
# `link:` block's own witness is the control — a harness where the pair exists must not be
# reported, which is what stops this from flagging every `gone_ok` in existence.
#
# ## every_gone_ok_tag_is_witnessed_somewhere
#
# **The name is here because three documents cite it and it existed in none of them.**
# `run-in-container.sh`'s `dir:` block names this gate as what stops the next twin being added
# without a witness, and `why.md` and `spec/plan.md` both name it too — all three written while
# this was an inline block with an `echo` header, so a reader who grepped the citation found prose
# and no gate. That is the same defect this repository files issues about for `V.n`
# ("a citation that resolves to nothing makes the mandatory read impossible"), in the one corpus
# that has no test for it yet: **`V.n` citations are checked by
# `every_citation_of_a_why_entry_resolves_to_one`, and gate names are not checked at all.**
#
# It is a block rather than a function because it mutates this file's shared `TOTAL`/`BAD`
# counters, and wrapping it would be a refactor of a working gate to serve a comment. The marker
# is the smaller change that makes the three citations true, and `grep` now resolves them.
for src in $SOURCES; do
    echo "== $src: every gone_ok tag is witnessed in the same harness"
    if [ ! -f "$src" ]; then echo "  FATAL: no such harness"; BAD=$((BAD + 1)); continue; fi

    _gt="$(grep -oE 'gone_ok "[^"]*" [a-z][a-z0-9-]*' "$src" | grep -oE '[a-z][a-z0-9-]*$' | sort -u)"
    _wt="$(grep -oE '^[[:space:]]*witness [a-z][a-z0-9-]*' "$src" | grep -oE '[a-z][a-z0-9-]*$' | sort -u)"

    TOTAL=$((TOTAL + 1))
    _gn=$(printf '%s\n' "$_gt" | grep -c . )
    _wn=$(printf '%s\n' "$_wt" | grep -c . )
    # The floor first: on a tree where the scan stopped matching, the answer below would be
    # "nothing is missing", which is the passing answer for a scan that examined nothing.
    # A floor of 2, and it is 2 because the Windows harness genuinely has two: `pkg-binary` and
    # `registry-value`, both witnessed. A floor set to the container harness's ten would report
    # that harness as broken, which is the move this file keeps refusing — a budget read off one
    # host class enforced on another. Two is the floor that still catches "the scan stopped
    # matching", which is the failure it exists for; what discriminates a witnessed tag from an
    # unwitnessed one is the control below, not the count.
    if [ "$_gn" -lt 2 ] || [ "$_wn" -lt 2 ]; then
        echo "  BAD   found $_gn gone_ok tag(s) and $_wn witness(es); the scan has stopped"
        echo "        matching the file, and \"nothing is unwitnessed\" would be a pass"
        BAD=$((BAD + 1))
        continue
    fi

    _missing="$(comm -23 <(printf '%s\n' "$_gt") <(printf '%s\n' "$_wt"))"
    if [ -n "$_missing" ]; then
        echo "  BAD   gone_ok tag(s) nothing ever witnesses:"
        printf '        %s\n' $_missing
        echo "        Each of these can never be scored, so its harness reports the missing"
        echo "        witness as if the product had failed to create the thing. Add the"
        echo "        \`witness <tag>\` at the site that asserts the presence, or drop the"
        echo "        gone_ok. Measured: \`dir-dst\` did this on all eight distro legs."
        BAD=$((BAD + 1))
    else
        echo "  ok    all $_gn gone_ok tag(s) have a witness in the same harness"
    fi

    # The control: a tag that IS witnessed must not be reported, and the shape of the answer
    # above must be the passing one when there is nothing missing.
    # The control, and it uses EACH harness's own vocabulary rather than a shared tag: the point
    # is that a tag present on both sides is not reported, so the check can tell a witnessed tag
    # from an unwitnessed one rather than only ever answering "nothing is missing".
    _ctrl="$(printf '%s\n' "$_gt" | head -1)"
    TOTAL=$((TOTAL + 1))
    if [ -n "$_ctrl" ] && printf '%s\n' "$_wt" | grep -qx "$_ctrl"; then
        echo "  ok    \`$_ctrl\` is on both sides and not reported — the scan discriminates"
    else
        echo "  BAD   the control is wrong: \"$_ctrl\" is not on both sides, so this check"
        echo "        cannot tell a witnessed tag from an unwitnessed one"
        BAD=$((BAD + 1))
    fi
done

# ---------------------------------------------------------------------------
# `witness`, `gone_ok` and `stays_ok`, driven in both directions.
#
# II.23: the oracle drives the same predicate the check drives. These three exist to make a
# harness check capable of failing, and the only way to know one still can is to take it away
# from a working run and watch it go red — a check of the check that stops matching is a check
# that stops being a check.
#
# **`stays_ok` is the newest and the one that needed this most**, because the defect it fixes is
# invisible to a review of the harness text: `ok "$PKG is still installed after unmanage"` reads
# as an assertion, and on a machine that already had the package it was one — just not of
# Shall. Both directions are driven, and so is the one that matters most, which is the one where
# the subject is present and unwitnessed. That case is the whole defect, and if the predicate
# ever stops refusing it, every survival proof in both harnesses silently returns to being a
# tautology.
for src in $SOURCES; do
    echo "== $src: a survival proof needs an arrival"
    [ -f "$src" ] || { echo "  FATAL: no such harness"; BAD=$((BAD + 1)); continue; }

    PASS=0; FAILC=0; SOFTC=0; FAILED_NAMES=""
    soft() { SOFTC=$((SOFTC + 1)); }
    hard() { FAILC=$((FAILC + 1)); FAILED_NAMES="$FAILED_NAMES
    - $1"; }

    for _fn in _seen_tag witness gone_ok stays_ok; do
        _body="$(lift "$_fn" "$src")"
        if [ -z "$_body" ]; then
            echo "  FATAL: could not lift $_fn() from $src"
            TOTAL=$((TOTAL + 1)); BAD=$((BAD + 1)); continue 2
        fi
        eval "$_body"
    done

    _wd="$(mktemp -d)"; LEDGER="$_wd"; mkdir -p "$LEDGER"
    : > "$_wd/present"; rm -f "$_wd/absent"

    # The control, and the reason the other three are worth reading: a survival proof about a
    # package this run installed. `witness` on something true, then the command passes.
    witness pkg test -f "$_wd/present"
    outcome "a subject that arrived and is still there" pass \
        stays_ok "arrived and survived" pkg test -f "$_wd/present"
    # **The defect.** The subject is right there and this run never saw it arrive — the machine
    # had it before the harness started. A bare `ok` scores this `pass`, on a `shall` that
    # installed nothing, which is the entire reason the predicate exists.
    outcome "a subject this run never saw arrive" fail \
        stays_ok "present but unwitnessed" never-arrived test -f "$_wd/present"
    # And the command actually failing is not a substitute for the arrival — that is how a
    # package the run removed for its own reasons would pass as a survival proof.
    outcome "an arrival recorded and the subject then gone" fail \
        stays_ok "arrived and vanished" pkg test -f "$_wd/absent"

    # The other direction, because the two are the same rule read from opposite ends and an
    # oracle that only drives one of them is half an oracle.
    outcome "an arrival that went away" pass \
        gone_ok "arrived and removed" pkg test -f "$_wd/absent"
    outcome "an absence with no arrival behind it" fail \
        gone_ok "gone but never seen" never-arrived test -f "$_wd/absent"

    rm -rf "$_wd"
done

# ---------------------------------------------------------------------------
# Every subcommand a harness invokes must exist in the binary.
#
# This is not pedantry: the `doctor`, `status`, `absent`, `unmanaged`, `conflicts` and
# `audit` were folded into `check <section>`, the host harness was never updated, and
# clap answered "unrecognized subcommand" with exit 2. One of those calls builds
# READY_LIST — so the entire real-lifecycle section and the entire plan-smoke section
# iterated over an empty list and reported nothing wrong. A stale name does not announce
# itself as missing coverage; it announces itself as no coverage at all.
#
# Runs only when a binary is given, so the predicate tests above stay runnable anywhere.
audit_subcommands() { # bin source...
    _as_bin="$1"; shift
    _as_real="$("$_as_bin" --help 2>&1 | sed -n '/^Commands:/,/^Options:/p' \
        | awk '{print $1}' | grep -E '^[a-z]' | sort -u)"
    for _as_src in "$@"; do
        _used="$(grep -oE '(\b(lx|lx_slow|smoke_lx|silent_lx|restore_lx))( +-[-a-zA-Z]+)* +[a-z][a-z-]*' "$_as_src" \
            | awk '{print $NF}' | sort -u)"
        TOTAL=$((TOTAL + 1))
        # A scan that examined nothing has not cleared the harness: the grep has stopped
        # matching how the harness invokes the binary, so the audit is offline.
        if [ -z "$_used" ]; then
            echo "  BAD   $(basename "$_as_src") no subcommand invocations found — the scan no longer matches the harness"
            BAD=$((BAD + 1))
            continue
        fi
        _unknown=""
        for _v in $_used; do
            printf '%s\n' "$_as_real" | grep -qx "$_v" || _unknown="$_unknown $_v"
        done
        if [ -z "$_unknown" ]; then
            echo "  ok    $(basename "$_as_src") invokes only subcommands that exist"
        else
            echo "  BAD   $(basename "$_as_src") invokes subcommands the binary does not have:$_unknown"
            BAD=$((BAD + 1))
        fi
    done
}
BIN="${SHALL_BIN:-}"
if [ -n "$BIN" ] && "$BIN" --version >/dev/null 2>&1; then
    echo "== subcommands invoked vs subcommands that exist ($BIN)"
    _real="$("$BIN" --help 2>&1 | sed -n '/^Commands:/,/^Options:/p' \
        | awk '{print $1}' | grep -E '^[a-z]' | sort -u)"
    audit_subcommands "$BIN" $SOURCES
    # The other half, and the half that was missing. An exemption says "this subcommand
    # exists and cannot be driven here, for this reason" — so a name that does not exist
    # cannot be exempt, it can only be stale. `undo` sat in both lists after the command was
    # renamed to snapshot/rollback, and nothing looked, because the audit only ever checked
    # the names that were *used*. An unvalidated exemption list is where coverage goes to
    # disappear quietly: the printed "5 exempt" was wrong and read as reassurance.
    echo "== subcommands exempted vs subcommands that exist ($BIN)"
    for src in $SOURCES; do
        _exempt="$(sed -n 's/^[[:space:]]*EXEMPT_CMDS="\([^"]*\)".*/\1/p' "$src" | tr ' ' '\n' \
            | grep -E '^[a-z]' | sort -u)"
        [ -n "$_exempt" ] || continue
        _stale=""
        for _v in $_exempt; do
            printf '%s\n' "$_real" | grep -qx "$_v" || _stale="$_stale $_v"
        done
        TOTAL=$((TOTAL + 1))
        if [ -z "$_stale" ]; then
            echo "  ok    $(basename "$src") exempts only subcommands that exist"
        else
            echo "  BAD   $(basename "$src") exempts subcommands the binary does not have:$_stale"
            BAD=$((BAD + 1))
        fi
    done
else
    if [ -n "$BIN" ]; then
        TOTAL=$((TOTAL + 1))
        echo "  BAD   SHALL_BIN=$BIN cannot answer --version, so the subcommand audit did not run"
        BAD=$((BAD + 1))
    else
        echo "== subcommands invoked vs subcommands that exist: SKIPPED (SHALL_BIN is unset)"
    fi
fi
# The audit's own floor, driven against a stub binary and stub harnesses: a scan that matched
# nothing is a failed audit, not a clean harness.
_as_dir="$(mktemp -d)"
printf '#!/bin/sh\nif [ "$1" = --help ]; then\n    printf "Commands:\\n  sync  Apply the file\\nOptions:\\n  -h, --help\\n"; fi\n' > "$_as_dir/shall"
chmod +x "$_as_dir/shall"
printf '#!/bin/sh\n"$SHALL" sync\n' > "$_as_dir/empty.sh"
printf '#!/bin/sh\nlx sync\n' > "$_as_dir/used.sh"
_as_run() { # source
    (
        TOTAL=0; BAD=0
        audit_subcommands "$_as_dir/shall" "$1"
        printf 'TOTAL=%s BAD=%s\n' "$TOTAL" "$BAD"
    ) 2>&1
}
TOTAL=$((TOTAL + 1))
_as_out="$(_as_run "$_as_dir/empty.sh")"
if printf '%s\n' "$_as_out" | grep -q "BAD.*no subcommand invocations found" \
   && printf '%s\n' "$_as_out" | grep -q "TOTAL=1 BAD=1"; then
    echo "  ok    subcommand audit: a harness the scan matched nothing in is a BAD, not a pass"
else
    echo "  BAD   subcommand audit: a scan that matched nothing passed"
    printf '%s\n' "$_as_out" | sed 's/^/        /'
    BAD=$((BAD + 1))
fi
TOTAL=$((TOTAL + 1))
_as_out="$(_as_run "$_as_dir/used.sh")"
if printf '%s\n' "$_as_out" | grep -q "ok.*invokes only subcommands that exist" \
   && printf '%s\n' "$_as_out" | grep -q "TOTAL=1 BAD=0"; then
    echo "  ok    subcommand audit: a harness that still invokes the wrapper passes"
else
    echo "  BAD   subcommand audit: a harness that invokes a real subcommand was not passed"
    printf '%s\n' "$_as_out" | sed 's/^/        /'
    BAD=$((BAD + 1))
fi
rm -rf "$_as_dir"

# E5's classifier, in both harnesses. The catch-all it replaced softened ANY install failure
# to "network/ecosystem variance" and skipped that backend's whole remaining lifecycle; in one
# observed run it fired four times and not once was it the network. The verdicts are what
# matter, so they are tested rather than the wording: a refusal is a pass, a timeout is a soft,
# and — the half that actually lost coverage — a transient must let the lifecycle CONTINUE.
echo "== an install failure is classified, not assumed to be the network"
for _src in $SOURCES; do
    TOTAL=$((TOTAL + 1))
    _body="$(lift classify_install "$_src")"
    if [ -z "$_body" ]; then
        echo "  BAD   $(basename "$_src") has no classify_install(): its install failures are unclassified"
        BAD=$((BAD + 1))
        continue
    fi
    # **The helpers `classify_install` calls, lifted with it.** `culprit_of` and `_ci_defect`
    # are separate functions, so lifting the classifier alone leaves them undefined in the
    # subshell below: every call to them fails, the counters never move, and the predicates
    # read "the harness is broken" for what is really "the gate did not bring the whole thing
    # with it". A harness that loses a helper the classifier needs is a harness whose verdicts
    # are the shell's defaults, so a missing helper is a BAD here too.
    _missing=""
    for _fn in culprit_of _ci_defect; do
        _helper="$(lift "$_fn" "$_src")"
        if [ -z "$_helper" ]; then
            echo "  BAD   $(basename "$_src") has no $_fn(): classify_install calls it"
            BAD=$((BAD + 1))
            _missing=1
            break
        fi
        _body="$_helper
$_body"
    done
    [ -n "$_missing" ] && continue
    (
        PASS=0; FAILC=0; SOFTC=0
        # The environment the lifted body runs in, not this script's own variables — both are
        # read by `run-in-container.sh`'s `classify_install` and its callers, and shellcheck
        # cannot see through the `eval` below to know that. Dropping them would make the lifted
        # code run against unset names, which is the failure this whole file exists to catch.
        #
        # One directive per line, and the assignments split off the line above for that reason:
        # a directive attaches to the next *command*, so on `A=1; B=2` it covers `A` and leaves
        # `B` reported — which is how the first attempt at this suppression did nothing.
        # shellcheck disable=SC2034
        FAILED_NAMES=""
        # shellcheck disable=SC2034
        TO_LONG="timeout 900"
        soft() { SOFTC=$((SOFTC + 1)); }
        # The verdict's WORDS are part of what this gate measures: a failure names the
        # declaration that actually failed, and the test below reads that name. The stub counts
        # the failure and keeps the sentence it was given.
        hard() { FAILC=$((FAILC + 1)); VERDICT="$1"; }
        VERDICT=""
        refused() { PASS=$((PASS + 1)); }
        eval "$_body"
        _log="$(mktemp)"; : > "$_log"

        _bad=0
        classify_install be spec 3 "$_log" >/dev/null 2>&1
        [ "$CLASS" = refused ] && [ "$PASS" -eq 1 ] || { echo "  BAD   exit 3 is not scored as a refusal (got '$CLASS')"; _bad=1; }
        classify_install be spec 124 "$_log" >/dev/null 2>&1
        [ "$CLASS" = timeout ] && [ "$SOFTC" -eq 1 ] || { echo "  BAD   exit 124 is not scored as a timeout (got '$CLASS')"; _bad=1; }
        # Neither may be counted as a hard failure: that is the "refusal reported as a defect"
        # half of E5, and it is as wrong as the variance catch-all was.
        [ "$FAILC" -eq 0 ] || { echo "  BAD   a refusal or a timeout was recorded as a hard failure"; _bad=1; }

        # R-3, both directions. The classifier reads `shall-failure-class:` instead of retrying
        # the install to guess at it, and the two branches fail in opposite ways: a permanent
        # failure retried is a minute wasted per backend, and a transient one scored a defect is
        # a red CI leg over a rate-limit window that has since moved.
        LEDGER="$(mktemp -d)"; : > "$LEDGER/be-life-unmeasured"
        lx() { echo "the retry must not be reached"; return 1; }
        lx() { echo "the retry must not be reached"; return 1; }
        lx_slow() { lx "$@"; }

        FAILC=0; SOFTC=0; PASS=0
        printf 'shall-failure-class: permanent\n' > "$_log"
        # To a file, not a `$( )`: command substitution runs in a subshell, so `CLASS` set
        # inside it never reaches this scope and the assertion below reads the PREVIOUS call's
        # answer. It did, and reported `timeout`.
        _out="$(mktemp)"
        classify_install be spec 1 "$_log" > "$_out" 2>&1
        [ "$CLASS" = defect ] || { echo "  BAD   a permanent failure is not a defect (got '$CLASS')"; _bad=1; }
        grep -q retrying "$_out" && { echo "  BAD   a permanent failure was retried anyway"; _bad=1; }
        rm -f "$_out"

        FAILC=0; SOFTC=0
        printf 'shall-failure-class: transient\n' > "$_log"
        classify_install be spec 1 "$_log" >/dev/null 2>&1
        [ "$CLASS" = exhausted ] || { echo "  BAD   a transient failure that did not clear is not exhausted (got '$CLASS')"; _bad=1; }
        [ "$FAILC" -eq 0 ] || { echo "  BAD   a transient failure that did not clear was scored a hard failure — this is the red macOS leg"; _bad=1; }
        # **Which log the rest of the lifecycle reads.** A retry that cleared wrote its own
        # output, and every assertion after this one asks an install log where the binary went -
        # so a transient retry left them reading the attempt that failed. Measured on the guix
        # nightly of 2026-08-21: the install worked and the PATH check reported that nothing said
        # where it went, because it was looking at the wrong page.
        FAILC=0; SOFTC=0
        printf 'shall-failure-class: transient
' > "$_log"
        # BOTH names: the container harness retries through `lx_slow`, the Windows one through
        # `lx`, and a stub for one of them tests one twin and lies about the other.
        lx() { return 0; }
        lx_slow() { return 0; }
        classify_install be spec 1 "$_log" >/dev/null 2>&1
        [ "$CLASS" = transient ] || { echo "  BAD   a retry that cleared is not transient (got '$CLASS')"; _bad=1; }
        case "$LIFELOG" in
            */life2.out|*/itw-retry.out) : ;;
            *) echo "  BAD   after a cleared retry the lifecycle still reads '$LIFELOG', which is the attempt that failed"; _bad=1 ;;
        esac
        lx_slow() { lx "$@"; }

        grep -qx be "$LEDGER/be-life-unmeasured" || { echo "  BAD   an unmeasurable lifecycle was not recorded, so the ratchet cannot excuse it by name"; _bad=1; }

        # And a failure with no class at all is a defect, not a free pass: its absence means the
        # binary under test predates the line, so the run is not measuring the tree it claims to.
        FAILC=0
        : > "$_log"
        classify_install be spec 1 "$_log" >/dev/null 2>&1
        [ "$CLASS" = defect ] && [ "$FAILC" -eq 1 ] || { echo "  BAD   a failure with no class line was not scored a defect (got '$CLASS')"; _bad=1; }

        # **The verdict names the declaration that actually failed.** Under the pre-`C7` shape the
        # install converged the whole configuration, so a DIFFERENT line — one whose package name
        # exists nowhere — is what failed the command, and Shall says so in its own output:
        #     while applying `slackpkg:clucene` (/tmp/…/adopted.txt:107).
        # The harness titled its FAIL after the subject it happened to be driving, so the slackware
        # nightly blamed `go` for `slackpkg:clucene` for a run (#113). The class of the verdict
        # does not change — it is still a defect — but the NAME in it must be the real one, and a
        # log with no such line must not grow one.
        FAILC=0; PASS=0; SOFTC=0
        printf 'shall-failure-class: permanent\nError: `slackpkg` failed (exit 20): No packages match the pattern for install.\n    while applying `slackpkg:clucene` (/tmp/shall-it-config/modules/adopted.txt:107).\n' > "$_log"
        VERDICT=""
        classify_install be spec 1 "$_log" >/dev/null 2>&1
        [ "$CLASS" = defect ] || { echo "  BAD   a failure with a culprit in it is not a defect (got '$CLASS')"; _bad=1; }
        case "$VERDICT" in
            *slackpkg:clucene*) : ;;
            *) echo "  BAD   the verdict does not name the declaration that failed: '$VERDICT'"; _bad=1 ;;
        esac
        FAILC=0; PASS=0; SOFTC=0
        printf 'shall-failure-class: permanent\nError: 404\n' > "$_log"
        VERDICT=""
        classify_install be spec 1 "$_log" >/dev/null 2>&1
        case "$VERDICT" in
            *"Shall names the failing declaration"*) echo "  BAD   a failure with no culprit in its log grew one anyway: '$VERDICT'"; _bad=1 ;;
            *) : ;;
        esac

        rm -rf "$LEDGER"
        rm -f "$_log"
        exit "$_bad"
    )
    if [ $? -eq 0 ]; then
        echo "  ok    $(basename "$_src") tells a refusal, a timeout, a defect and an unmeasurable apart"
    else
        BAD=$((BAD + 1))
    fi
done

# `install_delivered` — the gate #100 is about, driven in both directions.
#
# **`classify_install` cannot catch this, and the reason is the whole finding:** it only runs when
# the install *failed*, so an install that returned 0 having delivered nothing never reaches it.
# On 2026-10-02 `void` reported `PASS uv installed pyjokes for real` for four backends whose
# package was never on the machine, and every removal check below it passed *vacuously* —
# `nok "... is gone from list"` is satisfied by a grep that finds nothing.
# **Both harnesses have to have it, and that is checked here rather than asserted in a
# comment.** The Windows harness had no gate until 2026-10-26: it scored "PASS <be> installed
# <pkg> for real" on rc=0 alone, and the two checks under it were the only witnesses — both
# reported as failures, with no evidence of which one was broken. The sentence that excused
# it — "the Windows harness has no real-lifecycle section and no be-life ledger" — was true
# when it was written and stopped being true when the lifecycle and the ledger arrived; the
# sentence outlived the fact and the gate stayed in one harness. A harness without the gate is
# a FAIL here, not a skip.
for _src in $SOURCES; do
    TOTAL=$((TOTAL + 1))
    # shellcheck disable=SC2043
    _body="$(lift install_delivered "$_src")"
    if [ -z "$_body" ]; then
        echo "  BAD   $(basename "$_src") has no install_delivered — an install that returned 0 having delivered nothing is scored as a real lifecycle there"
        BAD=$((BAD + 1))
        continue
    fi
    (
        # shellcheck disable=SC2034
        PASS=0; FAILC=0; SOFTC=0
        soft() { SOFTC=$((SOFTC + 1)); }
        # The lifted scoring helpers credit the section they ran in, and the credit is
        # bookkeeping this test does not measure — so it is a no-op here rather than a call
        # into a section file this test has no reason to keep.
        _credit_section() { :; }
        # **`excerpt` is asked by the body when it reports a failure, and nothing stubbed it.**
        # `install_delivered` prints the listing it saw so a FAIL carries its evidence; the
        # section that owns `excerpt` is not sourced here, so the call became `command not found`
        # — three times, once per failing case, printed between the FAIL line and the evidence it
        # was reporting. The cases still scored correctly (the defect is a missing excerpt, not a
        # missing verdict), which is exactly why it went unnoticed: the run stayed green and the
        # output read as a failure the harness had produced.
        excerpt() { :; }
        # Both stubs are lifted too: the point is that `install_delivered` asks them, and a stub
        # here that the real body does not call would make this test pass for the wrong reason.
        _ok="$(lift grep_ok "$_src")"
        # `grep_ok` asks `answered` whether the code it got is an answer, so lifting the
        # predicate without its dependency leaves it calling a command that is not there — a
        # 127, read as "no answer", and the listing half of this gate fails for a reason that
        # has nothing to do with the gate. Measured: exactly this, two `BAD` lines, the first
        # time `grep_ok` grew a second predicate.
        _ans="$(lift answered "$_src")"
        _abr="$(lift assert_binary_reachable "$_src")"
        _lcs="$(lift list_cannot_show "$_src")"
        # **The body under test is eval'd here, not just its stubs.** The first version of this
        # lifted the three helpers and forgot the gate, so every case reported
        # `install_delivered: command not found` and the run failed for the wrong reason — which
        # is the same discarded-evidence shape as the control in #106.
        eval "$_body"; eval "$_ok"; eval "$_ans"; eval "$_abr"; eval "$_lcs"

        _bad=0
        # Read by the `eval`'d body, which shellcheck cannot see across the boundary. These are
        # the inputs the gate under test reads; shellcheck reports the ones it cannot trace.
        # shellcheck disable=SC2034
        cbin="the-binary"
        # shellcheck disable=SC2034
        ctok="the-pkg"
        # shellcheck disable=SC2034
        LIFELOG=/dev/null
        # shellcheck disable=SC2034
        _prepath=""

        # (1) The listing shows it — delivered. **And the PATH check is still asked**, which is
        # the regression the section floor caught first: an earlier version returned 0 as soon as
        # the listing matched, so `assert_binary_reachable` never ran and every backend lost its
        # "is on PATH" line (alpine 34 -> 29). The count of PASS lines is the assertion, because
        # "delivered" and "still asked the second witness" are different facts.
        lx() { echo "the-pkg 1.0"; return 0; }
        path_of() { case "$1" in the-binary) echo /usr/bin/the-binary ;; *) echo "" ;; esac; }
        PASS=0; FAILC=0
        install_delivered be || { echo "  BAD   a package its own listing reports was judged undelivered"; _bad=1; }
        [ "$PASS" -eq 2 ] || {
            echo "  BAD   the listing matched and the PATH check was never asked ($PASS credit(s), wanted 2) — the gate returns early and silently drops a check"
            _bad=1
        }

        # (2) The listing does NOT show it, but the binary is on PATH — still delivered, and the
        # PATH check is what caught it. Both signals are evidence.
        path_of() { case "$1" in the-binary) echo /usr/bin/the-binary ;; *) echo "" ;; esac; }
        lx() { echo "some other package"; return 0; }
        install_delivered be || { echo "  BAD   a package on PATH was judged undelivered because its listing was empty"; _bad=1; }

        # (3) Neither — and this is the case that has been passing vacuously.
        path_of() { echo ""; }
        lx() { echo "some other package"; return 0; }
        if install_delivered be; then
            echo "  BAD   an install that delivered nothing was reported as delivered, so the removal half scores a package that was never here"
            _bad=1
        fi

        # (4) A manager whose listing cannot show the package is judged by its BINARY — the
        # listing is the wrong witness for it, so it is not asked at all. This is the control
        # for (3): the same empty listing, opposite answers, and the difference is whether the
        # lister can speak for this backend at all.
        #
        # **It used to be judged DELIVERED without asking anything**, because the code returned
        # before the binary witness, while the comment above it said "only the PATH check
        # decides". A cabal install that put nothing on the machine was therefore scored as a
        # full lifecycle — the same bug this gate exists for, wearing the listing's name. The
        # binary is asked now, and it is the witness that decides.
        list_cannot_show() { echo "this lister reports the library DB, not executables"; }
        path_of() { case "$1" in the-binary) echo /usr/bin/the-binary ;; *) echo "" ;; esac; }
        install_delivered cabal || {
            echo "  BAD   a backend whose lister cannot speak for it was judged undelivered even though its binary was on PATH"
            _bad=1
        }
        # (5) And with neither — a lister that cannot speak for it AND no binary anywhere — it
        # is undelivered, because nothing arrived and there is no witness that says otherwise.
        path_of() { echo ""; }
        if install_delivered cabal; then
            echo "  BAD   a backend with no witness at all was judged delivered, so an install that put nothing on the machine is scored as a lifecycle"
            _bad=1
        fi

        exit "$_bad"
    )
    if [ $? -eq 0 ]; then
        echo "  ok    $(basename "$_src") asks whether an install DELIVERED, not whether it returned 0"
    else
        BAD=$((BAD + 1))
    fi
done

# `grep_ok` — the mirror of the gate above, and the hole #157 is about.
#
# `install_delivered` asks "did anything arrive"; `grep_ok` is the predicate that asks "did
# Shall *say* this", and it was a pipeline, so `$?` was `grep`'s and the command's was thrown
# away. A command that printed its first line and then died scored a PASS — measured: `lx
# --dry-run upgrade` printing its preview and exiting 1. **A crash prints whatever it printed
# first**, which is why output alone cannot tell the product from a crash any more than it can
# tell the product from a stub.
#
# The answer set is asserted here as code, not as a comment: 0 (converged) and 2 (differences)
# pass; 1 (failed), 3 (refused on purpose) and 124 (never ran) do not.
for _src in $SOURCES; do
    TOTAL=$((TOTAL + 1))
    (
        PASS=0; FAILC=0; SOFTC=0
        _credit_section() { :; }
        excerpt() { :; }
        _ans="$(lift answered "$_src")"
        _gk="$(lift grep_ok "$_src")"
        if [ -z "$_ans" ] || [ -z "$_gk" ]; then
            echo "  BAD   $(basename "$_src") has no answered()/grep_ok() to test"
            exit 1
        fi
        eval "$_ans"
        eval "$_gk"
        _bad=0
        # A stub that prints the sentence the check looks for and exits with the code under
        # test — the shape of a command that said something and then died half-way.
        _says() { printf '%s\n' "the sentence the check looks for"; return "$1"; }
        _silent() { return 0; }
        case_in() { # rc  want(pass|fail)  what
            _cr="$1"; _want="$2"; _what="$3"
            _p=$PASS; _f=$FAILC
            grep_ok "$_what" "the sentence" _says "$_cr" >/dev/null 2>&1
            if [ "$PASS" -gt "$_p" ]; then _got=pass; else _got=fail; fi
            if [ "$_got" != "$_want" ]; then
                echo "  BAD   grep_ok: $_what -> $_got (wanted $_want)"
                _bad=1
            fi
        }
        case_in 0   pass "the line, exit 0"
        case_in 2   pass "the line, exit 2: it found differences"
        # (7) The command READS the file the other predicates capture into. Capturing into the
        # same name truncates it before `cat` opens it, and the check fails over output the
        # product printed — measured on `void` at `repo list says which backends cannot
        # enumerate`, which is the one site that does this.
        case "$(basename "$_src")" in
            integration-windows.sh) _capt=/tmp/itw.out ;;
            *)                     _capt=/tmp/it.out  ;;
        esac
        printf '%s\n' "the sentence the check looks for" > "$_capt"
        _p=$PASS
        grep_ok "reads the file it would capture into" "the sentence" cat "$_capt" >/dev/null 2>&1
        if [ "$PASS" -le "$_p" ]; then
            echo "  BAD   grep_ok clobbers a capture file its own command reads"
            _bad=1
        fi
        case_in 1   fail "THE LINE, THEN EXIT 1 (a crash is not an answer)"
        case_in 3   fail "the line, then a refusal (exit 3 is a refusal, not this check's answer)"
        case_in 124 fail "the line, then a timeout"
        # And the other half: an answer with no line is still a failure.
        _p=$PASS; _f=$FAILC
        grep_ok "silent" "the sentence" _silent >/dev/null 2>&1
        if [ "$FAILC" -le "$_f" ]; then
            echo "  BAD   grep_ok: exit 0 without the line -> pass"
            _bad=1
        fi
        for _c in 0 2; do
            answered "$_c" || { echo "  BAD   answered $_c is false"; _bad=1; }
        done
        for _c in 1 3 124 126 127; do
            ! answered "$_c" || { echo "  BAD   answered $_c is true"; _bad=1; }
        done
        exit "$_bad"
    )
    if [ $? -eq 0 ]; then
        echo "  ok    $(basename "$_src") scores output AND the answer, so a crash cannot pass a grep"
    else
        BAD=$((BAD + 1))
    fi
done

# The health gate — one verdict, and the count follows it.
#
# **The native sweep's gate had no teeth, and left behind a FAIL it had excused.** It asked
# `grep -v "\[$BACKEND\]"` to find the sick rows that were NOT about the backend under test,
# and a health row reads `[FAIL] composer` — so the exclusion matched nothing, every sick
# manager matched, and a sick backend under test was excused by a sick manager that was not.
# And the soft branch never took back the FAIL `ok` had already counted, so the sweep went
# red on a check it had just excused: measured on the 2026-10-26 nightly, where composer and
# winget were named as the sick managers and the sweep still failed on them.
for _src in $SOURCES; do
    # shellcheck disable=SC2043
    _body="$(lift health_gate "$_src")"
    [ -n "$_body" ] || continue          # this harness has no health gate
    TOTAL=$((TOTAL + 1))
    (
        PASS=0; FAILC=0; SOFTC=0
        soft() { SOFTC=$((SOFTC + 1)); }
        _credit_section() { :; }
        FAILED_NAMES=""
        excerpt() { :; }
        # Read by the `eval`'d body, which shellcheck cannot see across the boundary.
        # shellcheck disable=SC2034
        BACKEND=scoop
        eval "$_body"

        _bad=0
        # (1) Healthy: one pass, and nothing else counted.
        lx() { return 0; }
        health_gate >/dev/null
        [ "$PASS" -eq 1 ] && [ "$FAILC" -eq 0 ] || {
            echo "  BAD   a healthy machine was not scored as exactly one pass (pass=$PASS fail=$FAILC)"
            _bad=1
        }

        # (2) Sick in a manager this sweep does not test: a soft, and NOT a failure. The count
        # follows the verdict — the old gate counted the FAIL first and never took it back.
        lx() { echo "  [FAIL] composer — says it is ready but cannot list"; return 2; }
        PASS=0; FAILC=0; SOFTC=0
        health_gate >/dev/null
        [ "$SOFTC" -eq 1 ] && [ "$FAILC" -eq 0 ] || {
            echo "  BAD   a sick manager this sweep does not test left a FAIL counted (soft=$SOFTC fail=$FAILC)"
            _bad=1
        }

        # (3) Sick in the backend under test: a failure, whatever else is sick with it.
        lx() {
            echo "  [FAIL] composer — says it is ready but cannot list"
            echo "  [FAIL] scoop — says it is ready but cannot list"
            return 2
        }
        PASS=0; FAILC=0; SOFTC=0
        health_gate >/dev/null
        [ "$FAILC" -eq 1 ] || {
            echo "  BAD   the backend under test being sick was excused because another manager was sick too (fail=$FAILC)"
            _bad=1
        }

        exit "$_bad"
    )
    if [ $? -eq 0 ]; then
        echo "  ok    $(basename "$_src") keeps the health verdict and the failure count the same fact"
    else
        BAD=$((BAD + 1))
    fi
done

# The container harness's health evidence: the sick rows, by name.
#
# **The failure excerpt is the tail, and the sick rows are printed above the system section.**
# So a health check that failed on a backend showed the system checks and hid the backend that
# was sick — the evidence named the wrong thing. "Some checks are CRITICAL" is not a diagnosis.
for _src in $SOURCES; do
    # shellcheck disable=SC2043
    _body="$(lift health_check "$_src")"
    [ -n "$_body" ] || continue          # this harness prints its own sick rows
    TOTAL=$((TOTAL + 1))
    (
        PASS=0; FAILC=0; SOFTC=0
        soft() { SOFTC=$((SOFTC + 1)); }
        _credit_section() { :; }
        FAILED_NAMES=""
        eval "$_body"
        _ok="$(lift ok "$_src")"
        eval "$_ok"

        _bad=0
        lx() { echo "  [FAIL] apt — says it is ready but cannot list"; return 2; }
        _out="$(health_check 2>&1)"
        case "$_out" in
            *"[FAIL] apt"*) : ;;
            *) echo "  BAD   the health evidence did not name the sick backend, so the failure showed the system checks instead"; _bad=1 ;;
        esac
        exit "$_bad"
    )
    if [ $? -eq 0 ]; then
        echo "  ok    $(basename "$_src") names the sick backend when the health check fails"
    else
        BAD=$((BAD + 1))
    fi
done

# A harness that has NEITHER gate was skipped by both loops above, so deleting the one it had
# left its predicate untested with no BAD and a smaller denominator. Every harness must carry
# a health gate under one of the two names.
_health_gates_present() { # source...
    for _hg_src in "$@"; do
        TOTAL=$((TOTAL + 1))
        if [ -z "$(lift health_gate "$_hg_src")" ] && [ -z "$(lift health_check "$_hg_src")" ]; then
            echo "  BAD   $(basename "$_hg_src") has no health gate (neither health_gate nor health_check)"
            BAD=$((BAD + 1))
        fi
    done
}
_health_gates_present $SOURCES

TOTAL=$((TOTAL + 1))
_hg_dir="$(mktemp -d)"
printf 'health_gate() {\n    :\n}\n' > "$_hg_dir/gated.sh"
printf 'other() {\n    :\n}\n' > "$_hg_dir/ungated.sh"
_hg_out="$(
    TOTAL=0; BAD=0
    _health_gates_present "$_hg_dir/gated.sh"
    printf 'gated TOTAL=%s BAD=%s\n' "$TOTAL" "$BAD"
    _health_gates_present "$_hg_dir/ungated.sh"
    printf 'ungated TOTAL=%s BAD=%s\n' "$TOTAL" "$BAD"
) 2>&1"
if printf '%s\n' "$_hg_out" | grep -q "gated TOTAL=1 BAD=0" \
   && printf '%s\n' "$_hg_out" | grep -q "BAD.*ungated.sh has no health gate" \
   && printf '%s\n' "$_hg_out" | grep -q "ungated TOTAL=2 BAD=1"; then
    echo "  ok    a harness without either health gate is a BAD, not a silent skip"
else
    echo "  BAD   a harness without either health gate was skipped instead of failed"
    printf '%s\n' "$_hg_out" | sed 's/^/        /'
    BAD=$((BAD + 1))
fi
rm -rf "$_hg_dir"

# The drift register, in both harnesses. `classify_install` above degrades an ecosystem failure
# to `exhausted`, which the real-lifecycle ratchet then counts as coverage merely unmeasured —
# right for a rate-limit window, wrong for Hackage rotating its TUF root past what the image's
# cabal trusts, which no later run clears on its own. An excuse nobody can see is `|| true` with
# better manners, so the excuse needs a dated line and every run says how old it is.
#
# Both halves are arithmetic on dates, which is exactly the shape that is wrong on a leap year
# and right on every day somebody tests it by hand.
echo "== an ecosystem excuse is dated, and says how long it has stood"
for _src in $SOURCES; do
    TOTAL=$((TOTAL + 1))
    _de="$(lift days_since_epoch "$_src")"
    _dv="$(lift drift_verdict "$_src")"
    if [ -z "$_de" ] || [ -z "$_dv" ]; then
        echo "  BAD   $(basename "$_src") has no drift register: an ecosystem failure is excused forever"
        BAD=$((BAD + 1))
        continue
    fi
    (
        # Read by the lifted `drift_verdict` and by nothing shellcheck can see through
        # the `eval` below — the same suppression, and the same reason, as `TO_LONG` above.
        # shellcheck disable=SC2034
        DRIFT_WINDOW_DAYS=14
        eval "$_de"
        eval "$_dv"
        _bad=0

        # Civil-to-days, against dates computed elsewhere. The leap cases are the point: the
        # formula shifts March to the start of the year precisely so 29 February needs no
        # special case, and a wrong shift is invisible on any date in the second half of a year.
        for _pair in 1970-01-01:0 2000-02-29:11016 2024-12-31:20088 2026-02-28:20512                      2026-03-01:20513 2026-08-21:20686; do
            _want="${_pair#*:}"
            _got="$(days_since_epoch "${_pair%%:*}")"
            [ "$_got" = "$_want" ] || { echo "  BAD   ${_pair%%:*} is $_got days, not $_want"; _bad=1; }
        done
        # A date nobody can parse must not become day zero, which is 1970 and therefore an
        # excuse fifty-six years past its expiry.
        for _junk in "" "2026-8-21" "yesterday" "20260821" "2026-13-01"; do
            days_since_epoch "$_junk" >/dev/null 2>&1 &&
                { echo "  BAD   '$_junk' was accepted as a date"; _bad=1; }
        done

        _reg="$(mktemp)"
        {
            printf 'container-linux-tools-ci 25\n'
            printf 'drift container-linux-tools-ci cabal 2026-08-21\n'
        } > "$_reg"
        _today=20686   # 2026-08-21, the day the line was written

        _v="$(drift_verdict container-linux-tools-ci cabal "$_reg" "$_today")"
        [ "${_v%% *}" = ok ] || { echo "  BAD   a register line dated today does not excuse (got '$1')"; _bad=1; }
        _v="$(drift_verdict container-linux-tools-ci cabal "$_reg" $((_today + 5000)))"
        [ "${_v%% *}" = ok ] || { echo "  BAD   an old excuse stopped excusing (got '$_v')"; _bad=1; }
        [ "${_v#* }" = 5000 ] || { echo "  BAD   the run does not report how long the excuse has stood (got '$_v')"; _bad=1; }

        # **The expiry was removed on 2026-08-21, by owner ruling, and this is where it would
        # come back.** Fourteen days was right for a repository somebody reads daily and wrong
        # for one that is not: an expiry turns one upstream rotation into a board that goes red
        # and stays red, and a board that stays red is one nobody reads. The age is reported on
        # every run instead - nobody has to act, nobody can say they were not told.
        # The three ways to have no excuse, which must never be the same as having one: another
        # backend, another host class, and a register that is not there at all. The host-class
        # case is the one that matters — a drift line for the tools image must not excuse the
        # same backend on ubuntu, where the lifecycle really did stop running.
        _v="$(drift_verdict container-linux-tools-ci stack "$_reg" "$_today")"
        [ "${_v%% *}" = unrecorded ] || { echo "  BAD   an unlisted backend was excused (got '$1')"; _bad=1; }
        _v="$(drift_verdict container-linux-ubuntu-ci cabal "$_reg" "$_today")"
        [ "${_v%% *}" = unrecorded ] || { echo "  BAD   one host class excused another's backend (got '$1')"; _bad=1; }
        _v="$(drift_verdict container-linux-tools-ci cabal /no/such/register "$_today")"
        [ "${_v%% *}" = unrecorded ] || { echo "  BAD   a missing register excused something (got '$1')"; _bad=1; }
        # A line dated tomorrow is a typo, and must buy nothing.
        _v="$(drift_verdict container-linux-tools-ci cabal "$_reg" $((_today - 1)))"
        [ "${_v%% *}" = unrecorded ] || { echo "  BAD   a future-dated line was honoured (got '$1')"; _bad=1; }
        # And a `drift` line whose date is rubbish must report, not excuse.
        printf 'drift container-linux-tools-ci opam soon
' >> "$_reg"
        _v="$(drift_verdict container-linux-tools-ci opam "$_reg" "$_today")"
        [ "${_v%% *}" = unrecorded ] || { echo "  BAD   an unparseable date was honoured (got '$1')"; _bad=1; }

        rm -f "$_reg"
        exit "$_bad"
    )
    if [ $? -eq 0 ]; then
        echo "  ok    $(basename "$_src") dates an ecosystem excuse and reports its age"
    else
        BAD=$((BAD + 1))
    fi
done

# ---------------------------------------------------------------------------
# The section floor: did every section run, against `scripts/section-floor.txt`.
#
# **This is the only gate in the file whose failure is invisible in the run it judges.** Every
# other predicate here has a check that must be capable of failing; this one is the claim that
# they all did, and its own subject — a section that stops running — produces no failing check
# to find. Measured: `crash/groupkill` lost 10 of its 10 checks on one image, printed one
# `soft`, and the run ended `pass=391 fail=1 soft=5` — green, and eight checks short of the 405
# the previous `main` ran on the same image with the same backend. So both halves below are the
# whole point and both are driven: a shortfall with nothing to say for itself must FAIL, and a
# shortfall the harness ANNOUNCED must not — because a gate that punishes the instrument for
# declining to measure is a gate that gets switched off, and this one would be switched off on
# eleven images at once the first time a `SIGKILL` landed outside a transaction window.
#
# The functions are lifted from the harness, so this tests the bytes CI runs. The control is
# the first case and it matters more than the rest: a floor that cannot tell a section at its
# number from a section that was never compared reports the second as the first, and "every
# section is above its floor" is exactly what a gate holding no record at all would say.
echo "== a section below its floor is a failure, and a section that SAID why is not"
for _src in $SOURCES; do
    if ! grep -q 'print_section_tally' "$_src"; then
        # The Windows and macOS harnesses have no section tally, so there is nothing for a
        # floor to compare and nothing worth mounting one for. That is a stated gap and not a
        # second implementation of this gate — the shape that WOULD be a defect is a harness
        # that mounts the file and prints no tally, and
        # `tests/the_review_apparatus_is_rust_tests.rs` watches that one.
        TOTAL=$((TOTAL + 1))
        if grep -q 'check_section_floors' "$_src"; then
            echo "  BAD   $(basename "$_src") has a section floor and no tally: it compares every section against zero"
            BAD=$((BAD + 1))
        else
            echo "  ok    $(basename "$_src"): no section tally, so no section floor — the gap is Q12 rule 6's other half, still open"
        fi
        continue
    fi
    _body=""
    for _fn in section_count section_floor_record section_soft_says section_floor_suggestion \
               _credit_section _credit_covered _record_soft check_section_floors \
               report_section_floors; do
        _b="$(lift "$_fn" "$_src")"
        if [ -z "$_b" ]; then _body=""; break; fi
        _body="$_body
$_b"
    done
    if [ -z "$_body" ]; then
        TOTAL=$((TOTAL + 1))
        echo "  BAD   $(basename "$_src") has no section floor: nothing compares what its sections ran"
        BAD=$((BAD + 1))
        continue
    fi
    (
        PASS=0; FAILC=0; SOFTC=0; FAILED_NAMES=""
        # shellcheck disable=SC2034
        SMOKE=""
        soft() { SOFTC=$((SOFTC + 1)); _record_soft "$1"; }
        eval "$_body"

        _sf_dir="$(mktemp -d)"
        SECTIONS="$_sf_dir/sections"; SECTION_CHECKS="$_sf_dir/checks"
        SECTION_SOFTS="$_sf_dir/softs"; SECTION_COVERED="$_sf_dir/covered"
        FLOOR="$_sf_dir/section-floor.txt"
        : > "$SECTIONS"; : > "$SECTION_CHECKS"; : > "$SECTION_SOFTS"; : > "$SECTION_COVERED"
        # Two sections, because a gate that only ever sees one cannot be shown to be reading
        # the right one. `Bootstrap` is at its floor, `SIGKILL` is the section the finding was
        # in, and the record gives the second a `soft`-bound — the shape a real entry has.
        printf '0\tBootstrap\n1\tSIGKILL mid-transaction, then heal\n' > "$SECTIONS"
        printf '%s\n' \
            "# a comment, which the parser must skip" \
            "container-linux-ubuntu-local  Bootstrap  4" \
            "container-linux-ubuntu-local  SIGKILL mid-transaction, then heal  41  soft  22  2026-09-30  the kill opened no new entry in the write-ahead log" \
            > "$FLOOR"
        # `idx` is the section a check is credited to, which is the only thing the tally's two
        # files hold; `credit N` writes N of them against the current one.
        credit() { _i=0; while [ "$_i" -lt "$1" ]; do printf '%s\n' "$idx" >> "$SECTION_CHECKS"; _i=$((_i + 1)); done; }
        # `cover N` is what the harness's `_credit_covered` writes for a section whose scope is
        # the complement of an earlier one: N checks it owed and that section already made.
        cover() { _i=0; while [ "$_i" -lt "$1" ]; do printf '%s\n' "$idx" >> "$SECTION_COVERED"; _i=$((_i + 1)); done; }
        reset() { PASS=0; FAILC=0; SOFTC=0; FAILED_NAMES=""; : > "$SECTION_COVERED"; }
        judge() {
            check_section_floors container-linux-ubuntu-local "$1" > "$_sf_dir/out" 2>&1
            report_section_floors >> "$_sf_dir/out" 2>&1
        }
        _bad=0

        # The control, and the run every other case here is a deviation of.
        reset; : > "$SECTION_CHECKS"; : > "$SECTION_SOFTS"
        idx=0; credit 4; idx=1; credit 41
        judge "$FLOOR"
        [ "$FAILC" -eq 0 ] || { echo "  BAD   two sections at their floors failed the run"; _bad=1; }
        grep -q "2 section(s) at or above the floor" "$_sf_dir/out" \
            || { echo "  BAD   the pass did not say how many sections it compared — which is what a gate that compared nothing would also print"; _bad=1; }
        [ "$_bad" = 0 ] && echo "  ok    $(basename "$_src"): sections at their floors pass, and the pass says it compared two"

        # The defect this exists for, in the exact shape of the measured one: the section is
        # short, nothing printed, and the run must end in a FAILURE rather than a quiet number.
        reset; : > "$SECTION_CHECKS"; : > "$SECTION_SOFTS"
        idx=0; credit 4; idx=1; credit 4
        judge "$FLOOR"
        [ "$FAILC" -eq 1 ] || { echo "  BAD   a section that credited 4 of 41 checks did not fail the run"; _bad=1; }
        grep -qF "[SIGKILL mid-transaction, then heal](4, floor 41)" "$_sf_dir/out" \
            || { echo "  BAD   the failure did not name the section, the count and the floor:"; sed -n 's/^/          /p' "$_sf_dir/out"; _bad=1; }
        [ "$_bad" = 0 ] && echo "  ok    $(basename "$_src"): a section that stopped running in silence fails, and is named"

        # The mirror, and the reason a `soft`-bound line exists at all: the same shortfall, with
        # the harness announcing it. Matched with `grep -F` against what this run actually
        # printed, so an excuse is worth exactly as much as the sentence in it — and it is
        # reported, because an excuse honoured silently is how a floor becomes a comment.
        reset; : > "$SECTION_CHECKS"; : > "$SECTION_SOFTS"
        idx=0; credit 4; idx=1; credit 22
        _record_soft "crash/groupkill: the kill opened no new entry in the write-ahead log (0 before, 0 after), so this iteration measured no recovery"
        judge "$FLOOR"
        [ "$FAILC" -eq 0 ] || { echo "  BAD   a shortfall the harness announced was scored as a failure"; _bad=1; }
        grep -q "excused by a recorded" "$_sf_dir/out" \
            || { echo "  BAD   the excuse was honoured silently"; _bad=1; }
        [ "$_bad" = 0 ] && echo "  ok    $(basename "$_src"): a shortfall with the soft that explains it is excused, loudly"

        # **And the count still binds.** The same soft, the same section, and a run that lost
        # more than the excuse covers: the excusal says 22, this measured 4, and the reason is
        # not a reason for the other eighteen checks. A bound that did not bind would excuse
        # the measured collapse as thoroughly as the one it was written for.
        reset; : > "$SECTION_CHECKS"; : > "$SECTION_SOFTS"
        idx=0; credit 4; idx=1; credit 4
        _record_soft "crash/groupkill: the kill opened no new entry in the write-ahead log (0 before, 0 after), so this iteration measured no recovery"
        judge "$FLOOR"
        [ "$FAILC" -eq 1 ] || { echo "  BAD   an excusal covered a count below the one it was written for"; _bad=1; }
        [ "$_bad" = 0 ] && echo "  ok    $(basename "$_src"): the excuse's count binds — 4 is not the 22 it was written for"

        # **And the text binds.** A record that excuses a shortfall only while the run prints
        # THAT soft cannot be used to absorb a different one, which is the whole reason the
        # line carries words and not just a number.
        reset; : > "$SECTION_CHECKS"; : > "$SECTION_SOFTS"
        idx=0; credit 4; idx=1; credit 22
        _record_soft "crash/groupkill: something else went wrong entirely"
        judge "$FLOOR"
        [ "$FAILC" -eq 1 ] || { echo "  BAD   a soft this run did not print was accepted as the excuse"; _bad=1; }
        [ "$_bad" = 0 ] && echo "  ok    $(basename "$_src"): an excuse is honoured only by the soft it names"

        # A `soft` in a DIFFERENT section does not excuse this one. Attribution is the whole
        # mechanism: an excuse matching any soft anywhere in the run would be honoured by the
        # run's least informative line.
        reset; : > "$SECTION_CHECKS"; : > "$SECTION_SOFTS"
        idx=0; credit 4; credit 22
        _record_soft "crash/groupkill: the kill opened no new entry in the write-ahead log (0 before, 0 after), so this iteration measured no recovery"
        judge "$FLOOR"
        [ "$FAILC" -eq 1 ] || { echo "  BAD   a soft attributed to another section excused this one"; _bad=1; }
        [ "$_bad" = 0 ] && echo "  ok    $(basename "$_src"): a soft excuses only the section that printed it"

        # **And the section index is a whole field, not a prefix.** A soft recorded against
        # index 10 must not be read as section 1's excuse: `1*` matches `10<TAB>...` when the
        # separator is left out of the pattern, and section 1's shortfall would be excused by
        # a different section's line.
        _bad_idx=0
        printf '0\tBootstrap\n1\tSIGKILL mid-transaction, then heal\n10\tAnother section\n' > "$SECTIONS"
        printf '10\tthe kill opened no new entry in the write-ahead log\n' > "$SECTION_SOFTS"
        if section_soft_says "SIGKILL mid-transaction, then heal" "the kill opened no new entry in the write-ahead log"; then
            echo "  BAD   a soft recorded against index 10 excused section 1"; _bad_idx=1; _bad=1
        fi
        # The control: the same phrase recorded against the exact index still matches.
        printf '1\tthe kill opened no new entry in the write-ahead log\n' > "$SECTION_SOFTS"
        if ! section_soft_says "SIGKILL mid-transaction, then heal" "the kill opened no new entry in the write-ahead log"; then
            echo "  BAD   a soft recorded against section 1 was not read as its own excuse"; _bad_idx=1; _bad=1
        fi
        printf '0\tBootstrap\n1\tSIGKILL mid-transaction, then heal\n' > "$SECTIONS"
        [ "$_bad_idx" = 0 ] && echo "  ok    $(basename "$_src"): the section index is matched whole, so 1 cannot read 10's soft"

        # A run that beat its record, which is the other half of a ratchet: it passes AND it
        # prints the edit, because a floor that can only fall is a ceiling nobody set.
        reset; : > "$SECTION_CHECKS"; : > "$SECTION_SOFTS"
        idx=0; credit 9; idx=1; credit 41
        judge "$FLOOR"
        [ "$FAILC" -eq 0 ] || { echo "  BAD   a section above its floor failed"; _bad=1; }
        grep -q 'ratchet up:.*container-linux-ubuntu-local  Bootstrap  9' "$_sf_dir/out" \
            || { echo "  BAD   a section above its floor did not print the line to add:"; sed -n 's/^/          /p' "$_sf_dir/out"; _bad=1; }
        [ "$_bad" = 0 ] && echo "  ok    $(basename "$_src"): beating the record passes and prints the edit"

        # **A check this section owed and an earlier section made is not a check it lost.**
        # `Plan-smoke`'s scope is every backend the sections above could not drive for real, so
        # promoting one into a real lifecycle takes a check out of this section's count and
        # gives it to the section above: measured on `slackware`, run 42012538348, where the
        # audit printed coverage UP (8 real lifecycle, 48 plan-smoked of 56) while this
        # section's own number fell 52 -> 51 and reddened the board. The floor is compared
        # against credited + covered, so a promotion is flat: 22 credited + 19 covered is the
        # 41 this section owes, and the run passes without a lowered number.
        reset; : > "$SECTION_CHECKS"; : > "$SECTION_SOFTS"
        idx=0; credit 4; idx=1; credit 22; cover 19
        judge "$FLOOR"
        [ "$FAILC" -eq 0 ] || { echo "  BAD   a check an earlier section made was scored as this section stopping"; _bad=1; }
        [ "$_bad" = 0 ] && echo "  ok    $(basename "$_src"): a promoted backend's check counts for this section and is not a shortfall"

        # **And covered cannot manufacture a collapse into a pass.** The union has to leave a
        # real hole below the floor, or the rule would excuse exactly the silence it exists to
        # find: 4 credited + 2 covered is 6, not the 41 in the record.
        reset; : > "$SECTION_CHECKS"; : > "$SECTION_SOFTS"
        idx=0; credit 4; idx=1; credit 4; cover 2
        judge "$FLOOR"
        [ "$FAILC" -eq 1 ] || { echo "  BAD   covered checks absorbed a collapse past the floor"; _bad=1; }
        grep -qF "[SIGKILL mid-transaction, then heal](6, floor 41)" "$_sf_dir/out" \
            || { echo "  BAD   the union's shortfall did not print the two halves added:"; sed -n 's/^/          /p' "$_sf_dir/out"; _bad=1; }
        [ "$_bad" = 0 ] && echo "  ok    $(basename "$_src"): covered is added, never subtracted from the hole"

        # The producer the two cases above assume exists: `_credit_covered N` opens N lines
        # against the section that is currently open, which is the same key the tally and the
        # floor read — and it must land on THAT section, not on the first one or on none.
        reset; : > "$SECTION_CHECKS"; : > "$SECTION_SOFTS"
        idx=0; credit 4; idx=1; credit 3; _credit_covered 5
        [ "$(section_count 1)" = "3 5" ] || { echo "  BAD   _credit_covered did not land on the open section: $(section_count 1)"; _bad=1; }
        [ "$(section_count 0)" = "4 0" ] || { echo "  BAD   _credit_covered leaked onto a section that was already closed"; _bad=1; }
        [ "$_bad" = 0 ] && echo "  ok    $(basename "$_src"): covered checks are written against the section that owed them"

        # **The gate that is not in force must say so, loudly.** A file that is not mounted —
        # the state N-5 describes for the ratchet that shares this shape, on five legs at once,
        # with every one of them green — lands in the branch that compared nothing, and
        # "nothing is short" is what that branch must never report.
        reset
        judge "$_sf_dir/no-such-file"
        [ "$FAILC" -eq 1 ] || { echo "  BAD   a missing floor file passed the gate"; _bad=1; }
        grep -q "no record for container-linux-ubuntu-local" "$_sf_dir/out" \
            || { echo "  BAD   the missing file was not named as a missing record"; _bad=1; }
        [ "$_bad" = 0 ] && echo "  ok    $(basename "$_src"): a class with no record at all is a failure, not a pass"

        # **The line the gate prints for a shortfall has to name the section it is about.**
        # The suggestion used to be built by splitting `Name(31, floor 41)` on `[(),]`, which
        # reads `SIGKILL mid-transaction` — a name the harness does not declare — and
        # `Real lifecycle, every other manager on this image` lost more still. Nothing could see
        # it until a run printed the block for a name containing a comma, which tools did on
        # 2026-11-06. A printed edit that is nearly right is worse than no edit, because it is
        # the one thing here meant to be pasted.
        for _pfx in "SIGKILL mid-transaction, then heal" \
                    "Real lifecycle, every other manager on this image" \
                    "Bootstrap"; do
            reset; : > "$SECTION_CHECKS"; : > "$SECTION_SOFTS"
            printf '0\t%s\n' "$_pfx" > "$SECTIONS"
            # A floor file that knows this section, so the run takes the shortfall branch rather
            # than the "no record at all" one — which has its own format and its own case below.
            printf 'container-linux-ubuntu-local  %s  9\n' "$_pfx" > "$FLOOR"
            idx=0; credit 1
            judge "$FLOOR"
            # The name and the shape, not the number: what this case is about is that the
            # section survives the split, and the floor is the file's to supply.
            grep -qF "            container-linux-ubuntu-local  $_pfx  9  soft  " "$_sf_dir/out" \
                || { echo "  BAD   the suggested line for '$_pfx' does not keep the section's name:"; sed -n 's/^/          /p' "$_sf_dir/out"; _bad=1; }
        done
        [ "$_bad" = 0 ] && echo "  ok    $(basename "$_src"): the line a shortfall prints names the section, commas and all"

        # The loop above rewrote the floor fixture, and every case after this one reads the file
        # the block was set up with — two sections, one with a `soft`-bound.
        : > "$SECTIONS"
        printf '0\tBootstrap\n1\tSIGKILL mid-transaction, then heal\n' > "$SECTIONS"
        printf '%s\n' \
            "# a comment, which the parser must skip" \
            "container-linux-ubuntu-local  Bootstrap  4" \
            "container-linux-ubuntu-local  SIGKILL mid-transaction, then heal  41  soft  22  2026-09-30  the kill opened no new entry in the write-ahead log" \
            > "$FLOOR"

        # A class with no line for ONE section is neither passed nor failed, and says what to
        # add. Q12's rule 4: a gate that fails the first time it meets a new platform is a gate
        # that stops people adding platforms — and it is still not a pass, because a record
        # that is not there compares nothing.
        reset; : > "$SECTION_CHECKS"; : > "$SECTION_SOFTS"
        idx=0; credit 4; idx=1; credit 41
        printf '2\tA section added after this file was written\n' >> "$SECTIONS"
        judge "$FLOOR"
        [ "$FAILC" -eq 0 ] || { echo "  BAD   a section with no record failed the run"; _bad=1; }
        grep -q "no record yet for: A section added after this file was written (0)" "$_sf_dir/out" \
            || { echo "  BAD   the unrecorded section was not named, so nothing says to add it:"; sed -n 's/^/          /p' "$_sf_dir/out"; _bad=1; }
        [ "$_bad" = 0 ] && echo "  ok    $(basename "$_src"): an unrecorded section is reported and counted as neither"

        # SMOKE_ONLY measures a different run, and a floor over it reports the mode. This is
        # the branch that keeps a documented local invocation (`SMOKE_ONLY=1`) from reddening
        # on every image, and it has to be a `soft` — a PASS would be a section compared
        # against nothing and scoring perfectly.
        reset; : > "$SECTION_CHECKS"; : > "$SECTION_SOFTS"
        idx=0; credit 0; idx=1; credit 0
        # shellcheck disable=SC2034
        SMOKE=1
        judge "$FLOOR"
        [ "$SOFTC" -eq 1 ] || { echo "  BAD   SMOKE_ONLY was neither softened nor refused"; _bad=1; }
        [ "$PASS" -eq 0 ] || { echo "  BAD   SMOKE_ONLY scored a pass on the section floor"; _bad=1; }
        [ "$_bad" = 0 ] && echo "  ok    $(basename "$_src"): SMOKE_ONLY is not judged, and does not pass either"

        rm -rf "$_sf_dir"
        exit "$_bad"
    )
    if [ $? -eq 0 ]; then :; else BAD=$((BAD + 1)); fi
    TOTAL=$((TOTAL + 1))

done

# ---------------------------------------------------------------------------
# The crash pool: a short count with no kill inside a transaction is not the poll.
#
# Run 42204340681 measured 31 of this section's checks on `tools` where the record says 41, and
# the section's own `soft` — `crash/groupkill: the kill opened no new entry in the write-ahead
# log` — was a true account of where two of the iterations landed. Both of the ways a short count
# happens print a `soft`, and only one of them is honest about a measurement: an iteration that
# did not put its kill inside a transaction measured nothing, and a section where that happened
# to EVERY iteration made none of the assertions after a real crash at all. Under the floor's
# `soft`-bound those two are the same number against the same one excuse, so the harness has to
# tell them apart itself rather than letting the gate think it did.
#
# Driven through the real producers (`_crash_witness`, written by the two branches that score a
# kill) and the real pool, so this cannot drift from what CI runs.
echo "== a crash section where no kill landed inside a transaction is not a short count"
for _src in $SOURCES; do
    if ! grep -q 'CRASH_LEDGER' "$_src"; then
        TOTAL=$((TOTAL + 1))
        echo "  ok    $(basename "$_src"): has no crash loop, so it has no pool to get wrong"
        continue
    fi
    _wind="$(lift _crash_witness "$_src")"
    if [ -z "$_wind" ]; then
        TOTAL=$((TOTAL + 1))
        echo "  BAD   $(basename "$_src") has no _crash_witness(): the crash pool cannot tell a soft from a kill"
        BAD=$((BAD + 1))
        continue
    fi
    (
        PASS=0; FAILC=0; SOFTC=0; FAILED_NAMES=""
        _credit_section() { :; }
        soft() { SOFTC=$((SOFTC + 1)); }
        eval "$_wind"

        _cp_dir="$(mktemp -d)"
        CRASH_LEDGER="$_cp_dir/measured"
        reset() { PASS=0; FAILC=0; SOFTC=0; FAILED_NAMES=""; }
        # **Lifted out of the section, not written here.** The pool is four lines inside a
        # 300-line else-branch and `lift` reads functions, so a version of it in this file would
        # be a copy — and a copy of the pool is what this case would then be testing. The two
        # lines it is made of are asserted verbatim below instead: a `grep` at the ledger and an
        # arithmetic `>= 1` over the result, which is how the gate can be shown to fail even
        # though the shape it guards lives inline.
        # Pattern in a single-quoted shell string, so the only thing `$` can expand is
        # `$CRASH_LEDGER` — which has to, because the line being matched has a variable in it.
        # A double-quoted pattern instead expanded `$(grep …)` at ASSIGNMENT time, against a
        # ledger that did not exist yet: the pattern became `_crash_measured=` and matched
        # nothing, which is precisely the silent-empty-check this case exists to refuse.
        # Two seds and not one alternation: `\|` inside a BRE also means `|`, and the second
        # line of the pool contains one literally — so the alternation form split it at the
        # pipe and `sed` answered `unknown option to s`. `@` is the delimiter for the same
        # reason: `s|…|` with a `|` in the pattern is the same collision one layer down.
        _pool_pat='^        \(_crash_measured=$(grep -c . "$CRASH_LEDGER" 2>\/dev\/null)\)$'
        _pool_default_pat='^        \(\[ -n "$_crash_measured" \] || _crash_measured=0\)$'
        _pool_lines="$(sed -n "s@$_pool_pat@\\1@p" "$_src"; sed -n "s@$_pool_default_pat@\\1@p" "$_src")"
        if [ -z "$_pool_lines" ]; then
            echo "  BAD   $(basename "$_src") has no pool reading \$CRASH_LEDGER — a short crash section is compared against nothing"
            exit 1
        fi
        # The number is what the pool READS, so it is re-measured every time the ledger moves —
        # which is what `pool` below does before it decides. `_pool_measure` is the lifted file's
        # arithmetic and nothing else.
        _pool_measure() { eval "$_pool_lines"; }
        _pool_measure
        # The pool's own arithmetic, asserted rather than assumed: a `grep -c` that found no
        # ledger at all leaves the variable EMPTY, not 0, because `grep` exits 2 on a missing
        # file. Empty is a number that is not a number, and the `[` below would then die with
        # `integer expected` and take the else branch — passing on a ledger that was never read.
        [ -n "$_crash_measured" ] \
            || { echo "  BAD   the crash pool left \$_crash_measured empty when the ledger was absent, so its comparison is on a broken gate"; exit 1; }
        # The branch the number selects. Read as text because it is one `if` inside the loop's
        # own `else`, and driven here against the number the real lines above produced.
        _pool_branch="$(grep -c 'if \[ "\$_crash_measured" -ge 1 \]; then' "$_src")"
        [ "$_pool_branch" = 1 ] \
            || { echo "  BAD   the crash pool does not pass on at least one kill inside a transaction"; exit 1; }
        # `[ -n … ] || 0`, because the measured line above hands over whatever `grep -c` said
        # and an empty string is not the number zero.
        pool() { _pool_measure; _p="${_crash_measured:-0}"; if [ "$_p" -ge 1 ]; then PASS=$((PASS + 1)); else FAILC=$((FAILC + 1)); fi; }
        _bad=0

        # The control. One iteration killed inside a transaction, so the section did its work
        # and whatever it lost was the poll — which is the flat `soft` case, and a pass.
        reset; rm -f "$CRASH_LEDGER"
        _crash_witness open-open
        pool
        [ "$PASS" -eq 1 ] || { echo "  BAD   a section with one real kill did not pass its pool check"; _bad=1; }

        # **Two real kills, one from each scoring branch — and both call sites are read out of
        # the harness rather than assumed.** `open`/`midway`/`groupkill` and `completed` score
        # through different code and both must reach the ledger; a producer left wired into only
        # one of them reports a run of the other as having measured nothing, and the pool above
        # would then pass on a section that killed nothing. Deleting either call site is the
        # mutation this case is for, so each is matched by name and the tags are counted.
        rm -f "$CRASH_LEDGER"
        _open_sites="$(grep -c '^        _crash_witness "open-$_tag"$' "$_src")"
        _closed_sites="$(grep -c '^        _crash_witness "closed-$_tag"$' "$_src")"
        [ "$_open_sites" = 1 ] \
            || { echo "  BAD   the branch that scores a kill leaving an entry open does not write the ledger ($_open_sites call sites)"; _bad=1; }
        [ "$_closed_sites" = 1 ] \
            || { echo "  BAD   the branch that scores a kill with an entry CLOSED does not write the ledger ($_closed_sites call sites)"; _bad=1; }
        _crash_witness open-open
        _crash_witness closed-completed
        [ "$(grep -c . "$CRASH_LEDGER")" -eq 2 ] \
            || { echo "  BAD   a kill from each scoring branch did not both reach the ledger"; _bad=1; }

        # The defect. The fixture installed, every iteration declined, and the section is short
        # — the state that used to read as an excused shortfall and now fails by name.
        reset; rm -f "$CRASH_LEDGER"
        pool
        [ "$FAILC" -eq 1 ] || { echo "  BAD   a crash section in which no iteration killed anything passed"; _bad=1; }
        [ "$PASS" -eq 0 ] || { echo "  BAD   a crash section that measured no crash scored a pass"; _bad=1; }
        [ "$_bad" = 0 ] && echo "  ok    $(basename "$_src"): a section where no kill landed inside a transaction fails rather than reading as the poll"

        rm -rf "$_cp_dir"
        exit "$_bad"
    )
    if [ $? -eq 0 ]; then :; else BAD=$((BAD + 1)); fi
    TOTAL=$((TOTAL + 1))
done

# The coverage audit's floor. Both harnesses take `ALL_BACKENDS` and `HELP_CMDS` from the
# program under test and then assert set-containment — and a `for` over an empty list runs
# zero times, leaves the "untouched" string empty, and PASSes. Measured under a do-nothing
# stub: the audit printed "0 in --help … 0 registered" and passed both meta-checks. An audit
# that enumerates nothing scoring perfect coverage is the exact shape of every finding in this
# file, applied to the thing that was supposed to find them.
echo "== a collapsed registry cannot pass the coverage audit"
for _src in $SOURCES; do
    TOTAL=$((TOTAL + 1))
    _body="$(lift too_few_to_audit "$_src")"
    if [ -z "$_body" ]; then
        echo "  BAD   $(basename "$_src") has no too_few_to_audit(): its coverage audit has no floor"
        BAD=$((BAD + 1))
        continue
    fi
    eval "$_body"
    # 0 and 1 are collapse; a real registry is 48 on Windows and 56 on Ubuntu, and a real
    # `--help` is ~55 subcommands. Both directions, so a floor of zero cannot pass this.
    if too_few_to_audit 10 0 && too_few_to_audit 10 1 && ! too_few_to_audit 10 48; then
        echo "  ok    $(basename "$_src") refuses to audit a registry that came back empty"
    else
        echo "  BAD   $(basename "$_src") too_few_to_audit() does not tell collapse from a real registry"
        BAD=$((BAD + 1))
    fi
done

# The mutation gate's own collapse case. `grep -c` prints `0` AND exits 1 when it matches
# nothing, so `COUNT=$(grep -c … || echo 0)` captured the two-line string "0\n0". Both of the
# gate's guards then died with "integer expected", `[` returning an error took the else branch
# of each `if`, and the script fell through to its success message — reporting ok, exiting 0,
# in exactly the total-collapse case the guards exist to catch. A gate that cannot fail is the
# thing this whole file is about.
echo "== the mutation gate fails when the harness produced nothing at all"
TOTAL=$((TOTAL + 1))
_mg="$(dirname "$0")/harness-mutation-test.sh"
_silent="$(mktemp -d)/silent-harness.sh"
printf '#!/usr/bin/env bash\nexit 0\n' > "$_silent"
chmod +x "$_silent"
if bash "$_mg" "$_silent" --check >/tmp/mg.out 2>&1; then
    echo "  BAD   the mutation gate passed a harness that emitted no checks at all:"
    sed -n 's/^/        /p' /tmp/mg.out | tail -5
    BAD=$((BAD + 1))
else
    echo "  ok    a harness that emits no checks fails the mutation gate"
fi
rm -rf "$(dirname "$_silent")"

# And the other side of the same gate (R-7). A ceiling on survivors cannot tell "the checks got
# stronger" from "the checks were deleted": pointed at a harness with three checks, the gate
# reported `ok: 2 survivors, within the budget of 92; 1 checks did their job` and exited 0. The
# collapse case above only fires when a harness emits NOTHING; a harness reduced from 121 checks
# to 3 emits plenty.
echo "== the mutation gate fails when a harness still runs but its assertions are gone"
TOTAL=$((TOTAL + 1))
_tinydir="$(mktemp -d)"
_tiny="$_tinydir/tiny-harness.sh"
cat > "$_tiny" <<'TINYEOF'
#!/usr/bin/env bash
LX="${SHALL:-shall}"
ok()  { echo "  PASS  $1"; }
nok() { echo "  FAIL  $1"; }
if "$LX" --version >/dev/null 2>&1; then ok "Shall runs"; else nok "Shall runs"; fi
if "$LX" init      >/dev/null 2>&1; then ok "init runs";  else nok "init runs";  fi
if "$LX" eval | grep -q schema;       then ok "eval emits a model"; else nok "eval emits a model"; fi
TINYEOF
chmod +x "$_tiny"
if bash "$_mg" "$_tiny" --check >/tmp/mg-floor.out 2>&1; then
    echo "  BAD   the mutation gate passed a harness with three checks and one real assertion:"
    sed -n 's/^/        /p' /tmp/mg-floor.out | tail -3
    BAD=$((BAD + 1))
else
    echo "  ok    a harness whose assertions were deleted fails the mutation gate"
fi
rm -rf "$_tinydir"

# The six predicates that used to live here read `ci.yml`, the release scripts, the Dockerfiles
# and the harnesses as text and never ran a script or entered a container: gate parity, orphan
# scripts, function-defined-before-called, CRLF endings, floor mounts, image identity. They are
# `tests/the_review_apparatus_is_rust_tests.rs` now, where they fail in `cargo test` next to the
# twenty-seven other gates that read this repo, rather than at the end of a release script.
#
# What is left in this file is the half that cannot move: `lift` pulls function bodies out of
# the harnesses and runs them, which tests the bytes CI actually executes, in the interpreter
# that executes them.
# The register's own arithmetic. Two files tracked one number by hand and disagreed four ways
# at once — `decisions.md` said 109, 107 and 104 in three places, `SPEC.md` said 107. Counting
# is the fix; checking the count on every push is what stops it coming back.
echo "== the decision register's counts match the register"
TOTAL=$((TOTAL + 1))
if sh "$(dirname "$0")/decision-count.sh" --check >/tmp/dc.out 2>&1; then
    echo "  ok    every documented decision count matches the register"
else
    echo "  BAD   documented decision counts disagree with the register:"
    sed -n 's/^  BAD   /        /p' /tmp/dc.out
    BAD=$((BAD + 1))
fi

# **One upstream 504 must not read as lost coverage.** The real-lifecycle ratchet compares this
# run's real lifecycles against a floor recorded per host class, and a backend whose install
# failed for a reason Shall classed as PASSING belongs to neither side of that comparison: it is
# not coverage, and it is not a collapse. Until 2026-11-08 it counted toward the floor only when
# a dated `drift` line said it might, so one 5xx from `github.com` produced three red lines where
# one was a fact — the install, the ratchet and the section floor — and two of them named no
# cause. The rule is one function now, lifted here, so both harnesses are asked the same question
# and a backend that ran cannot hide inside the bucket for one that did not.
echo "== an unmeasurable lifecycle counts toward the floor without being coverage"
for _src in $SOURCES; do
    TOTAL=$((TOTAL + 1))
    _tu="$(lift tally_unmeasurable "$_src")"
    # The verdict the tally asks about each name, lifted with it for the same reason: the
    # question here is the bucketing, so the register's arithmetic must be the harness's own and
    # not a second copy this file keeps of it.
    _tudv="$(lift drift_verdict "$_src")"
    # And the civil-to-days arithmetic `drift_verdict` is built on, for its own reason: a tally
    # test that pasted a date formula would pass while the harness's own parsed the register
    # wrong.
    _tude="$(lift days_since_epoch "$_src")"
    if [ -z "$_tu" ] || [ -z "$_tudv" ]; then
        echo "  BAD   $(basename "$_src") has no tally_unmeasurable: an unmeasurable backend is either lost coverage or excused forever"
        BAD=$((BAD + 1))
        continue
    fi
    (
        # Read by the lifted function and by nothing shellcheck can see through `eval`.
        # shellcheck disable=SC2034
        DRIFT_TODAY=20686
        eval "$_tude"
        eval "$_tudv"
        eval "$_tu"
        _bad=0
        LEDGER="$(mktemp -d)"
        _reg="$(mktemp)"
        {
            printf 'container-linux-tools-ci 25\n'
            printf 'drift container-linux-tools-ci cabal 2026-08-21\n'
        } > "$_reg"
        # `tally_unmeasurable` reads both as globals; it reaches this scope through `eval` of the
        # extracted function, which shellcheck cannot follow, so it reports them unused.
        # shellcheck disable=SC2034
        FLOOR_FILE="$_reg"
        # shellcheck disable=SC2034
        HOST_CLASS="container-linux-tools-ci"
        # Prelude that would have failed with them undone: nothing here is ran here.
        : > "$LEDGER/be-life"
        : > "$LEDGER/be-life.u"
        # Three backends, three verdicts, in one run.
        printf 'cabal\nhelm\nnimble\n' > "$LEDGER/be-life-unmeasured"
        EXCUSED=0; EXHAUSTED_UNREGISTERED=0
        tally_unmeasurable
        [ "$EXCUSED" -eq 1 ] || { echo "  BAD   a dated drift line did not excuse cabal (EXCUSED=$EXCUSED)"; _bad=1; }
        [ "$EXHAUSTED_UNREGISTERED" -eq 2 ] || { echo "  BAD   two unregistered unmeasurable backends did not count as not-this-run's-coverage (got $EXHAUSTED_UNREGISTERED)"; _bad=1; }
        [ -s "$LEDGER/be-life-unmeasured.u" ] && { echo "  BAD   a backend that merely could not be measured was left in the bucket for a real collapse"; _bad=1; }

        # A backend both recorded as unmeasured AND proved by this run is coverage, and must not
        # be counted a second time as an excuse.
        printf 'cabal\nhelm\nnimble\n' > "$LEDGER/be-life-unmeasured"
        printf 'helm\n' > "$LEDGER/be-life"
        printf 'helm\n' > "$LEDGER/be-life.u"
        EXCUSED=0; EXHAUSTED_UNREGISTERED=0
        tally_unmeasurable
        [ "$EXHAUSTED_UNREGISTERED" -eq 1 ] || { echo "  BAD   a lifecycle this run proved was also counted as unmeasured (got $EXHAUSTED_UNREGISTERED)"; _bad=1; }
        [ "$EXCUSED" -eq 1 ] || { echo "  BAD   the drift line stopped excusing when another backend ran (got $EXCUSED)"; _bad=1; }

        rm -rf "$LEDGER" "$_reg"
        exit "$_bad"
    )
    if [ $? -eq 0 ]; then
        echo "  ok    $(basename "$_src") counts an unmeasurable lifecycle without calling it coverage"
    else
        echo "  BAD   $(basename "$_src")'s ratchet buckets are wrong"; BAD=$((BAD + 1))
    fi
done

# **"Succeeds without saying X" is two assertions, and the one that gets dropped is the exit
# status.** `ok_without` was added for `shall update`, whose property is that it succeeded and
# reported no failure — and it replaced a `nok_saying`, which demanded the opposite exit status
# (see #150). A predicate like this passes trivially if it only greps, so both halves are driven
# here, plus the case a grep-only version would score as a pass.
echo "== a success-without-a-pattern predicate fails both ways"
_ow_src="$(cd "$(dirname "$0")/.." && pwd)/docker/integration/run-in-container.sh"
(
    PASS=0; FAILC=0; SOFTC=0; FAILED_NAMES=""
    _credit_section() { :; }
    excerpt() { :; }
    _body="$(lift ok_without "$_ow_src")"
    if [ -z "$_body" ]; then
        echo "  BAD   run-in-container.sh has no ok_without — the update check is back to asserting a failure"
        exit 1
    fi
    eval "$_body"
    _bad=0
    # (1) It succeeded and said nothing: the property holds.
    ok_without "silent success" "failed" sh -c 'exit 0' >/dev/null
    [ "$PASS" -eq 1 ] || { echo "  BAD   a silent success was not scored a pass (PASS=$PASS)"; _bad=1; }
    # (2) It succeeded and its output said the forbidden word: the property does not hold, and a
    # grep-only predicate would still call this a pass because the pattern matched what it looks for.
    ok_without "succeeded saying failed" "failed" sh -c 'echo "update failed"; exit 0' >/dev/null
    [ "$FAILC" -eq 1 ] || { echo "  BAD   a success that reported a failure was scored a pass"; _bad=1; }
    # (3) It failed: the exit-status half, which is the half `nok_saying` used to invert.
    ok_without "failed quietly" "failed" sh -c 'exit 1' >/dev/null
    [ "$FAILC" -eq 2 ] || { echo "  BAD   a non-zero exit was scored a pass because its output was clean"; _bad=1; }
    [ "$PASS" -eq 1 ] || { echo "  BAD   an unrelated case credited a pass (PASS=$PASS)"; _bad=1; }
    exit "$_bad"
)
if [ $? -eq 0 ]; then
    echo "  ok    ok_without requires the exit status and the absence of the pattern"
else
    echo "  BAD   ok_without does not enforce both halves"; BAD=$((BAD + 1))
fi
TOTAL=$((TOTAL + 1))

# `refuses_saying` — the third word, and the one #157 needed.
#
# It exists because a check that means "this exact rule refused" was written as `grep_ok`, which
# asserted the sentence and discarded the exit code. Both neighbouring words pass a strictly
# weaker property, so both are driven as controls: `refuses_with_3` alone passes case (2) — the
# right code for the wrong reason — and `nok_saying` alone passes case (3), a crash that happens
# to print the right words.
for _src in $SOURCES; do
    TOTAL=$((TOTAL + 1))
    (
        PASS=0; FAILC=0; SOFTC=0; FAILED_NAMES=""
        _credit_section() { :; }
        excerpt() { :; }
        never_ran() { [ "$1" = 127 ] || [ "$1" = 126 ] || [ "$1" = 124 ]; }
        _body="$(lift refuses_saying "$_src")"
        if [ -z "$_body" ]; then
            echo "  BAD   $(basename "$_src") has no refuses_saying — a refusal check there can only assert one half"
            exit 1
        fi
        eval "$_body"
        _bad=0
        # (1) Refused on purpose and said which rule: the only shape that passes.
        refuses_saying "the ratio refused" "allow-mass-purge" sh -c 'echo "Run adopt first, or --allow-mass-purge"; exit 3' >/dev/null
        [ "$PASS" -eq 1 ] || { echo "  BAD   a refusal that named its rule was not scored a pass"; _bad=1; }
        # (2) Refused on purpose, for a reason it did not state — what `refuses_with_3` alone cannot see.
        refuses_saying "wrong reason" "allow-mass-purge" sh -c 'echo "something else entirely"; exit 3' >/dev/null
        [ "$FAILC" -eq 1 ] || { echo "  BAD   a refusal for some other reason was scored a pass (only the exit code was checked)"; _bad=1; }
        # (3) The words, from a command that FAILED rather than refused — the hole `grep_ok` had.
        refuses_saying "a crash with the right words" "allow-mass-purge" sh -c 'echo "Run adopt first, or --allow-mass-purge"; exit 1' >/dev/null
        [ "$FAILC" -eq 2 ] || { echo "  BAD   exit 1 with the refusal's words was scored a pass"; _bad=1; }
        # (4) And success is not a refusal, however it reads.
        refuses_saying "succeeded saying it refused" "allow-mass-purge" sh -c 'echo "Run adopt first, or --allow-mass-purge"; exit 0' >/dev/null
        [ "$FAILC" -eq 3 ] || { echo "  BAD   a success quoting the refusal was scored a pass"; _bad=1; }
        [ "$PASS" -eq 1 ] || { echo "  BAD   an unrelated case credited a pass (PASS=$PASS)"; _bad=1; }
        exit "$_bad"
    )
    if [ $? -eq 0 ]; then
        echo "  ok    $(basename "$_src") asserts a refusal's REASON and its exit code together"
    else
        echo "  BAD   $(basename "$_src")'s refuses_saying enforces only half of it"; BAD=$((BAD + 1))
    fi
done

# `fails_saying` — the fourth corner, and the one #181 needed.
#
# It exists because the `unsupported` remove-mode site was checked with `grep_ok`, a predicate for
# commands that ANSWER, at a site whose contract is that the command FAILS. The product exited 1
# with `Error: Operation not supported by backend 'cabal'`, which `src/core/exit.rs` makes the
# correct row, and the tools leg called that "it did not answer" for five nights.
#
# The near neighbours are driven as controls, because both pass a strictly weaker property:
# `nok_saying` alone accepts 2 and 3, and `grep_ok` alone accepts a success.
for _src in $SOURCES; do
    TOTAL=$((TOTAL + 1))
    (
        PASS=0; FAILC=0; SOFTC=0; FAILED_NAMES=""
        _credit_section() { :; }
        excerpt() { :; }
        never_ran() { [ "$1" = 127 ] || [ "$1" = 126 ] || [ "$1" = 124 ]; }
        _body="$(lift fails_saying "$_src")"
        if [ -z "$_body" ]; then
            echo "  BAD   $(basename "$_src") has no fails_saying — a failure check there can only assert one half"
            exit 1
        fi
        eval "$_body"
        _bad=0
        _line='echo "Error: Operation not supported by backend cabal"'
        # (1) The only shape that passes: exit 1, and the output says why.
        fails_saying "the unsupported removal" "not supported" sh -c "$_line; exit 1" >/dev/null
        [ "$PASS" -eq 1 ] || { echo "  BAD   a failure that said why was not scored a pass"; _bad=1; }
        # (2) It succeeded. The manager has no uninstall verb, so this cannot be right, and
        # `grep_ok` would have passed it.
        fails_saying "succeeded anyway" "not supported" sh -c "$_line; exit 0" >/dev/null
        [ "$FAILC" -eq 1 ] || { echo "  BAD   a success was scored a pass at a site that must fail"; _bad=1; }
        # (3) The guard refused (3) — a different answer from `Shall failed`, which
        # `nok_saying` alone cannot tell apart.
        fails_saying "the guard refused" "not supported" sh -c "$_line; exit 3" >/dev/null
        [ "$FAILC" -eq 2 ] || { echo "  BAD   exit 3 was scored a pass where 3 is the wrong answer"; _bad=1; }
        # (4) It reported differences (2) — `check`'s answer, not `apply`'s.
        fails_saying "reported differences" "not supported" sh -c "$_line; exit 2" >/dev/null
        [ "$FAILC" -eq 3 ] || { echo "  BAD   exit 2 was scored a pass where 2 is the wrong answer"; _bad=1; }
        # (5) The right code for the wrong reason: a crash that never said why.
        fails_saying "failed silently" "not supported" sh -c 'exit 1' >/dev/null
        [ "$FAILC" -eq 4 ] || { echo "  BAD   exit 1 without the sentence was scored a pass"; _bad=1; }
        # (6) It never ran — rc 124/126/127 is not a failure of the product.
        fails_saying "never ran" "not supported" sh -c 'exit 127' >/dev/null
        [ "$FAILC" -eq 5 ] || { echo "  BAD   a never-ran was scored a pass"; _bad=1; }
        [ "$PASS" -eq 1 ] || { echo "  BAD   an unrelated case credited a pass (PASS=$PASS)"; _bad=1; }
        exit "$_bad"
    )
    if [ $? -eq 0 ]; then
        echo "  ok    $(basename "$_src") asserts a FAILURE's exit code (1 exactly) and its reason"
    else
        echo "  BAD   $(basename "$_src")'s fails_saying does not pin the code or the reason"; BAD=$((BAD + 1))
    fi
done

# `plan_names` — the package names in a saved plan, which `#151` needed and no count carries.
#
# Driven on a real plan document's shape rather than a hand-typed one-liner, because the whole
# value of this helper is that its `sed` range finds the `installs` block in the file `shall plan`
# actually writes: a range that matched nothing would print `<nothing to install>` for every
# crash failure and read as a converged machine.
# The container harness only: the Windows sweep has no crash section to print a plan in.
for _src in $(printf '%s\n' $SOURCES | grep -v integration-windows); do
    TOTAL=$((TOTAL + 1))
    (
        _body="$(lift plan_names "$_src")"
        if [ -z "$_body" ]; then
            echo "  BAD   $(basename "$_src") has no plan_names — a crash failure cannot say which packages it planned"
            exit 1
        fi
        eval "$_body"
        _dir=$(mktemp -d)
        _bad=0
        # (1) Two installs and a removal: only the installs are named.
        cat > "$_dir/plan.json" <<'JSON'
{
  "schema": 3,
  "installs": [
    {
      "name": "pv",
      "backend": "xbps",
      "options": {},
      "requires": [],
      "present": true
    },
    {
      "name": "ncdu",
      "backend": "xbps",
      "options": {},
      "requires": [],
      "present": true
    }
  ],
  "removals": [
    {
      "name": "gone",
      "backend": "xbps",
      "version": null,
      "options": {}
    }
  ],
  "resources": {
    "place": [],
    "undo": [],
    "place_intents": []
  }
}
JSON
        _got=$(plan_names "$_dir/plan.json")
        [ "$_got" = "pv ncdu " ] || { echo "  BAD   plan_names read '$_got' from a two-install plan"; _bad=1; }
        # (2) A converged machine: an empty installs array, which must not be confused with
        # a file this helper could not read.
        printf '{
  "schema": 3,
  "installs": [],
  "removals": []
}
' > "$_dir/empty.json"
        _got=$(plan_names "$_dir/empty.json")
        [ "$_got" = "<nothing to install>" ] || { echo "  BAD   an empty installs array read as '$_got'"; _bad=1; }
        # (3) And a plan that was never written says so rather than printing an empty name.
        _got=$(plan_names "$_dir/absent.json")
        [ "$_got" = "<no plan written>" ] || { echo "  BAD   a missing plan file read as '$_got'"; _bad=1; }
        rm -rf "$_dir"
        exit "$_bad"
    )
    if [ $? -eq 0 ]; then
        echo "  ok    $(basename "$_src") names the packages a saved plan would install"
    else
        echo "  BAD   $(basename "$_src")'s plan_names cannot say what a plan installs"; BAD=$((BAD + 1))
    fi
done

# ---- retry.sh says which failure it was when it gives up (#286) --------------------------
#
# The opensuse leg died on run `47911180434` at `docker build`, and the log said only that the
# step failed — so a Tumbleweed mirror caught mid-rewrite and a Dockerfile with a real mistake
# were the same red line, on the one leg whose job is to prove `zypper` is real. The verdict is
# one grep over the attempt's own output, so it can be tested in a second without Docker, a
# network or a mirror. `RETRY_DELAY=0` keeps the three attempts instant.
_try_retry() { # what want-grep body
    _rr_out=$(RETRY_DELAY=0 sh "$HERE/docker/integration/retry.sh" "$3" 2>&1)
    _rr_code=$?
    TOTAL=$((TOTAL + 1))
    if printf '%s' "$_rr_out" | grep -q "$2" && [ "$_rr_code" -ne 0 ]; then
        echo "  ok    retry.sh: $1"
    else
        echo "  BAD   retry.sh: $1 (exit $_rr_code)"
        printf '%s\n' "$_rr_out" | tail -4 | sed 's/^/        /'
        BAD=$((BAD + 1))
    fi
}

if [ -f "$HERE/docker/integration/retry.sh" ]; then
    _try_retry "a mirror 404 is named as the network, and the exit code is kept" \
        'THIS IS THE NETWORK, NOT THE BUILD' \
        'echo "File '\''./x86_64/jq-1.7.rpm'\'' not found on medium" >&2; exit 4'
    _try_retry "a compiler error is named as the build" \
        'THIS IS THE BUILD' \
        'echo "src/main.c:3:1: error: expected declaration" >&2; exit 2'
    _try_retry "a host that does not resolve is the network" \
        'THIS IS THE NETWORK, NOT THE BUILD' \
        'echo "Could not resolve host: download.opensuse.org" >&2; exit 6'
    # And the other direction, which is what stops the verdict being wallpaper: an attempt that
    # clears says nothing about mirrors and does not fail the build.
    TOTAL=$((TOTAL + 1))
    _rr_state="$(mktemp -d)/seen"
    _rr_out=$(RETRY_DELAY=0 sh "$HERE/docker/integration/retry.sh" \
        "echo nope >&2; if [ -e '$_rr_state' ]; then exit 0; fi; : > '$_rr_state'; exit 1" 2>&1)
    _rr_code=$?
    if [ "$_rr_code" -eq 0 ] && printf '%s' "$_rr_out" | grep -q 'attempt 1 of 3 failed' \
       && ! printf '%s' "$_rr_out" | grep -q 'THIS IS THE'; then
        echo "  ok    retry.sh: a second attempt that clears exits 0 and passes no verdict"
    else
        echo "  BAD   retry.sh: a cleared retry (exit $_rr_code)"
        printf '%s\n' "$_rr_out" | tail -4 | sed 's/^/        /'
        BAD=$((BAD + 1))
    fi
    rm -rf "$(dirname "$_rr_state")"
else
    echo "  BAD   docker/integration/retry.sh is not in this tree"; BAD=$((BAD + 1)); TOTAL=$((TOTAL + 1))
fi

# **A schedules run with no systemd to ask is not a green step.** The no-systemd branch called
# `na` and exited 0, so a container whose PID 1 had died reported a passing schedules job.
_rs_dir="$(mktemp -d)"
mkdir -p "$_rs_dir/bin"
printf '#!/bin/sh\nif [ "$1" = is-system-running ]; then echo offline; exit 0; fi\nexit 0\n' > "$_rs_dir/bin/systemctl"
printf '#!/bin/sh\nexit 0\n' > "$_rs_dir/shall"
chmod +x "$_rs_dir/bin/systemctl" "$_rs_dir/shall"
TOTAL=$((TOTAL + 1))
_rs_out="$(PATH="$_rs_dir/bin:$PATH" SHALL="$_rs_dir/shall" bash "$HERE/docker/integration/run-schedules.sh" 2>&1)"
_rs_rc=$?
if [ "$_rs_rc" -ne 0 ] && printf '%s\n' "$_rs_out" | grep -q "skip  a schedule reaches a real systemd"; then
    echo "  ok    run-schedules: no systemd to ask exits non-zero, not green"
else
    echo "  BAD   run-schedules: no systemd to ask exited 0"
    printf '%s\n' "$_rs_out" | tail -6 | sed 's/^/        /'
    BAD=$((BAD + 1))
fi
TOTAL=$((TOTAL + 1))
_rs_out="$(PATH="$_rs_dir/bin:$PATH" SHALL="$_rs_dir/shall" bash "$HERE/docker/integration/run-schedules.sh" --allow-skip 2>&1)"
_rs_rc=$?
if [ "$_rs_rc" -eq 0 ]; then
    echo "  ok    run-schedules: --allow-skip keeps a local skip green"
else
    echo "  BAD   run-schedules: --allow-skip still exited $_rs_rc"
    printf '%s\n' "$_rs_out" | tail -6 | sed 's/^/        /'
    BAD=$((BAD + 1))
fi
rm -rf "$_rs_dir"

# **The round-trip's sync half had a vacuous package assertion.** A handover holding no line
# for the image's backend made "every one of them is installed" a universal over nothing.
_rt_dir="$(mktemp -d)"
mkdir -p "$_rt_dir/empty/config/modules"
printf '# adopted\n' > "$_rt_dir/empty/config/modules/adopted.txt"
printf '#!/bin/sh\nif [ "$1" = sync ] && [ "$2" = -n ]; then echo "already up to date"; exit 0; fi\nexit 0\n' > "$_rt_dir/shall"
chmod +x "$_rt_dir/shall"
TOTAL=$((TOTAL + 1))
_rt_out="$(BACKEND=apt SHALL="$_rt_dir/shall" sh "$HERE/docker/integration/round-trip.sh" sync "$_rt_dir/empty" 2>&1)"
_rt_rc=$?
if [ "$_rt_rc" -ne 0 ] \
   && printf '%s\n' "$_rt_out" | grep -q "FAIL  the handover holds at least one apt package line"; then
    echo "  ok    round-trip sync: a handover with no apt line fails the package assertion"
else
    echo "  BAD   round-trip sync: a handover with no apt line still passed"
    printf '%s\n' "$_rt_out" | tail -6 | sed 's/^/        /'
    BAD=$((BAD + 1))
fi
rm -rf "$_rt_dir"

# **A `sync -n` that never answered is not a converged second plan.** The else branch scored any
# unrecognised output — an error message included — as "only what this machine cannot place".
_rt_dir="$(mktemp -d)"
mkdir -p "$_rt_dir/handover/config/modules" "$_rt_dir/bin"
printf 'apt:jq\n' > "$_rt_dir/handover/config/modules/adopted.txt"
printf '#!/bin/sh\nexit 0\n' > "$_rt_dir/bin/dpkg"
printf '#!/bin/sh\nif [ "$1" = sync ] && [ "$2" = -n ]; then echo "Error: could not read config" >&2; exit 1; fi\nexit 0\n' > "$_rt_dir/shall"
chmod +x "$_rt_dir/bin/dpkg" "$_rt_dir/shall"
TOTAL=$((TOTAL + 1))
_rt_out="$(PATH="$_rt_dir/bin:$PATH" BACKEND=apt SHALL="$_rt_dir/shall" sh "$HERE/docker/integration/round-trip.sh" sync "$_rt_dir/handover" 2>&1)"
_rt_rc=$?
if [ "$_rt_rc" -ne 0 ] \
   && printf '%s\n' "$_rt_out" | grep -q "FAIL  a second plan answered 1" \
   && ! printf '%s\n' "$_rt_out" | grep -q "PASS  a second plan has no package work left"; then
    echo "  ok    round-trip sync: a failed second plan is a FAIL, not 'no package work left'"
else
    echo "  BAD   round-trip sync: a failed second plan still passed as converged"
    printf '%s\n' "$_rt_out" | tail -8 | sed 's/^/        /'
    BAD=$((BAD + 1))
fi
printf '#!/bin/sh\nif [ "$1" = sync ] && [ "$2" = -n ]; then echo "something nobody recognises"; exit 0; fi\nexit 0\n' > "$_rt_dir/shall-garbage"
chmod +x "$_rt_dir/shall-garbage"
TOTAL=$((TOTAL + 1))
_rt_out="$(PATH="$_rt_dir/bin:$PATH" BACKEND=apt SHALL="$_rt_dir/shall-garbage" sh "$HERE/docker/integration/round-trip.sh" sync "$_rt_dir/handover" 2>&1)"
_rt_rc=$?
if [ "$_rt_rc" -ne 0 ] \
   && printf '%s\n' "$_rt_out" | grep -q "FAIL  a second plan printed neither a converged answer nor a plan listing"; then
    echo "  ok    round-trip sync: an unrecognised second plan is a FAIL, not 'no package work left'"
else
    echo "  BAD   round-trip sync: an unrecognised second plan still passed as converged"
    printf '%s\n' "$_rt_out" | tail -8 | sed 's/^/        /'
    BAD=$((BAD + 1))
fi
rm -rf "$_rt_dir"

# **A SHALL_BIN that is set and cannot answer is a failed audit, not a skipped one.** The
# audit exists to catch a subcommand the harness invokes after it was renamed or folded; a
# stale path in CI's `Harness predicates` step would otherwise disable the whole audit and
# still exit 0. The child run is what proves the top of this file fails: it is the same
# script, the same check, with only SHALL_BIN broken.
if [ "${_HARNESS_LOGIC_CHILD:-}" != 1 ]; then
    TOTAL=$((TOTAL + 1))
    _hb_out="$(SHALL_BIN=/nonexistent/shall _HARNESS_LOGIC_CHILD=1 bash "$HERE/scripts/harness-logic-test.sh" 2>&1)"
    _hb_rc=$?
    if [ "$_hb_rc" -ne 0 ] \
       && printf '%s\n' "$_hb_out" | grep -q "BAD.*SHALL_BIN=/nonexistent/shall cannot answer --version"; then
        echo "  ok    a set but unexecutable SHALL_BIN is a BAD, not a skipped audit"
    else
        echo "  BAD   a set but unexecutable SHALL_BIN passed the audit"
        printf '%s\n' "$_hb_out" | tail -8 | sed 's/^/        /'
        BAD=$((BAD + 1))
    fi
fi

echo "--------------------------------------------------------------"
echo " harness predicates: $((TOTAL - BAD))/$TOTAL ok"
[ "$BAD" = 0 ] || { echo " FAILED"; exit 1; }
