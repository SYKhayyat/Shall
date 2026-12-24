# shtar regression: `adopt` refuses every `:run` backend

Work only in /home/shaul/shall-hunt/fix/sh-batch (git worktree, branch fix/batch). Read fix/issues/shtar-40.md (in /home/shaul/shall-hunt).
Commit c54b43b ("adopt: an empty listable backend is not an error") made `adopt` require a :list or :lisp key. A `:run` backend such as the shipped `pipe` (backends/pipe.lisp; its script answers `pipe list`) has neither, so
  ./shtar --config /nonexistent/none.lisp adopt pipe
now exits 2 "cannot list" both when the backend is empty AND when ~/.config/shtar/pipe holds files. Before c54b43b it printed (pipe "foo") when there were items. The issue's own repro (empty pipe -> no output, exit 0) still fails too.
Fix the cause: decide listability the way src/run actually lists (see command-items), so that an empty listable backend prints nothing and exits 0, and a backend that truly cannot list still exits 2 (a :run backend whose script has no `list` action must not silently look empty). Fix the whole family: prune's listable-p and anything else that asks "can this backend list". If an existing test asserts the wrong behaviour, say so in the report rather than weakening it.
Add a regression test that uses the shipped `pipe` backend, both empty and with an item. Use a throwaway HOME. Run `timeout 900 make test` (line budget for src/ is 3900). Do not run cargo. Commit by path with a subject naming the symptom. Never push, stash, pkill, or use the network or nix.
Write fix/reports/sh-adopt.md, then create the empty file /home/shaul/shall-hunt/fix/reports/sh-adopt.done as your very last action.
