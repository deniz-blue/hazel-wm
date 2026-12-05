use std::{ffi::OsStr, process::Command, time::Duration};

use rustix::process::Signal;
use tracing::{info, warn};

use crate::processes::{Processes, run_to_completion};

const TIMEOUT: Duration = Duration::from_secs(2);

const SYSTEMD_COMMAND: [&str; 3] = ["systemctl", "--user", "set-environment"];
const SYSTEMD_UNSET_COMMAND: [&str; 3] = ["systemctl", "--user", "unset-environment"];
const DBUS_COMMAND: [&str; 1] = ["dbus-update-activation-environment"];
// systemd makes units for new autostart files only on a reload, and the user manager can outlive a login.
const DAEMON_RELOAD_COMMAND: [&str; 3] = ["systemctl", "--user", "daemon-reload"];
const SYSTEMCTL_USER_COMMAND: [&str; 2] = ["systemctl", "--user"];
// A session that ends without quitting leaves its units up or dead, and starting an active target brings none of them back.
const SESSION_TARGET_START_SCRIPT: &str = r#""$@" stop graphical-session.target; "$@" start hazel-session.target"#;
const SESSION_TARGET_STOP_COMMAND: [&str; 4] = ["systemctl", "--user", "stop", "hazel-session.target"];
// xdg-desktop-portal reads XDG_CURRENT_DESKTOP once at start to pick its backends, and outlives the session.
const PORTAL_STOP_COMMAND: [&str; 4] = ["systemctl", "--user", "stop", "xdg-desktop-portal.service"];
const DEFAULT_DESKTOP_NAME: &str = "hazel";

pub fn is_valid_name(name: &str) -> bool {
    let mut chars = name.chars();
    chars.next().is_some_and(|first| first.is_ascii_alphabetic() || first == '_') && chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn assignments(variables: &[(String, String)]) -> Vec<String> {
    variables.iter().map(|(name, value)| format!("{name}={value}")).collect()
}

fn run_with_arguments(base: &[&str], arguments: &[String]) -> Result<(), String> {
    let (program, fixed) = base.split_first().ok_or("empty command")?;
    let mut command = Command::new(program);
    command.args(fixed);
    command.args(arguments);
    let completed = run_to_completion(command, Some(TIMEOUT)).map_err(|e| format!("{program}: {e}"))?;
    if completed.report.timed_out {
        return Err(format!("{program}: no answer after {} ms", TIMEOUT.as_millis()));
    }
    if completed.report.code == Some(0) {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&completed.stderr);
        Err(format!("{program}: {}", stderr.lines().next().unwrap_or("failed")))
    }
}

fn import_environment_with(systemd: &[&str], dbus: &[&str], variables: &[(String, String)]) -> Vec<String> {
    if variables.is_empty() {
        return vec![];
    }
    let arguments = assignments(variables);
    [systemd, dbus].into_iter().filter_map(|base| run_with_arguments(base, &arguments).err()).collect()
}

pub fn import_environment(variables: &[(String, String)]) -> Vec<String> {
    import_environment_with(&SYSTEMD_COMMAND, &DBUS_COMMAND, variables)
}

fn session_target_start_command(systemctl: &[&str]) -> Command {
    let mut command = Command::new("sh");
    command.args(["-c", SESSION_TARGET_START_SCRIPT, "sh"]).args(systemctl);
    command
}

struct PublishOutcome {
    environment_import_failures: Vec<String>,
    session_target_failures: Vec<String>,
    session_target_starter: Option<u32>,
}

fn publish_with(
    systemd: &[&str],
    dbus: &[&str],
    daemon_reload: &[&str],
    systemctl: &[&str],
    variables: &[(String, String)],
    processes: &mut Processes,
) -> PublishOutcome {
    let environment_import_failures = import_environment_with(systemd, dbus, variables);
    let mut session_target_failures: Vec<String> = run_with_arguments(daemon_reload, &[]).err().into_iter().collect();
    let session_target_starter =
        processes.spawn_with_shared_stderr(session_target_start_command(systemctl)).map_err(|e| session_target_failures.push(format!("sh: {e}"))).ok();
    PublishOutcome { environment_import_failures, session_target_failures, session_target_starter }
}

fn withdraw_with(systemd_unset: &[&str], dbus: &[&str], target_stop: &[&str], portal_stop: &[&str], names: &[String]) -> Vec<String> {
    if names.is_empty() {
        return vec![];
    }
    let emptied: Vec<(String, String)> = names.iter().map(|name| (name.clone(), String::new())).collect();
    [
        run_with_arguments(systemd_unset, names),
        run_with_arguments(dbus, &assignments(&emptied)),
        run_with_arguments(target_stop, &[]),
        run_with_arguments(portal_stop, &[]),
    ]
    .into_iter()
    .filter_map(Result::err)
    .collect()
}

