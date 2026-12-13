use std::{cell::RefCell, rc::Rc};

use smithay::utils::{Logical, Rectangle, Size};

use super::{LayoutCache, refresh};
use crate::{
    animation::spring::Spring,
    drawing::{
        container::{DrawableContainer, Flow},
        drawable::{Drawable, DrawableRect},
        drawable_text::DrawableText,
        listing::{ListedDrawable, Listing},
        placement::AxisAnchors,
        plain_or_animated::PlainOrAnimated::Plain,
        store::SharedDrawable,
        text::TextEngine,
    },
    geometry::insets::LuaInsets,
};

fn shared(drawable: Drawable) -> SharedDrawable {
    Rc::new(RefCell::new(drawable))
}

fn axis(start: Option<f64>, end: Option<f64>, length: Option<f64>) -> AxisAnchors {
    AxisAnchors { start: start.map(Plain), end: end.map(Plain), length: length.map(Plain) }
}

fn rect(horizontal: AxisAnchors, vertical: AxisAnchors) -> SharedDrawable {
    let mut rect = DrawableRect::default();
    (rect.placement.horizontal, rect.placement.vertical) = (horizontal, vertical);
    shared(Drawable::Rect(rect))
}

fn sized(width: f64, height: f64) -> SharedDrawable {
    rect(axis(None, None, Some(width)), axis(None, None, Some(height)))
}

fn container(flow: Option<Flow>, horizontal: AxisAnchors, vertical: AxisAnchors, configure: impl FnOnce(&mut DrawableContainer)) -> SharedDrawable {
    let mut container = DrawableContainer { flow, ..DrawableContainer::default() };
    (container.placement.horizontal, container.placement.vertical) = (horizontal, vertical);
    configure(&mut container);
    shared(Drawable::Container(container))
}

fn fill(container: &SharedDrawable, children: &[&SharedDrawable]) {
    let Drawable::Container(container) = &mut *container.borrow_mut() else { unreachable!() };
    for child in children {
        container.children.add((*child).clone(), false).unwrap();
    }
}

struct Laid {
    listing: Listing,
    cache: RefCell<LayoutCache>,
    engine: RefCell<TextEngine>,
}

impl Laid {
    fn new(roots: &[&SharedDrawable]) -> Self {
        let mut listing = Listing::default();
        for root in roots {
            listing.add((*root).clone(), false).unwrap();
        }
        Self { listing, cache: RefCell::default(), engine: RefCell::default() }
    }

    fn lay_out(&self, size: (f64, f64), now_ms: f64) {
        super::super::generation::note_change();
        refresh(&self.listing, &self.cache, Size::from(size), now_ms, &self.engine);
    }

    fn settled(&self) -> bool {
        self.cache.borrow().settled
    }
}

fn find(items: &[Rc<ListedDrawable>], drawable: &SharedDrawable) -> Option<Rc<ListedDrawable>> {
    for item in items {
        if Rc::ptr_eq(&item.drawable, drawable) {
            return Some(item.clone());
        }
        if let Drawable::Container(container) = &*item.drawable.borrow()
            && let Some(found) = find(container.children.items(), drawable)
        {
            return Some(found);
        }
    }
    None
}

fn area(laid: &Laid, drawable: &SharedDrawable) -> Rectangle<f64, Logical> {
    find(laid.listing.items(), drawable).expect("listed").laid_out.get().area
}

fn assert_area(actual: Rectangle<f64, Logical>, expected: (f64, f64, f64, f64)) {
    let close = |a: f64, b: f64| (a - b).abs() < 0.01;
    assert!(
        close(actual.loc.x, expected.0) && close(actual.loc.y, expected.1) && close(actual.size.w, expected.2) && close(actual.size.h, expected.3),
        "{actual:?} is not {expected:?}"
    );
}

#[test]
fn each_axis_of_a_root_drawable_takes_any_two_of_start_end_and_length() {
    let at = |start, end, length| {
        let drawable = rect(axis(start, end, length), axis(None, None, Some(10.0)));
        let laid = Laid::new(&[&drawable]);
        laid.lay_out((100.0, 50.0), 0.0);
        let area = area(&laid, &drawable);
        (area.loc.x, area.size.w)
    };
    assert_eq!(at(Some(10.0), Some(20.0), None), (10.0, 70.0));
    assert_eq!(at(Some(10.0), None, Some(30.0)), (10.0, 30.0));
    assert_eq!(at(None, Some(10.0), Some(30.0)), (60.0, 30.0));
    assert_eq!(at(Some(-2.0), Some(-2.0), None), (-2.0, 104.0));
    assert_eq!(at(None, None, Some(30.0)), (0.0, 30.0));
    assert_eq!(at(Some(60.0), Some(60.0), None), (60.0, 0.0));
}

