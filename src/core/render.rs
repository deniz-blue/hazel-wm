use std::time::Duration;

use crate::core::drawing::pixels::Color;
use smithay::{
    backend::{
        drm::{DrmNode, compositor::FrameFlags},
        renderer::{
            ImportAll, ImportMem, RendererSuper,
            element::{
                AsRenderElements, Kind,
                memory::MemoryRenderBufferRenderElement,
                solid::SolidColorRenderElement,
                surface::{WaylandSurfaceRenderElement, render_elements_from_surface_tree},
                texture::TextureRenderElement,
                utils::{CropRenderElement, RescaleRenderElement},
            },
        },
    },
    desktop::{layer_map_for_output, space::SurfaceTree, utils::send_frames_surface_tree},
    input::pointer::{CursorIcon, CursorImageStatus},
    reexports::{
        calloop::{
            LoopHandle,
            timer::{TimeoutAction, Timer},
        },
        drm::control::crtc::Handle as CrtcHandle,
    },
    utils::{IsAlive, Logical, Physical, Point, Scale, Size},
    wayland::shell::wlr_layer::Layer,
};
use tracing::info;

use crate::{
    backend::Backend,
    core::{
        Hazel,
        animation::value::Value,
        blur::{BlurElement, BlurRequest, SurfaceTreePlacement},
        compositor::HazelCompositor,
        corner_cutout::CornerCutoutElement,
        outputs::is_output_drawn,
        gles_backed::GlesBackedRenderer,
        drawing::window_picture::PictureElement,
        input::{
            cursor::{CursorShape, default_cursor_size, default_cursor_theme},
            pointer::PointerState,
        },
    },
};

pub trait HazelRenderer: ImportAll + ImportMem + GlesBackedRenderer {}

impl<R: ImportAll + ImportMem + GlesBackedRenderer> HazelRenderer for R {}

smithay::backend::renderer::element::render_elements! {
    pub HazelElement<R> where R: HazelRenderer;
    Space=WaylandSurfaceRenderElement<R>,
    Wrapped=smithay::backend::renderer::element::Wrap<WaylandSurfaceRenderElement<R>>,
    Memory=MemoryRenderBufferRenderElement<R>,
    Solid=SolidColorRenderElement,
    Rescaled=RescaleRenderElement<WaylandSurfaceRenderElement<R>>,
    Snapshot=RescaleRenderElement<TextureRenderElement<<R as RendererSuper>::TextureId>>,
    CutoutSurface=CornerCutoutElement<RescaleRenderElement<WaylandSurfaceRenderElement<R>>>,
    CutoutSnapshot=CornerCutoutElement<RescaleRenderElement<TextureRenderElement<<R as RendererSuper>::TextureId>>>,
    PictureSurface=PictureElement<CropRenderElement<RescaleRenderElement<WaylandSurfaceRenderElement<R>>>>,
    PicturePopup=PictureElement<RescaleRenderElement<WaylandSurfaceRenderElement<R>>>,
    PictureSnapshot=PictureElement<CropRenderElement<RescaleRenderElement<TextureRenderElement<<R as RendererSuper>::TextureId>>>>,
    Blur=BlurElement,
}

