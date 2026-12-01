use std::ffi::OsString;

pub const CHILD_ENVIRONMENT_DEFAULTS: [(&str, &str); 1] = [("ELECTRON_OZONE_PLATFORM_HINT", "auto")];

pub fn child_environment_defaults_missing_from(variable: impl Fn(&str) -> Option<OsString>) -> Vec<(&'static str, &'static str)> {
    CHILD_ENVIRONMENT_DEFAULTS.into_iter().filter(|(name, _)| variable(name).is_none()).collect()
}

pub fn set_child_environment_defaults() {
    for (name, value) in child_environment_defaults_missing_from(|name| std::env::var_os(name)) {
        // Safety: single threaded
        unsafe { std::env::set_var(name, value) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_inherited_value_is_kept_and_a_missing_one_gets_the_default() {
        assert_eq!(child_environment_defaults_missing_from(|_| None), [("ELECTRON_OZONE_PLATFORM_HINT", "auto")]);
        assert_eq!(child_environment_defaults_missing_from(|_| Some(OsString::from("x11"))), []);
    }
}
