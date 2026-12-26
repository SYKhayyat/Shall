use super::*;

fn plan_at(destination: &str) -> TreePlan {
    TreePlan {
        placements: vec![Placement {
            source: PathBuf::from("source"),
            destination: PathBuf::from(destination),
            relative: PathBuf::from("name"),
        }],
        ..Default::default()
    }
}

/// Two trees claiming `C:\t\a` and `c:\t\A` claim one destination on Windows, so the refusal
/// named in U25 must fire there; a case-sensitive filesystem keeps them apart.
#[test]
fn a_case_only_difference_in_a_destination_is_one_conflict() {
    let clashes = conflicting_destinations(&[
        ("a".into(), plan_at(r"C:\t\a")),
        ("b".into(), plan_at(r"c:\t\A")),
    ]);
    if cfg!(windows) {
        assert_eq!(clashes.len(), 1, "{clashes:?}");
        let trees = clashes.values().next().unwrap();
        assert_eq!(trees, &vec!["a".to_string(), "b".to_string()]);
    } else {
        assert_eq!(clashes.len(), 2, "{clashes:?}");
    }
}
