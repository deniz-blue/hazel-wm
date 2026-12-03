use std::{ffi::OsStr, process::Command, time::Duration};

use tracing::{info, warn};

use super::run_to_completion;

const TIMEOUT: Duration = Duration::from_secs(2);

const SYSTEMD_COMMAND: [&str; 3] = ["systemctl", "--user", "set-environment"];
const SYSTEMD_UNSET_COMMAND: [&str; 3] = ["systemctl", "--user", "unset-environment"];
const DBUS_COMMAND: [&str; 1] = ["dbus-update-activation-environment"];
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
    if let Some(0) = completed.report.code {
        Ok(())
    } else {
        let stderr = String::from_utf8_lossy(&completed.stderr);
        Err(format!("{program}: {}", stderr.lines().next().unwrap_or("failed")))
    }
}

fn import_environment_with(systemd: &[&str], dbus: &[&str], variables: &[(String, String)]) -> Vec<String> {
    if variables.is_empty() {
        return Vec::new();
    }
    let arguments = assignments(variables);
    [systemd, dbus].into_iter().filter_map(|base| run_with_arguments(base, &arguments).err()).collect()
}

pub fn import_environment(variables: &[(String, String)]) -> Vec<String> {
    import_environment_with(&SYSTEMD_COMMAND, &DBUS_COMMAND, variables)
}

fn withdraw_environment_with(systemd_unset: &[&str], dbus: &[&str], portal_stop: &[&str], names: &[String]) -> Vec<String> {
    if names.is_empty() {
        return Vec::new();
    }
    let emptied: Vec<(String, String)> = names.iter().map(|name| (name.clone(), String::new())).collect();
    [run_with_arguments(systemd_unset, names), run_with_arguments(dbus, &assignments(&emptied)), run_with_arguments(portal_stop, &[])]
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
}

impl PublishedSessionEnvironment {
    pub fn publish(socket_name: &OsStr) -> Self {
        let variables = session_variables(&socket_name.to_string_lossy(), std::env::var("XDG_CURRENT_DESKTOP").ok());
        for (name, value) in &variables {
            // Safety: single threaded
            unsafe { std::env::set_var(name, value) };
        }
        let failures = import_environment(&variables);
        for failure in &failures {
            warn!("Could not push the session environment: {failure}");
        }
        if failures.is_empty() {
            info!("Pushed {} to systemd and dbus", assignments(&variables).join(" "));
        }
        Self { names: variables.into_iter().map(|(name, _)| name).collect() }
    }

    pub fn withdraw(self) {
        for failure in withdraw_environment_with(&SYSTEMD_UNSET_COMMAND, &DBUS_COMMAND, &PORTAL_STOP_COMMAND, &self.names) {
            warn!("Could not withdraw the session environment: {failure}");
        }
    }
}

#[cfg(test)]
mod tests {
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

    #[test]
    fn both_commands_get_every_assignment() {
        let dir = std::env::temp_dir().join(format!("hazel-session-env-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("log");
        let script = format!("echo \"$0 $*\" >> {}", log.display());
        let logging = |name: &str| ["sh".to_owned(), "-c".to_owned(), script.clone(), name.to_owned()];
        let (first, second) = (logging("first"), logging("second"));
        let failures = import_environment_with(&borrowed(&first), &borrowed(&second), &vars());
        assert_eq!(failures, [] as [String; 0]);
        let logged = std::fs::read_to_string(&log).unwrap();
        assert_eq!(logged, "first WAYLAND_DISPLAY=wayland-9 DISPLAY=:3\nsecond WAYLAND_DISPLAY=wayland-9 DISPLAY=:3\n");
        std::fs::remove_dir_all(dir).unwrap();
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
    fn withdrawing_unsets_in_systemd_empties_in_dbus_then_stops_the_portal() {
        let dir = std::env::temp_dir().join(format!("hazel-session-withdraw-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("log");
        let script = format!("echo \"$0 $*\" >> {}", log.display());
        let logging = |name: &str| ["sh".to_owned(), "-c".to_owned(), script.clone(), name.to_owned()];
        let (systemd, dbus, portal) = (logging("unset"), logging("dbus"), logging("portal"));
        let names = ["WAYLAND_DISPLAY".to_owned(), "XDG_SESSION_TYPE".to_owned()];
        assert_eq!(withdraw_environment_with(&borrowed(&systemd), &borrowed(&dbus), &borrowed(&portal), &names), [] as [String; 0]);
        let logged = std::fs::read_to_string(&log).unwrap();
        assert_eq!(logged, "unset WAYLAND_DISPLAY XDG_SESSION_TYPE\ndbus WAYLAND_DISPLAY= XDG_SESSION_TYPE=\nportal \n");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn nothing_runs_without_variables() {
        assert_eq!(import_environment_with(&["/nonexistent"], &["/nonexistent"], &[]), [] as [String; 0]);
    }
}
