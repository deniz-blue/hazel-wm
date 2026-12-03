use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use smithay::{
    desktop::Window,
    input::pointer::PointerHandle,
    output::Output,
    utils::{Logical, Point, Rectangle},
    wayland::shell::wlr_layer::Layer,
};

use super::{
    drawable::{Drawable, DrawableParent},
    image::ImageCache,
    prepared::PreparedByScale,
    text::TextEngine,
    window_picture::{ClosedWindowFrame, PictureElementIds},
};
use crate::core::Hazel;

pub type SharedDrawable = Rc<RefCell<Drawable>>;

pub struct ListedDrawable {
    pub drawable: SharedDrawable,
    pub prepared: RefCell<PreparedByScale>,
    pub picture_ids: PictureElementIds,
    pub drawn_area: Cell<Option<Rectangle<f64, Logical>>>,
}

impl ListedDrawable {
    fn new(drawable: SharedDrawable) -> Self {
        Self { drawable, prepared: RefCell::default(), picture_ids: PictureElementIds::default(), drawn_area: Cell::new(None) }
    }
}

pub struct ParentDrawables {
    parent: DrawableParent,
    listed: Vec<ListedDrawable>,
}

#[derive(Default)]
pub struct Drawing {
    parents: Vec<ParentDrawables>,
    pub text: RefCell<TextEngine>,
    pub images: ImageCache,
}

impl Drawing {
    fn listed(&self, parent: &DrawableParent) -> &[ListedDrawable] {
        self.parents.iter().find(|entry| entry.parent == *parent).map_or(&[], |entry| &entry.listed)
    }

    fn listed_mut(&mut self, parent: &DrawableParent) -> &mut Vec<ListedDrawable> {
        let index = if let Some(index) = self.parents.iter().position(|entry| entry.parent == *parent) {
            index
        } else {
            self.parents.push(ParentDrawables { parent: parent.clone(), listed: Vec::new() });
            self.parents.len() - 1
        };
        &mut self.parents[index].listed
    }

    pub fn drawables_of(&self, parent: &DrawableParent) -> Vec<SharedDrawable> {
        self.listed(parent).iter().map(|listed| listed.drawable.clone()).collect()
    }

    pub fn add(&mut self, parent: &DrawableParent, drawable: SharedDrawable) -> Result<(), String> {
        let listed = self.listed_mut(parent);
        if listed.iter().any(|listed| Rc::ptr_eq(&listed.drawable, &drawable)) {
            return Err("the drawable is already in this list".to_owned());
        }
        listed.push(ListedDrawable::new(drawable));
        Ok(())
    }

    pub fn remove(&mut self, parent: &DrawableParent, drawable: &SharedDrawable) -> bool {
        let listed = self.listed_mut(parent);
        let before = listed.len();
        listed.retain(|listed| !Rc::ptr_eq(&listed.drawable, drawable));
        let removed = listed.len() != before;
        if removed {
            self.drop_closed_frames_of_unlisted([drawable.clone()]);
        }
        removed
    }

    pub fn clear(&mut self, parent: &DrawableParent) {
        let cleared: Vec<ParentDrawables> = self.parents.extract_if(.., |entry| entry.parent == *parent).collect();
        self.drop_closed_frames_of_unlisted(cleared.into_iter().flat_map(|entry| entry.listed).map(|listed| listed.drawable));
    }

    fn is_listed(&self, drawable: &SharedDrawable) -> bool {
        self.parents.iter().flat_map(|entry| &entry.listed).any(|listed| Rc::ptr_eq(&listed.drawable, drawable))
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
        for listed in self.parents.iter().flat_map(|entry| &entry.listed) {
            if let Drawable::Window(picture) = &mut *listed.drawable.borrow_mut() {
                picture.window_closed(window, frame.cloned());
            }
        }
    }

    pub fn windows_in_pictures(&self, list_is_drawn: impl Fn(&DrawableParent) -> bool) -> Vec<Window> {
        let mut windows: Vec<Window> = Vec::new();
        for entry in self.parents.iter().filter(|entry| list_is_drawn(&entry.parent)) {
            for listed in &entry.listed {
                let drawable = listed.drawable.borrow();
                let Drawable::Window(picture) = &*drawable else { continue };
                if let Some(window) = picture.live_window().filter(|window| picture.placement.visible && !windows.contains(window)) {
                    windows.push(window.clone());
                }
            }
        }
        windows
    }

