use smithay::backend::renderer::gles::{GlesError, GlesRenderer, ffi, link_program};
use tracing::warn;

const PASS_VERTEX_SHADER: &str = include_str!("pass.vert");
const DOWNSAMPLE_SHADER: &str = include_str!("downsample.frag");
const UPSAMPLE_SHADER: &str = include_str!("upsample.frag");
const COMPOSITE_VERTEX_SHADER: &str = include_str!("composite.vert");
const COMPOSITE_SHADER: &str = include_str!("composite.frag");

#[derive(Clone, Copy, Debug)]
pub(super) struct PassProgram {
    pub(super) program: ffi::types::GLuint,
    pub(super) texture: ffi::types::GLint,
    pub(super) half_texel: ffi::types::GLint,
    pub(super) offset: ffi::types::GLint,
    pub(super) corner: ffi::types::GLint,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct CompositeProgram {
    pub(super) program: ffi::types::GLuint,
    pub(super) texture: ffi::types::GLint,
    pub(super) projection: ffi::types::GLint,
    pub(super) source_rect: ffi::types::GLint,
    pub(super) clip_matrix: ffi::types::GLint,
    pub(super) clip_rect: ffi::types::GLint,
    pub(super) clip_radii: ffi::types::GLint,
    pub(super) alpha: ffi::types::GLint,
    pub(super) position: ffi::types::GLint,
}

#[derive(Clone, Copy, Debug)]
pub(super) struct BlurPrograms {
    pub(super) downsample: PassProgram,
    pub(super) upsample: PassProgram,
    pub(super) composite: CompositeProgram,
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

pub(super) fn compiled_programs(renderer: &mut GlesRenderer) -> Option<BlurPrograms> {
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
