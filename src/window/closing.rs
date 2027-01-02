use std::{any::Any, cell::RefCell, rc::Rc};

use smithay::{
    backend::renderer::{
        ContextId, Texture,
        element::{Id, Kind, texture::TextureRenderElement},
        utils::{RendererSurfaceStateUserData, with_renderer_surface_state},
    },
    desktop::Window,
    reexports::wayland_server::protocol::wl_surface::WlSurface,
    utils::{Logical, Physical, Point, Rectangle, Scale, Size, Transform},
    wayland::compositor::{BufferAssignment, SurfaceAttributes, TraversalAction, get_parent, with_states, with_surface_tree_downward},
};

use crate::{
    compositor::state::HazelCompositor,
    window::{properties::window_properties, shell_window::ShellWindow},
};

struct SurfaceSnapshot<T> {
    id: Id,
    texture: T,
    location: Point<i32, Logical>,
    buffer_scale: i32,
    transform: Transform,
    source: Rectangle<f64, Logical>,
    size: Size<i32, Logical>,
}

pub struct WindowSnapshot<T: Texture> {
    context: ContextId<T>,
    surfaces: Vec<SurfaceSnapshot<T>>,
}

impl<T: Texture + Clone + 'static> WindowSnapshot<T> {
    fn capture(context: &ContextId<T>, root: &WlSurface) -> Option<Self> {
        let mut surfaces = vec![];
        let mut every_surface_imported = true;
        let view_offset = |states: &smithay::wayland::compositor::SurfaceData| {
            let data = states.data_map.get::<RendererSurfaceStateUserData>()?;
            data.lock().ok()?.view().map(|view| view.offset)
        };
        with_surface_tree_downward(
            root,
            Point::<i32, Logical>::default(),
            |_, states, location| match view_offset(states) {
                Some(offset) => TraversalAction::DoChildren(*location + offset),
                None => TraversalAction::SkipChildren,
            },
            |_, states, location| {
                let Some(data) = states.data_map.get::<RendererSurfaceStateUserData>() else {
                    return;
                };
                let Ok(data) = data.lock() else {
                    return;
                };
                let Some(view) = data.view() else {
                    return;
                };
                let Some(texture) = data.texture::<T>(context.clone()) else {
                    every_surface_imported = false;
                    return;
                };
                surfaces.push(SurfaceSnapshot {
                    id: Id::new(),
                    texture: texture.clone(),
                    location: *location + view.offset,
                    buffer_scale: data.buffer_scale(),
                    transform: data.buffer_transform(),
                    source: view.src,
                    size: view.dst,
                });
            },
            |_, _, _| true,
        );
        every_surface_imported.then(|| Self { context: context.clone(), surfaces })
    }

    pub fn elements(&self, origin: Point<i32, Physical>, scale: Scale<f64>, alpha: f32) -> Vec<TextureRenderElement<T>> {
        self.surfaces
            .iter()
            .map(|surface| {
                let location = origin + surface.location.to_physical_precise_round(scale);
                TextureRenderElement::from_static_texture(
                    surface.id.clone(),
                    self.context.clone(),
                    location.to_f64(),
                    surface.texture.clone(),
                    surface.buffer_scale,
                    surface.transform,
                    Some(alpha),
                    Some(surface.source),
                    Some(surface.size),
                    None,
                    Kind::Unspecified,
                )
            })
            .collect()
    }
}

type CaptureSnapshot = Box<dyn Fn(&WlSurface) -> Option<Box<dyn Any>>>;

