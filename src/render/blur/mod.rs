mod background_effect;
mod element;
mod gl_state;
mod programs;
mod regions;
mod textures;

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

pub use element::BlurElement;
pub use regions::SurfaceTreePlacement;
use smithay::{
    backend::renderer::{damage::OutputDamageTracker, element::Id, utils::CommitCounter},
    output::Output,
    reexports::wayland_server::{Resource, backend::ObjectId, protocol::wl_surface::WlSurface},
    utils::{Logical, Physical, Point, Rectangle, Size},
};
use textures::BlurTextures;
use tracing::warn;

use crate::render::{
    elements::{HazelElement, HazelRenderer},
    gles_backed::GlesBackedRenderer,
};

const DEFAULT_BLUR_RADIUS: f64 = 24.0;
pub const LARGEST_BLUR_RADIUS: f64 = 192.0;
const MOST_PASSES: u32 = 6;
const WIDEST_OFFSET: f64 = 3.0;

fn passes_and_offset(radius: f64) -> (u32, f64) {
    let spread = |passes: u32| f64::from(1u32 << passes);
    let passes = (1..=MOST_PASSES).find(|&passes| radius / spread(passes) <= WIDEST_OFFSET).unwrap_or(MOST_PASSES);
    (passes, radius / spread(passes))
}

#[derive(Clone, Debug, PartialEq)]
struct BlurShape {
    geometry: Rectangle<i32, Physical>,
    regions: Vec<Rectangle<i32, Physical>>,
    clip: Option<(Rectangle<i32, Physical>, [f32; 4])>,
    radius: f64,
}

struct BlurSlot {
    id: Id,
    commit: Cell<CommitCounter>,
    shape: RefCell<Option<BlurShape>>,
    behind: RefCell<OutputDamageTracker>,
    textures: RefCell<BlurTextures>,
    used: Cell<bool>,
}

impl BlurSlot {
    fn advance(&self) -> CommitCounter {
        let mut commit = self.commit.get();
        commit.increment();
        self.commit.set(commit);
        commit
    }
}

pub struct Blur {
    pub radius: f64,
    slots: RefCell<HashMap<(ObjectId, String), Rc<BlurSlot>>>,
    textures_to_delete: RefCell<Vec<BlurTextures>>,
}

impl Default for Blur {
    fn default() -> Self {
        Self { radius: DEFAULT_BLUR_RADIUS, slots: RefCell::default(), textures_to_delete: RefCell::default() }
    }
}

pub struct BlurRequest<'a> {
    pub surface: &'a WlSurface,
    pub placement: SurfaceTreePlacement,
    pub clip: Option<(Rectangle<i32, Physical>, [f32; 4])>,
    pub alpha: f32,
    pub radius: Option<f64>,
    pub behind: Option<Rectangle<i32, Logical>>,
}

impl Blur {
    pub fn element_behind<R: GlesBackedRenderer>(&self, renderer: &mut R, output: &Output, request: &BlurRequest<'_>) -> Option<BlurElement> {
        let radius = request.radius.unwrap_or(self.radius);
        if radius <= 0.0 || request.alpha <= 0.0 {
            return None;
        }
        let regions = request.regions();
        if regions.is_empty() {
            return None;
        }
        let programs = programs::compiled_programs(renderer.gles_renderer())?;
        let mode = output.current_mode()?;
        let output_area = Rectangle::from_size(output.current_transform().transform_size(mode.size));
        let radius = radius * request.placement.scale.x;
        let padding = (2.0 * radius).ceil() as i32;
        let regions: Vec<_> = regions.into_iter().filter_map(|region| region.intersection(output_area)).collect();
        let bounds = regions.iter().copied().reduce(Rectangle::merge)?;
        let geometry =
            Rectangle::new(bounds.loc - Point::from((padding, padding)), bounds.size + Size::from((2 * padding, 2 * padding))).intersection(output_area)?;
        let shape = BlurShape { geometry, regions, clip: request.clip, radius };

        let key = (request.surface.id(), output.name());
        let slot = self
            .slots
            .borrow_mut()
            .entry(key)
            .or_insert_with(|| {
                Rc::new(BlurSlot {
                    id: Id::new(),
                    commit: Cell::new(CommitCounter::default()),
                    shape: RefCell::new(None),
                    behind: RefCell::new(OutputDamageTracker::from_output(output)),
                    textures: RefCell::default(),
                    used: Cell::new(false),
                })
            })
            .clone();
        slot.used.set(true);
        let commit = if slot.shape.borrow().as_ref() == Some(&shape) {
            slot.commit.get()
        } else {
            *slot.shape.borrow_mut() = Some(shape.clone());
            slot.advance()
        };
        let (passes, offset) = passes_and_offset(radius);
        Some(BlurElement { slot, commit, shape, programs, passes, offset: offset as f32, alpha: request.alpha })
    }

    pub fn settle<R>(&self, output: &Output, elements: &mut [HazelElement<R>])
    where
        R: HazelRenderer,
        <R as smithay::backend::renderer::RendererSuper>::TextureId: Send + Clone + 'static,
    {
        for index in (0..elements.len()).rev() {
            let (front, behind) = elements.split_at_mut(index + 1);
            if let HazelElement::Blur(blur) = &mut front[index] {
                blur.notice_changes_behind(behind);
            }
        }
        let name = output.name();
        let mut textures_to_delete = self.textures_to_delete.borrow_mut();
        self.slots.borrow_mut().retain(|(_, slot_output), slot| {
            if *slot_output != name {
                return true;
            }
            let used = slot.used.replace(false);
            if !used {
                textures_to_delete.push(slot.textures.take());
            }
            used
        });
    }

    pub fn delete_unused_textures<R: GlesBackedRenderer>(&self, renderer: &mut R) {
        let mut unused = self.textures_to_delete.borrow_mut();
        if unused.is_empty() {
            return;
        }
        let deleted = renderer.gles_renderer().with_context(|gl| {
            for textures in unused.iter_mut() {
                unsafe { textures.delete(gl) };
            }
        });
        if let Err(error) = deleted {
            warn!(?error, "could not delete blur textures");
        }
        unused.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_radius_blurs_like_three_passes_at_offset_three() {
        assert_eq!(passes_and_offset(DEFAULT_BLUR_RADIUS), (3, 3.0));
        assert_eq!(passes_and_offset(4.0), (1, 2.0));
        assert_eq!(passes_and_offset(LARGEST_BLUR_RADIUS), (6, 3.0));
    }
}
