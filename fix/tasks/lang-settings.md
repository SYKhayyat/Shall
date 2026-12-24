Repo /home/shaul/shall-hunt/Shall (Rust machine-management tool).
Read-only: edit nothing, build nothing, run no command that changes this machine. Only write your report.
The owner wants the configuration language and the settings around it to be COHESIVE, INTUITIVE and EXTREMELY POWERFUL.
Shape already ruled: safe by default, and a power user can always override explicitly. No legacy/compat shims (breaking changes are fine).
Think as a language designer: what the language can and cannot express, what it should deliberately forbid, orthogonality, composition, scoping, precedence, one-spelling-per-concept, error messages, and what a user would guess but be wrong about.
Every claim needs file:line evidence and a concrete config example. Verify in the code, not only the docs. Rank findings by impact; for each give: problem, example, proposed design, what it costs/breaks, and whether it conflicts with an existing ruling (docs/spec/decisions.md, never edit docs/spec/*). Also list what is already good and must be kept. At most 15 findings, plain language.

Lens: SETTINGS AND OVERRIDES. Catalogue every place behaviour is configured: preferences.toml keys, adapter TOML files, per-line @options, CLI flags. Is it predictable which of these a given thing belongs in? Check precedence, naming consistency, silently ignored keys, and whether every refusal has an explicit, discoverable override.
Write the report to /home/shaul/shall-hunt/fix/reports/lang-settings.md
HARD TIME LIMIT: write the report within 8 minutes of starting. Write it early with your top findings, then improve it.
