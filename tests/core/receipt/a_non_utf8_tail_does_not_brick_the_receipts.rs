use super::*;

/// The receipts are one JSON value per line beside the WAL and follow the same torn-tail rule:
/// invalid UTF-8 after a complete line is a skipped line, not an unreadable file.
#[test]
fn a_non_utf8_tail_does_not_brick_the_receipts() {
    let tmp = tempdir().unwrap();
    let path = tmp.path().join(Receipts::FILE_NAME);
    let mut receipts = Receipts::at(path.clone()).unwrap();
    receipts.record("apt", "jq", 1).unwrap();

    let mut body = std::fs::read(&path).unwrap();
    body.extend_from_slice(b"\xff\xfe\n");
    std::fs::write(&path, body).unwrap();

    let read = Receipts::at(path).expect("a torn non-UTF-8 receipt line must not fail");
    assert!(read.claims("apt", "jq"));
}
