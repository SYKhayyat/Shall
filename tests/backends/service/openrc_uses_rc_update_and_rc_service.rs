use super::*;

#[test]
fn openrc_uses_rc_update_and_rc_service() {
    let p = shipped("openrc");
    assert_eq!(
        p.plan(ServiceAction::Enable, "sshd"),
        vec![(
            ServiceAction::Enable,
            vec![
                "rc-update".to_string(),
                "add".into(),
                "sshd".into(),
                "default".into()
            ]
        )]
    );
    assert_eq!(
        p.plan(ServiceAction::Start, "sshd"),
        vec![(
            ServiceAction::Start,
            vec!["rc-service".to_string(), "sshd".into(), "start".into()]
        )]
    );
}

/// `rc-status --servicelist` prints a `Runlevel: default` header between runlevel sections;
/// the old pattern took its first word as a running service.
#[test]
fn openrc_lists_the_services_and_not_the_runlevel_headers() {
    let p = shipped("openrc");
    let listing = "Runlevel: default\n\
                    sshd                                                    [  started  ]\n\
                    cron                                                    [  started  ]\n\
                    Dynamic Runlevel: hotplugged\n\
                    Dynamic Runlevel: needed/wanted\n\
                    Dynamic Runlevel: manual\n";
    let names: Vec<String> = p.parse_list(listing).into_iter().map(|s| s.name).collect();
    assert_eq!(names, vec!["sshd".to_string(), "cron".to_string()]);
}
