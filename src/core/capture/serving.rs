use std::error::Error as StdError;

use smithay::{
    backend::{
        allocator::{Fourcc, dmabuf::Dmabuf},
        renderer::{Bind, Blit, ExportMem, Offscreen, TextureFilter, damage::OutputDamageTracker, gles::GlesTexture},
    },
    output::Output,
    utils::{Buffer, Physical, Rectangle, Size},
};
use tracing::{error, warn};

use crate::core::{
    capture::{CaptureRequest, shm::copy_region_to_shm, target::CaptureTarget},
    compositor::HazelCompositor,
    render::HazelRenderer,
    screenshot::ScreenshotRequest,
};

pub trait CaptureRenderer: HazelRenderer + ExportMem + Blit + Bind<Dmabuf> + Offscreen<GlesTexture> {}

impl<R: HazelRenderer + ExportMem + Blit + Bind<Dmabuf> + Offscreen<GlesTexture>> CaptureRenderer for R {}

type CaptureResult<T> = Result<T, Box<dyn StdError>>;

impl HazelCompositor {
    pub fn serve_captures<R>(&mut self, renderer: &mut R, output: &Output, is_main: bool)
    where
        R: CaptureRenderer,
        R::Error: 'static,
        R::TextureId: Send + Clone + 'static,
    {
        let requests = self.take_capture_requests(output);
        let (with_cursor, without_cursor): (Vec<_>, Vec<_>) = self.take_screenshots(output, is_main).into_iter().partition(|shot| shot.with_cursor);
        let size = output.current_mode().map(|mode| mode.size).unwrap_or_default();
        if !requests.is_empty() || !without_cursor.is_empty() {
            match self.copy_output(renderer, output, size, &requests, &without_cursor) {
                Ok(copies) => requests.into_iter().zip(copies).for_each(|(request, copy)| self.answer_capture(request, copy, output, size)),
                Err(e) => {
                    error!("Capturing {} failed: {e}", output.name());
                    requests.into_iter().for_each(CaptureRequest::fail);
                }
            }
        }
        if !with_cursor.is_empty()
            && let Err(e) = self.screenshot_with_cursor(renderer, output, size, &with_cursor)
        {
            error!("Capturing {} with its cursor failed: {e}", output.name());
        }
    }

    fn answer_capture(&self, request: CaptureRequest, copy: CaptureResult<()>, output: &Output, size: Size<i32, Physical>) {
        match copy {
            Ok(()) => self.finish_capture(request, output, size),
            Err(e) => {
                warn!("capture failed: {e}");
                request.fail();
            }
        }
    }

    fn copy_output<R>(
        &self,
        renderer: &mut R,
        output: &Output,
        size: Size<i32, Physical>,
        requests: &[CaptureRequest],
        screenshots: &[ScreenshotRequest],
    ) -> CaptureResult<Vec<CaptureResult<()>>>
    where
        R: CaptureRenderer,
        R::Error: 'static,
        R::TextureId: Send + Clone + 'static,
    {
        let mut texture = offscreen_texture(renderer, size)?;
        let framebuffer = self.render_offscreen(renderer, &mut texture, output, false)?;
        // NOTE: smithay's copy_framebuffer leaves the GL read buffer at GL_NONE, so a later blit from the framebuffer copies nothing and reports no error.
        let blits: Vec<_> = requests.iter().map(|request| blit_if_dmabuf(renderer, &framebuffer, request)).collect();
        let needs_pixels = !screenshots.is_empty() || blits.iter().any(Option::is_none);
        let mapping = needs_pixels.then(|| read_back(renderer, &framebuffer, size)).transpose()?;
        let pixels = mapping.as_ref().map(|mapping| renderer.map_texture(mapping)).transpose()?;
        if let Some(pixels) = pixels {
            save_screenshots(screenshots, size, pixels);
        }
        Ok(requests.iter().zip(blits).map(|(request, blit)| blit.unwrap_or_else(|| copy_to_shm(request, size, pixels))).collect())
    }

