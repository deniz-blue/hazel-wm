use std::error::Error as StdError;

use smithay::{
    backend::{
        allocator::{Fourcc, dmabuf::Dmabuf},
        renderer::{Bind, Blit, Color32F, ExportMem, Offscreen, TextureFilter, damage::OutputDamageTracker, gles::GlesTexture},
    },
    desktop::Window,
    output::Output,
    utils::{Buffer, Physical, Rectangle, Size, Transform},
};
use tracing::{error, warn};

use crate::{
    capture::{CaptureRequest, screenshot::ScreenshotRequest, shm::copy_region_to_shm, target::CaptureTarget},
    compositor::state::HazelCompositor,
    render::elements::{HazelElement, HazelRenderer},
    stall_log::{self, Work},
    window::shell_window::ShellWindow,
};

pub trait CaptureRenderer: HazelRenderer + ExportMem + Blit + Bind<Dmabuf> + Offscreen<GlesTexture> {}

impl<R: HazelRenderer + ExportMem + Blit + Bind<Dmabuf> + Offscreen<GlesTexture>> CaptureRenderer for R {}

type CaptureResult<T> = Result<T, Box<dyn StdError>>;

struct Picture<R: HazelRenderer> {
    size: Size<i32, Physical>,
    scale: f64,
    transform: Transform,
    background: Color32F,
    elements: Vec<HazelElement<R>>,
}

impl HazelCompositor {
    pub fn serve_captures<R>(&mut self, renderer: &mut R, output: &Output, is_main: bool)
    where
        R: CaptureRenderer,
        R::Error: 'static,
        R::TextureId: Send + Clone + 'static,
    {
        let (requests_with_cursor, requests): (Vec<_>, Vec<_>) = self.take_capture_requests(output).into_iter().partition(|request| request.with_cursor);
        let (shots_with_cursor, shots): (Vec<_>, Vec<_>) = self.take_screenshots(output, is_main).into_iter().partition(|shot| shot.with_cursor);
        self.serve_one_picture(renderer, output, false, requests, &shots);
        self.serve_one_picture(renderer, output, true, requests_with_cursor, &shots_with_cursor);
        if is_main {
            self.serve_window_captures(renderer);
        }
    }

    fn serve_one_picture<R>(&self, renderer: &mut R, output: &Output, with_cursor: bool, requests: Vec<CaptureRequest>, screenshots: &[ScreenshotRequest])
    where
        R: CaptureRenderer,
        R::Error: 'static,
        R::TextureId: Send + Clone + 'static,
    {
        if requests.is_empty() && screenshots.is_empty() {
            return;
        }
        let size = output.current_mode().map(|mode| mode.size).unwrap_or_default();
        stall_log::warn_if_slow(Work::Capture(output), || {
            let copies = self.copy_output(renderer, output, with_cursor, &requests, screenshots);
            self.answer_captures(&output.name(), requests, copies, output.current_transform(), size);
        });
    }

    fn serve_window_captures<R>(&mut self, renderer: &mut R)
    where
        R: CaptureRenderer,
        R::Error: 'static,
        R::TextureId: Send + Clone + 'static,
    {
        for (window, request) in self.take_window_capture_requests() {
            let app_id = window.last_known_app_id().unwrap_or_default();
            stall_log::warn_if_slow(Work::WindowCapture(&app_id), || self.serve_window_capture(renderer, &window, request));
        }
    }

    fn serve_window_capture<R>(&self, renderer: &mut R, window: &Window, request: CaptureRequest)
    where
        R: CaptureRenderer,
        R::Error: 'static,
        R::TextureId: Send + Clone + 'static,
    {
        let size = request.region.size;
        let picture = Picture {
            size,
            scale: self.window_capture_scale(window),
            transform: Transform::Normal,
            background: self.window_capture_background(),
            elements: self.window_capture_elements(renderer, window, request.with_cursor),
        };
        let copies = copy_picture(renderer, &picture, std::slice::from_ref(&request), &[]);
        self.answer_captures("a window", vec![request], copies, Transform::Normal, size);
    }

    fn answer_captures(
        &self,
        captured: &str,
        requests: Vec<CaptureRequest>,
        copies: CaptureResult<Vec<CaptureResult<()>>>,
        transform: Transform,
        size: Size<i32, Physical>,
    ) {
        match copies {
            Ok(copies) => requests.into_iter().zip(copies).for_each(|(request, copy)| self.answer_capture(request, copy, transform, size)),
            Err(e) => {
                error!("Capturing {captured} failed: {e}");
                requests.into_iter().for_each(CaptureRequest::fail);
            }
        }
    }

    fn answer_capture(&self, request: CaptureRequest, copy: CaptureResult<()>, transform: Transform, size: Size<i32, Physical>) {
        match copy {
            Ok(()) => self.finish_capture(request, transform, size),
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
        with_cursor: bool,
        requests: &[CaptureRequest],
        screenshots: &[ScreenshotRequest],
    ) -> CaptureResult<Vec<CaptureResult<()>>>
    where
        R: CaptureRenderer,
        R::Error: 'static,
        R::TextureId: Send + Clone + 'static,
    {
        let picture = Picture {
            size: output.current_mode().map(|mode| mode.size).unwrap_or_default(),
            scale: output.current_scale().fractional_scale(),
            transform: output.current_transform(),
            elements: self.output_elements(renderer, output, with_cursor),
            background: self.backdrop_color().into(),
        };
        copy_picture(renderer, &picture, requests, screenshots)
    }
}

fn copy_picture<R>(
    renderer: &mut R,
    picture: &Picture<R>,
    requests: &[CaptureRequest],
    screenshots: &[ScreenshotRequest],
) -> CaptureResult<Vec<CaptureResult<()>>>
where
    R: CaptureRenderer,
    R::Error: 'static,
    R::TextureId: Send + Clone + 'static,
{
    let size = picture.size;
    let mut texture = offscreen_texture(renderer, size)?;
    let mut framebuffer = renderer.bind(&mut texture)?;
    OutputDamageTracker::new(size, picture.scale, picture.transform).render_output(renderer, &mut framebuffer, 0, &picture.elements, picture.background)?;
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
        return Err("the picture was not read back".into());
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
