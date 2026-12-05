use std::{
    cell::RefCell,
    path::Path,
    rc::Rc,
    time::{Duration, Instant},
};

use smithay::{
    backend::renderer::RendererSuper,
    output::Output,
    utils::{Logical, Point, Rectangle, Size},
};

use crate::{
    core::{
        compositor::HazelCompositor,
        drawing::{
            drawable::RectangleStyle,
            drawable_text::{TextAlignX, TextAlignY, TextStyle},
            elements::physical_area,
            fonts::{FontSource, FontSpec},
            pixels::Color,
            prepared::PreparedByScale,
        },
    },
    render::elements::{HazelElement, HazelRenderer},
};

const CALLBACK_ERROR_SHOWN_FOR: Duration = Duration::from_secs(10);

const BOX_MARGIN: f64 = 8.0;
const BOX_GAP: f64 = 6.0;
const BOX_PADDING_X: f64 = 10.0;
const BOX_PADDING_Y: f64 = 6.0;
const BOX_FILL: Color = [0.42, 0.08, 0.08, 1.0];
const BOX_BORDER: Color = [0.88, 0.42, 0.42, 1.0];
const TEXT_COLOR: Color = [1.0, 1.0, 1.0, 1.0];

pub type SharedLuaErrors = Rc<RefCell<LuaErrors>>;

struct RecordedLuaError {
    line: String,
    full_text: String,
    count: u32,
    last_at: Instant,
}

impl RecordedLuaError {
    fn is_shown_as_callback_error(&self, now: Instant) -> bool {
        self.last_at + CALLBACK_ERROR_SHOWN_FOR > now
    }

    fn shown_line(&self) -> String {
        if self.count > 1 { format!("{}  x{}", self.line, self.count) } else { self.line.clone() }
    }

    fn report(&self, kind: &str, now: Instant) -> String {
        let times = if self.count == 1 { "1 time".to_owned() } else { format!("{} times", self.count) };
        format!("{kind}, {times}, last {}:\n{}", seconds_ago(self.last_at, now), self.full_text)
    }
}

fn record_error(slot: &mut Option<RecordedLuaError>, line: String, full_text: String, now: Instant) {
    match slot {
        Some(recorded) if recorded.line == line => {
            recorded.count += 1;
            recorded.full_text = full_text;
            recorded.last_at = now;
        }
        _ => *slot = Some(RecordedLuaError { line, full_text, count: 1, last_at: now }),
    }
}

fn seconds_ago(then: Instant, now: Instant) -> String {
    format!("{:.1} s ago", now.saturating_duration_since(then).as_secs_f64())
}

struct LoadAttempt {
    at: Instant,
    succeeded: bool,
}

#[derive(Default)]
pub struct LuaErrors {
    last_load: Option<LoadAttempt>,
    load_error: Option<RecordedLuaError>,
    callback_error: Option<RecordedLuaError>,
}

impl LuaErrors {
    pub fn record_failed_load(&mut self, line: String, full_text: String, now: Instant) {
        self.last_load = Some(LoadAttempt { at: now, succeeded: false });
        record_error(&mut self.load_error, line, full_text, now);
    }

    pub fn record_successful_load(&mut self, now: Instant) {
        self.last_load = Some(LoadAttempt { at: now, succeeded: true });
        self.load_error = None;
    }

    pub fn add_callback_error(&mut self, line: String, full_text: String, now: Instant) {
        if self.callback_error.as_ref().is_some_and(|shown| !shown.is_shown_as_callback_error(now)) {
            self.callback_error = None;
        }
        record_error(&mut self.callback_error, line, full_text, now);
    }

    fn shown_callback_error(&self, now: Instant) -> Option<&RecordedLuaError> {
        self.callback_error.as_ref().filter(|shown| shown.is_shown_as_callback_error(now))
    }

    fn shown_lines(&self, now: Instant) -> Vec<String> {
        self.load_error.iter().chain(self.shown_callback_error(now)).map(RecordedLuaError::shown_line).collect()
    }

    pub fn report(&self, now: Instant) -> Result<String, String> {
        let load_line = match &self.last_load {
            None => "not loaded yet".to_owned(),
            Some(LoadAttempt { at, succeeded: true }) => format!("loaded {}", seconds_ago(*at, now)),
            Some(LoadAttempt { at, succeeded: false }) => format!("load failed {}", seconds_ago(*at, now)),
        };
        let errors: Vec<String> = [("load error", self.load_error.as_ref()), ("callback error", self.shown_callback_error(now))]
            .into_iter()
            .filter_map(|(kind, error)| error.map(|error| error.report(kind, now)))
            .collect();
        if errors.is_empty() { Ok(load_line) } else { Err(format!("{load_line}\n\n{}", errors.join("\n\n"))) }
    }
}