    pub fn replace(&mut self, parent: &DrawableParent, drawables: Vec<SharedDrawable>) -> Result<(), String> {
        for (index, drawable) in drawables.iter().enumerate() {
            if drawables[..index].iter().any(|earlier| Rc::ptr_eq(earlier, drawable)) {
                return Err(format!("drawable {} is already in the list at an earlier place", index + 1));
            }
        }
        let mut kept = std::mem::take(self.listed_mut(parent));
        let replaced = drawables
            .into_iter()
            .map(|drawable| match kept.iter().position(|listed| Rc::ptr_eq(&listed.drawable, &drawable)) {
                Some(index) => kept.swap_remove(index),
                None => ListedDrawable::new(drawable),
            })
            .collect();
        *self.listed_mut(parent) = replaced;
        self.drop_closed_frames_of_unlisted(kept.into_iter().map(|listed| listed.drawable));
        Ok(())
    }

    pub fn contains(&self, drawable: &SharedDrawable, point: Point<f64, Logical>) -> bool {
        drawable.borrow().placement().visible
            && self
                .parents
                .iter()
                .flat_map(|entry| &entry.listed)
                .filter(|listed| Rc::ptr_eq(&listed.drawable, drawable))
                .any(|listed| listed.drawn_area.get().is_some_and(|area| area.contains(point)))
    }

    pub fn forget_window(&mut self, window: &Window) {
        self.clear(&DrawableParent::Window(window.clone()));
    }

    pub fn forget_output(&mut self, output: &Output) {
        self.clear(&DrawableParent::Output(output.downgrade()));
    }

    pub fn parents(&self) -> impl Iterator<Item = &DrawableParent> {
        self.parents.iter().map(|entry| &entry.parent)
    }

    pub fn keep_only(&mut self, keeps: impl Fn(&DrawableParent, &SharedDrawable) -> bool) -> Vec<ParentDrawables> {
        let mut as_they_were = Vec::new();
        for ParentDrawables { parent, listed } in std::mem::take(&mut self.parents) {
            let (mut kept, mut before) = (Vec::new(), Vec::new());
            for listed in listed {
                if keeps(&parent, &listed.drawable) {
                    before.push(ListedDrawable::new(listed.drawable.clone()));
                    kept.push(listed);
                } else {
                    before.push(listed);
                }
            }
            if !kept.is_empty() {
                self.parents.push(ParentDrawables { parent: parent.clone(), listed: kept });
            }
            as_they_were.push(ParentDrawables { parent, listed: before });
        }
        as_they_were
    }

    pub fn restore_all(&mut self, saved: Vec<ParentDrawables>) {
        self.parents = saved;
    }

    fn visible_front_first(&self, parent: &DrawableParent, keep: impl Fn(&Drawable) -> bool) -> Vec<&ListedDrawable> {
        let mut found: Vec<(usize, &ListedDrawable)> = self
            .listed(parent)
            .iter()
            .enumerate()
            .filter(|(_, listed)| {
                let drawable = listed.drawable.borrow();
                drawable.placement().visible && keep(&drawable)
            })
            .collect();
        found.sort_by_key(|(index, listed)| std::cmp::Reverse((listed.drawable.borrow().placement().z, *index)));
        found.into_iter().map(|(_, listed)| listed).collect()
    }

    pub fn on_output(&self, output: &Output, layer: Layer) -> Vec<&ListedDrawable> {
        self.visible_front_first(&DrawableParent::Output(output.downgrade()), |drawable| drawable.placement().layer_or_default() == layer)
    }

    pub fn on_desktop(&self) -> Vec<&ListedDrawable> {
        self.visible_front_first(&DrawableParent::Desktop, |_| true)
    }

    pub fn on_cursor(&self, pointer: &PointerHandle<Hazel>) -> Vec<&ListedDrawable> {
        self.visible_front_first(&DrawableParent::Cursor(pointer.clone()), |_| true)
    }

