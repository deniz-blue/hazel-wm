use std::{cell::Cell, error::Error as StdError, rc::Rc, time::Instant};

use smithay::{
    backend::{
        drm::{DrmDeviceFd, DrmNode},
        egl::EGLDevice,
        renderer::{ImportDma, Renderer, damage::OutputDamageTracker, gles::GlesRenderer},
        winit::{self, WinitEvent},
    },
    output::{Mode, Output, PhysicalProperties, Subpixel},
    reexports::{
        wayland_server::DisplayHandle,
        winit::{dpi::PhysicalSize, window::WindowAttributes},
    },
    utils::{Physical, Size, Transform},
    wayland::dmabuf::DmabufState,
};
use tracing::{error, info};

use crate::{
    backend::ModeChange,
    capture::target::DmabufCaptureSupport,
    compositor::{Hazel, HazelEventLoop},
    output::is_output_drawn,
    stall_log::{self, Work},
    surface::{dmabuf::create_dmabuf_global, explicit_sync::open_gpu_device, presentation::ShownAt},
};

const FRAME_INTERVAL: std::time::Duration = std::time::Duration::from_micros(16_667);

/// The window framebuffer has its origin at the bottom left, so what the output shows is flipped on top of the output transform.
fn framebuffer_transform(output: &Output) -> Transform {
    flipped_vertically_after(output.current_transform())
}

/// `Transform + Transform` only adds degrees and xors the flip, which is not a composition for the 90 and 270 variants.
const fn flipped_vertically_after(transform: Transform) -> Transform {
    match transform {
        Transform::Normal => Transform::Flipped180,
        Transform::_90 => Transform::Flipped90,
        Transform::_180 => Transform::Flipped,
        Transform::_270 => Transform::Flipped270,
        Transform::Flipped => Transform::_180,
        Transform::Flipped90 => Transform::_90,
        Transform::Flipped180 => Transform::Normal,
        Transform::Flipped270 => Transform::_270,
    }
}

fn framebuffer_tracker(output: &Output, size: Size<i32, Physical>) -> OutputDamageTracker {
    OutputDamageTracker::new(size, output.current_scale().fractional_scale(), framebuffer_transform(output))
}

// winit holds the redraw after a submitted frame until the host's frame callback. After a redraw that submits nothing, the next follows at once.
struct HostRefresh {
    frame_submitted: bool,
    last: Instant,
}

impl HostRefresh {
    fn has_passed(&mut self) -> bool {
        let passed = std::mem::take(&mut self.frame_submitted) || self.last.elapsed() >= FRAME_INTERVAL;
        if passed {
            self.last = Instant::now();
        }
        passed
    }
}

#[derive(Default)]
struct WindowTracker {
    current: Option<(Size<i32, Physical>, u64, Transform, OutputDamageTracker)>,
}

impl WindowTracker {
    fn for_output(&mut self, output: &Output, size: Size<i32, Physical>) -> &mut OutputDamageTracker {
        let scale = output.current_scale().fractional_scale().to_bits();
        let transform = framebuffer_transform(output);
        let current = match self.current.take() {
            Some(current) if current.0 == size && current.1 == scale && current.2 == transform => current,
            _ => (size, scale, transform, framebuffer_tracker(output, size)),
        };
        &mut self.current.insert(current).3
    }
}

fn adopt_window_size(state: &mut Hazel, output: &Output, size: Size<i32, Physical>) {
    if output.current_mode().is_some_and(|mode| mode.size == size) {
        return;
    }
    if let Some(previous) = output.current_mode() {
        output.delete_mode(previous);
    }
    let mode = Mode { size, refresh: 60_000 };
    output.change_current_state(Some(mode), None, None, None);
    output.set_preferred(mode);
    state.output_geometry_changed(output);
}

fn render_node_of(renderer: &GlesRenderer) -> Option<DrmNode> {
    EGLDevice::device_for_display(renderer.egl_context().display()).ok().and_then(|device| device.try_get_render_node().ok().flatten())
}

