use super::*;
use crate::mock_providers::TestKernel;

/// `shall add ./shared/neovim.txt` names a single module file already on disk. It used to be
/// handed to the directory walk as if it were a repo, which found nothing and printed
/// "has nothing to vendor" at exit 0 — the advertised "path to a module file" was a silent
/// no-op. It must land under `modules/` like the raw-file-URL branch does. An adapter or
/// script path keeps its category.
#[tokio::test]
async fn a_local_module_file_is_vendored() {
    let kernel = TestKernel::new().await;
    let root = kernel.tmp.path().to_path_buf();
    let shared = root.join("shared");
    std::fs::create_dir_all(&shared).unwrap();
    let module = shared.join("neovim.txt");
    std::fs::write(&module, "apt:neovim\n").unwrap();

    handle_add(&kernel.app, &module.to_string_lossy(), false, false)
        .await
        .expect("adding a local module file succeeds");
    let landed = root.join("modules/neovim.txt");
    assert!(
        landed.exists(),
        "the local file lands as a module, not a silent no-op"
    );
    assert_eq!(
        std::fs::read_to_string(&landed).unwrap(),
        "apt:neovim\n",
        "the module's content is what was copied"
    );

    let adapters = root.join("theirs").join("adapters");
    std::fs::create_dir_all(&adapters).unwrap();
    let adapter = adapters.join("mine.toml");
    std::fs::write(&adapter, "[backend]\nname = \"mine\"\n").unwrap();
    handle_add(&kernel.app, &adapter.to_string_lossy(), false, false)
        .await
        .expect("adding a local adapter file succeeds");
    assert!(
        root.join("adapters/mine.toml").exists(),
        "an adapter file keeps its category"
    );
}
