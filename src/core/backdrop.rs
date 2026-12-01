use std::{cell::RefCell, collections::HashMap};

use smithay::{
    backend::renderer::element::{
        Kind,
        solid::{SolidColorBuffer, SolidColorRenderElement},
    },
    output::Output,
    utils::{Logical, Scale, Size},
};

use crate::core::drawing::{pixels::Color, plain_or_animated::PlainOrAnimated};

pub struct Backdrop {
    pub color: PlainOrAnimated<Color>,
    buffers: RefCell<HashMap<String, SolidColorBuffer>>,
}

impl Backdrop {
    pub fn new(color: Color) -> Self {
        Self { color: PlainOrAnimated::Plain(color), buffers: RefCell::default() }
    }

    pub fn element(&self, output: &Output, size: Size<i32, Logical>, scale: Scale<f64>, now_ms: f64) -> SolidColorRenderElement {
        let mut buffers = self.buffers.borrow_mut();
        let buffer = buffers.entry(output.name()).or_default();
        buffer.update(size, self.color.value_at(now_ms));
        SolidColorRenderElement::from_buffer(buffer, (0, 0), scale, 1.0, Kind::Unspecified)
    }

    pub fn forget_outputs(&self) {
        self.buffers.borrow_mut().clear();
    }
}
