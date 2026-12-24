//! A run that leaves by `process::exit` leaves no lock stamp behind.
//!
//! `DataLock::drop` removes `<data>/shall.lock.owner`, and `process::exit` runs no destructor.
//! Every exit 3 (a guard refusal) and exit 2 (a difference) went through `finish`, which called
//! `exit` directly — so the stamp naming a dead writer stayed on disk and every later reader
//! saw `writer_active`, treated a stable read as a torn one and lost the one-moment property for
//! good. The closed-stdout hook and the interrupt handler already released it by name; the
//! ordinary refusal did not.

use crate::harness::Fixture;

#[test]
fn a_refused_writer_leaves_no_owner_stamp_behind() {
    let f = Fixture::new("refusal-stamp");
    // A config repo exists, so `reset` refuses to forget the registry (K5).
    f.write_module("# nothing declared\n");
    let (out, code) = f.run(&["reset"]);

    assert_eq!(
        code, 3,
        "the refusal did not leave through the documented code:\n{out}"
    );
    assert!(
        out.contains("A config repo still exists"),
        "the fixture did not take the refusal branch:\n{out}"
    );
    assert!(
        !f.data().join("shall.lock.owner").exists(),
        "the lock's owner stamp outlived the process, so every later reader now sees a writer \
         that is not there:\n{out}"
    );
    // The control: the lock really was taken before the refusal, so the absence above is the
    // stamp being released rather than the lock never having existed.
    assert!(
        f.data().join("shall.lock").exists(),
        "the fixture never took the data lock, so the assertion above proves nothing:\n{out}"
    );
}
