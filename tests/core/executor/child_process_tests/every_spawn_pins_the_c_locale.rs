use super::*;
use shall::core::executor::DryRunOutput;

/// Managers translate their labels and prose with the locale, and the parsers match the C-locale
/// words (`Depends On`, `is not owned by any package`). Pinning LC_ALL on every spawn is what
/// keeps those words stable.
#[tokio::test]
async fn every_spawn_pins_the_c_locale() {
    let (e, mock) = wired();
    mock.set_response("pacman -Si jq", Ok(DryRunOutput::default().into()));
    let _ = e.run("pacman", &["-Si", "jq"], false).await;
    let env = mock.last_env.lock().await.clone();
    assert_eq!(env.get("LC_ALL").map(String::as_str), Some("C"));
}
