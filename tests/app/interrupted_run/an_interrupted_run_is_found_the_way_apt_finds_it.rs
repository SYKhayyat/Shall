use super::*;

/// apt refuses exactly when an all-digit name is there, so a wider rule would run dpkg on a
/// healthy machine and a narrower one would leave apt refusing.
#[test]
fn only_a_numbered_file_means_a_run_was_cut_short() {
    assert_eq!(find(&holding(&["0001", "tmp.i"])).len(), 1);
    assert!(find(&holding(&[])).is_empty());
    assert!(find(&holding(&["tmp.i", "0001.dpkg-new", ""])).is_empty());
}
