use std::{cell::RefCell, rc::Rc};

use smithay::{
    desktop::Window,
    input::pointer::PointerHandle,
    output::Output,
    utils::{Logical, Point, Size},
    wayland::shell::wlr_layer::Layer,
};

use super::{
    drawable::{Drawable, DrawableParent},
    generation::note_change,
    image_cache::ImageCache,
    layout::{LayoutCache, refresh},
    listing::{ListedDrawable, Listing, visit_tree},
    text::TextEngine,
    window_picture::ClosedWindowFrame,
};
use crate::{compositor::Hazel, window::weak_window_ref::WeakWindowRef};

pub type SharedDrawable = Rc<RefCell<Drawable>>;

pub struct ParentDrawables {
    parent: DrawableParent,
    listing: Listing,
    layout: RefCell<LayoutCache>,
}

impl ParentDrawables {
    fn new(parent: DrawableParent, listing: Listing) -> Self {
        Self { parent, listing, layout: RefCell::default() }
    }
}

#[derive(Default)]
pub struct Drawing {
    parents: Vec<ParentDrawables>,
    pub text: RefCell<TextEngine>,
    pub images: ImageCache,
}

fn with_container_listing<T>(container: &SharedDrawable, change: impl FnOnce(&mut Listing, bool) -> T) -> T {
    let mut drawable = container.borrow_mut();
    let Drawable::Container(inner) = &mut *drawable else {
        unreachable!("a container parent always holds a container");
    };
    let animate = inner.animates_children().is_some();
    change(&mut inner.children, animate)
}

fn would_loop(container: &SharedDrawable, added: &[SharedDrawable]) -> bool {
    added
        .iter()
        .any(|drawable| Rc::ptr_eq(drawable, container) || matches!(&*drawable.borrow(), Drawable::Container(inner) if inner.contains_drawable(container)))
}

impl Drawing {
    fn entry(&self, parent: &DrawableParent) -> Option<&ParentDrawables> {
        self.parents.iter().find(|entry| entry.parent == *parent)
    }

    fn root_listing_mut(&mut self, parent: &DrawableParent) -> &mut Listing {
        let index = if let Some(index) = self.parents.iter().position(|entry| entry.parent == *parent) {
            index
        } else {
            self.parents.push(ParentDrawables::new(parent.clone(), Listing::default()));
            self.parents.len() - 1
        };
        &mut self.parents[index].listing
    }

    fn change_listing<T>(&mut self, parent: &DrawableParent, change: impl FnOnce(&mut Listing, bool) -> T) -> T {
        note_change();
        match parent {
            DrawableParent::Container(container) => with_container_listing(&container.0, change),
            root => change(self.root_listing_mut(root), false),
        }
    }

    pub fn drawables_of(&self, parent: &DrawableParent) -> Vec<SharedDrawable> {
        match parent {
            DrawableParent::Container(container) => match &*container.0.borrow() {
                Drawable::Container(inner) => inner.children.drawables(),
                _ => vec![],
            },
            root => self.entry(root).map_or_else(Vec::new, |entry| entry.listing.drawables()),
        }
    }

    pub fn add(&mut self, parent: &DrawableParent, drawable: SharedDrawable) -> Result<(), String> {
        if matches!(parent, DrawableParent::Container(container) if would_loop(&container.0, std::slice::from_ref(&drawable))) {
            return Err("a container cannot hold itself, directly or through the containers inside it".to_owned());
        }
        self.change_listing(parent, |listing, animate| listing.add(drawable, animate))
    }

    pub fn remove(&mut self, parent: &DrawableParent, drawable: &SharedDrawable) -> bool {
        let removed = self.change_listing(parent, |listing, animate| {
            let had = listing.contains(drawable);
            let gone = listing.remove(drawable, animate);
            (had, gone)
        });
        self.drop_closed_frames_of_unlisted(removed.1);
        removed.0
    }

