use smithay::{
    backend::drm::{DrmNode, compositor::FrameFlags},
    reexports::{
        calloop::{
            LoopHandle,
            timer::{TimeoutAction, Timer},
        },
        drm::control::crtc,
    },
};
use tracing::info;

use crate::{
    backend::Backend,
    core::{
        Hazel,
        output::{is_output_drawn, refresh_interval},
    },
};

impl Hazel {
    pub(super) fn render_tty_output(&mut self, node: DrmNode, crtc: crtc::Handle, generation: u64, handle: &LoopHandle<Self>) {
        if !matches!(self.backend, Backend::Udev(_)) {
            return;
        }
        self.prepare_frame();
        let Some(output) = self.backend.as_tty().and_then(|tty| tty.output_on(node, crtc)) else { return };
        self.apply_commits_timed_for_next_refresh(&output);
        let is_main = self.main_output().as_ref() == Some(&output);
        let Backend::Udev(tty) = &mut self.backend else { return };

        let Some(device) = tty.output_devices.get_mut(&node) else {
            return;
        };
        let Some(surface) = device.surfaces.get_mut(&crtc) else {
            return;
        };

        if surface.render_generation != generation || !is_output_drawn(&output) {
            return;
        }

        let render_node = device.render_node.unwrap_or(tty.primary_gpu);
        let Ok(mut renderer) = tty.gpu_manager.single_renderer(&render_node) else {
            return;
        };

        let elements = self.compositor.output_elements(&mut renderer, &output, true);

        let clear_color = self.compositor.backdrop_color();
        let queued = match surface.compositor.render_frame::<_, _>(&mut renderer, &elements, clear_color, FrameFlags::DEFAULT) {
            Ok(result) if !result.is_empty => surface.compositor.queue_frame(()).is_ok(),
            _ => false,
        };
        if queued {
            surface.frame_queued_by_generation = Some(generation);
            info!("Flip on {} ({} elements)", output.name(), elements.len());
        }

        self.compositor.serve_captures(&mut renderer, &output, is_main);
        self.latch_fifo_barriers(&output);
        self.compositor.send_frame_callbacks(&output);

        if queued {
            return;
        }

        let timer = Timer::from_duration(refresh_interval(&output));
        let h = handle.clone();
        let _ = handle.insert_source(timer, move |_, (), state: &mut Self| {
            state.release_latched_fifo_barriers(&output);
            state.render_tty_output(node, crtc, generation, &h);
            TimeoutAction::Drop
        });
    }
}