pub struct ClosingWindow {
    pub window: Window,
    pub window_above: Option<Window>,
    pub geometry: Rectangle<i32, Logical>,
    pub snapshot: Option<Rc<dyn Any>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum StackEntry {
    Live(usize),
    Closing(usize),
}

fn place_closing_windows_below<W: PartialEq>(anchor: &W, closing: &[(W, Option<W>)], placed: &mut [bool], order: &mut Vec<StackEntry>) {
    for (index, (window, above)) in closing.iter().enumerate() {
        if !placed[index] && above.as_ref() == Some(anchor) {
            placed[index] = true;
            order.push(StackEntry::Closing(index));
            place_closing_windows_below(window, closing, placed, order);
        }
    }
}

pub fn interleave_closing_windows<W: PartialEq>(live_front_to_back: &[W], closing: &[(W, Option<W>)]) -> Vec<StackEntry> {
    let known = |window: &W| live_front_to_back.contains(window) || closing.iter().any(|(other, _)| other == window);
    let mut placed = vec![false; closing.len()];
    let mut order = Vec::with_capacity(live_front_to_back.len() + closing.len());
    for (index, (window, above)) in closing.iter().enumerate() {
        if !placed[index] && above.as_ref().is_none_or(|above| !known(above)) {
            placed[index] = true;
            order.push(StackEntry::Closing(index));
            place_closing_windows_below(window, closing, &mut placed, &mut order);
        }
    }
    for (index, window) in live_front_to_back.iter().enumerate() {
        order.push(StackEntry::Live(index));
        place_closing_windows_below(window, closing, &mut placed, &mut order);
    }
    order
}

#[derive(Default)]
pub struct ClosingWindows {
    pub windows: Vec<ClosingWindow>,
    capture: RefCell<Option<CaptureSnapshot>>,
}

struct LastFrame {
    geometry: Rectangle<i32, Logical>,
    snapshot: Option<Box<dyn Any>>,
}

#[derive(Default)]
struct FrameBeforeUnmap(RefCell<Option<LastFrame>>);

#[derive(Default)]
struct FrameBeforeCommit(RefCell<Option<LastFrame>>);

fn frame_before_unmap(window: &Window) -> &FrameBeforeUnmap {
    window.user_data().get_or_insert(FrameBeforeUnmap::default)
}

fn frame_before_commit(window: &Window) -> &FrameBeforeCommit {
    window.user_data().get_or_insert(FrameBeforeCommit::default)
}

fn shows_a_buffer(surface: &WlSurface) -> bool {
    with_renderer_surface_state(surface, |state| state.view().is_some()).unwrap_or_default()
}

impl ClosingWindows {
    #[cfg(test)]
    pub fn capture_with(&self, capture: impl Fn(&WlSurface) -> Option<Box<dyn Any>> + 'static) {
        *self.capture.borrow_mut() = Some(Box::new(capture));
    }

    pub fn learn_renderer<T: Texture + Clone + 'static>(&self, context: ContextId<T>) {
        let mut capture = self.capture.borrow_mut();
        if capture.is_none() {
            *capture = Some(Box::new(move |root| WindowSnapshot::capture(&context, root).map(|snapshot| Box::new(snapshot) as Box<dyn Any>)));
        }
    }

    fn frame_shown_now(&self, window: &Window) -> Option<LastFrame> {
        let root = window.root_surface().filter(shows_a_buffer)?;
        let snapshot = self.capture.borrow().as_ref().and_then(|capture| capture(&root))?;
        Some(LastFrame { geometry: window.geometry(), snapshot: Some(snapshot) })
    }

    fn remember_imported_frame(&self, window: &Window) {
        if let Some(frame) = self.frame_shown_now(window) {
            *frame_before_commit(window).0.borrow_mut() = Some(frame);
        }
    }

    fn remember_frame_before_unmap(&self, window: &Window) {
        let frame = self
            .frame_shown_now(window)
            .or_else(|| frame_before_commit(window).0.borrow_mut().take())
            .unwrap_or_else(|| LastFrame { geometry: window.geometry(), snapshot: None });
        *frame_before_unmap(window).0.borrow_mut() = Some(frame);
    }

    pub fn take_last_frame(&self, window: &Window) -> (Rectangle<i32, Logical>, Option<Rc<dyn Any>>) {
        let before_unmap = frame_before_unmap(window).0.borrow_mut().take();
        let before_commit = frame_before_commit(window).0.borrow_mut().take();
        match self.frame_shown_now(window).or(before_unmap).or(before_commit) {
            Some(frame) => (frame.geometry, frame.snapshot.map(Rc::from)),
            None => (window.geometry(), None),
        }
    }
}

