use super::*;

#[test]
fn a_module_that_cannot_be_read_is_not_reported_as_missing() {
    let tmp = TempDir::new().unwrap();
    let layout = Layout::new(tmp.path().join("cfg"), tmp.path().join("data"));
    std::fs::create_dir_all(layout.modules_dir()).unwrap();
    std::fs::write(layout.modules_dir().join("broken.txt"), b"\xff\xfe\x00bad").unwrap();

    let mut loader = ModuleLoader::new(&layout, &known);
    let err = loader.load("broken", &Origin::argument()).unwrap_err();
    assert!(
        !err.what.contains("no module named"),
        "an unreadable module was reported as missing: {}",
        err
    );
    assert!(err.what.contains("cannot be read"), "{}", err);
    assert!(
        err.origin.file.ends_with("modules/broken.txt"),
        "the read failure does not name the file: {}",
        err.origin
    );
}
