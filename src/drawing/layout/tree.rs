use std::rc::Rc;

use smithay::utils::{Logical, Point, Rectangle, Size};
use taffy::{Dimension, Display, FlexDirection, NodeId, Position, Style, TaffyTree, style_helpers::length};

use super::{
    Leaf,
    style::{Offsets, child_style, container_style},
};
use crate::{
    animation::spring::Spring,
    drawing::{
        container::Flow,
        drawable::Drawable,
        listing::{LaidOut, ListedDrawable},
    },
};

const DEEPEST_NESTING: usize = 32;

#[derive(Clone, Copy)]
pub struct Parent {
    pub flow: Option<Flow>,
    pub cross_wraps: bool,
    pub spring: Option<Spring>,
}

impl Parent {
    pub const ROOT: Self = Self { flow: None, cross_wraps: false, spring: None };
}

struct Slot {
    node: NodeId,
    cross_animates: bool,
    amount: f64,
    child_style: Style,
    flow: Flow,
}

pub struct Built {
    listed: Rc<ListedDrawable>,
    node: NodeId,
    slot: Option<Slot>,
    children: Vec<Built>,
    width_from_above: bool,
}

impl Built {
    pub fn outer_node(&self) -> NodeId {
        self.slot.as_ref().map_or(self.node, |slot| slot.node)
    }
}

pub struct Builder<'a> {
    pub tree: &'a mut TaffyTree<Leaf>,
    pub now_ms: f64,
    pub settled: bool,
}

impl Builder<'_> {
    pub fn build_all(&mut self, items: &[Rc<ListedDrawable>], parent: &Parent, depth: usize) -> Vec<Built> {
        items.iter().filter_map(|item| self.build(item, parent, depth)).collect()
    }

    fn build(&mut self, item: &Rc<ListedDrawable>, parent: &Parent, depth: usize) -> Option<Built> {
        let drawable = item.drawable.borrow();
        let placement = drawable.placement();
        let offsets = Offsets::of(&drawable, self.now_ms);
        let flows = parent.flow.is_some() && !offsets.is_anchored();
        let spring = if flows { parent.spring } else { None };
        let amount = item.presence.borrow_mut().amount_at(placement.visible, spring, self.now_ms);
        self.settled &= item.presence.borrow().settled(self.now_ms) && placement.settled(self.now_ms);
        if amount <= 0.0 || depth > DEEPEST_NESTING {
            item.forget_drawing();
            return None;
        }
        let width_stretched = flows && parent.flow == Some(Flow::Column) && offsets.across.length.is_none();
        let height_stretched = flows && parent.flow == Some(Flow::Row) && offsets.down.length.is_none();
        let width_from_above = offsets.width_from_above(width_stretched);
        let style = child_style(&offsets, flows);
        let (node, children) = match &*drawable {
            Drawable::Container(container) => {
                self.settled &= container.settled(self.now_ms);
                let cross_from_above = if container.flow == Some(Flow::Column) { width_from_above } else { offsets.height_from_above(height_stretched) };
                let inner = Parent { flow: container.flow, cross_wraps: !cross_from_above, spring: container.animates_children() };
                let children = self.build_all(container.children.items(), &inner, depth + 1);
                let nodes: Vec<NodeId> = children.iter().map(Built::outer_node).collect();
                let padding = container.padding.value_at(self.now_ms).sides();
                let container_style = container_style(&style, container.flow, container.gap.value_at(self.now_ms), padding);
                (self.tree.new_with_children(container_style, &nodes).ok()?, children)
            }
            Drawable::Text(text) => {
                (self.tree.new_leaf_with_context(style.clone(), Leaf::Text { text: text.text.clone(), font: text.font.clone(), wrap: text.wrap }).ok()?, vec![])
            }
            Drawable::Image(image) => (self.tree.new_leaf_with_context(style.clone(), Leaf::Natural(image.image.size())).ok()?, vec![]),
            Drawable::Window(picture) => (self.tree.new_leaf_with_context(style.clone(), Leaf::Natural(picture.natural_size())).ok()?, vec![]),
            Drawable::Rect(_) => (self.tree.new_leaf(style.clone()).ok()?, vec![]),
        };
        let animating = flows && spring.is_some() && !(item.presence.borrow().settled(self.now_ms) && (amount - 1.0).abs() < f64::EPSILON);
        let slot = if animating { self.slot_for(node, parent, amount, &style) } else { None };
        Some(Built { listed: item.clone(), node, slot, children, width_from_above })
    }

    fn slot_for(&mut self, node: NodeId, parent: &Parent, amount: f64, child_style: &Style) -> Option<Slot> {
        let flow = parent.flow?;
        let style = Style {
            display: Display::Flex,
            position: Position::Relative,
            flex_direction: if flow == Flow::Column { FlexDirection::Column } else { FlexDirection::Row },
            flex_shrink: 0.0,
            flex_grow: 0.0,
            ..Style::default()
        };
        let slot = self.tree.new_with_children(style, &[node]).ok()?;
        let in_flow = Style { position: Position::Relative, inset: taffy::Rect::auto(), ..child_style.clone() };
        self.tree.set_style(node, in_flow.clone()).ok()?;
        Some(Slot { node: slot, cross_animates: parent.cross_wraps, amount, child_style: in_flow, flow })
    }
}