    pub fn clear(&mut self, parent: &DrawableParent) {
        match parent {
            DrawableParent::Container(_) => {
                let gone = self.change_listing(parent, |listing, animate| listing.replace(vec![], animate));
                self.drop_closed_frames_of_unlisted(gone.unwrap_or_default());
            }
            root => {
                note_change();
                let cleared: Vec<ParentDrawables> = self.parents.extract_if(.., |entry| entry.parent == *root).collect();
                self.drop_closed_frames_of_unlisted(cleared.into_iter().flat_map(|entry| entry.listing.into_items()).map(|item| item.drawable.clone()));
            }
        }
    }

    pub fn replace(&mut self, parent: &DrawableParent, drawables: Vec<SharedDrawable>) -> Result<(), String> {
        if matches!(parent, DrawableParent::Container(container) if would_loop(&container.0, &drawables)) {
            return Err("a container cannot hold itself, directly or through the containers inside it".to_owned());
        }
        let gone = self.change_listing(parent, |listing, animate| listing.replace(drawables, animate))?;
        self.drop_closed_frames_of_unlisted(gone);
        Ok(())
    }

    pub fn items_of(&self, parent: &DrawableParent) -> Vec<Rc<ListedDrawable>> {
        self.entry(parent).map_or_else(Vec::new, |entry| entry.listing.items().to_vec())
    }

    pub fn is_listed(&self, drawable: &SharedDrawable) -> bool {
        let mut found = false;
        for entry in &self.parents {
            visit_tree(entry.listing.items(), &mut |item| found |= Rc::ptr_eq(&item.drawable, drawable));
        }
        found
    }

    fn drop_closed_frames_of_unlisted(&self, drawables: impl IntoIterator<Item = SharedDrawable>) {
        for drawable in drawables {
            if self.is_listed(&drawable) {
                continue;
            }
            if let Drawable::Window(picture) = &mut *drawable.borrow_mut() {
                picture.closed_frame = None;
            }
        }
    }

    pub fn window_closed(&self, window: &Window, frame: Option<&ClosedWindowFrame>) {
        for entry in &self.parents {
            visit_tree(entry.listing.items(), &mut |item| {
                if let Drawable::Window(picture) = &mut *item.drawable.borrow_mut() {
                    picture.window_closed(window, frame.cloned());
                }
            });
        }
    }

    pub fn windows_in_pictures(&self, list_is_drawn: impl Fn(&DrawableParent) -> bool) -> Vec<Window> {
        let mut windows: Vec<Window> = vec![];
        for entry in self.parents.iter().filter(|entry| list_is_drawn(&entry.parent)) {
            collect_shown_windows(entry.listing.items(), &mut windows);
        }
        windows
    }

    pub fn contains(&self, drawable: &SharedDrawable, point: Point<f64, Logical>) -> bool {
        let mut inside = false;
        let visible = drawable.borrow().placement().visible;
        for entry in &self.parents {
            visit_tree(entry.listing.items(), &mut |item| inside |= visible && Rc::ptr_eq(&item.drawable, drawable) && item.hit_by(point));
        }
        inside
    }

    pub fn drawn_rect(&self, drawable: &SharedDrawable) -> Option<smithay::utils::Rectangle<f64, Logical>> {
        let mut found = None;
        for entry in &self.parents {
            visit_tree(entry.listing.items(), &mut |item| {
                if found.is_none() && Rc::ptr_eq(&item.drawable, drawable) {
                    found = item.drawn_area.get();
                }
            });
        }
        found
    }

    pub fn forget_window(&mut self, window: &Window) {
        self.clear(&DrawableParent::Window(WeakWindowRef::new(window)));
    }

    pub fn forget_output(&mut self, output: &Output) {
        self.clear(&DrawableParent::Output(output.downgrade()));
    }

    pub fn parents(&self) -> impl Iterator<Item = &DrawableParent> {
        self.parents.iter().map(|entry| &entry.parent)
    }

    pub fn keep_only(&mut self, keeps: impl Fn(&DrawableParent, &SharedDrawable) -> bool) -> Vec<ParentDrawables> {
        note_change();
        let mut as_they_were = vec![];
        for ParentDrawables { parent, listing, .. } in std::mem::take(&mut self.parents) {
            let items = listing.into_items();
            let kept: Vec<Rc<ListedDrawable>> = items.iter().filter(|item| keeps(&parent, &item.drawable)).cloned().collect();
            if !kept.is_empty() {
                self.parents.push(ParentDrawables::new(parent.clone(), Listing::from_items(kept)));
            }
            as_they_were.push(ParentDrawables::new(parent, Listing::from_items(items)));
        }
        as_they_were
    }

