use super::*;

#[test]
fn a_list_option_differing_after_the_first_item_is_a_conflict() {
    // Two `requires=` lists that agree only on their first item are still two different
    // declarations; neither may silently drop the other's values.
    let a = decl("modules/a.txt", 1, &[("requires", "a"), ("requires", "b")]);
    let b = decl("modules/b.txt", 3, &[("requires", "a"), ("requires", "c")]);
    let err = reconcile("apt:foo", a, b, now()).unwrap_err();
    let msg = err.to_string();
    assert!(msg.contains("modules/a.txt:1"), "{}", msg);
    assert!(msg.contains("modules/b.txt:3"), "{}", msg);
}