    fn screenshot_with_cursor<R>(&self, renderer: &mut R, output: &Output, size: Size<i32, Physical>, screenshots: &[ScreenshotRequest]) -> CaptureResult<()>
    where
        R: CaptureRenderer,
        R::Error: 'static,
        R::TextureId: Send + Clone + 'static,
    {
        let mut texture = offscreen_texture(renderer, size)?;
        let framebuffer = self.render_offscreen(renderer, &mut texture, output, true)?;
        let mapping = read_back(renderer, &framebuffer, size)?;
        let pixels = renderer.map_texture(&mapping)?;
        save_screenshots(screenshots, size, pixels);
        Ok(())
    }

    fn render_offscreen<'texture, R>(
        &self,
        renderer: &mut R,
        texture: &'texture mut GlesTexture,
        output: &Output,
        with_cursor: bool,
    ) -> CaptureResult<R::Framebuffer<'texture>>
    where
        R: CaptureRenderer,
        R::Error: 'static,
        R::TextureId: Send + Clone + 'static,
    {
        let size = output.current_mode().map(|mode| mode.size).unwrap_or_default();
        let mut framebuffer = renderer.bind(texture)?;
        let elements = self.output_elements(renderer, output, with_cursor);
        OutputDamageTracker::new(size, output.current_scale().fractional_scale(), output.current_transform()).render_output(
            renderer,
            &mut framebuffer,
            0,
            &elements,
            self.backdrop_color(),
        )?;
        Ok(framebuffer)
    }
}

fn save_screenshots(screenshots: &[ScreenshotRequest], size: Size<i32, Physical>, pixels: &[u8]) {
    for screenshot in screenshots {
        screenshot.save(size, pixels);
    }
}

fn offscreen_texture<R>(renderer: &mut R, size: Size<i32, Physical>) -> CaptureResult<GlesTexture>
where
    R: CaptureRenderer,
    R::Error: 'static,
{
    Ok(renderer.create_buffer(Fourcc::Abgr8888, Size::<i32, Buffer>::from((size.w, size.h)))?)
}

fn read_back<R>(renderer: &mut R, framebuffer: &R::Framebuffer<'_>, size: Size<i32, Physical>) -> CaptureResult<R::TextureMapping>
where
    R: CaptureRenderer,
    R::Error: 'static,
{
    let region = Rectangle::<i32, Buffer>::from_size((size.w, size.h).into());
    Ok(renderer.copy_framebuffer(framebuffer, region, Fourcc::Abgr8888)?)
}

fn blit_if_dmabuf<R>(renderer: &mut R, framebuffer: &R::Framebuffer<'_>, request: &CaptureRequest) -> Option<CaptureResult<()>>
where
    R: CaptureRenderer,
    R::Error: 'static,
{
    match &request.target {
        CaptureTarget::Dmabuf(dmabuf) => Some(blit_to_dmabuf(renderer, framebuffer, dmabuf, request.region)),
        CaptureTarget::Shm(_) => None,
    }
}

fn copy_to_shm(request: &CaptureRequest, size: Size<i32, Physical>, pixels: Option<&[u8]>) -> CaptureResult<()> {
    let (CaptureTarget::Shm(buffer), Some(pixels)) = (&request.target, pixels) else {
        return Err("the output was not read back".into());
    };
    Ok(copy_region_to_shm(buffer, request.region, size, pixels)?)
}

fn blit_to_dmabuf<R>(renderer: &mut R, framebuffer: &R::Framebuffer<'_>, dmabuf: &Dmabuf, region: Rectangle<i32, Physical>) -> CaptureResult<()>
where
    R: CaptureRenderer,
    R::Error: 'static,
{
    let mut dmabuf = dmabuf.clone();
    let mut destination = renderer.bind(&mut dmabuf)?;
    renderer.blit(framebuffer, &mut destination, region, Rectangle::from_size(region.size), TextureFilter::Nearest)?.wait()?;
    Ok(())
}
