use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

use smithay::{
    backend::renderer::{
        Frame,
        damage::OutputDamageTracker,
        element::{Element, Id, Kind, RenderElement, UnderlyingStorage},
        gles::{GlesError, GlesRenderer, ffi, link_program},
        utils::{CommitCounter, RendererSurfaceStateUserData},
    },
    output::Output,
    reexports::wayland_server::{Resource, backend::ObjectId, protocol::wl_surface::WlSurface},
    utils::{Buffer as BufferCoords, Logical, Physical, Point, Rectangle, Scale, Size},
    wayland::{
        background_effect::BackgroundEffectSurfaceCachedState,
        compositor::{RectangleKind, RegionAttributes, SurfaceData, TraversalAction, with_surface_tree_downward},
    },
};
use tracing::warn;

use crate::core::{
    corner_cutout::{Matrix3, fragment_to_output_matrix},
    gles_backed::GlesBackedRenderer,
    render::{HazelElement, HazelRenderer},
};

pub const DEFAULT_BLUR_RADIUS: f64 = 24.0;
pub const LARGEST_BLUR_RADIUS: f64 = 192.0;
const MOST_PASSES: u32 = 6;
const WIDEST_OFFSET: f64 = 3.0;

const PASS_VERTEX_SHADER: &str = include_str!("blur_pass.vert");
const DOWNSAMPLE_SHADER: &str = include_str!("blur_downsample.frag");
const UPSAMPLE_SHADER: &str = include_str!("blur_upsample.frag");
const COMPOSITE_VERTEX_SHADER: &str = include_str!("blur_composite.vert");
const COMPOSITE_SHADER: &str = include_str!("blur_composite.frag");
const PIXEL_TOLERANCE: f64 = 1.0e-3;
const UNIT_SQUARE: [f32; 8] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0];

pub fn passes_and_offset(radius: f64) -> (u32, f64) {
    let spread = |passes: u32| f64::from(1u32 << passes);
    let passes = (1..=MOST_PASSES).find(|&passes| radius / spread(passes) <= WIDEST_OFFSET).unwrap_or(MOST_PASSES);
    (passes, radius / spread(passes))
}

pub fn blur_region_rects(region: &RegionAttributes, surface: Rectangle<i32, Logical>) -> Vec<Rectangle<i32, Logical>> {
    region.rects.iter().fold(Vec::new(), |mut rects, (kind, rect)| match kind {
        RectangleKind::Add => {
            let added = rect.intersection(surface).map(|rect| Rectangle::subtract_rects_many([rect], rects.iter().copied())).unwrap_or_default();
            rects.extend(added);
            rects
        }
        RectangleKind::Subtract => Rectangle::subtract_rects_many(rects, [*rect]),
    })
}

fn surface_offset(states: &SurfaceData) -> Option<(Point<i32, Logical>, Size<i32, Logical>)> {
    let state = states.data_map.get::<RendererSurfaceStateUserData>()?.lock().ok()?;
    state.view().map(|view| (view.offset, view.dst))
}

fn rounded(area: Rectangle<f64, Physical>) -> Rectangle<i32, Physical> {
    let start = area.loc.to_i32_round();
    let end = (area.loc + area.size).to_i32_round::<i32>();
    Rectangle::new(start, (end.x - start.x, end.y - start.y).into())
}

pub struct SurfaceTreePlacement {
    pub location: Point<i32, Physical>,
    pub stretch: Option<(Point<i32, Physical>, Scale<f64>)>,
    pub scale: Scale<f64>,
}

impl SurfaceTreePlacement {
    fn place(&self, area: Rectangle<f64, Physical>) -> Rectangle<i32, Physical> {
        let Some((origin, stretch)) = self.stretch else {
            return rounded(area);
        };
        let origin = origin.to_f64();
        let loc = Point::from(((area.loc.x - origin.x) * stretch.x + origin.x, (area.loc.y - origin.y) * stretch.y + origin.y));
        rounded(Rectangle::new(loc, (area.size.w * stretch.x, area.size.h * stretch.y).into()))
    }

