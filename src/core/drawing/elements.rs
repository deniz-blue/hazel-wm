use std::cell::Cell;

use smithay::{
    backend::renderer::RendererSuper,
    desktop::Window,
    input::pointer::PointerHandle,
    output::Output,
    utils::{Logical, Physical, Point, Rectangle, Scale, Size},
    wayland::shell::wlr_layer::Layer,
};

use super::{
    drawable::Drawable,
    image::fit_image,
    store::ListedDrawable,
};
use crate::core::{
    Hazel,
    compositor::HazelCompositor,
    render::{HazelElement, HazelRenderer},
};

pub struct DrawableElements<R: HazelRenderer> {
    pub in_front: Vec<HazelElement<R>>,
    pub behind: Vec<HazelElement<R>>,
}

pub struct DrawableParentArea {
    pub area: Rectangle<f64, Logical>,
    pub output_origin: Point<f64, Logical>,
    pub output_area: Rectangle<i32, Physical>,
    pub scale: Scale<f64>,
    pub alpha: f32,
}

pub fn physical_area(area: Rectangle<f64, Logical>, scale: Scale<f64>) -> Rectangle<i32, Physical> {
    let location = area.loc.to_physical(scale).to_i32_round();
    let size = Size::from(((area.size.w * scale.x).round() as i32, (area.size.h * scale.y).round() as i32));
    Rectangle::new(location, size)
}

impl DrawableParentArea {
    pub fn physical(&self, area: Rectangle<f64, Logical>) -> Rectangle<i32, Physical> {
        physical_area(area, self.scale)
    }

    pub fn record_drawn_area(&self, drawn_area: &Cell<Option<Rectangle<f64, Logical>>>, area: Rectangle<f64, Logical>) {
        drawn_area.set(Some(Rectangle::new(area.loc + self.output_origin, area.size)));
    }
}

impl HazelCompositor {
    fn drawable_elements<R>(&self, renderer: &mut R, listed: &ListedDrawable, parent: &DrawableParentArea) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let now_ms = self.frame_clock.now_ms();
        let drawable = listed.drawable.borrow();
        let mut prepared = listed.prepared.borrow_mut();
        match &*drawable {
            Drawable::Rect(rect) => {
                let area = rect.placement.area_at(now_ms, parent.area, Size::default());
                parent.record_drawn_area(&listed.drawn_area, area);
                let area = parent.physical(area);
                if !area.overlaps(parent.output_area) {
                    return Vec::new();
                }
                prepared.rectangle(parent.scale.x, &rect.style_at(now_ms)).elements(renderer, area, parent.alpha)
            }
            Drawable::Text(text) => {
                let style = text.style_at(now_ms, parent.area.size.w);
                let mut engine = self.drawing.text.borrow_mut();
                let prepared = prepared.text(parent.scale.x, &style, &mut engine);
                let Some(text_size) = prepared.bitmap().map(|bitmap| bitmap.logical_size().to_f64()) else {
                    return Vec::new();
                };
                parent.record_drawn_area(&listed.drawn_area, text.placement.area_at(now_ms, parent.area, text_size));
                let location = text.placement.text_location_at(now_ms, parent.area, text_size, (style.align_x, style.align_y));
                let area = parent.physical(Rectangle::new(location, text_size));
                if !area.overlaps(parent.output_area) {
                    return Vec::new();
                }
                prepared.element(renderer, area.loc, parent.alpha).into_iter().collect()
            }
            Drawable::Image(image) => {
                let area = image.placement.area_at(now_ms, parent.area, image.image.size());
                parent.record_drawn_area(&listed.drawn_area, area);
                let fitted = fit_image(image.fit, image.image.size(), area);
                let destination = parent.physical(fitted.destination);
                if destination.is_empty() || !destination.overlaps(parent.output_area) {
                    return Vec::new();
                }
                let size = Size::from((fitted.destination.size.w.round() as i32, fitted.destination.size.h.round() as i32));
                prepared.image(&image.image).element(renderer, destination.loc, fitted.source, size, parent.alpha).into_iter().collect()
            }
            Drawable::Window(picture) => self.window_picture_elements(renderer, picture, listed, parent),
        }
    }

    fn elements_of_drawables<R>(&self, renderer: &mut R, drawables: &[&ListedDrawable], parent: &DrawableParentArea) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        drawables.iter().flat_map(|drawable| self.drawable_elements(renderer, drawable, parent)).collect()
    }

    fn elements_in_front_and_behind<R>(&self, renderer: &mut R, drawables: Vec<&ListedDrawable>, parent: &DrawableParentArea) -> DrawableElements<R>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let (in_front, behind): (Vec<&ListedDrawable>, Vec<&ListedDrawable>) = drawables.into_iter().partition(|listed| listed.drawable.borrow().placement().z >= 0);
        DrawableElements {
            in_front: self.elements_of_drawables(renderer, &in_front, parent),
            behind: self.elements_of_drawables(renderer, &behind, parent),
        }
    }

    fn output_parent(&self, output: &Output, area: Rectangle<f64, Logical>, alpha: f32) -> Option<DrawableParentArea> {
        let geometry = self.space.output_geometry(output)?;
        let scale = Scale::from(output.current_scale().fractional_scale());
        let output_area = Rectangle::from_size(geometry.size.to_f64().to_physical(scale).to_i32_round());
        Some(DrawableParentArea { area, output_origin: geometry.loc.to_f64(), output_area, scale, alpha })
    }

    pub fn output_drawable_elements<R>(&self, renderer: &mut R, output: &Output, layer: Layer) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let Some(geometry) = self.space.output_geometry(output) else {
            return Vec::new();
        };
        let Some(parent) = self.output_parent(output, Rectangle::from_size(geometry.size.to_f64()), 1.0) else {
            return Vec::new();
        };
        let drawables = self.drawing.on_output(output, layer);
        self.elements_of_drawables(renderer, &drawables, &parent)
    }

    pub fn desktop_drawable_elements<R>(&self, renderer: &mut R, output: &Output) -> DrawableElements<R>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let origin = self.space.output_geometry(output).map(|geometry| geometry.loc).unwrap_or_default();
        let area = Rectangle::new(Point::from((-f64::from(origin.x), -f64::from(origin.y))), Size::default());
        match self.output_parent(output, area, 1.0) {
            Some(parent) => self.elements_in_front_and_behind(renderer, self.drawing.on_desktop(), &parent),
            None => DrawableElements { in_front: Vec::new(), behind: Vec::new() },
        }
    }

    pub fn cursor_drawable_elements<R>(&self, renderer: &mut R, pointer: &PointerHandle<Hazel>, output: &Output) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let origin = self.space.output_geometry(output).map(|geometry| geometry.loc).unwrap_or_default();
        let area = Rectangle::new(pointer.current_location() - origin.to_f64(), Size::default());
        match self.output_parent(output, area, 1.0) {
            Some(parent) => self.elements_of_drawables(renderer, &self.drawing.on_cursor(pointer), &parent),
            None => Vec::new(),
        }
    }

    pub fn window_drawable_elements<R>(&self, renderer: &mut R, window: &Window, output: &Output, drawn: Rectangle<f64, Logical>, alpha: f32) -> DrawableElements<R>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let origin = self.space.output_geometry(output).map(|geometry| geometry.loc).unwrap_or_default();
        let area = Rectangle::new(drawn.loc - origin.to_f64(), drawn.size);
        match self.output_parent(output, area, alpha) {
            Some(parent) => self.elements_in_front_and_behind(renderer, self.drawing.on_window(window), &parent),
            None => DrawableElements { in_front: Vec::new(), behind: Vec::new() },
        }
    }
}