    pub fn restore_all(&mut self, saved: Vec<ParentDrawables>) {
        note_change();
        self.parents = saved;
    }

    pub fn lay_out(&self, parent: &DrawableParent, size: Size<f64, Logical>, now_ms: f64) {
        let Some(entry) = self.entry(parent) else { return };
        let gone = prune_departed(entry.listing.items(), now_ms);
        if !gone.is_empty() {
            note_change();
            self.drop_closed_frames_of_unlisted(gone);
        }
        refresh(&entry.listing, &entry.layout, size, now_ms, &self.text);
    }

    fn front_first(&self, parent: &DrawableParent, keep: impl Fn(&Drawable) -> bool) -> Vec<Rc<ListedDrawable>> {
        self.entry(parent).map_or_else(Vec::new, |entry| entry.listing.front_first(keep))
    }

    pub fn on_output(&self, output: &Output, layer: Layer) -> Vec<Rc<ListedDrawable>> {
        self.front_first(&DrawableParent::Output(output.downgrade()), |drawable| drawable.placement().layer_or_default() == layer)
    }

    pub fn on_desktop(&self) -> Vec<Rc<ListedDrawable>> {
        self.front_first(&DrawableParent::Desktop, |_| true)
    }

    pub fn on_cursor(&self, pointer: &PointerHandle<Hazel>) -> Vec<Rc<ListedDrawable>> {
        self.front_first(&DrawableParent::Cursor(pointer.clone()), |_| true)
    }

    pub fn on_window(&self, window: &Window) -> Vec<Rc<ListedDrawable>> {
        self.front_first(&DrawableParent::Window(WeakWindowRef::new(window)), |_| true)
    }
}

fn collect_shown_windows(items: &[Rc<ListedDrawable>], windows: &mut Vec<Window>) {
    for item in items.iter().filter(|item| !item.is_leaving()) {
        match &*item.drawable.borrow() {
            Drawable::Window(picture) => {
                if let Some(window) = picture.live_window().filter(|window| picture.placement.visible && !windows.contains(window)) {
                    windows.push(window);
                }
            }
            Drawable::Container(container) if container.placement.visible => collect_shown_windows(container.children.items(), windows),
            _ => {}
        }
    }
}

fn prune_departed(items: &[Rc<ListedDrawable>], now_ms: f64) -> Vec<SharedDrawable> {
    let mut gone = vec![];
    for item in items {
        if let Drawable::Container(container) = &mut *item.drawable.borrow_mut() {
            gone.extend(container.children.prune_departed(now_ms));
            gone.extend(prune_departed(container.children.items(), now_ms));
        }
    }
    gone
}

#[cfg(test)]
mod tests {
    use smithay::{
        output::{PhysicalProperties, Subpixel},
        utils::Rectangle,
    };

    use super::*;
    use crate::drawing::{drawable::DrawableRect, plain_or_animated::PlainOrAnimated, window_picture::DrawableWindow};

    fn output(name: &str) -> Output {
        Output::new(
            name.into(),
            PhysicalProperties { size: (0, 0).into(), subpixel: Subpixel::Unknown, make: String::new(), model: String::new(), serial_number: String::new() },
        )
    }

    fn rectangle(z: i32, layer: Option<Layer>) -> SharedDrawable {
        let mut drawable = DrawableRect::default();
        drawable.placement.z = z;
        drawable.placement.layer = layer;
        Rc::new(RefCell::new(Drawable::Rect(drawable)))
    }

    fn add_on(drawing: &mut Drawing, output: &Output, z: i32, layer: Layer) -> SharedDrawable {
        let drawable = rectangle(z, Some(layer));
        drawing.add(&DrawableParent::Output(output.downgrade()), drawable.clone()).unwrap();
        drawable
    }

    fn same(found: &[Rc<ListedDrawable>], expected: &[&SharedDrawable]) -> bool {
        found.len() == expected.len() && found.iter().zip(expected).all(|(listed, drawable)| Rc::ptr_eq(&listed.drawable, drawable))
    }