fn innermost_message(error: &mlua::Error) -> String {
    match error {
        mlua::Error::CallbackError { cause, .. } | mlua::Error::WithContext { cause, .. } => innermost_message(cause),
        mlua::Error::RuntimeError(message) | mlua::Error::MemoryError(message) | mlua::Error::SyntaxError { message, .. } => message.clone(),
        other => other.to_string(),
    }
}

pub fn first_line_of_lua_error(error: &mlua::Error, config_dir: &Path) -> String {
    let message = innermost_message(error);
    let mut lines = message.lines().map(str::trim).filter(|line| !line.is_empty());
    let first = lines.next().unwrap_or_default();
    let line = if first.starts_with("error loading module") { lines.next().unwrap_or(first) } else { first };
    without_config_dir(line, config_dir)
}

fn without_config_dir(line: &str, config_dir: &Path) -> String {
    let dir_prefix = format!("{}/", config_dir.display());
    let line = line.replace(&dir_prefix, "");
    // Lua shortens a chunk name longer than LUA_IDSIZE (60) to "..." and its tail.
    let Some(tail) = line.strip_prefix("...") else { return line };
    let cut_dir = (1..dir_prefix.len()).filter(|&start| dir_prefix.is_char_boundary(start)).map(|start| &dir_prefix[start..]).find(|cut| tail.starts_with(cut));
    cut_dir.map_or_else(|| line.clone(), |cut| tail[cut.len()..].to_owned())
}

#[derive(Default)]
pub struct LuaErrorBoxes {
    prepared: RefCell<Vec<PreparedByScale>>,
}

fn box_text_style(line: String, width: i32) -> TextStyle {
    TextStyle {
        text: line,
        font: FontSpec { source: FontSource::Family("monospace".to_owned()), size: 13.0, weight: 400 },
        color: TEXT_COLOR,
        box_width: Some(width),
        wrap: true,
        align_x: TextAlignX::Left,
        align_y: TextAlignY::Top,
    }
}

const BOX_STYLE: RectangleStyle = RectangleStyle { fill: Some(BOX_FILL), radius: 6, border_width: 1, border_color: BOX_BORDER };