    fn blur_regions(&self, surface: &WlSurface) -> Vec<Rectangle<i32, Physical>> {
        let mut regions = Vec::new();
        let scale = self.scale;
        with_surface_tree_downward(
            surface,
            self.location.to_f64(),
            |_, states, location| match surface_offset(states) {
                Some((offset, _)) => TraversalAction::DoChildren(*location + offset.to_f64().to_physical(scale)),
                None => TraversalAction::SkipChildren,
            },
            |_, states, location| {
                let Some((offset, size)) = surface_offset(states) else { return };
                let Some(region) = states.cached_state.get::<BackgroundEffectSurfaceCachedState>().current().blur_region.clone() else { return };
                let location = *location + offset.to_f64().to_physical(scale);
                for rect in blur_region_rects(&region, Rectangle::from_size(size)) {
                    let area = Rectangle::new(location + rect.loc.to_f64().to_physical(scale), rect.size.to_f64().to_physical(scale));
                    regions.push(self.place(area));
                }
            },
            |_, _, _| true,
        );
        regions.retain(|region| !region.is_empty());
        regions
    }
}

#[derive(Clone, Copy, Debug)]
struct PassProgram {
    program: ffi::types::GLuint,
    texture: ffi::types::GLint,
    half_texel: ffi::types::GLint,
    offset: ffi::types::GLint,
    corner: ffi::types::GLint,
}

#[derive(Clone, Copy, Debug)]
struct CompositeProgram {
    program: ffi::types::GLuint,
    texture: ffi::types::GLint,
    projection: ffi::types::GLint,
    source_rect: ffi::types::GLint,
    clip_matrix: ffi::types::GLint,
    clip_rect: ffi::types::GLint,
    clip_radii: ffi::types::GLint,
    alpha: ffi::types::GLint,
    position: ffi::types::GLint,
}

#[derive(Clone, Copy, Debug)]
struct BlurPrograms {
    downsample: PassProgram,
    upsample: PassProgram,
    composite: CompositeProgram,
}

unsafe fn pass_program(gl: &ffi::Gles2, fragment: &str) -> Result<PassProgram, GlesError> {
    unsafe {
        let program = link_program(gl, PASS_VERTEX_SHADER, fragment)?;
        Ok(PassProgram {
            program,
            texture: gl.GetUniformLocation(program, c"tex".as_ptr()),
            half_texel: gl.GetUniformLocation(program, c"half_texel".as_ptr()),
            offset: gl.GetUniformLocation(program, c"offset".as_ptr()),
            corner: gl.GetAttribLocation(program, c"corner".as_ptr()),
        })
    }
}

unsafe fn composite_program(gl: &ffi::Gles2) -> Result<CompositeProgram, GlesError> {
    unsafe {
        let program = link_program(gl, COMPOSITE_VERTEX_SHADER, COMPOSITE_SHADER)?;
        Ok(CompositeProgram {
            program,
            texture: gl.GetUniformLocation(program, c"tex".as_ptr()),
            projection: gl.GetUniformLocation(program, c"projection".as_ptr()),
            source_rect: gl.GetUniformLocation(program, c"source_rect".as_ptr()),
            clip_matrix: gl.GetUniformLocation(program, c"clip_matrix".as_ptr()),
            clip_rect: gl.GetUniformLocation(program, c"clip_rect".as_ptr()),
            clip_radii: gl.GetUniformLocation(program, c"clip_radii".as_ptr()),
            alpha: gl.GetUniformLocation(program, c"alpha".as_ptr()),
            position: gl.GetAttribLocation(program, c"position".as_ptr()),
        })
    }
}

struct CompiledBlurPrograms(Option<BlurPrograms>);