impl HazelCompositor {
    pub fn remember_frame_if_unmapping(&self, surface: &WlSurface) {
        let unmapping =
            with_states(surface, |states| matches!(states.cached_state.get::<SurfaceAttributes>().current().buffer, Some(BufferAssignment::Removed)));
        if let Some(window) = self.window_with_root_surface(surface).filter(|_| unmapping) {
            self.closing_windows.remember_frame_before_unmap(window);
        }
    }

    pub fn remember_imported_frame_before_commit(&self, surface: &WlSurface) {
        let mut root = surface.clone();
        while let Some(parent) = get_parent(&root) {
            root = parent;
        }
        if let Some(window) = self.window_with_root_surface(&root) {
            self.closing_windows.remember_imported_frame(window);
        }
    }

    pub fn window_above(&self, window: &Window) -> Option<Window> {
        self.space.elements().skip_while(|other| *other != window).nth(1).cloned()
    }

    pub fn drop_settled_closing_windows(&mut self) {
        let now_ms = self.frame_clock.now_ms();
        let settled = self.closing_windows.windows.extract_if(.., |closing| window_properties(&closing.window).borrow().settled(now_ms));
        for closing in settled {
            self.drawing.forget_window(&closing.window);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use super::{StackEntry::*, interleave_closing_windows, shows_a_buffer};
    use crate::{
        compositor::headless_session::HeadlessHazel,
        drawing::{
            drawable::{Drawable, DrawableParent},
            window_picture::DrawableWindow,
        },
        window::weak_window_ref::WeakWindowRef,
    };

    #[test]
    fn a_closing_window_is_drawn_right_below_the_window_that_was_above_it() {
        let order = interleave_closing_windows(&["top", "bottom"], &[("middle", Some("top"))]);
        assert_eq!(order, [Live(0), Closing(0), Live(1)]);
    }

    #[test]
    fn a_closing_window_that_was_on_top_stays_on_top() {
        assert_eq!(interleave_closing_windows(&["a", "b"], &[("c", None)]), [Closing(0), Live(0), Live(1)]);
    }

    #[test]
    fn a_closing_window_follows_the_window_above_it_when_that_one_closes_too() {
        let closing = [("lower", Some("upper")), ("upper", Some("top"))];
        assert_eq!(interleave_closing_windows(&["top", "bottom"], &closing), [Live(0), Closing(1), Closing(0), Live(1)]);
    }

    #[test]
    fn windows_that_closed_from_the_top_keep_their_order() {
        let closing = [("first", None), ("second", None)];
        assert_eq!(interleave_closing_windows(&["live"], &closing), [Closing(0), Closing(1), Live(0)]);
    }

    #[test]
    fn a_closing_window_whose_window_above_is_gone_is_drawn_on_top() {
        assert_eq!(interleave_closing_windows(&["a"], &[("b", Some("gone"))]), [Closing(0), Live(0)]);
    }

    #[test]
    fn a_client_that_vanishes_leaves_its_last_frame_behind() {
        let mut server = HeadlessHazel::start();
        let output = server.add_output("A", 800, 600);
        server.hazel.compositor.closing_windows.capture_with(|root| Some(Box::new(shows_a_buffer(root))));
        let mut client = server.connect();
        let surface = client.map_window(&mut server, (100, 100));
        surface.commit();
        client.roundtrip(&mut server).unwrap();
        let window = server.hazel.compositor.all_windows()[0].clone();
        let picture = Rc::new(RefCell::new(Drawable::Window(DrawableWindow::new(Some(WeakWindowRef::new(&window))))));
        server.hazel.compositor.drawing.add(&DrawableParent::Output(output.downgrade()), picture.clone()).unwrap();

        server.disconnect(client);

        let Drawable::Window(picture) = &*picture.borrow() else { unreachable!() };
        let frame = picture.closed_frame.as_ref().expect("a last frame");
        assert_eq!(frame.snapshot.downcast_ref::<bool>(), Some(&true), "the frame was taken after the surfaces were gone");
        assert_eq!(frame.geometry.size, (100, 100).into());
    }
}
