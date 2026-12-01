use std::time::Duration;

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
    core::{Hazel, outputs::is_output_drawn},
};

impl Hazel {
    pub(super) fn render_tty_output(&mut self, node: DrmNode, crtc: crtc::Handle, generation: u64, handle: &LoopHandle<Hazel>) {
        if !matches!(self.backend, Backend::Udev(_)) {
            return;
        }
        self.prepare_frame();
        let Backend::Udev(tty) = &mut self.backend else { return };

        let Some(device) = tty.output_devices.get_mut(&node) else {
            return;
        };
        let Some(surface) = device.surfaces.get_mut(&crtc) else {
            return;
        };

        let output = surface.output.clone();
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
        }

        self.compositor.send_frame_callbacks(&output);

        if queued {
            info!("Flip on {} ({} elements)", output.name(), elements.len());
            return;
        }

        if let Some(refresh) = output.current_mode().map(|m| m.refresh) {
            let interval = Duration::from_micros(1_000_000 / refresh as u64);
            let timer = Timer::from_duration(interval);
            let h = handle.clone();
            let _ = handle.insert_source(timer, move |_, (), state: &mut Hazel| {
                state.render_tty_output(node, crtc, generation, &h);
                TimeoutAction::Drop
            });
        }
    }
}