fn compiled_programs(renderer: &mut GlesRenderer) -> Option<BlurPrograms> {
    if let Some(CompiledBlurPrograms(programs)) = renderer.egl_context().user_data().get::<CompiledBlurPrograms>() {
        return *programs;
    }
    let compiled = renderer.with_context(|gl| unsafe {
        Ok::<_, GlesError>(BlurPrograms {
            downsample: pass_program(gl, DOWNSAMPLE_SHADER)?,
            upsample: pass_program(gl, UPSAMPLE_SHADER)?,
            composite: composite_program(gl)?,
        })
    });
    let programs = match compiled {
        Ok(Ok(programs)) => Some(programs),
        Ok(Err(error)) | Err(error) => {
            warn!(?error, "the blur shaders did not compile, nothing is blurred");
            None
        }
    };
    renderer.egl_context().user_data().insert_if_missing(|| CompiledBlurPrograms(programs));
    programs
}

#[derive(Debug)]
struct GlTarget {
    texture: ffi::types::GLuint,
    framebuffer: ffi::types::GLuint,
    size: Size<i32, Physical>,
}

impl GlTarget {
    unsafe fn new(gl: &ffi::Gles2, size: Size<i32, Physical>, format: ffi::types::GLenum, renderable: bool) -> Self {
        unsafe {
            let mut texture = 0;
            gl.GenTextures(1, &raw mut texture);
            gl.BindTexture(ffi::TEXTURE_2D, texture);
            gl.TexParameteri(ffi::TEXTURE_2D, ffi::TEXTURE_MIN_FILTER, ffi::LINEAR as i32);
            gl.TexParameteri(ffi::TEXTURE_2D, ffi::TEXTURE_MAG_FILTER, ffi::LINEAR as i32);
            gl.TexParameteri(ffi::TEXTURE_2D, ffi::TEXTURE_WRAP_S, ffi::CLAMP_TO_EDGE as i32);
            gl.TexParameteri(ffi::TEXTURE_2D, ffi::TEXTURE_WRAP_T, ffi::CLAMP_TO_EDGE as i32);
            gl.TexImage2D(ffi::TEXTURE_2D, 0, format as i32, size.w, size.h, 0, format, ffi::UNSIGNED_BYTE, std::ptr::null());
            let mut framebuffer = 0;
            if renderable {
                gl.GenFramebuffers(1, &raw mut framebuffer);
                gl.BindFramebuffer(ffi::FRAMEBUFFER, framebuffer);
                gl.FramebufferTexture2D(ffi::FRAMEBUFFER, ffi::COLOR_ATTACHMENT0, ffi::TEXTURE_2D, texture, 0);
            }
            Self { texture, framebuffer, size }
        }
    }

    unsafe fn delete(&self, gl: &ffi::Gles2) {
        unsafe {
            if self.framebuffer != 0 {
                gl.DeleteFramebuffers(1, &raw const self.framebuffer);
            }
            gl.DeleteTextures(1, &raw const self.texture);
        }
    }
}

#[derive(Debug, Default)]
struct BlurTextures {
    copy: Option<GlTarget>,
    levels: Vec<GlTarget>,
    result: Option<GlTarget>,
    blurred_for: Option<(CommitCounter, Rectangle<i32, Physical>)>,
}

impl BlurTextures {
    unsafe fn delete(&mut self, gl: &ffi::Gles2) {
        unsafe {
            for target in self.copy.take().into_iter().chain(self.levels.drain(..)).chain(self.result.take()) {
                target.delete(gl);
            }
        }
        self.blurred_for = None;
    }

    fn fits(&self, size: Size<i32, Physical>, passes: u32) -> bool {
        self.copy.as_ref().is_some_and(|copy| copy.size == size) && self.levels.len() == passes as usize
    }

    unsafe fn prepare(&mut self, gl: &ffi::Gles2, size: Size<i32, Physical>, passes: u32) {
        if self.fits(size, passes) {
            return;
        }
        unsafe {
            self.delete(gl);
            self.copy = Some(GlTarget::new(gl, size, ffi::RGB, false));
            self.levels = (1..=passes)
                .map(|pass| {
                    let shrink = |length: i32| ((length + (1 << pass) - 1) >> pass).max(1);
                    GlTarget::new(gl, (shrink(size.w), shrink(size.h)).into(), ffi::RGBA, true)
                })
                .collect();
            self.result = Some(GlTarget::new(gl, size, ffi::RGBA, true));
        }
    }
}

