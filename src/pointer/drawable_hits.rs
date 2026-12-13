use std::rc::Rc;

use smithay::{
    desktop::Window,
    output::Output,
    utils::{Logical, Point},
    wayland::shell::wlr_layer::Layer,
};

use crate::{
    compositor::state::HazelCompositor,
    drawing::{drawable::Drawable, listing::ListedDrawable, store::SharedDrawable},
    window::stacking::RelativeToTopLayer,
};

struct Hits {
    point: Point<f64, Logical>,
    front_first: Vec<SharedDrawable>,
}

impl Hits {
    fn add_item(&mut self, item: &ListedDrawable) {
        if !self.front_first.iter().any(|known| Rc::ptr_eq(known, &item.drawable)) {
            self.front_first.push(item.drawable.clone());
        }
    }

    fn add_list(&mut self, front_first: &[Rc<ListedDrawable>]) {
        for item in front_first {
            let children = match &*item.drawable.borrow() {
                Drawable::Container(container) => Self::shown_children(container.children.items()),
                _ => vec![],
            };
            self.add_list(&children);
            if item.hit_by(self.point) && item.drawable.borrow().placement().visible {
                self.add_item(item);
            }
        }
    }

    fn shown_children(children: &[Rc<ListedDrawable>]) -> Vec<Rc<ListedDrawable>> {
        let mut shown: Vec<(usize, Rc<ListedDrawable>)> = children.iter().cloned().enumerate().filter(|(_, child)| child.laid_out.get().shown).collect();
        shown.sort_by_key(|(index, child)| std::cmp::Reverse((child.drawable.borrow().placement().z, *index)));
        shown.into_iter().map(|(_, child)| child).collect()
    }
}

fn in_front_of_and_behind_the_window(items: Vec<Rc<ListedDrawable>>) -> (Vec<Rc<ListedDrawable>>, Vec<Rc<ListedDrawable>>) {
    items.into_iter().partition(|item| item.drawable.borrow().placement().z >= 0)
}

impl HazelCompositor {
    pub fn drawables_under(&self, point: Point<f64, Logical>) -> Vec<SharedDrawable> {
        let mut hits = Hits { point, front_first: vec![] };
        if !self.session_lock.is_active() {
            let _ = self.collect_hits(&mut hits);
        }
        hits.front_first
    }

    fn collect_hits(&self, hits: &mut Hits) -> Option<()> {
        for pointer in self.pointers.keys() {
            hits.add_list(&self.drawing.on_cursor(pointer));
        }
        self.collect_layer_hits(hits, &[Layer::Overlay])?;
        self.collect_window_hits(hits, RelativeToTopLayer::Above)?;
        self.collect_layer_hits(hits, &[Layer::Top])?;
        self.collect_window_hits(hits, RelativeToTopLayer::Below)?;
        self.collect_layer_hits(hits, &[Layer::Bottom])?;
        self.collect_layer_hits(hits, &[Layer::Background])
    }

    fn collect_layer_hits(&self, hits: &mut Hits, layers: &[Layer]) -> Option<()> {
        if self.layer_under(hits.point, layers).is_some() {
            return None;
        }
        let outputs: Vec<&Output> = self.space.outputs().collect();
        for layer in layers {
            for output in &outputs {
                hits.add_list(&self.drawing.on_output(output, *layer));
            }
        }
        Some(())
    }

    fn collect_window_hits(&self, hits: &mut Hits, side: RelativeToTopLayer) -> Option<()> {
        let desktop = match side {
            RelativeToTopLayer::Above => (vec![], vec![]),
            RelativeToTopLayer::Below => in_front_of_and_behind_the_window(self.drawing.on_desktop()),
        };
        hits.add_list(&desktop.0);
        let windows: Vec<Window> = self.space.elements().rev().filter(|window| self.relative_to_top_layer(window) == side).cloned().collect();
        for window in &windows {
            let (in_front, behind) = in_front_of_and_behind_the_window(self.drawing.on_window(window));
            hits.add_list(&in_front);
            if self.surface_under_window(window, hits.point).is_some() {
                return None;
            }
            hits.add_list(&behind);
        }
        hits.add_list(&desktop.1);
        Some(())
    }
}
