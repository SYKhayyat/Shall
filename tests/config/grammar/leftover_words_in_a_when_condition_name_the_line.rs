use super::*;

#[test]
fn leftover_words_in_a_when_condition_name_the_line() {
    let err = doc("apt:htop\nwhen os == linux and family == debian {\n  apt:htop\n}\n")
        .unwrap()
        .statements_for(&facts())
        .unwrap_err();
    let shown = err.to_string();
    assert!(shown.contains("modules/dev.txt:2"), "{shown}");
    assert!(shown.contains("left over"), "{shown}");
}
