use super::*;

#[test]
fn history_strips_a_channel_prefix() {
    // `conda install conda-forge::numpy` records the channel-qualified spec; `conda list
    // --json` names the same install `numpy`, and the two must agree.
    let input = r#"{
      "name": "base",
      "channels": ["conda-forge"],
      "dependencies": [
        "conda-forge::numpy",
        "conda-forge/linux-64::pandas",
        "conda-forge::python=3.13",
        "pip"
      ],
      "prefix": "/opt/conda"
    }"#;
    let names: Vec<String> = parse_conda_history(input)
        .expect("this fixture parses")
        .into_iter()
        .map(|p| p.name)
        .collect();
    assert_eq!(names, vec!["numpy", "pandas", "python", "pip"]);
}