struct SavedGlState {
    framebuffer: ffi::types::GLint,
    viewport: [ffi::types::GLint; 4],
    scissor_box: [ffi::types::GLint; 4],
    scissor_test: bool,
    blend: bool,
    program: ffi::types::GLint,
    active_texture: ffi::types::GLint,
    texture: ffi::types::GLint,
    array_buffer: ffi::types::GLint,
}

impl SavedGlState {
    unsafe fn read(gl: &ffi::Gles2) -> Self {
        let integer = |name| {
            let mut value = 0;
            unsafe { gl.GetIntegerv(name, &raw mut value) };
            value
        };
        let four = |name| {
            let mut value = [0; 4];
            unsafe { gl.GetIntegerv(name, value.as_mut_ptr()) };
            value
        };
        unsafe {
            Self {
                framebuffer: integer(ffi::FRAMEBUFFER_BINDING),
                viewport: four(ffi::VIEWPORT),
                scissor_box: four(ffi::SCISSOR_BOX),
                scissor_test: gl.IsEnabled(ffi::SCISSOR_TEST) == ffi::TRUE,
                blend: gl.IsEnabled(ffi::BLEND) == ffi::TRUE,
                program: integer(ffi::CURRENT_PROGRAM),
                active_texture: integer(ffi::ACTIVE_TEXTURE),
                texture: integer(ffi::TEXTURE_BINDING_2D),
                array_buffer: integer(ffi::ARRAY_BUFFER_BINDING),
            }
        }
    }

    unsafe fn restore(&self, gl: &ffi::Gles2) {
        let enable = |capability, enabled: bool| unsafe { if enabled { gl.Enable(capability) } else { gl.Disable(capability) } };
        unsafe {
            gl.BindFramebuffer(ffi::FRAMEBUFFER, self.framebuffer as u32);
            gl.Viewport(self.viewport[0], self.viewport[1], self.viewport[2], self.viewport[3]);
            gl.Scissor(self.scissor_box[0], self.scissor_box[1], self.scissor_box[2], self.scissor_box[3]);
            enable(ffi::SCISSOR_TEST, self.scissor_test);
            enable(ffi::BLEND, self.blend);
            gl.BlendFunc(ffi::ONE, ffi::ONE_MINUS_SRC_ALPHA);
            gl.UseProgram(self.program as u32);
            gl.ActiveTexture(self.active_texture as u32);
            gl.BindTexture(ffi::TEXTURE_2D, self.texture as u32);
            gl.BindBuffer(ffi::ARRAY_BUFFER, self.array_buffer as u32);
        }
    }

    fn viewport(&self) -> Rectangle<i32, Physical> {
        Rectangle::new((self.viewport[0], self.viewport[1]).into(), (self.viewport[2], self.viewport[3]).into())
    }
}

fn project(projection: &Matrix3, point: Point<f64, Physical>) -> (f64, f64) {
    let m = projection.map(f64::from);
    (m[0] * point.x + m[3] * point.y + m[6], m[1] * point.x + m[4] * point.y + m[7])
}

pub fn framebuffer_area(projection: &Matrix3, viewport: Rectangle<i32, Physical>, area: Rectangle<i32, Physical>) -> Option<Rectangle<i32, Physical>> {
    let area = area.to_f64();
    let corners = [area.loc, area.loc + Point::from((area.size.w, 0.0)), area.loc + Point::from((0.0, area.size.h)), area.loc + area.size.to_point()];
    let pixels = corners.map(|corner| {
        let (x, y) = project(projection, corner);
        (
            f64::from(viewport.loc.x) + f64::midpoint(x, 1.0) * f64::from(viewport.size.w),
            f64::from(viewport.loc.y) + f64::midpoint(y, 1.0) * f64::from(viewport.size.h),
        )
    });
    let least = |pick: fn(&(f64, f64)) -> f64| pixels.iter().map(pick).fold(f64::INFINITY, f64::min);
    let most = |pick: fn(&(f64, f64)) -> f64| pixels.iter().map(pick).fold(f64::NEG_INFINITY, f64::max);
    let (left, bottom) = ((least(|p| p.0) + PIXEL_TOLERANCE).floor() as i32, (least(|p| p.1) + PIXEL_TOLERANCE).floor() as i32);
    let (right, top) = ((most(|p| p.0) - PIXEL_TOLERANCE).ceil() as i32, (most(|p| p.1) - PIXEL_TOLERANCE).ceil() as i32);
    Rectangle::new((left, bottom).into(), (right - left, top - bottom).into()).intersection(viewport)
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
}

