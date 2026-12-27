use super::*;
use shall::core::executor::DryRunOutput;

/// Managers translate their labels and prose with the locale, and the parsers match the C-locale
/// words (`Depends On`, `is not owned by any package`). Pinning the *message* locale is what
/// keeps those words stable — and only the message locale: `LC_ALL=C` also switched the
/// character encoding, so every non-ASCII name and description the manager printed was no
/// longer the bytes the machine holds.
#[tokio::test]
async fn every_spawn_pins_the_c_locale() {
    let (e, mock) = wired();
    mock.set_response("pacman -Si jq", Ok(DryRunOutput::default().into()));
    let _ = e.run("pacman", &["-Si", "jq"], false).await;
    let env = mock.last_env.lock().await.clone();
    assert_eq!(env.get("LC_MESSAGES").map(String::as_str), Some("C"));
    // An inherited `LC_ALL` or `LANGUAGE` outranks `LC_MESSAGES`, and the env map can only add
    // variables — so both are emptied rather than left to the caller.
    assert_eq!(env.get("LC_ALL").map(String::as_str), Some(""));
    assert_eq!(env.get("LANGUAGE").map(String::as_str), Some(""));
    // The character encoding is the caller's: no `LC_CTYPE` and no `LC_ALL=C` override.
    assert!(
        !env.contains_key("LC_CTYPE") && !env.contains_key("LANG"),
        "the character encoding was pinned too: {env:?}"
    );
}