fn advertise_dmabuf(
    display_handle: &DisplayHandle,
    dmabuf_state: &mut DmabufState,
    renderer: &mut GlesRenderer,
    render_node: Option<DrmNode>,
) -> Option<DmabufCaptureSupport> {
    let formats = renderer.dmabuf_formats();
    let support = render_node.and_then(|node| DmabufCaptureSupport::for_renderer(node, renderer));
    create_dmabuf_global(display_handle, dmabuf_state, render_node, &formats);
    support
}

fn create_window_output(size: Size<i32, Physical>) -> Output {
    let mode = Mode { size, refresh: 60_000 };

    let output = Output::new(
        "winit".to_string(),
        PhysicalProperties { size: (0, 0).into(), subpixel: Subpixel::Unknown, make: "Smithay".into(), model: "Winit".into(), serial_number: "Unknown".into() },
    );

    output.change_current_state(Some(mode), Some(Transform::Normal), None, Some((0, 0).into()));

    output.set_preferred(mode);
    output
}

#[derive(Debug)]
pub struct HazelWinitBackend {
    pub output: Output,
    pub dmabuf_capture: Option<DmabufCaptureSupport>,
    pub rendering_gpu_device: Option<DrmDeviceFd>,
    requested_size: Rc<Cell<Option<Size<i32, Physical>>>>,
}

impl HazelWinitBackend {
    pub fn new(
        display_handle: &DisplayHandle,
        dmabuf_state: &mut DmabufState,
        event_loop: &mut HazelEventLoop,
    ) -> std::result::Result<Self, Box<dyn StdError>> {
        let (mut backend, winit) = winit::init_from_attributes(WindowAttributes::default().with_title("Hazel"))?;

        let render_node = render_node_of(backend.renderer());
        let dmabuf_capture = advertise_dmabuf(display_handle, dmabuf_state, backend.renderer(), render_node);
        let rendering_gpu_device = render_node.and_then(|node| open_gpu_device(&node.dev_path()?));

        let output = create_window_output(backend.window_size());

        let mut window_tracker = WindowTracker::default();
        let mut next_buffer_age = 0;
        let mut host_refresh = HostRefresh { frame_submitted: false, last: Instant::now() };
        let requested_size: Rc<Cell<Option<Size<i32, Physical>>>> = Rc::new(Cell::new(None));
        let pending_size = requested_size.clone();
        let cloned_output = output.clone();
        event_loop
            .handle()
            .insert_source(winit, move |event, (), state| match event {
                WinitEvent::Resized { size, .. } => {
                    adopt_window_size(state, &cloned_output, size);
                }
                WinitEvent::Input(event) => {
                    if let Err(e) = stall_log::warn_if_slow(Work::InputEvent, || state.process_input(event)) {
                        error!("Error processing input event");
                        error!("{e:?}");
                    }
                    // winit has no touch frames, so each of its touch events is a whole frame.
                    state.frame_touches();
                }
                WinitEvent::Redraw => stall_log::warn_if_slow(Work::OutputRender(&cloned_output), || {
                    state.answer_dmabuf_imports(backend.renderer());
                    if let Some(size) = pending_size.take() {
                        let answer = backend.window().request_surface_size(PhysicalSize::new(size.w as u32, size.h as u32).into());
                        info!("Asked the window for {}x{}: {answer:?}", size.w, size.h);
                    }
                    let size = backend.window_size();
                    adopt_window_size(state, &cloned_output, size);
                    state.prepare_frame();
                    if host_refresh.has_passed() {
                        state.release_latched_fifo_barriers(&cloned_output);
                        for output in state.compositor.virtual_outputs() {
                            state.release_latched_fifo_barriers(&output);
                        }
                    }
                    state.apply_commits_timed_for_next_refresh(&cloned_output);
                    let age = next_buffer_age;

                    let feedback = state.compositor.take_presentation_feedback(&cloned_output);
                    let drawn = is_output_drawn(&cloned_output);
                    let damage = if drawn {
                        match backend.bind() {
                            Ok((renderer, mut framebuffer)) => {
                                let elements = state.compositor.output_elements(renderer, &cloned_output, false);
                                let clear_color = state.compositor.backdrop_color();
                                match window_tracker.for_output(&cloned_output, size).render_output(renderer, &mut framebuffer, age, &elements, clear_color) {
                                    Ok(result) => result.damage.cloned(),
                                    Err(e) => {
                                        error!("Rendering failed: {e}");
                                        None
                                    }
                                }
                            }
                            Err(e) => {
                                error!("Could not bind the window framebuffer: {e}");
                                None
                            }
                        }
                    } else {
                        None
                    };
                    if let Some(damage) = damage {
                        match backend.submit(Some(&damage)) {
                            Ok(()) => {
                                host_refresh.frame_submitted = true;
                                state.compositor.send_presentation_feedback(feedback, FRAME_INTERVAL, ShownAt::Now);
                            }
                            Err(e) => error!("Could not submit the frame: {e}"),
                        }
                        next_buffer_age = backend.buffer_age().unwrap_or_default();
                    }
                    state.latch_fifo_barriers(&cloned_output);
                    state.compositor.serve_captures(backend.renderer(), &cloned_output, true);
                    for output in state.compositor.virtual_outputs() {
                        state.apply_commits_timed_for_next_refresh(&output);
                        state.latch_fifo_barriers(&output);
                        state.compositor.serve_captures(backend.renderer(), &output, false);
                        if is_output_drawn(&output) {
                            state.compositor.send_frame_callbacks(&output);
                        }
                    }
                    if let Err(e) = backend.renderer().cleanup_texture_cache() {
                        error!("Could not clean up the texture cache: {e}");
                    }

                    if drawn {
                        state.compositor.send_frame_callbacks(&cloned_output);
                    }

                    backend.window().request_redraw();
                }),
                WinitEvent::CloseRequested => {
                    state.loop_signal.stop();
                }
                WinitEvent::Focus(_) => (),
            })
            .map_err(|e| Box::new(e) as Box<dyn StdError>)?;

        info!("Initialized Winit backend");

        Ok(Self { output, dmabuf_capture, rendering_gpu_device, requested_size })
    }

