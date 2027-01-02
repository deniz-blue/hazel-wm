use std::{cell::Cell, rc::Rc};

use smithay::{
    backend::renderer::RendererSuper,
    desktop::Window,
    input::pointer::PointerHandle,
    output::Output,
    utils::{Logical, Physical, Point, Rectangle, Scale, Size},
    wayland::shell::wlr_layer::Layer,
};

use super::{
    align::offset_in_leftover,
    drawable::{Drawable, DrawableParent},
    image::rendering_to_draw,
    image_fit::fit_image,
    listing::ListedDrawable,
};
use crate::{
    compositor::{Hazel, state::HazelCompositor},
    output::view::OutputView,
    render::elements::{HazelElement, HazelRenderer},
    window::weak_window_ref::WeakWindowRef,
};

pub struct DrawableElements<R: HazelRenderer> {
    pub in_front: Vec<HazelElement<R>>,
    pub behind: Vec<HazelElement<R>>,
}

pub type PlacedArea = (Rectangle<f64, Logical>, Option<Rectangle<f64, Logical>>);

pub struct DrawableParentArea {
    pub area: Rectangle<f64, Logical>,
    canvas_origin: Point<f64, Logical>,
    canvas_per_unit: f64,
    zoom: f64,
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
    fn of_output(output: &Output, view: OutputView) -> Self {
        Self::on_screen(output, view, Rectangle::from_size(view.screen_size.to_f64()))
    }

    fn of_desktop(output: &Output, view: OutputView) -> Self {
        let canvas_origin = Rectangle::new(Point::from((-view.area.loc.x, -view.area.loc.y)), Size::default());
        Self::on_canvas(output, view, canvas_origin, 1.0)
    }

    fn of_window(output: &Output, view: OutputView, drawn: Rectangle<f64, Logical>, alpha: f32) -> Self {
        Self::on_canvas(output, view, Rectangle::new(drawn.loc - view.area.loc, drawn.size), alpha)
    }

    fn of_cursor(output: &Output, view: OutputView, location: Point<f64, Logical>) -> Self {
        Self::on_screen(output, view, Rectangle::new(view.screen_point_of(location), Size::default()))
    }

    fn on_canvas(output: &Output, view: OutputView, area_from_view_corner: Rectangle<f64, Logical>, alpha: f32) -> Self {
        let scale = Scale::from(output.current_scale().fractional_scale());
        let output_area = Rectangle::from_size(view.area.size.to_physical(scale).to_i32_round());
        Self { area: area_from_view_corner, canvas_origin: view.area.loc, canvas_per_unit: 1.0, zoom: view.zoom(), output_area, scale, alpha }
    }

    fn on_screen(output: &Output, view: OutputView, area: Rectangle<f64, Logical>) -> Self {
        let scale = Scale::from(output.current_scale().fractional_scale());
        let output_area = Rectangle::from_size(view.screen_size.to_f64().to_physical(scale).to_i32_round());
        Self { area, canvas_origin: view.area.loc, canvas_per_unit: view.zoom().recip(), zoom: 1.0, output_area, scale, alpha: 1.0 }
    }

    pub fn physical(&self, area: Rectangle<f64, Logical>) -> Rectangle<i32, Physical> {
        physical_area(area, self.scale)
    }

    pub fn record_clip(&self, drawn_clip: &Cell<Option<Rectangle<f64, Logical>>>, clip: Option<Rectangle<f64, Logical>>) {
        drawn_clip.set(clip.map(|clip| Rectangle::new(self.canvas_origin + clip.loc.upscale(self.canvas_per_unit), clip.size.upscale(self.canvas_per_unit))));
    }

    pub fn place(&self, listed: &ListedDrawable, clip: Option<Rectangle<f64, Logical>>) -> Option<PlacedArea> {
        let laid_out = listed.laid_out.get();
        if !laid_out.shown {
            return None;
        }
        let area = offset_by(laid_out.area, self.area.loc);
        let clip = laid_out.slot.map_or(clip, |slot| Some(narrowed(clip, offset_by(slot, self.area.loc))));
        self.record_drawn_area(&listed.drawn_area, area);
        self.record_clip(&listed.drawn_clip, clip);
        if let Drawable::Container(container) = &*listed.drawable.borrow() {
            container.has_been_drawn.set(true);
        }
        Some((area, clip))
    }

    pub fn place_all(&self, items: &[Rc<ListedDrawable>], clip: Option<Rectangle<f64, Logical>>) {
        for item in items {
            let Some((area, clip)) = self.place(item, clip) else { continue };
            if let Drawable::Container(container) = &*item.drawable.borrow() {
                self.place_all(container.children.items(), if container.clip { Some(narrowed(clip, area)) } else { clip });
            }
        }
    }

