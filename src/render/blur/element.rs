use std::rc::Rc;

use smithay::{
    backend::renderer::{
        Frame,
        element::{Element, Id, Kind, RenderElement, UnderlyingStorage},
        gles::ffi,
        utils::CommitCounter,
    },
    utils::{Buffer as BufferCoords, Physical, Rectangle, Scale},
};
use tracing::warn;

use super::{
    BlurShape, BlurSlot,
    gl_state::{SavedGlState, framebuffer_area},
    programs::{BlurPrograms, PassProgram},
    textures::{BlurTextures, GlTarget},
};
use crate::render::{
    corner_cutout::{Matrix3, fragment_to_output_matrix},
    gles_backed::GlesBackedRenderer,
};

const UNIT_SQUARE: [f32; 8] = [0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 1.0];

pub struct BlurElement {
    pub(super) slot: Rc<BlurSlot>,
    pub(super) commit: CommitCounter,
    pub(super) shape: BlurShape,
    pub(super) programs: BlurPrograms,
    pub(super) passes: u32,
    pub(super) offset: f32,
    pub(super) alpha: f32,
}

impl BlurElement {
    pub(super) fn notice_changes_behind<E: Element>(&mut self, behind: &[E]) {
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