    fn on_output(drawing: &Drawing, output: &Output, layer: Layer) -> Vec<Rc<ListedDrawable>> {
        drawing.lay_out(&DrawableParent::Output(output.downgrade()), Size::from((100.0, 100.0)), 0.0);
        drawing.on_output(output, layer)
    }

    #[test]
    fn drawables_come_back_front_first_with_later_ones_on_top_of_equal_z() {
        let (mut drawing, output) = (Drawing::default(), output("a"));
        let low = add_on(&mut drawing, &output, 0, Layer::Top);
        let high = add_on(&mut drawing, &output, 5, Layer::Top);
        let later = add_on(&mut drawing, &output, 0, Layer::Top);
        assert!(same(&on_output(&drawing, &output, Layer::Top), &[&high, &later, &low]));
    }

    #[test]
    fn a_layer_only_returns_its_own_drawables_and_top_is_the_default() {
        let (mut drawing, output) = (Drawing::default(), output("a"));
        add_on(&mut drawing, &output, 0, Layer::Bottom);
        drawing.add(&DrawableParent::Output(output.downgrade()), rectangle(0, None)).unwrap();
        assert_eq!(on_output(&drawing, &output, Layer::Top).len(), 1);
        assert_eq!(on_output(&drawing, &output, Layer::Bottom).len(), 1);
    }

    #[test]
    fn one_drawable_in_two_lists_is_drawn_in_each_with_its_own_pixels() {
        let (mut drawing, first, second) = (Drawing::default(), output("a"), output("b"));
        let shared = add_on(&mut drawing, &first, 0, Layer::Top);
        drawing.add(&DrawableParent::Output(second.downgrade()), shared.clone()).unwrap();
        let (on_first, on_second) = (on_output(&drawing, &first, Layer::Top), on_output(&drawing, &second, Layer::Top));
        assert!(same(&on_first, &[&shared]) && same(&on_second, &[&shared]));
        let first_cache = on_output(&drawing, &first, Layer::Top)[0].prepared.as_ptr();
        assert_ne!(first_cache, on_output(&drawing, &second, Layer::Top)[0].prepared.as_ptr());
    }

    #[test]
    fn adding_twice_to_one_list_is_refused() {
        let (mut drawing, output) = (Drawing::default(), output("a"));
        let drawable = add_on(&mut drawing, &output, 0, Layer::Top);
        assert!(drawing.add(&DrawableParent::Output(output.downgrade()), drawable).is_err());
    }

    #[test]
    fn replacing_keeps_the_order_given_and_refuses_repeats() {
        let (mut drawing, output) = (Drawing::default(), output("a"));
        let parent = DrawableParent::Output(output.downgrade());
        let (a, b) = (rectangle(0, None), rectangle(0, None));
        drawing.replace(&parent, vec![a.clone(), b.clone()]).unwrap();
        assert!(same(&on_output(&drawing, &output, Layer::Top), &[&b, &a]));
        drawing.replace(&parent, vec![b.clone(), a.clone()]).unwrap();
        assert!(same(&on_output(&drawing, &output, Layer::Top), &[&a, &b]));
        assert!(drawing.replace(&parent, vec![a.clone(), a.clone()]).is_err());
        assert_eq!(drawing.drawables_of(&parent).len(), 2);
    }

    #[test]
    fn forgetting_an_output_empties_its_list_only() {
        let (mut drawing, first, second) = (Drawing::default(), output("a"), output("b"));
        add_on(&mut drawing, &first, 0, Layer::Top);
        add_on(&mut drawing, &second, 0, Layer::Top);
        drawing.forget_output(&first);
        assert!(on_output(&drawing, &first, Layer::Top).is_empty());
        assert_eq!(on_output(&drawing, &second, Layer::Top).len(), 1);
    }

    #[test]
    fn the_desktop_takes_right_and_bottom_anchors() {
        let mut drawing = Drawing::default();
        let drawable = rectangle(0, None);
        drawable.borrow_mut().placement_mut().horizontal.end = Some(PlainOrAnimated::Plain(0.0));
        drawing.add(&DrawableParent::Desktop, drawable).unwrap();
    }

