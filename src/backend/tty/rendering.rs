use std::time::Instant;

use smithay::{
    backend::{
        drm::{DrmNode, compositor::FrameFlags},
        renderer::Renderer,
    },
    output::Output,
    reexports::{
        calloop::{
            LoopHandle,
            timer::{TimeoutAction, Timer},
        },
        drm::control::crtc,
    },
};
use tracing::{debug, error};

use crate::{
    backend::{Backend, tty::HazelTtyBackend},
    compositor::{Hazel, state::HazelCompositor},
    output::{is_output_drawn, refresh_interval},
    stall_log::{self, Wakeup, Work},
};

impl HazelTtyBackend {
    pub fn serve_virtual_output_captures(&mut self, compositor: &mut HazelCompositor, output: &Output, is_main: bool) {
        let mut renderer = match self.gpu_manager.single_renderer(&self.primary_gpu) {
            Ok(renderer) => renderer,
            Err(e) => {
                error!("No renderer to draw {}: {e}", output.name());
                return;
            }
        };
        compositor.serve_captures(&mut renderer, output, is_main);
        if let Err(e) = renderer.cleanup_texture_cache() {
            error!("Could not clean up the texture cache: {e}");
        }
    }
}

impl Hazel {
    pub(super) fn render_tty_output(&mut self, node: DrmNode, crtc: crtc::Handle, generation: u64, handle: &LoopHandle<Self>) {
        let Some(output) = self.backend.as_tty().and_then(|tty| tty.output_on(node, crtc)) else { return };
        stall_log::warn_if_slow(Work::OutputRender(&output), || self.draw_tty_output(node, crtc, generation, &output, handle));
    }

    fn draw_tty_output(&mut self, node: DrmNode, crtc: crtc::Handle, generation: u64, output: &Output, handle: &LoopHandle<Self>) {
        self.prepare_frame();
        self.apply_commits_timed_for_next_refresh(output);
        let is_main = self.main_output().as_ref() == Some(output);
        let Backend::Udev(tty) = &mut self.backend else { return };

        let Some(device) = tty.output_devices.get_mut(&node) else {
            return;
        };
        let Some(surface) = device.surfaces.get_mut(&crtc) else {
            return;
        };

        if !surface.frames.is_current(generation) || !is_output_drawn(output) || !device.drm.is_active() {
            return;
        }

        let render_node = device.render_node.unwrap_or(tty.primary_gpu);
        let Ok(mut renderer) = tty.gpu_manager.single_renderer(&render_node) else {
            return;
        };

        let elements = self.compositor.output_elements(&mut renderer, output, true);

        let clear_color = self.compositor.backdrop_color();
        let queued = match surface.compositor.render_frame::<_, _>(&mut renderer, &elements, clear_color, FrameFlags::DEFAULT) {
            Ok(result) if !result.is_empty => surface
                .compositor
                .queue_frame(self.compositor.take_presentation_feedback(output))
                .inspect_err(|e| error!("Could not queue a frame on {}: {e}", output.name()))
                .is_ok(),
            Ok(_) => false,
            Err(e) => {
                error!("Could not render a frame for {}: {e}", output.name());
                false
            }
        };
        if queued {
            surface.frames.frame_queued(Instant::now());
            debug!("Flip on {} ({} elements)", output.name(), elements.len());
        }

        self.compositor.serve_captures(&mut renderer, output, is_main);
        self.latch_fifo_barriers(output);
        self.compositor.send_frame_callbacks(output);

        if queued {
            return;
        }

        let timer = Timer::from_duration(refresh_interval(output));
        let h = handle.clone();
        let output = output.clone();
        let _ = handle.insert_source(timer, move |due, (), state: &mut Self| {
            stall_log::warn_if_late(Wakeup::RedrawTimer(&output), due.elapsed());
            state.release_latched_fifo_barriers(&output);
            state.render_tty_output(node, crtc, generation, &h);
            TimeoutAction::Drop
        });
    }
}
