use smithay::backend::{
    drm::DrmDeviceFd,
    renderer::{
        Renderer,
        gles::{GlesFrame, GlesRenderer},
        multigpu::{MultiFrame, MultiRenderer, gbm::GbmGlesBackend},
    },
};

pub trait GlesBackedRenderer: Renderer {
    fn gles_renderer(&mut self) -> &mut GlesRenderer;
    fn gles_frame<'a, 'frame, 'buffer>(frame: &'a mut Self::Frame<'frame, 'buffer>) -> &'a mut GlesFrame<'frame, 'buffer>
    where
        'buffer: 'frame;
}

impl GlesBackedRenderer for GlesRenderer {
    fn gles_renderer(&mut self) -> &mut GlesRenderer {
        self
    }

    fn gles_frame<'a, 'frame, 'buffer>(frame: &'a mut GlesFrame<'frame, 'buffer>) -> &'a mut GlesFrame<'frame, 'buffer>
    where
        'buffer: 'frame,
    {
        frame
    }
}

type TtyGles = GbmGlesBackend<GlesRenderer, DrmDeviceFd>;

impl GlesBackedRenderer for MultiRenderer<'_, '_, TtyGles, TtyGles> {
    fn gles_renderer(&mut self) -> &mut GlesRenderer {
        self.as_mut()
    }

    fn gles_frame<'a, 'frame, 'buffer>(frame: &'a mut MultiFrame<'_, '_, 'frame, 'buffer, TtyGles, TtyGles>) -> &'a mut GlesFrame<'frame, 'buffer>
    where
        'buffer: 'frame,
    {
        frame.as_mut()
    }
}