    #[test]
    fn only_the_kept_drawables_stay_listed_and_the_lists_come_back_when_restored() {
        let (mut drawing, output) = (Drawing::default(), output("a"));
        let below = add_on(&mut drawing, &output, 0, Layer::Top);
        let dropped = add_on(&mut drawing, &output, 0, Layer::Top);
        let above = add_on(&mut drawing, &output, 0, Layer::Top);
        let saved = drawing.keep_only(|_, drawable| !Rc::ptr_eq(drawable, &dropped));
        assert!(same(&on_output(&drawing, &output, Layer::Top), &[&above, &below]));
        drawing.restore_all(saved);
        assert!(same(&on_output(&drawing, &output, Layer::Top), &[&above, &dropped, &below]));
    }

    fn closed_window_picture() -> SharedDrawable {
        let mut picture = DrawableWindow::new(None);
        let geometry = smithay::utils::Rectangle::from_size((40, 30).into());
        picture.closed_frame = Some(ClosedWindowFrame { geometry, snapshot: Rc::new(()) });
        Rc::new(RefCell::new(Drawable::Window(picture)))
    }

    fn keeps_closed_frame(drawable: &SharedDrawable) -> bool {
        matches!(&*drawable.borrow(), Drawable::Window(picture) if picture.closed_frame.is_some())
    }

    #[test]
    fn a_closed_window_frame_is_kept_while_the_picture_is_in_any_list() {
        let (mut drawing, first, second) = (Drawing::default(), output("a"), output("b"));
        let (first, second) = (DrawableParent::Output(first.downgrade()), DrawableParent::Output(second.downgrade()));
        let picture = closed_window_picture();
        drawing.add(&first, picture.clone()).unwrap();
        drawing.add(&DrawableParent::Desktop, picture.clone()).unwrap();
        drawing.add(&second, picture.clone()).unwrap();
        drawing.remove(&first, &picture);
        drawing.replace(&DrawableParent::Desktop, vec![]).unwrap();
        assert!(keeps_closed_frame(&picture));
        drawing.clear(&second);
        assert!(!keeps_closed_frame(&picture));
    }

    #[test]
    fn a_drawable_contains_points_inside_any_copy_while_visible_and_listed() {
        let (mut drawing, first, second) = (Drawing::default(), output("a"), output("b"));
        let drawable = add_on(&mut drawing, &first, 0, Layer::Top);
        let (first, second) = (DrawableParent::Output(first.downgrade()), DrawableParent::Output(second.downgrade()));
        drawing.add(&second, drawable.clone()).unwrap();
        let inside_first = Point::from((5.0, 5.0));
        let inside_second = Point::from((105.0, 5.0));
        assert!(!drawing.contains(&drawable, inside_first), "nothing is drawn before the first frame");
        let draw = |parent: &DrawableParent, x: f64| {
            let listed = drawing.entry(parent).unwrap().listing.items().iter().find(|listed| Rc::ptr_eq(&listed.drawable, &drawable)).unwrap();
            listed.drawn_area.set(Some(Rectangle::new((x, 0.0).into(), (10.0, 10.0).into())));
        };
        draw(&first, 0.0);
        draw(&second, 100.0);
        assert!(drawing.contains(&drawable, inside_first) && drawing.contains(&drawable, inside_second));
        assert!(!drawing.contains(&drawable, Point::from((50.0, 5.0))));
        drawable.borrow_mut().placement_mut().visible = false;
        assert!(!drawing.contains(&drawable, inside_first));
        drawable.borrow_mut().placement_mut().visible = true;
        drawing.remove(&first, &drawable);
        assert!(!drawing.contains(&drawable, inside_first) && drawing.contains(&drawable, inside_second));
    }

    #[test]
    fn hidden_drawables_are_not_returned_and_removed_ones_are_gone() {
        let (mut drawing, output) = (Drawing::default(), output("a"));
        let drawable = add_on(&mut drawing, &output, 0, Layer::Top);
        drawable.borrow_mut().placement_mut().visible = false;
        assert!(on_output(&drawing, &output, Layer::Top).is_empty());
        let parent = DrawableParent::Output(output.downgrade());
        assert!(drawing.remove(&parent, &drawable));
        assert!(!drawing.remove(&parent, &drawable));
    }
}