#[test]
fn a_root_drawable_without_a_size_or_a_natural_one_is_empty_at_its_anchor() {
    let drawable = rect(axis(Some(4.5), None, None), axis(None, Some(0.0), None));
    let laid = Laid::new(&[&drawable]);
    laid.lay_out((100.0, 50.0), 0.0);
    assert_area(area(&laid, &drawable), (4.5, 50.0, 0.0, 0.0));
}

#[test]
fn a_zero_sized_root_puts_right_and_bottom_anchors_before_its_origin() {
    let drawable = rect(axis(None, Some(0.0), Some(20.0)), axis(None, Some(5.0), Some(10.0)));
    let laid = Laid::new(&[&drawable]);
    laid.lay_out((0.0, 0.0), 0.0);
    assert_area(area(&laid, &drawable), (-20.0, -15.0, 20.0, 10.0));
}

#[test]
fn a_column_stacks_children_with_a_gap_and_stretches_them_across() {
    let (a, b) = (rect(axis(None, None, None), axis(None, None, Some(10.0))), sized(30.0, 20.0));
    let column = container(Some(Flow::Column), axis(Some(5.0), None, Some(100.0)), axis(Some(7.0), None, None), |container| {
        container.gap = Plain(4.0);
    });
    fill(&column, &[&a, &b]);
    let laid = Laid::new(&[&column]);
    laid.lay_out((400.0, 300.0), 0.0);
    assert_area(area(&laid, &column), (5.0, 7.0, 100.0, 34.0));
    assert_area(area(&laid, &a), (5.0, 7.0, 100.0, 10.0));
    assert_area(area(&laid, &b), (5.0, 21.0, 30.0, 20.0));
}

#[test]
fn a_row_puts_children_side_by_side_and_stretches_them_down() {
    let (a, b) = (rect(axis(None, None, Some(10.0)), axis(None, None, None)), sized(20.0, 5.0));
    let row = container(Some(Flow::Row), axis(Some(0.0), None, None), axis(Some(0.0), None, Some(40.0)), |container| container.gap = Plain(3.0));
    fill(&row, &[&a, &b]);
    let laid = Laid::new(&[&row]);
    laid.lay_out((400.0, 300.0), 0.0);
    assert_area(area(&laid, &row), (0.0, 0.0, 33.0, 40.0));
    assert_area(area(&laid, &a), (0.0, 0.0, 10.0, 40.0));
    assert_area(area(&laid, &b), (13.0, 0.0, 20.0, 5.0));
}

#[test]
fn a_container_without_a_size_wraps_its_children_and_padding() {
    let (a, b) = (sized(30.0, 10.0), sized(50.0, 10.0));
    let column = container(Some(Flow::Column), axis(Some(10.0), None, None), axis(Some(10.0), None, None), |container| {
        container.padding = Plain(LuaInsets::from_sides([1.0, 2.0, 3.0, 4.0]));
        container.gap = Plain(5.0);
    });
    fill(&column, &[&a, &b]);
    let laid = Laid::new(&[&column]);
    laid.lay_out((400.0, 300.0), 0.0);
    assert_area(area(&laid, &column), (10.0, 10.0, 56.0, 29.0));
    assert_area(area(&laid, &a), (14.0, 11.0, 30.0, 10.0));
    assert_area(area(&laid, &b), (14.0, 26.0, 50.0, 10.0));
}

#[test]
fn an_anchored_child_leaves_the_flow_and_sits_in_the_container() {
    let (flowing, pinned) = (sized(10.0, 10.0), rect(axis(None, Some(2.0), Some(6.0)), axis(Some(1.0), None, Some(6.0))));
    let column = container(Some(Flow::Column), axis(Some(0.0), None, Some(50.0)), axis(Some(0.0), None, Some(50.0)), |_| {});
    fill(&column, &[&pinned, &flowing]);
    let laid = Laid::new(&[&column]);
    laid.lay_out((400.0, 300.0), 0.0);
    assert_area(area(&laid, &flowing), (0.0, 0.0, 10.0, 10.0));
    assert_area(area(&laid, &pinned), (42.0, 1.0, 6.0, 6.0));
}

