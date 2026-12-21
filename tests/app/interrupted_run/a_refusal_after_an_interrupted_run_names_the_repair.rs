use super::*;

const APT_SAID: &str = "`apt` failed (exit 100): E: dpkg was interrupted, you must manually run \
                        'sudo dpkg --configure -a' to correct the problem.";

fn failed(said: &str) -> Error {
    Error::CommandFailed {
        message: said.into(),
        retry: Retryability::Unknown,
        absent_name: false,
    }
}

#[test]
fn the_sentence_names_heal_and_a_repeat_is_ruled_out() {
    let e = explain("apt", failed(APT_SAID));
    let said = e.to_string();
    assert!(said.contains("shall heal"), "{said}");
    assert!(said.contains("dpkg --configure -a"), "{said}");
    assert_eq!(e.retryability(), Retryability::Exhausted);
}

#[test]
fn any_other_failure_is_passed_through() {
    let other = "E: Unable to locate package qqqq";
    assert!(explain("apt", failed(other)).to_string().contains(other));
    assert_eq!(
        explain("apt", failed(other)).retryability(),
        Retryability::Unknown
    );
    // Another manager quoting dpkg is not dpkg refusing.
    assert!(explain("cargo", failed(APT_SAID))
        .to_string()
        .contains("exit 100"));
}
