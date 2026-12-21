use super::*;

/// Silence is bounded exactly as it was: the budget, and not a second more.
#[tokio::test(start_paused = true)]
async fn one_that_never_spoke_gets_its_budget() {
    let started = Instant::now();
    assert_eq!(
        while_it_speaks(BUDGET, BUDGET, std::future::pending::<()>()).await,
        None
    );
    assert_eq!(started.elapsed().as_secs(), BUDGET.as_secs());
}

/// Having spoken once buys one quiet spell from the last word, not the rest of the hour.
#[tokio::test(start_paused = true)]
async fn one_that_stopped_speaking_gets_one_quiet_spell() {
    let started = Instant::now();
    let done = while_it_speaks(BUDGET, BUDGET, async {
        tokio::time::sleep(Duration::from_secs(200)).await;
        current().unwrap().beat();
        std::future::pending::<()>().await
    })
    .await;
    assert_eq!(done, None);
    assert_eq!(started.elapsed().as_secs(), 500);
}

/// A batch's budget is longer than one quiet spell, and is never cut short by one.
#[tokio::test(start_paused = true)]
async fn a_batch_silent_for_longer_than_one_spell_still_gets_its_whole_budget() {
    let started = Instant::now();
    let done = while_it_speaks(BUDGET * 4, BUDGET, std::future::pending::<()>()).await;
    assert_eq!(done, None);
    assert_eq!(started.elapsed().as_secs(), (BUDGET * 4).as_secs());
}