fn session_variables(socket_name: &str, current_desktop: Option<String>) -> Vec<(String, String)> {
    let desktop = current_desktop.filter(|name| !name.is_empty()).unwrap_or_else(|| DEFAULT_DESKTOP_NAME.to_owned());
    vec![
        ("WAYLAND_DISPLAY".to_owned(), socket_name.to_owned()),
        ("XDG_CURRENT_DESKTOP".to_owned(), desktop),
        ("XDG_SESSION_TYPE".to_owned(), "wayland".to_owned()),
    ]
}

pub struct PublishedSessionEnvironment {
    names: Vec<String>,
    session_target_starter: Option<u32>,
}

impl PublishedSessionEnvironment {
    pub fn publish(socket_name: &OsStr, processes: &mut Processes) -> Self {
        let variables = session_variables(&socket_name.to_string_lossy(), std::env::var("XDG_CURRENT_DESKTOP").ok());
        for (name, value) in &variables {
            // Safety: single threaded
            unsafe { std::env::set_var(name, value) };
        }
        let outcome = publish_with(&SYSTEMD_COMMAND, &DBUS_COMMAND, &DAEMON_RELOAD_COMMAND, &SYSTEMCTL_USER_COMMAND, &variables, processes);
        for failure in &outcome.environment_import_failures {
            warn!("Could not push the session environment: {failure}");
        }
        if outcome.environment_import_failures.is_empty() {
            info!("Pushed {} to systemd and dbus", assignments(&variables).join(" "));
        }
        for failure in &outcome.session_target_failures {
            warn!("Could not start the session target: {failure}");
        }
        Self { names: variables.into_iter().map(|(name, _)| name).collect(), session_target_starter: outcome.session_target_starter }
    }

    fn cancel_session_target_start(&self, processes: &Processes) {
        if let Some(starter) = self.session_target_starter {
            processes.signal(starter, Signal::TERM);
        }
    }

