pub mod animated;
pub mod easing;
pub mod oklab;
pub mod property;
pub mod spring;
pub mod value;

pub mod lua;
#[cfg(test)]
mod lua_tests;
#[cfg(test)]
mod tests;

#[derive(Clone, Copy, Debug, Default)]
pub struct FrameClock {
    now_ms: f64,
}

impl FrameClock {
    pub const fn now_ms(&self) -> f64 {
        self.now_ms
    }

    pub const fn advance_to(&mut self, now_ms: f64) {
        self.now_ms = self.now_ms.max(now_ms);
    }
}
