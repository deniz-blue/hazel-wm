use crate::lua::typedefs::signature::signature_name;

#[derive(Clone, Copy, Debug)]
pub struct EventList {
    pub signatures: &'static [&'static str],
    pub takes_any_name: bool,
}

impl EventList {
    pub const fn only(signatures: &'static [&'static str]) -> Self {
        Self { signatures, takes_any_name: false }
    }

    pub const fn and_any_name(signatures: &'static [&'static str]) -> Self {
        Self { signatures, takes_any_name: true }
    }

    pub fn names(&self) -> impl Iterator<Item = &'static str> {
        self.signatures.iter().map(|signature| signature_name(signature))
    }

    pub fn check(&self, owner: &str, event_name: &str) -> mlua::Result<()> {
        if self.takes_any_name || self.names().any(|name| name == event_name) {
            return Ok(());
        }
        let names: Vec<_> = self.names().collect();
        Err(mlua::Error::external(format!("{owner} has no {event_name:?} event; its events are {}", names.join(", "))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EVENTS: EventList = EventList::only(&["opened(window: Window)", "moved(from: Point, to: Point)"]);

    #[test]
    fn an_event_list_checks_names_and_lists_them_in_its_error() {
        assert!(EVENTS.check("a thing", "moved").is_ok());
        let error = EVENTS.check("a thing", "closed").unwrap_err().to_string();
        assert!(error.contains("a thing has no \"closed\" event; its events are opened, moved"), "{error}");
        assert!(EventList::and_any_name(EVENTS.signatures).check("wm", "closed").is_ok());
    }
}