    pub fn record_drawn_area(&self, drawn_area: &Cell<Option<Rectangle<f64, Logical>>>, area: Rectangle<f64, Logical>) {
        let on_canvas = Rectangle::new(self.canvas_origin + area.loc.upscale(self.canvas_per_unit), area.size.upscale(self.canvas_per_unit));
        drawn_area.set(Some(on_canvas));
    }
}

fn offset_by(area: Rectangle<f64, Logical>, origin: Point<f64, Logical>) -> Rectangle<f64, Logical> {
    Rectangle::new(area.loc + origin, area.size)
}

fn narrowed(clip: Option<Rectangle<f64, Logical>>, to: Rectangle<f64, Logical>) -> Rectangle<f64, Logical> {
    clip.map_or(to, |clip| clip.intersection(to).unwrap_or_default())
}

fn cropped<R: HazelRenderer>(elements: Vec<HazelElement<R>>, scale: Scale<f64>, crop: Option<Rectangle<i32, Physical>>) -> Vec<HazelElement<R>> {
    match crop {
        None => elements,
        Some(crop) => elements.into_iter().filter_map(|element| element.cropped_to(scale, crop)).collect(),
    }
}

impl HazelCompositor {
    fn drawable_elements<R>(
        &self,
        renderer: &mut R,
        listed: &ListedDrawable,
        parent: &DrawableParentArea,
        clip: Option<Rectangle<f64, Logical>>,
    ) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let now_ms = self.frame_clock.now_ms();
        let laid_out = listed.laid_out.get();
        let Some((area, clip)) = parent.place(listed, clip) else {
            return vec![];
        };
        let physical_clip = clip.map(|clip| parent.physical(clip));
        let drawable = listed.drawable.borrow();
        let mut prepared = listed.prepared.borrow_mut();
        match &*drawable {
            Drawable::Rect(rect) => {
                let area = parent.physical(area);
                if !area.overlaps(parent.output_area) {
                    return vec![];
                }
                let elements = prepared.rectangle(parent.scale.x, &rect.style_at(now_ms)).elements(renderer, area, parent.alpha);
                cropped(elements, parent.scale, physical_clip)
            }
            Drawable::Text(text) => {
                let style = text.style_at(now_ms, laid_out.text_width);
                let mut engine = self.drawing.text.borrow_mut();
                let prepared = prepared.text(parent.scale.x, &style, &mut engine);
                let Some(text_size) = prepared.bitmap().map(|bitmap| bitmap.logical_size().to_f64()) else {
                    return vec![];
                };
                let leftover = Size::from((area.size.w - text_size.w, area.size.h - text_size.h));
                let location = area.loc + offset_in_leftover(text.align_at(now_ms), leftover);
                let placed = parent.physical(Rectangle::new(location, text_size));
                if !placed.overlaps(parent.output_area) {
                    return vec![];
                }
                let elements: Vec<HazelElement<R>> = prepared.element(renderer, placed.loc, parent.alpha).into_iter().collect();
                cropped(elements, parent.scale, physical_clip)
            }
            Drawable::Image(image) => {
                let fitted = fit_image(image.fit, image.image.size(), area, image.align.value_at(now_ms));
                let destination = parent.physical(fitted.destination);
                if destination.is_empty() || !destination.overlaps(parent.output_area) {
                    return vec![];
                }
                let size = Size::from((fitted.destination.size.w.round() as i32, fitted.destination.size.h.round() as i32));
                let wanted = rendering_to_draw(image.image.size(), fitted.source, destination.size, image.current_color.value_at(now_ms));
                let elements: Vec<HazelElement<R>> =
                    prepared.image(&image.image, wanted).element(renderer, destination.loc, fitted.source, size, parent.alpha).into_iter().collect();
                cropped(elements, parent.scale, physical_clip)
            }
            Drawable::Window(picture) => self.window_picture_elements(renderer, picture, listed, area, physical_clip, parent),
            Drawable::Container(container) => {
                let child_clip = if container.clip { Some(narrowed(clip, area)) } else { clip };
                let children = container.children.front_first(|_| true);
                children.iter().flat_map(|child| self.drawable_elements(renderer, child, parent, child_clip)).collect()
            }
        }
    }

    fn elements_of_drawables<R>(&self, renderer: &mut R, drawables: &[Rc<ListedDrawable>], parent: &DrawableParentArea) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let elements = drawables.iter().flat_map(|drawable| self.drawable_elements(renderer, drawable, parent, None));
        elements.map(|element| element.zoomed_from_screen_corner(parent.zoom)).collect()
    }

    fn elements_in_front_and_behind<R>(&self, renderer: &mut R, drawables: Vec<Rc<ListedDrawable>>, parent: &DrawableParentArea) -> DrawableElements<R>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let (in_front, behind): (Vec<Rc<ListedDrawable>>, Vec<Rc<ListedDrawable>>) =
            drawables.into_iter().partition(|listed| listed.drawable.borrow().placement().z >= 0);
        DrawableElements { in_front: self.elements_of_drawables(renderer, &in_front, parent), behind: self.elements_of_drawables(renderer, &behind, parent) }
    }

    pub fn output_drawable_elements<R>(&self, renderer: &mut R, output: &Output, layer: Layer) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let Some(view) = self.drawn_view_of(output) else {
            return vec![];
        };
        let parent = DrawableParentArea::of_output(output, view);
        self.drawing.lay_out(&DrawableParent::Output(output.downgrade()), parent.area.size, self.frame_clock.now_ms());
        let drawables = self.drawing.on_output(output, layer);
        self.elements_of_drawables(renderer, &drawables, &parent)
    }

    pub fn desktop_drawable_elements<R>(&self, renderer: &mut R, output: &Output) -> DrawableElements<R>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let Some(view) = self.drawn_view_of(output) else {
            return DrawableElements { in_front: vec![], behind: vec![] };
        };
        let parent = DrawableParentArea::of_desktop(output, view);
        self.drawing.lay_out(&DrawableParent::Desktop, parent.area.size, self.frame_clock.now_ms());
        self.elements_in_front_and_behind(renderer, self.drawing.on_desktop(), &parent)
    }

    pub fn cursor_drawable_elements<R>(&self, renderer: &mut R, pointer: &PointerHandle<Hazel>, output: &Output) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let Some(view) = self.drawn_view_of(output) else {
            return vec![];
        };
        let parent = DrawableParentArea::of_cursor(output, view, pointer.current_location());
        self.drawing.lay_out(&DrawableParent::Cursor(pointer.clone()), parent.area.size, self.frame_clock.now_ms());
        self.elements_of_drawables(renderer, &self.drawing.on_cursor(pointer), &parent)
    }

    pub fn window_drawable_elements<R>(
        &self,
        renderer: &mut R,
        window: &Window,
        output: &Output,
        drawn: Rectangle<f64, Logical>,
        alpha: f32,
    ) -> DrawableElements<R>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let Some(view) = self.drawn_view_of(output) else {
            return DrawableElements { in_front: vec![], behind: vec![] };
        };
        let parent = DrawableParentArea::of_window(output, view, drawn, alpha);
        self.drawing.lay_out(&DrawableParent::Window(WeakWindowRef::new(window)), parent.area.size, self.frame_clock.now_ms());
        self.elements_in_front_and_behind(renderer, self.drawing.on_window(window), &parent)
    }
}