#[test]
fn a_container_without_flow_only_anchors_its_children() {
    let background = rect(axis(Some(0.0), Some(0.0), None), axis(Some(0.0), Some(0.0), None));
    let corner = rect(axis(None, Some(2.0), Some(8.0)), axis(None, Some(2.0), Some(8.0)));
    let group = container(None, axis(Some(10.0), None, Some(60.0)), axis(Some(20.0), None, Some(40.0)), |_| {});
    fill(&group, &[&background, &corner]);
    let laid = Laid::new(&[&group]);
    laid.lay_out((400.0, 300.0), 0.0);
    assert_area(area(&laid, &background), (10.0, 20.0, 60.0, 40.0));
    assert_area(area(&laid, &corner), (60.0, 50.0, 8.0, 8.0));
}

#[test]
fn nested_containers_add_their_offsets() {
    let leaf = sized(5.0, 5.0);
    let inner = container(Some(Flow::Column), axis(Some(3.0), None, None), axis(Some(4.0), None, None), |_| {});
    fill(&inner, &[&leaf]);
    let outer = container(None, axis(Some(10.0), None, Some(100.0)), axis(Some(20.0), None, Some(100.0)), |_| {});
    fill(&outer, &[&inner]);
    let laid = Laid::new(&[&outer]);
    laid.lay_out((400.0, 300.0), 0.0);
    assert_area(area(&laid, &inner), (13.0, 24.0, 5.0, 5.0));
    assert_area(area(&laid, &leaf), (13.0, 24.0, 5.0, 5.0));
}

#[test]
fn a_hidden_child_takes_no_room_in_the_flow() {
    let (first, hidden, last) = (sized(10.0, 10.0), sized(10.0, 10.0), sized(10.0, 10.0));
    hidden.borrow_mut().placement_mut().visible = false;
    let column = container(Some(Flow::Column), axis(Some(0.0), None, Some(50.0)), axis(Some(0.0), None, None), |container| container.gap = Plain(2.0));
    fill(&column, &[&first, &hidden, &last]);
    let laid = Laid::new(&[&column]);
    laid.lay_out((400.0, 300.0), 0.0);
    assert_area(area(&laid, &last), (0.0, 12.0, 10.0, 10.0));
    assert!(!find(laid.listing.items(), &hidden).unwrap().laid_out.get().shown);
}

#[test]
fn text_in_a_column_is_given_the_container_width_and_otherwise_its_own() {
    let mut engine = TextEngine::default();
    assert!(engine.font_count() > 0, "these tests need at least one installed font");
    let stretched = shared(Drawable::Text(DrawableText { text: "hello".into(), ..DrawableText::default() }));
    let anchored = shared(Drawable::Text(DrawableText { text: "hello".into(), ..DrawableText::default() }));
    anchored.borrow_mut().placement_mut().horizontal = axis(Some(0.0), None, None);
    let column = container(Some(Flow::Column), axis(Some(0.0), None, Some(200.0)), axis(Some(0.0), None, None), |_| {});
    fill(&column, &[&stretched, &anchored]);
    let laid = Laid::new(&[&column]);
    laid.lay_out((400.0, 300.0), 0.0);
    let stretched_item = find(laid.listing.items(), &stretched).unwrap().laid_out.get();
    assert_eq!(stretched_item.text_width, Some(200));
    assert_eq!(stretched_item.area.size.w, 200.0);
    let anchored_item = find(laid.listing.items(), &anchored).unwrap().laid_out.get();
    assert_eq!(anchored_item.text_width, None);
    assert!(anchored_item.area.size.w > 5.0 && anchored_item.area.size.w < 200.0);
    assert_eq!(anchored_item.area.size.h, stretched_item.area.size.h);
}

#[test]
fn a_container_around_text_is_as_wide_as_the_text() {
    let mut engine = TextEngine::default();
    assert!(engine.font_count() > 0, "these tests need at least one installed font");
    let text = shared(Drawable::Text(DrawableText { text: "a label".into(), ..DrawableText::default() }));
    let row = container(Some(Flow::Row), axis(Some(0.0), None, None), axis(Some(0.0), None, None), |container| {
        container.padding = Plain(LuaInsets::from_sides([2.0, 6.0, 2.0, 6.0]));
    });
    fill(&row, &[&text]);
    let laid = Laid::new(&[&row]);
    laid.lay_out((400.0, 300.0), 0.0);
    let (row_area, text_area) = (area(&laid, &row), area(&laid, &text));
    assert!((row_area.size.w - text_area.size.w - 12.0).abs() < 0.01, "{row_area:?} {text_area:?}");
    assert!((row_area.size.h - text_area.size.h - 4.0).abs() < 0.01);
    assert_eq!(text_area.loc, (6.0, 2.0).into());
}

