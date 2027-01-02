use std::time::Duration;

use smithay::{
    desktop::{layer_map_for_output, utils::send_frames_surface_tree},
    utils::IsAlive,
};

use crate::compositor::{Hazel, state::HazelCompositor};

impl Hazel {
    pub fn prepare_frame(&mut self) {
        let now_ms = self.start_time.elapsed().as_secs_f64() * 1000.0;
        self.compositor.frame_clock.advance_to(now_ms);
        self.step_pointer_animations();
        self.refocus_pointers_on_outputs_that_slid();
    }
}

impl HazelCompositor {
    pub fn send_frame_callbacks(&self, output: &smithay::output::Output) {
        let time = Duration::from(self.presentation_clock.now());
        self.send_pointer_surface_frame_callbacks(output);
        if self.session_lock.is_active() {
            if let Some(lock_surface) = self.session_lock.surface_on(output) {
                send_frames_surface_tree(lock_surface.wl_surface(), output, time, Some(Duration::ZERO), |_, _| Some(output.clone()));
            }
            return;
        }
        for window in self.space.elements().filter(|window| self.does_output_pace_window(output, window)).chain(self.hidden_windows_still_shown().iter()) {
            window.send_frame(output, time, Some(Duration::ZERO), |_, _| Some(output.clone()));
        }
        self.send_layer_frame_callbacks(output);
    }

    fn send_layer_frame_callbacks(&self, output: &smithay::output::Output) {
        let time = Duration::from(self.presentation_clock.now());
        for layer in layer_map_for_output(output).layers() {
            if layer.alive() {
                layer.send_frame(output, time, Some(Duration::ZERO), |_, _| Some(output.clone()));
            }
        }
    }
}
