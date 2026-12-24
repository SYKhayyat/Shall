use super::*;

#[test]
fn a_value_containing_in_is_part_of_the_comparison() {
    let f = with_role("work in office");
    assert!(eval_when("$role == \"work in office\"", &f).unwrap());
    assert!(!eval_when("$role == \"work in the office\"", &f).unwrap());
}
