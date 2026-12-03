# anacron fixture (C41)

`anacrontab` is an `/etc/anacrontab` as `adopt` finds one: the three stock jobs a distribution
ships (lines 14–16), two a person added — one whose option carries an `=`, one written over two
lines — four lines that are not jobs, and a job with a margin before it.

**It was written by hand, on a Mac, from anacrontab(5) — it is not a capture, and no anacron has
read it.** That a line ending in a backslash continues on the next, and that the period may be an
`@name`, are the manual's; which names a given anacron takes is not known here, so the reader
quotes the name and claims nothing about it.

| File | What it is |
|---|---|
| `expected-reader.txt` | what `schedulers::anacron::table_jobs` returns for it, with `/etc/anacrontab` as the origin |

Every line of that file is a refusal: an anacron job is a catch-up and has no time of day, so the
reader states none of them.

**The binary cannot be run against this fixture.** `adopt` reads the real `/etc/anacrontab`, as it
reads the real `/Library/LaunchDaemons`, so only a caller of `table_jobs` can check the file, and
no such test exists in this checkout. It was produced by a scratch crate outside the repository:

```rust
let text = std::fs::read_to_string("tests/fixtures/anacron/anacrontab").unwrap();
let reading = shall::app::schedulers::anacron::table_jobs(&text, "/etc/anacrontab");
assert!(reading.found.is_empty());
for (name, reason) in &reading.refused {
    println!("refused {} | {}", name, reason);
}
```

with `== anacrontab` printed above it.
