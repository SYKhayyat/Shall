use super::*;

/// A schedule block closed by `} # end` ends there: removing it leaves its neighbour, rather
/// than running to the next plain `}` or the end of the file.
#[test]
fn remove_line_takes_a_block_closed_by_a_commented_brace() {
    let body = "schedule:nightly {\n  cron = 0 2 * * *\n  run  = sync\n} # end of nightly\n\
                schedule:weekly {\n  cron = @weekly\n  run  = clean\n}\n";
    let out = remove_line(body, "nightly").expect("the schedule is in the file");
    assert!(!out.contains("cron = 0 2 * * *"));
    assert!(
        out.contains("schedule:weekly {"),
        "the neighbour after the commented `}}` must survive: {out:?}"
    );
    assert!(out.contains("run  = clean"));
}
