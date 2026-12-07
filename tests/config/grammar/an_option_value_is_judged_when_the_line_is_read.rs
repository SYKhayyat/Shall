//! #246: an option's value is judged where the line is read, not by the phase that first
//! touches it. `@mode=9999` used to parse, plan, and fail inside a `chmod` on the next `sync`;
//! `@sha256=zzz` used to parse and then mismatch every download. Each value below is one a
//! machine can never satisfy, so no machine needs to be asked.

use super::*;

fn refusal(line: &str) -> Option<String> {
    doc(&format!("{line}\n")).err().map(|e| e.to_string())
}

const DIGEST: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

#[test]
fn a_mode_or_digest_no_machine_can_satisfy_is_refused_and_a_good_one_is_not() {
    let rows: [(String, bool); 8] = [
        ("dir:/tmp/shall-x@mode=0700".into(), true),
        ("dir:/tmp/shall-x@mode=755".into(), true),
        ("dir:/tmp/shall-x@mode=9999".into(), false),
        ("dir:/tmp/shall-x@mode=abc".into(), false),
        ("dir:/tmp/shall-x@mode=077777".into(), false),
        (format!("cargo:hexyl@sha256={DIGEST}"), true),
        ("cargo:hexyl@sha256=zzz".into(), false),
        (format!("cargo:hexyl@sha256={}", &DIGEST[..63]), false),
    ];
    for (line, accepted) in &rows {
        let (line, accepted) = (line.as_str(), *accepted);
        let got = refusal(line);
        assert_eq!(
            got.is_none(),
            accepted,
            "`{line}`: expected {}, got {got:?}",
            if accepted { "accepted" } else { "refused" }
        );
        if let Some(message) = got {
            assert!(
                message.contains("@mode") || message.contains("@sha256"),
                "the refusal of `{line}` should name the option: {message}"
            );
        }
    }
}