    pub fn request_mode(&mut self, mode: Mode) -> Result<ModeChange, String> {
        check_window_size(mode.size)?;
        self.requested_size.set(Some(mode.size));
        Ok(ModeChange::Requested)
    }
}

pub fn check_window_size(size: Size<i32, Physical>) -> Result<(), String> {
    if !(1..=16384).contains(&size.w) || !(1..=16384).contains(&size.h) {
        return Err(format!("{}x{} is not a window size", size.w, size.h));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Transform; 8] = [
        Transform::Normal,
        Transform::_90,
        Transform::_180,
        Transform::_270,
        Transform::Flipped,
        Transform::Flipped90,
        Transform::Flipped180,
        Transform::Flipped270,
    ];

    #[test]
    fn flipping_twice_gives_the_transform_back() {
        for transform in ALL {
            assert_eq!(flipped_vertically_after(flipped_vertically_after(transform)), transform);
        }
    }

    #[test]
    fn an_unrotated_output_is_just_flipped() {
        assert_eq!(flipped_vertically_after(Transform::Normal), Transform::Flipped180);
        assert_eq!(flipped_vertically_after(Transform::Flipped180), Transform::Normal);
    }

    #[test]
    fn a_half_turn_is_a_mirror_and_back() {
        assert_eq!(flipped_vertically_after(Transform::_180), Transform::Flipped);
        assert_eq!(flipped_vertically_after(Transform::Flipped), Transform::_180);
    }
}
