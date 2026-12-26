use super::*;

/// An absolute `$HOME` (or `%USERPROFILE%`) answers when the user database has no entry for the
/// running UID: the identity is already known from the process itself (C54).
#[test]
fn the_current_account_uses_an_absolute_env_home_without_a_passwd_entry() {
    #[cfg(unix)]
    {
        let home = PathBuf::from("/home/app");
        let account = shall::core::account::account_from_identity(
            12345,
            12345,
            None,
            Some(home.as_path()),
        )
        .expect("an absolute env home answers even with no passwd entry");
        assert_eq!(account.home(), home.as_path());
        assert_eq!(account.name(), "12345");

        // A relative home is not a home, exactly as for the passwd answer.
        assert!(
            shall::core::account::account_from_identity(
                12345,
                12345,
                None,
                Some(Path::new("relative/home")),
            )
            .is_none()
        );
        assert!(shall::core::account::account_from_identity(12345, 12345, None, None).is_none());

        // A name from `USER`/`LOGNAME` is used when there is one.
        let named = shall::core::account::account_from_identity(
            12345,
            12345,
            Some("app"),
            Some(home.as_path()),
        )
        .unwrap();
        assert_eq!(named.name(), "app");
    }
    #[cfg(windows)]
    {
        // On Windows the identity is a SID that only the user database answers, so there is
        // no fallback built from the environment; `Account::current()` keeps its answer.
        assert!(shall::core::account::account_from_identity(
            1,
            1,
            Some("app"),
            Some(Path::new("C:/Users/app")),
        )
        .is_none());
    }
}
