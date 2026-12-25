use super::*;

#[test]
fn plain_http_is_refused_and_the_flag_is_what_allows_it() {
    assert!(check_scheme("http://x/y", false, "x", PlainHttp::Line).is_err());
    assert!(check_scheme("http://x/y", true, "x", PlainHttp::Line).is_ok());
    assert!(check_scheme("https://x/y", false, "x", PlainHttp::Line).is_ok());

    // A caller with no line to carry `@allow_http` must not be told to add it.
    let refusal = check_scheme("http://x/y", false, "x", PlainHttp::NoLine)
        .unwrap_err()
        .to_string();
    assert!(
        !refusal.contains("add `@allow_http` to the line"),
        "a script or repo URL has no line to add the option to: {refusal}"
    );
    assert!(refusal.contains("https://"), "{refusal}");
    // The line-backed caller is still told about the option that works there.
    let line = check_scheme("http://x/y", false, "x", PlainHttp::Line)
        .unwrap_err()
        .to_string();
    assert!(line.contains("@allow_http"), "{line}");
}