impl Blur {
    pub fn element_behind<R: GlesBackedRenderer>(&self, renderer: &mut R, output: &Output, request: &BlurRequest<'_>) -> Option<BlurElement> {
        if self.radius <= 0.0 || request.alpha <= 0.0 {
            return None;
        }
        let regions = request.placement.blur_regions(request.surface);
        if regions.is_empty() {
            return None;
        }
        let programs = compiled_programs(renderer.gles_renderer())?;
        let mode = output.current_mode()?;
        let output_area = Rectangle::from_size(output.current_transform().transform_size(mode.size));
        let radius = self.radius * request.placement.scale.x;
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

pub struct BlurElement {
    slot: Rc<BlurSlot>,
    commit: CommitCounter,
    shape: BlurShape,
    programs: BlurPrograms,
    passes: u32,
    offset: f32,
    alpha: f32,
}

impl BlurElement {
    fn notice_changes_behind<E: Element>(&mut self, behind: &[E]) {
        let mut tracker = self.slot.behind.borrow_mut();
        let changed = match tracker.damage_output(1, behind) {
            Ok((damage, _)) => damage.is_some_and(|damage| damage.iter().any(|rect| rect.overlaps(self.shape.geometry))),
            Err(_) => true,
        };
        if changed {
            self.commit = self.slot.advance();
        }
    }

    unsafe fn run_pass(gl: &ffi::Gles2, program: &PassProgram, source: &GlTarget, target: &GlTarget, offset: f32) {
        unsafe {
            gl.BindFramebuffer(ffi::FRAMEBUFFER, target.framebuffer);
            gl.Viewport(0, 0, target.size.w, target.size.h);
            gl.UseProgram(program.program);
            gl.BindTexture(ffi::TEXTURE_2D, source.texture);
            gl.Uniform1i(program.texture, 0);
            gl.Uniform2f(program.half_texel, 0.5 / target.size.w as f32, 0.5 / target.size.h as f32);
            gl.Uniform1f(program.offset, offset);
            let corner = program.corner as u32;
            gl.VertexAttribPointer(corner, 2, ffi::FLOAT, ffi::FALSE, 0, UNIT_SQUARE.as_ptr().cast());
            gl.EnableVertexAttribArray(corner);
            gl.DrawArrays(ffi::TRIANGLE_STRIP, 0, 4);
            gl.DisableVertexAttribArray(corner);
        }
    }

    unsafe fn blur(&self, gl: &ffi::Gles2, textures: &mut BlurTextures, framebuffer: u32, source_area: Rectangle<i32, Physical>) {
        unsafe {
            textures.prepare(gl, source_area.size, self.passes);
            let (Some(copy), Some(result)) = (&textures.copy, &textures.result) else { return };
            gl.BindFramebuffer(ffi::FRAMEBUFFER, framebuffer);
            gl.BindTexture(ffi::TEXTURE_2D, copy.texture);
            gl.CopyTexSubImage2D(ffi::TEXTURE_2D, 0, 0, 0, source_area.loc.x, source_area.loc.y, source_area.size.w, source_area.size.h);
            gl.Disable(ffi::BLEND);
            let mut source = copy;
            for level in &textures.levels {
                Self::run_pass(gl, &self.programs.downsample, source, level, self.offset);
                source = level;
            }
            for target in textures.levels.iter().rev().skip(1).chain([result]) {
                Self::run_pass(gl, &self.programs.upsample, source, target, self.offset);
                source = target;
            }
        }
    }

    unsafe fn composite(
        &self,
        gl: &ffi::Gles2,
        result: &GlTarget,
        source_area: Rectangle<i32, Physical>,
        projection: &Matrix3,
        clip_matrix: &Matrix3,
        quads: &[Rectangle<i32, Physical>],
    ) {
        let program = &self.programs.composite;
        let vertices: Vec<f32> = quads
            .iter()
            .flat_map(|quad| {
                let (left, top) = (quad.loc.x as f32, quad.loc.y as f32);
                let (right, bottom) = (left + quad.size.w as f32, top + quad.size.h as f32);
                [left, top, right, top, left, bottom, left, bottom, right, top, right, bottom]
            })
            .collect();
        let (clip_rect, clip_radii) = match self.shape.clip {
            Some((rect, radii)) => ([rect.loc.x as f32, rect.loc.y as f32, rect.size.w as f32, rect.size.h as f32], radii),
            None => ([-1.0e6, -1.0e6, 2.0e6, 2.0e6], [0.0; 4]),
        };
        unsafe {
            gl.Enable(ffi::BLEND);
            gl.BlendFunc(ffi::ONE, ffi::ONE_MINUS_SRC_ALPHA);
            gl.UseProgram(program.program);
            gl.BindTexture(ffi::TEXTURE_2D, result.texture);
            gl.Uniform1i(program.texture, 0);
            gl.UniformMatrix3fv(program.projection, 1, ffi::FALSE, projection.as_ptr());
            gl.UniformMatrix3fv(program.clip_matrix, 1, ffi::FALSE, clip_matrix.as_ptr());
            gl.Uniform4f(program.source_rect, source_area.loc.x as f32, source_area.loc.y as f32, source_area.size.w as f32, source_area.size.h as f32);
            gl.Uniform4f(program.clip_rect, clip_rect[0], clip_rect[1], clip_rect[2], clip_rect[3]);
            gl.Uniform4f(program.clip_radii, clip_radii[0], clip_radii[1], clip_radii[2], clip_radii[3]);
            gl.Uniform1f(program.alpha, self.alpha);
            let position = program.position as u32;
            gl.VertexAttribPointer(position, 2, ffi::FLOAT, ffi::FALSE, 0, vertices.as_ptr().cast());
            gl.EnableVertexAttribArray(position);
            gl.DrawArrays(ffi::TRIANGLES, 0, (vertices.len() / 2) as i32);
            gl.DisableVertexAttribArray(position);
        }
    }

    unsafe fn draw_with(&self, gl: &ffi::Gles2, projection: &Matrix3, clip_matrix: &Matrix3, quads: &[Rectangle<i32, Physical>]) {
        unsafe {
            let saved = SavedGlState::read(gl);
            let Some(source_area) = framebuffer_area(projection, saved.viewport(), self.shape.geometry).filter(|area| !area.is_empty()) else { return };
            gl.Disable(ffi::SCISSOR_TEST);
            gl.ActiveTexture(ffi::TEXTURE0);
            gl.BindBuffer(ffi::ARRAY_BUFFER, 0);
            let mut textures = self.slot.textures.borrow_mut();
            let wanted = (self.commit, source_area);
            if textures.blurred_for != Some(wanted) || !textures.fits(source_area.size, self.passes) {
                self.blur(gl, &mut textures, saved.framebuffer as u32, source_area);
                textures.blurred_for = Some(wanted);
            }
            gl.BindFramebuffer(ffi::FRAMEBUFFER, saved.framebuffer as u32);
            gl.Viewport(saved.viewport[0], saved.viewport[1], saved.viewport[2], saved.viewport[3]);
            if let Some(result) = &textures.result {
                self.composite(gl, result, source_area, projection, clip_matrix, quads);
            }
            saved.restore(gl);
        }
    }
}

impl Element for BlurElement {
    fn id(&self) -> &Id {
        &self.slot.id
    }

    fn current_commit(&self) -> CommitCounter {
        self.commit
    }

    fn src(&self) -> Rectangle<f64, BufferCoords> {
        Rectangle::from_size((f64::from(self.shape.geometry.size.w), f64::from(self.shape.geometry.size.h)).into())
    }

    fn geometry(&self, _scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.shape.geometry
    }

    fn kind(&self) -> Kind {
        Kind::Unspecified
    }
}

impl<R: GlesBackedRenderer> RenderElement<R> for BlurElement {
    fn draw(
        &self,
        frame: &mut R::Frame<'_, '_>,
        _src: Rectangle<f64, BufferCoords>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        _opaque_regions: &[Rectangle<i32, Physical>],
        _cache: Option<&smithay::utils::user_data::UserDataMap>,
    ) -> Result<(), R::Error> {
        let gles = R::gles_frame(frame);
        let projection = *gles.projection();
        let viewport = gles.transformation().transform_size(gles.output_size());
        let Some(clip_matrix) = fragment_to_output_matrix(&projection, viewport) else {
            return Ok(());
        };
        let quads: Vec<_> = damage
            .iter()
            .map(|rect| Rectangle::new(rect.loc + dst.loc, rect.size))
            .flat_map(|rect| self.shape.regions.iter().filter_map(move |region| region.intersection(rect)))
            .collect();
        if quads.is_empty() {
            return Ok(());
        }
        if let Err(error) = gles.with_context(|gl| unsafe { self.draw_with(gl, &projection, &clip_matrix, &quads) }) {
            warn!(?error, "could not draw a blur");
        }
        Ok(())
    }

    fn underlying_storage(&self, _renderer: &mut R) -> Option<UnderlyingStorage<'_>> {
        None
    }
}

#[cfg(test)]
mod tests {
    use smithay::wayland::compositor::{RectangleKind, RegionAttributes};

