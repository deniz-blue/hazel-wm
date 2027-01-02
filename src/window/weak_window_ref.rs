use std::hash::{Hash, Hasher};

use smithay::desktop::{WeakWindow, Window};

use crate::window::shell_window::ShellWindow;

#[derive(Clone, Debug)]
pub struct WeakWindowRef {
    id: u64,
    window: WeakWindow,
}

impl WeakWindowRef {
    pub fn new(window: &Window) -> Self {
        Self { id: window.lua_id(), window: window.downgrade() }
    }

    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn upgrade(&self) -> Option<Window> {
        self.window.upgrade()
    }

    pub fn refers_to(&self, window: &Window) -> bool {
        self.id == window.lua_id()
    }
}

impl PartialEq for WeakWindowRef {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for WeakWindowRef {}

impl Hash for WeakWindowRef {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}