    pub fn withdraw(self, processes: &Processes) {
        self.cancel_session_target_start(processes);
        for failure in withdraw_with(&SYSTEMD_UNSET_COMMAND, &DBUS_COMMAND, &SESSION_TARGET_STOP_COMMAND, &PORTAL_STOP_COMMAND, &self.names) {
            warn!("Could not withdraw the session environment: {failure}");
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{path::PathBuf, time::Instant};

    use super::*;

    fn vars() -> Vec<(String, String)> {
        vec![("WAYLAND_DISPLAY".to_owned(), "wayland-9".to_owned()), ("DISPLAY".to_owned(), ":3".to_owned())]
    }

    fn borrowed(args: &[String]) -> Vec<&str> {
        args.iter().map(String::as_str).collect()
    }

    #[test]
    fn names_follow_the_environment_variable_rules() {
        assert!(is_valid_name("WAYLAND_DISPLAY"));
        assert!(is_valid_name("_x1"));
        assert!(!is_valid_name(""));
        assert!(!is_valid_name("1X"));
        assert!(!is_valid_name("A=B"));
        assert!(!is_valid_name("-h"));
    }

    struct CommandLog {
        dir: PathBuf,
    }

    impl CommandLog {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("hazel-session-{name}-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            Self { dir }
        }

        fn command(&self, name: &str) -> [String; 4] {
            let script = format!("echo \"$0 $*\" >> {}", self.dir.join("log").display());
            ["sh".to_owned(), "-c".to_owned(), script, name.to_owned()]
        }

        fn take(self) -> String {
            let logged = std::fs::read_to_string(self.dir.join("log")).unwrap();
            std::fs::remove_dir_all(self.dir).unwrap();
            logged
        }
    }

    #[test]
    fn both_commands_get_every_assignment() {
        let log = CommandLog::new("import");
        let (first, second) = (log.command("first"), log.command("second"));
        let failures = import_environment_with(&borrowed(&first), &borrowed(&second), &vars());
        assert_eq!(failures, [] as [String; 0]);
        assert_eq!(log.take(), "first WAYLAND_DISPLAY=wayland-9 DISPLAY=:3\nsecond WAYLAND_DISPLAY=wayland-9 DISPLAY=:3\n");
    }

    fn wait_for_exit(processes: &mut Processes, pid: u32) {
        for _ in 0..1000 {
            processes.poll(Instant::now());
            if !processes.is_running(pid) {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("process {pid} is still running");
    }

    #[test]
    fn publishing_imports_reloads_then_stops_the_graphical_session_and_starts_the_target() {
        let log = CommandLog::new("publish");
        let (systemd, dbus, reload, systemctl) = (log.command("set"), log.command("dbus"), log.command("reload"), log.command("systemctl"));
        let mut processes = Processes::default();
        let outcome = publish_with(&borrowed(&systemd), &borrowed(&dbus), &borrowed(&reload), &borrowed(&systemctl), &vars(), &mut processes);
        assert_eq!(outcome.environment_import_failures, [] as [String; 0]);
        assert_eq!(outcome.session_target_failures, [] as [String; 0]);
        wait_for_exit(&mut processes, outcome.session_target_starter.unwrap());
        assert_eq!(
            log.take(),
            "set WAYLAND_DISPLAY=wayland-9 DISPLAY=:3\ndbus WAYLAND_DISPLAY=wayland-9 DISPLAY=:3\nreload \n\
             systemctl stop graphical-session.target\nsystemctl start hazel-session.target\n"
        );
    }

    #[test]
    fn the_target_is_still_started_when_everything_before_it_fails() {
        let log = CommandLog::new("publish-failing");
        let failing = ["sh", "-c", "echo no bus >&2; exit 1", "x"];
        let script = format!("echo \"$*\" >> {}; [ \"$1\" = start ]", log.dir.join("log").display());
        let mut processes = Processes::default();
        let outcome = publish_with(&failing, &failing, &failing, &["sh", "-c", &script, "systemctl"], &vars(), &mut processes);
        assert_eq!(outcome.environment_import_failures, ["sh: no bus", "sh: no bus"]);
        assert_eq!(outcome.session_target_failures, ["sh: no bus"]);
        wait_for_exit(&mut processes, outcome.session_target_starter.unwrap());
        assert_eq!(log.take(), "stop graphical-session.target\nstart hazel-session.target\n");
    }

    #[test]
    fn a_slow_stop_holds_up_neither_publishing_nor_quitting_and_quitting_cancels_the_start() {
        let log = CommandLog::new("publish-slow");
        let quiet = ["true"];
        let script = format!("echo \"$1\" >> {}; [ \"$1\" = start ] || exec sleep 30", log.dir.join("log").display());
        let mut processes = Processes::default();
        let outcome = publish_with(&quiet, &quiet, &quiet, &["sh", "-c", &script, "systemctl"], &vars(), &mut processes);
        let starter = outcome.session_target_starter.unwrap();
        while !log.dir.join("log").exists() {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(processes.is_running(starter));
        PublishedSessionEnvironment { names: vec![], session_target_starter: Some(starter) }.cancel_session_target_start(&processes);
        wait_for_exit(&mut processes, starter);
        assert_eq!(log.take(), "stop\n");
    }

    #[test]
    fn a_missing_program_and_a_failing_one_are_both_reported() {
        let failing = ["sh", "-c", "echo no bus >&2; exit 1", "x"];
        let failures = import_environment_with(&["/nonexistent/systemctl"], &failing, &vars());
        assert_eq!(failures.len(), 2);
        assert!(failures[0].starts_with("/nonexistent/systemctl"));
        assert_eq!(failures[1], "sh: no bus");
    }

    #[test]
    fn the_session_names_hazel_unless_a_desktop_is_already_set() {
        let names = |variables: Vec<(String, String)>| variables.into_iter().map(|(name, value)| format!("{name}={value}")).collect::<Vec<_>>();
        assert_eq!(names(session_variables("wayland-1", None)), ["WAYLAND_DISPLAY=wayland-1", "XDG_CURRENT_DESKTOP=hazel", "XDG_SESSION_TYPE=wayland"]);
        assert_eq!(names(session_variables("wayland-1", Some("sway:wlroots".to_owned())))[1], "XDG_CURRENT_DESKTOP=sway:wlroots");
        assert_eq!(names(session_variables("wayland-1", Some(String::new())))[1], "XDG_CURRENT_DESKTOP=hazel");
    }

    #[test]
    fn withdrawing_unsets_in_systemd_empties_in_dbus_then_stops_the_target_and_the_portal() {
        let log = CommandLog::new("withdraw");
        let (systemd, dbus, target, portal) = (log.command("unset"), log.command("dbus"), log.command("target"), log.command("portal"));
        let names = ["WAYLAND_DISPLAY".to_owned(), "XDG_SESSION_TYPE".to_owned()];
        let failures = withdraw_with(&borrowed(&systemd), &borrowed(&dbus), &borrowed(&target), &borrowed(&portal), &names);
        assert_eq!(failures, [] as [String; 0]);
        assert_eq!(log.take(), "unset WAYLAND_DISPLAY XDG_SESSION_TYPE\ndbus WAYLAND_DISPLAY= XDG_SESSION_TYPE=\ntarget \nportal \n");
    }

    #[test]
    fn nothing_runs_without_variables() {
        assert_eq!(import_environment_with(&["/nonexistent"], &["/nonexistent"], &[]), [] as [String; 0]);
    }
}
