use smithay::{
    backend::renderer::{gles::ffi, utils::CommitCounter},
    utils::{Physical, Rectangle, Size},
};

#[derive(Debug)]
pub(super) struct GlTarget {
    pub(super) texture: ffi::types::GLuint,
    pub(super) framebuffer: ffi::types::GLuint,
    pub(super) size: Size<i32, Physical>,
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
pub(super) struct BlurTextures {
    pub(super) copy: Option<GlTarget>,
    pub(super) levels: Vec<GlTarget>,
    pub(super) result: Option<GlTarget>,
    pub(super) blurred_for: Option<(CommitCounter, Rectangle<i32, Physical>)>,
}

impl BlurTextures {
    pub(super) unsafe fn delete(&mut self, gl: &ffi::Gles2) {
        unsafe {
            for target in self.copy.take().into_iter().chain(self.levels.drain(..)).chain(self.result.take()) {
                target.delete(gl);
            }
        }
        self.blurred_for = None;
    }

    pub(super) fn fits(&self, size: Size<i32, Physical>, passes: u32) -> bool {
        self.copy.as_ref().is_some_and(|copy| copy.size == size) && self.levels.len() == passes as usize
    }

    pub(super) unsafe fn prepare(&mut self, gl: &ffi::Gles2, size: Size<i32, Physical>, passes: u32) {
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
