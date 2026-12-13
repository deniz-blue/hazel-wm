mod style;
#[cfg(test)]
mod tests;
mod tree;

use std::{
    cell::RefCell,
    collections::hash_map::DefaultHasher,
    hash::{Hash, Hasher},
};

use smithay::utils::{Logical, Point, Size};
use taffy::{AvailableSpace, TaffyTree, compute_leaf_layout};

use self::tree::{Builder, Parent, apply, fix_slot_sizes};
use super::{
    drawable::Drawable,
    fonts::FontSpec,
    generation::changes_so_far,
    listing::Listing,
    text::{TextEngine, TextWidthLimit},
};

pub enum Leaf {
    Text { text: String, font: FontSpec, wrap: bool },
    Natural(Size<f64, Logical>),
}

pub struct LayoutCache {
    key: Option<LayoutKey>,
    settled: bool,
    tree: TaffyTree<Leaf>,
}

impl Default for LayoutCache {
    fn default() -> Self {
        Self { key: None, settled: false, tree: TaffyTree::new() }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct LayoutKey {
    changes: u64,
    size: [u64; 2],
    natural_sizes: u64,
}

fn natural_sizes_of_windows(listing: &Listing) -> u64 {
    let mut hasher = DefaultHasher::new();
    for item in listing.items() {
        match &*item.drawable.borrow() {
            Drawable::Window(picture) => {
                let size = picture.natural_size();
                (size.w.to_bits(), size.h.to_bits()).hash(&mut hasher);
            }
            Drawable::Container(container) => natural_sizes_of_windows(&container.children).hash(&mut hasher),
            _ => {}
        }
    }
    hasher.finish()
}

fn measure_text(engine: &mut TextEngine, text: &str, font: &FontSpec, wrap: bool, known: taffy::Size<Option<f32>>) -> taffy::Size<f32> {
    let limit = match known.width {
        None => TextWidthLimit::None,
        Some(width) if wrap => TextWidthLimit::WrapLines(width),
        Some(width) => TextWidthLimit::CutWithEllipsis(width),
    };
    let measured = engine.measure(text, font, limit).map_or((0.0, 0.0), |metrics| (metrics.width, metrics.height));
    taffy::Size { width: known.width.unwrap_or(measured.0), height: known.height.unwrap_or(measured.1) }
}

fn run(tree: &mut TaffyTree<Leaf>, root: taffy::NodeId, size: Size<f64, Logical>, engine: &mut TextEngine) {
    let available = taffy::Size { width: AvailableSpace::Definite(size.w as f32), height: AvailableSpace::Definite(size.h as f32) };
    let _ = tree.compute_layout_with_measure(root, available, |input, _, leaf, style| {
        compute_leaf_layout(
            input,
            style,
            |_, _| 0.0,
            |known, _| match leaf {
                Some(Leaf::Text { text, font, wrap }) => measure_text(engine, text, font, *wrap, known),
                Some(Leaf::Natural(natural)) => taffy::Size { width: natural.w as f32, height: natural.h as f32 },
                None => taffy::Size::ZERO,
            },
        )
    });
}

fn compute(cache: &mut LayoutCache, listing: &Listing, size: Size<f64, Logical>, now_ms: f64, engine: &mut TextEngine) -> bool {
    let tree = &mut cache.tree;
    tree.clear();
    tree.disable_rounding();
    let mut builder = Builder { tree, now_ms, settled: true };
    let built = builder.build_all(listing.items(), &Parent::ROOT, 0);
    let settled = builder.settled;
    let nodes: Vec<_> = built.iter().map(tree::Built::outer_node).collect();
    let Ok(root) = tree.new_with_children(style::root_style(taffy::Size { width: size.w as f32, height: size.h as f32 }), &nodes) else {
        return settled;
    };
    run(tree, root, size, engine);
    if fix_slot_sizes(tree, &built) {
        run(tree, root, size, engine);
    }
    apply(tree, &built, Point::default());
    settled
}

pub fn refresh(listing: &Listing, cache: &RefCell<LayoutCache>, size: Size<f64, Logical>, now_ms: f64, engine: &RefCell<TextEngine>) {
    let key = LayoutKey { changes: changes_so_far(), size: [size.w.to_bits(), size.h.to_bits()], natural_sizes: natural_sizes_of_windows(listing) };
    let mut cache = cache.borrow_mut();
    if cache.settled && cache.key == Some(key) {
        return;
    }
    let settled = compute(&mut cache, listing, size, now_ms, &mut engine.borrow_mut());
    cache.key = Some(key);
    cache.settled = settled;
}
