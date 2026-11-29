# FARM-NOTE — this checkout has no test suite

The `tests/` tree is **not present in this repository**. It was removed so the
project fits an environment's file-count limit.

What that means for anyone working here:

- **Do not claim the tests pass.** There is no suite to run.
- Verify what you can: `cargo build --all-targets`, `cargo clippy --all-targets --all-features -- -D warnings`, `cargo fmt -- --check`.
- Say plainly, in your final message, what you could not verify and why.
- Do not write a new test harness to compensate; keep changes small, reasoned,
  and explained in the commit message.

The upstream repository (with its suite) is `github.com/SYKhayyat/Shall`.
