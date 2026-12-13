use std::{cell::Cell, rc::Rc};

use super::{drawable::Drawable, listing::Listing, placement::DrawablePlacement, plain_or_animated::PlainOrAnimated};
use crate::{animation::spring::Spring, geometry::insets::LuaInsets};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Flow {
    Row,
    Column,
}

#[derive(Clone, Debug)]
pub struct DrawableContainer {
    pub placement: DrawablePlacement,
    pub children: Listing,
    pub flow: Option<Flow>,
    pub gap: PlainOrAnimated<f64>,
    pub padding: PlainOrAnimated<LuaInsets>,
    pub clip: bool,
    pub child_spring: Option<Spring>,
    pub has_been_drawn: Rc<Cell<bool>>,
    pub listed: Rc<Cell<bool>>,
}

impl Default for DrawableContainer {
    fn default() -> Self {
        Self {
            placement: DrawablePlacement::default(),
            children: Listing::default(),
            flow: None,
            gap: PlainOrAnimated::Plain(0.0),
            padding: PlainOrAnimated::Plain(LuaInsets::default()),
            clip: false,
            child_spring: None,
            has_been_drawn: Rc::default(),
            listed: Rc::default(),
        }
    }
}

impl DrawableContainer {
    pub fn animates_children(&self) -> Option<Spring> {
        self.flow.and(self.child_spring).filter(|_| self.has_been_drawn.get())
    }

    pub fn settled(&self, now_ms: f64) -> bool {
        self.gap.settled(now_ms) && self.padding.settled(now_ms)
    }

    pub fn contains_drawable(&self, wanted: &super::store::SharedDrawable) -> bool {
        self.children
            .items()
            .iter()
            .any(|item| Rc::ptr_eq(&item.drawable, wanted) || matches!(&*item.drawable.borrow(), Drawable::Container(inner) if inner.contains_drawable(wanted)))
    }
}