#[test]
fn a_change_is_picked_up_once_it_is_announced() {
    let drawable = sized(10.0, 10.0);
    let laid = Laid::new(&[&drawable]);
    laid.lay_out((100.0, 100.0), 0.0);
    assert!(laid.settled());
    drawable.borrow_mut().placement_mut().horizontal = axis(Some(30.0), None, Some(10.0));
    laid.lay_out((100.0, 100.0), 0.0);
    assert_eq!(area(&laid, &drawable).loc.x, 30.0);
}

fn spring_column(spring: bool) -> SharedDrawable {
    container(Some(Flow::Column), axis(Some(0.0), None, Some(50.0)), axis(Some(0.0), None, None), |container| {
        container.child_spring = spring.then(Spring::default);
        container.has_been_drawn.set(true);
    })
}

fn add_to_container(parent: &SharedDrawable, child: &SharedDrawable) {
    let Drawable::Container(container) = &mut *parent.borrow_mut() else { unreachable!() };
    container.children.add(child.clone(), true).unwrap();
}

#[test]
fn an_added_child_grows_along_the_flow_and_is_clipped_to_its_growing_slot() {
    let (first, second) = (sized(20.0, 20.0), sized(20.0, 20.0));
    let column = spring_column(true);
    fill(&column, &[&first]);
    let laid = Laid::new(&[&column]);
    laid.lay_out((400.0, 300.0), 0.0);
    add_to_container(&column, &second);
    laid.lay_out((400.0, 300.0), 1000.0);
    assert_area(area(&laid, &column), (0.0, 0.0, 50.0, 20.0));
    laid.lay_out((400.0, 300.0), 1060.0);
    let item = find(laid.listing.items(), &second).unwrap().laid_out.get();
    let slot = item.slot.expect("a growing child has a slot");
    assert!(slot.size.h > 0.0 && slot.size.h < 20.0, "{slot:?}");
    assert_eq!(item.area.size.h, 20.0);
    assert!(!laid.settled());
    laid.lay_out((400.0, 300.0), 20_000.0);
    assert!(laid.settled());
    assert_area(area(&laid, &second), (0.0, 20.0, 20.0, 20.0));
    assert!(find(laid.listing.items(), &second).unwrap().laid_out.get().slot.is_none());
}

#[test]
fn a_removed_child_shrinks_to_nothing_and_is_then_dropped() {
    let (first, second) = (sized(20.0, 20.0), sized(20.0, 20.0));
    let column = spring_column(true);
    fill(&column, &[&first, &second]);
    let laid = Laid::new(&[&column]);
    laid.lay_out((400.0, 300.0), 0.0);
    {
        let Drawable::Container(inner) = &mut *column.borrow_mut() else { unreachable!() };
        inner.children.remove(&first, true);
    }
    laid.lay_out((400.0, 300.0), 1000.0);
    laid.lay_out((400.0, 300.0), 1060.0);
    let item = find(laid.listing.items(), &first).unwrap().laid_out.get();
    assert!(item.shown && item.slot.unwrap().size.h < 20.0);
    laid.lay_out((400.0, 300.0), 20_000.0);
    assert!(!find(laid.listing.items(), &first).unwrap().laid_out.get().shown);
    assert_area(area(&laid, &second), (0.0, 0.0, 20.0, 20.0));
    let Drawable::Container(inner) = &mut *column.borrow_mut() else { unreachable!() };
    assert_eq!(inner.children.prune_departed(20_000.0).len(), 1);
}

#[test]
fn without_a_child_spring_children_appear_and_vanish_at_once() {
    let (first, second) = (sized(20.0, 20.0), sized(20.0, 20.0));
    let column = spring_column(false);
    fill(&column, &[&first]);
    let laid = Laid::new(&[&column]);
    laid.lay_out((400.0, 300.0), 0.0);
    add_to_container(&column, &second);
    laid.lay_out((400.0, 300.0), 1000.0);
    assert_area(area(&laid, &second), (0.0, 20.0, 20.0, 20.0));
    assert!(laid.settled());
}