impl HazelCompositor {
    pub fn lua_error_elements<R>(&self, renderer: &mut R, output: &Output) -> Vec<HazelElement<R>>
    where
        R: HazelRenderer,
        <R as RendererSuper>::TextureId: Send + Clone + 'static,
    {
        let lines = self.lua_errors.borrow().shown_lines(Instant::now());
        let Some(geometry) = self.space.output_geometry(output) else { return vec![] };
        if lines.is_empty() {
            return vec![];
        }
        let scale = output.current_scale().fractional_scale();
        let text_width = (f64::from(geometry.size.w) - 2.0 * (BOX_MARGIN + BOX_PADDING_X)).max(1.0) as i32;
        let mut prepared = self.lua_error_boxes.prepared.borrow_mut();
        if prepared.len() < lines.len() {
            prepared.resize_with(lines.len(), PreparedByScale::default);
        }
        let mut engine = self.drawing.text.borrow_mut();
        let mut elements = vec![];
        let mut top = BOX_MARGIN;
        for (line, prepared) in lines.into_iter().zip(prepared.iter_mut()) {
            let text = prepared.text(scale, &box_text_style(line, text_width), &mut engine);
            let Some(text_size) = text.bitmap().map(|bitmap| bitmap.logical_size().to_f64()) else { continue };
            let text_location = Point::<f64, Logical>::from((BOX_MARGIN + BOX_PADDING_X, top + BOX_PADDING_Y));
            elements.extend(text.element(renderer, text_location.to_physical(scale).to_i32_round(), 1.0));
            let box_size = Size::from((text_size.w + 2.0 * BOX_PADDING_X, text_size.h + 2.0 * BOX_PADDING_Y));
            let box_area = Rectangle::new(Point::from((BOX_MARGIN, top)), box_size);
            elements.extend(prepared.rectangle(scale, &BOX_STYLE).elements(renderer, physical_area(box_area, scale.into()), 1.0));
            top += box_size.h + BOX_GAP;
        }
        elements
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shown_line_is_the_first_line_of_the_innermost_error_without_the_config_dir() {
        let lua = mlua::Lua::new();
        let call = lua.create_function(|_, function: mlua::Function| function.call::<()>(())).unwrap();
        lua.globals().set("call", call).unwrap();
        let error = lua.load("\n\ncall(function() oops() end)").set_name("@/home/me/.config/hazel/main.lua").exec().unwrap_err();
        assert!(matches!(error, mlua::Error::CallbackError { .. }), "{error:?}");
        assert_eq!(first_line_of_lua_error(&error, Path::new("/home/me/.config/hazel")), "main.lua:3: attempt to call a nil value (global 'oops')");
    }

    #[test]
    fn a_shortened_chunk_name_loses_what_is_left_of_the_config_dir() {
        let line = "...ork/hazel-wm/round32/cfg-errbox/main.lua:8: attempt to index a nil value";
        assert_eq!(without_config_dir(line, Path::new("/home/me/.cache/miso-work/hazel-wm/round32/cfg-errbox")), "main.lua:8: attempt to index a nil value");
        assert_eq!(without_config_dir("...elsewhere/x.lua:1: boom", Path::new("/home/me/.config/hazel")), "...elsewhere/x.lua:1: boom");
    }

    #[test]
    fn a_module_that_fails_to_load_shows_the_line_under_the_header() {
        let error = mlua::Error::RuntimeError("error loading module 'main' from file '/c/main.lua':\n\t/c/main.lua:3: unexpected symbol near '='".to_owned());
        assert_eq!(first_line_of_lua_error(&error, Path::new("/c")), "main.lua:3: unexpected symbol near '='");
    }

    fn add(errors: &mut LuaErrors, line: &str, now: Instant) {
        errors.add_callback_error(line.to_owned(), format!("{line}\nstack traceback:"), now);
    }

    #[test]
    fn the_same_callback_error_counts_up_and_a_different_one_replaces_it() {
        let mut errors = LuaErrors::default();
        let now = Instant::now();
        add(&mut errors, "a.lua:1: boom", now);
        add(&mut errors, "a.lua:1: boom", now);
        add(&mut errors, "a.lua:1: boom", now);
        assert_eq!(errors.shown_lines(now), ["a.lua:1: boom  x3"]);
        add(&mut errors, "a.lua:2: other", now);
        assert_eq!(errors.shown_lines(now), ["a.lua:2: other"]);
    }

    #[test]
    fn a_callback_error_goes_after_ten_seconds_and_a_load_error_stays_until_a_load_works() {
        let mut errors = LuaErrors::default();
        let now = Instant::now();
        errors.record_failed_load("main.lua:1: bad".to_owned(), "main.lua:1: bad".to_owned(), now);
        add(&mut errors, "main.lua:9: boom", now);
        assert_eq!(errors.shown_lines(now), ["main.lua:1: bad", "main.lua:9: boom"]);
        let later = now + CALLBACK_ERROR_SHOWN_FOR;
        assert_eq!(errors.shown_lines(later), ["main.lua:1: bad"]);
        add(&mut errors, "main.lua:9: boom", later);
        assert_eq!(errors.shown_lines(later), ["main.lua:1: bad", "main.lua:9: boom"]);
        errors.record_successful_load(later);
        assert_eq!(errors.shown_lines(later), ["main.lua:9: boom"]);
    }

    #[test]
    fn the_report_starts_with_the_last_load_and_gives_each_error_in_full() {
        let mut errors = LuaErrors::default();
        let now = Instant::now();
        assert_eq!(errors.report(now), Ok("not loaded yet".to_owned()));
        errors.record_successful_load(now);
        assert_eq!(errors.report(now + Duration::from_millis(2500)), Ok("loaded 2.5 s ago".to_owned()));
        errors.record_failed_load("main.lua:1: bad".to_owned(), "/c/main.lua:1: bad".to_owned(), now);
        errors.record_failed_load("main.lua:1: bad".to_owned(), "/c/main.lua:1: bad".to_owned(), now);
        add(&mut errors, "main.lua:9: boom", now + Duration::from_secs(1));
        let report = errors.report(now + Duration::from_secs(2)).unwrap_err();
        assert_eq!(
            report,
            "load failed 2.0 s ago\n\nload error, 2 times, last 2.0 s ago:\n/c/main.lua:1: bad\n\ncallback error, 1 time, last 1.0 s ago:\nmain.lua:9: boom\nstack traceback:"
        );
        errors.record_successful_load(now + Duration::from_secs(3));
        assert_eq!(errors.report(now + Duration::from_secs(20)), Ok("loaded 17.0 s ago".to_owned()));
    }
}