pub fn fix_slot_sizes(tree: &mut TaffyTree<Leaf>, built: &[Built]) -> bool {
    let mut any = false;
    for item in built {
        if let Some(slot) = &item.slot {
            any = true;
            let Ok(measured) = tree.layout(slot.node).map(|layout| layout.size) else { continue };
            let (main, cross) = if slot.flow == Flow::Column { (measured.height, measured.width) } else { (measured.width, measured.height) };
            let scaled = |full: f32| -> Dimension { length(full * slot.amount as f32) };
            let fixed = |full: f32| -> Dimension { length(full) };
            let mut slot_style = tree.style(slot.node).cloned().unwrap_or_default();
            let mut child_style = slot.child_style.clone();
            let (slot_size, child_size) = if slot.flow == Flow::Column {
                (&mut slot_style.size.height, &mut child_style.size.height)
            } else {
                (&mut slot_style.size.width, &mut child_style.size.width)
            };
            (*slot_size, *child_size) = (scaled(main), fixed(main));
            if slot.cross_animates {
                let (slot_cross, child_cross) = if slot.flow == Flow::Column {
                    (&mut slot_style.size.width, &mut child_style.size.width)
                } else {
                    (&mut slot_style.size.height, &mut child_style.size.height)
                };
                (*slot_cross, *child_cross) = (scaled(cross), fixed(cross));
            }
            let _ = tree.set_style(slot.node, slot_style);
            let _ = tree.set_style(item.node, child_style);
        }
        any |= fix_slot_sizes(tree, &item.children);
    }
    any
}

pub fn apply(tree: &TaffyTree<Leaf>, built: &[Built], origin: Point<f64, Logical>) {
    for item in built {
        let place = |node: NodeId| tree.layout(node).map(|layout| (layout.location, layout.size)).unwrap_or_default();
        let (outer_location, outer_size) = place(item.outer_node());
        let outer_origin = origin + Point::from((f64::from(outer_location.x), f64::from(outer_location.y)));
        let (node_origin, slot) = if item.slot.is_some() {
            let (location, _) = place(item.node);
            let slot = Rectangle::new(outer_origin, Size::from((f64::from(outer_size.width), f64::from(outer_size.height))));
            (outer_origin + Point::from((f64::from(location.x), f64::from(location.y))), Some(slot))
        } else {
            (outer_origin, None)
        };
        let (_, size) = place(item.node);
        let size = Size::from((f64::from(size.width), f64::from(size.height)));
        let text_width = (item.width_from_above && matches!(&*item.listed.drawable.borrow(), Drawable::Text(_))).then(|| size.w.round() as i32);
        item.listed.laid_out.set(LaidOut { shown: true, area: Rectangle::new(node_origin, size), slot, text_width });
        apply(tree, &item.children, node_origin);
    }
}