    pub fn on_window(&self, window: &Window) -> Vec<&ListedDrawable> {
        self.visible_front_first(&DrawableParent::Window(window.clone()), |_| true)
    }
}

#[cfg(test)]
mod tests {
    use smithay::output::{PhysicalProperties, Subpixel};

    use super::*;
    use crate::core::drawing::{drawable::DrawableRect, plain_or_animated::PlainOrAnimated, window_picture::DrawableWindow};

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

    fn same(found: &[&ListedDrawable], expected: &[&SharedDrawable]) -> bool {
        found.len() == expected.len() && found.iter().zip(expected).all(|(listed, drawable)| Rc::ptr_eq(&listed.drawable, drawable))
    }

    #[test]
    fn drawables_come_back_front_first_with_later_ones_on_top_of_equal_z() {
        let (mut drawing, output) = (Drawing::default(), output("a"));
        let low = add_on(&mut drawing, &output, 0, Layer::Top);
        let high = add_on(&mut drawing, &output, 5, Layer::Top);
        let later = add_on(&mut drawing, &output, 0, Layer::Top);
        assert!(same(&drawing.on_output(&output, Layer::Top), &[&high, &later, &low]));
    }

    #[test]
    fn a_layer_only_returns_its_own_drawables_and_top_is_the_default() {
        let (mut drawing, output) = (Drawing::default(), output("a"));
        add_on(&mut drawing, &output, 0, Layer::Bottom);
        drawing.add(&DrawableParent::Output(output.downgrade()), rectangle(0, None)).unwrap();
        assert_eq!(drawing.on_output(&output, Layer::Top).len(), 1);
        assert_eq!(drawing.on_output(&output, Layer::Bottom).len(), 1);
    }

    #[test]
    fn one_drawable_in_two_lists_is_drawn_in_each_with_its_own_pixels() {
        let (mut drawing, first, second) = (Drawing::default(), output("a"), output("b"));
        let shared = add_on(&mut drawing, &first, 0, Layer::Top);
        drawing.add(&DrawableParent::Output(second.downgrade()), shared.clone()).unwrap();
        let (on_first, on_second) = (drawing.on_output(&first, Layer::Top), drawing.on_output(&second, Layer::Top));
        assert!(same(&on_first, &[&shared]) && same(&on_second, &[&shared]));
        let first_cache = drawing.on_output(&first, Layer::Top)[0].prepared.as_ptr();
        assert_ne!(first_cache, drawing.on_output(&second, Layer::Top)[0].prepared.as_ptr());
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
        assert!(same(&drawing.on_output(&output, Layer::Top), &[&b, &a]));
        drawing.replace(&parent, vec![b.clone(), a.clone()]).unwrap();
        assert!(same(&drawing.on_output(&output, Layer::Top), &[&a, &b]));
        assert!(drawing.replace(&parent, vec![a.clone(), a.clone()]).is_err());
        assert_eq!(drawing.drawables_of(&parent).len(), 2);
    }

    #[test]
    fn forgetting_an_output_empties_its_list_only() {
        let (mut drawing, first, second) = (Drawing::default(), output("a"), output("b"));
        add_on(&mut drawing, &first, 0, Layer::Top);
        add_on(&mut drawing, &second, 0, Layer::Top);
        drawing.forget_output(&first);
        assert!(drawing.on_output(&first, Layer::Top).is_empty());
        assert_eq!(drawing.on_output(&second, Layer::Top).len(), 1);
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
        assert!(same(&drawing.on_output(&output, Layer::Top), &[&above, &below]));
        drawing.restore_all(saved);
        assert!(same(&drawing.on_output(&output, Layer::Top), &[&above, &dropped, &below]));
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
        drawing.replace(&DrawableParent::Desktop, Vec::new()).unwrap();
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
            let listed = drawing.listed(parent).iter().find(|listed| Rc::ptr_eq(&listed.drawable, &drawable)).unwrap();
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
        assert!(drawing.on_output(&output, Layer::Top).is_empty());
        let parent = DrawableParent::Output(output.downgrade());
        assert!(drawing.remove(&parent, &drawable));
        assert!(!drawing.remove(&parent, &drawable));
    }
}
