Work only in /home/shaul/shall-hunt/fix/w-arch (shtar, branch dec/shtar-arch).

CI failed on macOS (bash 3.2): `test/run.sh: line 32: syntax error near unexpected token ';;'`.
bash 3.2 cannot parse `case` patterns without a leading "(" inside `$( ... )`.

1. Fix it (write each pattern as `(pat) ...`, or move the case into a function).
2. Search every shell script in the repo (test/, *.sh, and any script CI runs) for the same
   construct and for other bash-4-only syntax added by commits 6750263..HEAD and 39efe44
   (declare -A, mapfile, ${x,,}, ${x^^}, |&, ;&). Fix all.
3. Verify: `bash -n` on each touched script; if a bash 3.2 binary is obtainable locally (nix), use it.
   Run `make e2e` with recording stubs first on PATH (see /tmp/claude-1000/s/908050880781/scratchpad/stubs)
   and report pass/fail counts and any stub calls.
4. Commit by path, message ending with:
Co-Authored-By: Claude Sonnet 5.6 <noreply@anthropic.com>
Do not push. Write the report.
