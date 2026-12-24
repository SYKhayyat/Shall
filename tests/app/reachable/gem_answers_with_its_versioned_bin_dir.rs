use super::*;

/// gem's executable directory carries the Ruby ABI/version segment, so a constant
/// `.../gem/ruby/bin` is never where the launchers are; the tool's own answer is.
#[tokio::test]
async fn gem_answers_with_its_versioned_bin_dir() {
    let dir = Path::new(SANDBOX)
        .join(".local")
        .join("share")
        .join("gem")
        .join("ruby")
        .join("3.3.0")
        .join("bin");
    let (exec, cfg) = mocked(&[("gem env executables", &dir.display().to_string())]);
    assert_eq!(user_bin_dirs("gem", &cfg, &exec).await, vec![dir]);
}
