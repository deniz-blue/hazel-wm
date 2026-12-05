use smithay::{
    backend::renderer::gles::ffi,
    utils::{Physical, Point, Rectangle},
};

use crate::render::corner_cutout::Matrix3;

const PIXEL_TOLERANCE: f64 = 1.0e-3;

pub(super) struct SavedGlState {
    pub(super) framebuffer: ffi::types::GLint,
    pub(super) viewport: [ffi::types::GLint; 4],
    scissor_box: [ffi::types::GLint; 4],
    scissor_test: bool,
    blend: bool,
    program: ffi::types::GLint,
    active_texture: ffi::types::GLint,
    texture: ffi::types::GLint,
    array_buffer: ffi::types::GLint,
}

impl SavedGlState {
    pub(super) unsafe fn read(gl: &ffi::Gles2) -> Self {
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

    pub(super) unsafe fn restore(&self, gl: &ffi::Gles2) {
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

    pub(super) fn viewport(&self) -> Rectangle<i32, Physical> {
        Rectangle::new((self.viewport[0], self.viewport[1]).into(), (self.viewport[2], self.viewport[3]).into())
    }
}

fn project(projection: &Matrix3, point: Point<f64, Physical>) -> (f64, f64) {
    let m = projection.map(f64::from);
    (m[0] * point.x + m[3] * point.y + m[6], m[1] * point.x + m[4] * point.y + m[7])
}

pub(super) fn framebuffer_area(projection: &Matrix3, viewport: Rectangle<i32, Physical>, area: Rectangle<i32, Physical>) -> Option<Rectangle<i32, Physical>> {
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

#[cfg(test)]
mod tests {
    use super::*;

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
