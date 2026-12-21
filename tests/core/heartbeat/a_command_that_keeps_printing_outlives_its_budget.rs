use super::*;

/// `#332`: a healthy `apt install` on a slow disk ran past 300 s, was killed mid-unpack, and
/// left dpkg refusing every later command.
#[tokio::test(start_paused = true)]
async fn a_command_that_keeps_printing_outlives_its_budget() {
    let started = Instant::now();
    let done = while_it_speaks(BUDGET, BUDGET, async {
        for _ in 0..20 {
            tokio::time::sleep(Duration::from_secs(60)).await;
            current().expect("the work runs under a heartbeat").beat();
        }
        "unpacked"
    })
    .await;
    assert_eq!(done, Some("unpacked"));
    assert!(
        started.elapsed() > BUDGET * 3,
        "it has to outlive the budget"
    );
}

/// The same through a real child, which is the only thing that proves the executor's pipes reach
/// the budget at all.
#[cfg(unix)]
#[tokio::test]
async fn a_real_childs_output_is_what_counts() {
    use shall::core::executor::{ChildStdin, ExecutionLayer, RawExecutor};
    let budget = Duration::from_secs(3);
    let layer = RawExecutor::with_idle(ChildStdin::Closed, None);
    let script = "for i in 1 2 3 4 5 6 7 8 9 10; do echo tick; sleep 0.5; done";
    let args = ["-c".to_string(), script.to_string()];
    let env = std::collections::HashMap::new();
    let started = Instant::now();
    let out = while_it_speaks(budget, budget, layer.execute("sh", &args, &env))
        .await
        .expect("a child that is still printing has not hung")
        .unwrap();
    assert!(out.status.success());
    assert!(started.elapsed() > budget, "it has to outlive the budget");
}
