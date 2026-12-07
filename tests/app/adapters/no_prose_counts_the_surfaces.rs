use std::path::{Path, PathBuf};

/// The table grows, and a count typed into prose does not follow it: the surfaces were called
/// eight, nine and ten at once. Prose names "every way", and only the table counts.
#[test]
fn no_prose_counts_the_surfaces() {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let p = e.path();
            if p.is_dir() && !p.ends_with("attic") {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "rs" || x == "md") {
                out.push(p);
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files = vec![root.join("README.md")];
    walk(&root.join("src"), &mut files);
    walk(&root.join("docs"), &mut files);

    let counted = regex::Regex::new(
        r"(?i)\b(two|three|four|five|six|seven|eight|nine|ten|eleven|twelve|\d+) (ways to extend|ways this repo can extend|things you can teach)",
    )
    .unwrap();
    let offenders: Vec<String> = files
        .iter()
        .flat_map(|p| {
            let body = std::fs::read_to_string(p).unwrap_or_default();
            body.lines()
                .enumerate()
                .filter(|(_, l)| counted.is_match(l))
                .map(|(i, l)| format!("{}:{}: {}", p.display(), i + 1, l.trim()))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(
        offenders.is_empty(),
        "prose counts the extension surfaces:\n{}",
        offenders.join("\n")
    );
}
