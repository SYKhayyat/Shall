//! `run =` is Shall's own arguments, so a found program goes behind `run --` (`#329`), and cron
//! hands its line to `/bin/sh` where Shall hands over words.

use shall::app::schedulers::crontab;

fn run_of(command: &str) -> Result<String, String> {
    let mut read = crontab(
        &format!("0 3 * * * {command}\n"),
        "crontab -l",
        false,
        "cron",
    );
    read.found.remove(0).run()
}

#[test]
fn a_plain_command_is_its_words() {
    assert_eq!(
        run_of("/usr/bin/backup --all").unwrap(),
        "run -- /usr/bin/backup --all"
    );
}

#[test]
fn shell_syntax_goes_to_a_shell_in_the_quote_it_does_not_use() {
    assert_eq!(
        run_of("cd / && make").unwrap(),
        "run -- sh -c 'cd / && make'"
    );
    assert_eq!(
        run_of("echo 'a  b' > x").unwrap(),
        "run -- sh -c \"echo 'a  b' > x\""
    );
}

#[test]
fn what_no_run_can_carry_is_refused_by_name() {
    for command in [r#"echo 'a' "b""#, "mail me%body"] {
        let reason = run_of(command).expect_err(command);
        assert!(!reason.is_empty());
    }
}

/// `run` is a command line: a `$` in it belongs to the shell that runs it, so the file gives
/// the character back unchanged.
#[test]
fn a_dollar_is_left_for_the_shell_that_runs_the_command() {
    let read = crontab("0 3 * * * echo $HOME\n", "crontab -l", false, "cron");
    assert_eq!(read.found[0].run().unwrap(), "run -- sh -c 'echo $HOME'");
}