    use super::*;

    #[test]
    fn the_default_radius_blurs_like_three_passes_at_offset_three() {
        assert_eq!(passes_and_offset(DEFAULT_BLUR_RADIUS), (3, 3.0));
        assert_eq!(passes_and_offset(4.0), (1, 2.0));
        assert_eq!(passes_and_offset(LARGEST_BLUR_RADIUS), (6, 3.0));
    }

    #[test]
    fn a_blur_region_adds_and_subtracts_in_order_and_stays_inside_the_surface() {
        let rect = |x, y, w, h| Rectangle::<i32, Logical>::new((x, y).into(), (w, h).into());
        let region = RegionAttributes {
            rects: vec![
                (RectangleKind::Add, rect(-50, -50, 1000, 1000)),
                (RectangleKind::Subtract, rect(0, 0, 100, 20)),
                (RectangleKind::Add, rect(10, 0, 20, 10)),
            ],
        };
        let rects = blur_region_rects(&region, rect(0, 0, 200, 100));
        let area: i32 = rects.iter().map(|rect| rect.size.w * rect.size.h).sum();
        assert_eq!(area, 200 * 100 - 100 * 20 + 20 * 10);
        let inside = |x, y| rects.iter().any(|rect| rect.contains((x, y)));
        assert!(inside(15, 5) && !inside(50, 5) && inside(150, 5) && inside(50, 50) && !inside(250, 50));
        for (index, a) in rects.iter().enumerate() {
            assert!(rects[index + 1..].iter().all(|b| !a.overlaps(*b)), "{rects:?} overlap");
        }
    }

    #[test]
    fn an_output_area_lands_on_the_framebuffer_pixels_it_covers() {
        let (w, h) = (800.0, 600.0);
        let projection = [2.0 / w, 0.0, 0.0, 0.0, -2.0 / h, 0.0, -1.0, 1.0, 1.0];
        let viewport = Rectangle::from_size((800, 600).into());
        let area = framebuffer_area(&projection, viewport, Rectangle::new((100, 50).into(), (200, 100).into()));
        assert_eq!(area, Some(Rectangle::new((100, 450).into(), (200, 100).into())));
        let past_the_edge = framebuffer_area(&projection, viewport, Rectangle::new((700, -20).into(), (200, 100).into()));
        assert_eq!(past_the_edge, Some(Rectangle::new((700, 520).into(), (100, 80).into())));
    }
}