impl HazelCompositor {
    fn pointer_image_elements<R>(
        &self,
        renderer: &mut R,
        state: &PointerState,
        cursor_physical: Point<f64, Physical>,
        output_scale: Scale<f64>,
    ) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let icon = match (state.cursor.shape, &state.app_cursor_image) {
            (Some(CursorShape::Hidden), _) | (None, CursorImageStatus::Hidden) => return Vec::new(),
            (Some(CursorShape::Named(icon)), _) => icon,
            (None, CursorImageStatus::Named(icon)) => *icon,
            (None, CursorImageStatus::Surface(surface)) if surface.alive() => {
                let hotspot = smithay::wayland::compositor::with_states(surface, |states| {
                    states
                        .data_map
                        .get::<smithay::input::pointer::CursorImageSurfaceData>()
                        .map(|d| crate::core::locking::LockRecovering::lock_recovering(d).hotspot)
                })
                .unwrap_or_default();
                let location = (cursor_physical - hotspot.to_f64().to_physical(output_scale)).to_i32_round();
                return SurfaceTree::from_surface(surface).render_elements::<HazelElement<_>>(renderer, location, output_scale, 1.0);
            }
            (None, CursorImageStatus::Surface(_)) => CursorIcon::Default,
        };
        let now_ms = self.frame_clock.now_ms();
        let size = state.cursor.size.drawn(now_ms, Value::number(default_cursor_size())).as_number().max(1.0);
        let theme = state.cursor.theme.clone().unwrap_or_else(default_cursor_theme);
        let image = self.cursor_images.image(&theme, icon, size * output_scale.x, now_ms);
        let image_to_logical = size / f64::from(image.nominal_size);
        let logical_size = Size::from((
            (f64::from(image.width) * image_to_logical).round().max(1.0) as i32,
            (f64::from(image.height) * image_to_logical).round().max(1.0) as i32,
        ));
        let hotspot = Point::<f64, Logical>::from((f64::from(image.hotspot.0) * image_to_logical, f64::from(image.hotspot.1) * image_to_logical));
        let location = cursor_physical - hotspot.to_physical(output_scale);
        MemoryRenderBufferRenderElement::from_buffer(renderer, location, &image.buffer, None, None, Some(logical_size), Kind::Cursor)
            .map(HazelElement::Memory)
            .into_iter()
            .collect()
    }

    pub fn cursor_elements<R>(
        &self,
        renderer: &mut R,
        output: &smithay::output::Output,
    ) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let mut elements = Vec::new();
        let Some(output_geometry) = self.drawn_output_area(output) else {
            return elements;
        };
        let output_scale = Scale::from(output.current_scale().fractional_scale());

        for seat in self.seats.values() {
            let Some(pointer) = seat.get_pointer() else {
                continue;
            };
            let Some(state) = self.pointers.get(&pointer) else {
                continue;
            };
            elements.extend(self.cursor_drawable_elements(renderer, &pointer, output));
            let cursor_global = pointer.current_location();
            if !output_geometry.to_f64().contains(cursor_global) {
                continue;
            }
            let cursor_physical = (cursor_global - output_geometry.loc.to_f64()).to_physical(output_scale).to_i32_round::<i32>().to_f64();
            elements.extend(self.pointer_image_elements(renderer, state, cursor_physical, output_scale));
        }

        elements
    }

    pub fn layer_elements<R>(
        &self,
        renderer: &mut R,
        output: &smithay::output::Output,
        layer: Layer,
    ) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Clone + 'static,
    {
        let mut elements = Vec::new();

        let output_scale = Scale::from(output.current_scale().fractional_scale());

        let layer_map = layer_map_for_output(output);
        for surface in layer_map.layers_on(layer) {
            if !surface.alive() || !surface.wl_surface().alive() {
                continue;
            }
            let Some(geo) = layer_map.layer_geometry(surface) else {
                continue;
            };
            let pos = geo.loc.to_f64().to_physical(output_scale).to_i32_round();
            elements.extend(surface.render_elements::<HazelElement<_>>(
                renderer,
                pos,
                output_scale,
                1.0,
            ));
            let request = BlurRequest {
                surface: surface.wl_surface(),
                placement: SurfaceTreePlacement { location: pos, stretch: None, scale: output_scale },
                clip: None,
                alpha: 1.0,
            };
            elements.extend(self.blur.element_behind(renderer, output, &request).map(HazelElement::Blur));
        }

        elements
    }

    pub fn send_frame_callbacks(&self, output: &smithay::output::Output) {
        let time = Duration::from(self.presentation_clock.now());
        if self.session_lock.is_active() {
            if let Some(lock_surface) = self.session_lock.surface_on(output) {
                send_frames_surface_tree(lock_surface.wl_surface(), output, time, Some(Duration::ZERO), |_, _| Some(output.clone()));
            }
            return;
        }
        for window in self.space.elements().filter(|window| !self.is_window_only_on_undrawn_outputs(window)).chain(self.windows_only_in_pictures().iter()) {
            window.send_frame(output, time, Some(Duration::ZERO), |_, _| Some(output.clone()));
        }
        self.send_layer_frame_callbacks(output);
    }

    pub fn send_layer_frame_callbacks(&self, output: &smithay::output::Output) {
        let time = Duration::from(self.presentation_clock.now());
        for layer in layer_map_for_output(output).layers() {
            if layer.alive() {
                layer.send_frame(output, time, Some(Duration::ZERO), |_, _| Some(output.clone()));
            }
        }
    }

    fn locked_elements<R>(
        &self,
        renderer: &mut R,
        output: &smithay::output::Output,
    ) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let Some(geometry) = self.drawn_output_area(output) else {
            return Vec::new();
        };
        let scale = Scale::from(output.current_scale().fractional_scale());
        let surface = self.session_lock.surface_on(output).map(|lock_surface| {
            render_elements_from_surface_tree(renderer, lock_surface.wl_surface(), (0, 0), scale, 1.0, Kind::Unspecified)
        });
        surface
            .into_iter()
            .flatten()
            .map(HazelElement::Space)
            .chain([HazelElement::Solid(self.session_lock.backdrop.element(output, geometry.size, scale, self.frame_clock.now_ms()))])
            .collect()
    }

    pub fn output_elements<R>(
        &self,
        renderer: &mut R,
        output: &smithay::output::Output,
        with_cursor: bool,
    ) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        self.blur.delete_unused_textures(renderer);
        let mut elements = Vec::new();
        if with_cursor {
            elements.extend(self.cursor_elements(renderer, output));
        }
        elements.extend(self.lua_error_elements(renderer, output));
        if self.session_lock.is_active() {
            elements.extend(self.locked_elements(renderer, output));
        } else {
            self.add_unlocked_elements(renderer, output, &mut elements);
        }
        self.blur.settle(output, &mut elements);
        elements
    }

    fn add_unlocked_elements<R>(&self, renderer: &mut R, output: &smithay::output::Output, elements: &mut Vec<HazelElement<R>>)
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        elements.extend(self.layer_elements(renderer, output, Layer::Overlay));
        elements.extend(self.output_drawable_elements(renderer, output, Layer::Overlay));
        elements.extend(self.window_elements(renderer, output, true));
        elements.extend(self.layer_elements(renderer, output, Layer::Top));
        elements.extend(self.output_drawable_elements(renderer, output, Layer::Top));
        elements.extend(self.window_elements(renderer, output, false));
        elements.extend(self.layer_elements(renderer, output, Layer::Bottom));
        elements.extend(self.output_drawable_elements(renderer, output, Layer::Bottom));
        elements.extend(self.layer_elements(renderer, output, Layer::Background));
        elements.extend(self.output_drawable_elements(renderer, output, Layer::Background));
        if let Some(geometry) = self.drawn_output_area(output) {
            let scale = Scale::from(output.current_scale().fractional_scale());
            elements.push(HazelElement::Solid(self.backdrop.element(output, geometry.size, scale, self.frame_clock.now_ms())));
        }
    }

    pub fn backdrop_color(&self) -> Color {
        if self.session_lock.is_active() {
            return self.session_lock.backdrop.color.value_at(self.frame_clock.now_ms());
        }
        self.backdrop.color.value_at(self.frame_clock.now_ms())
    }
}

impl Hazel {
    pub fn prepare_frame(&mut self) {
        let now_ms = self.start_time.elapsed().as_secs_f64() * 1000.0;
        self.compositor.frame_clock.advance_to(now_ms);
        self.slide_pointers_with_their_outputs();
    }

    pub fn render_tty_output(
        &mut self,
        node: DrmNode,
        crtc: CrtcHandle,
        generation: u64,
        handle: &LoopHandle<Hazel>,
    ) {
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
        let queued = match surface.compositor.render_frame::<_, _>(
            &mut renderer,
            &elements,
            clear_color,
            FrameFlags::DEFAULT,
        ) {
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