impl HazelCompositor {
    pub fn place_drawables(&self) {
        let now_ms = self.frame_clock.now_ms();
        let Some(view_for_all) = self.space.outputs().find_map(|output| Some((output, self.drawn_view_of(output)?))) else {
            return;
        };
        for parent in self.drawing.parents().cloned().collect::<Vec<_>>() {
            let (output, view) = view_for_all;
            let placed = match &parent {
                DrawableParent::Output(output) => {
                    let Some(output) = output.upgrade() else { continue };
                    let Some(view) = self.drawn_view_of(&output) else { continue };
                    DrawableParentArea::of_output(&output, view)
                }
                DrawableParent::Desktop => DrawableParentArea::of_desktop(output, view),
                DrawableParent::Window(window) => {
                    let Some(window) = window.upgrade() else { continue };
                    DrawableParentArea::of_window(output, view, self.drawn_box(&window), 1.0)
                }
                DrawableParent::Cursor(pointer) => {
                    let location = pointer.current_location();
                    let Some(showing) = self.drawn_view_showing(location) else { continue };
                    let Some(showing_output) = self.space.outputs().find(|output| self.drawn_view_of(output) == Some(showing)) else { continue };
                    DrawableParentArea::of_cursor(showing_output, showing, location)
                }
                DrawableParent::Container(_) => continue,
            };
            self.drawing.lay_out(&parent, placed.area.size, now_ms);
            placed.place_all(&self.drawing.items_of(&parent), None);
        }
    }
}
