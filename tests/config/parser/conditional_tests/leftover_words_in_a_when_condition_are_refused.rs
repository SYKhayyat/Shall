use super::*;

#[test]
fn leftover_words_in_a_when_condition_are_refused() {
    let f = facts();
    for condition in [
        "os == linux and family == debian",
        "os == linux extra",
        "os == \"linux\" extra",
        "os in [linux] extra",
        "arch != x86_64 and os == linux",
    ] {
        let err = eval_when(condition, &f).expect_err(condition).to_string();
        assert!(
            err.contains("left over"),
            "`{condition}` should report leftover words, got: {err}"
        );
    }
}
