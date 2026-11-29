use std::{cell::RefCell, collections::HashMap};

use smithay::{
    backend::{
        drm::DrmDeviceFd,
        renderer::{
            Frame, Renderer,
            element::{Element, Id, Kind, RenderElement, UnderlyingStorage},
            gles::{GlesFrame, GlesRenderer, GlesTexProgram, Uniform, UniformName, UniformType, UniformValue},
            multigpu::{MultiFrame, MultiRenderer, gbm::GbmGlesBackend},
            utils::{CommitCounter, DamageSet, OpaqueRegions},
        },
    },
    desktop::Window,
    output::Output,
    utils::{Buffer as BufferCoords, Logical, Physical, Point, Rectangle, Scale, Size, Transform},
};
use tracing::warn;

use crate::core::drawing::pixels::distance_to_rounded_box;

const CUTOUT_SHADER: &str = include_str!("corner_cutout.frag");

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CornerRadius {
    pub top_left: f64,
    pub top_right: f64,
    pub bottom_right: f64,
    pub bottom_left: f64,
}

impl CornerRadius {
    pub fn all(radius: f64) -> Self {
        Self { top_left: radius, top_right: radius, bottom_right: radius, bottom_left: radius }
    }

    pub fn is_square(&self) -> bool {
        [self.top_left, self.top_right, self.bottom_right, self.bottom_left].iter().all(|radius| *radius <= 0.0)
    }

    pub fn cuts_away(&self, area: Rectangle<f64, Logical>, point: Point<f64, Logical>) -> bool {
        if self.is_square() {
            return false;
        }
        let half = (area.size.w / 2.0, area.size.h / 2.0);
        let (x, y) = (point.x - area.loc.x - half.0, point.y - area.loc.y - half.1);
        let radius = match (x < 0.0, y < 0.0) {
            (true, true) => self.top_left,
            (false, true) => self.top_right,
            (false, false) => self.bottom_right,
            (true, false) => self.bottom_left,
        };
        let radius = radius.clamp(0.0, half.0.min(half.1).max(0.0));
        distance_to_rounded_box(x as f32, y as f32, (half.0 as f32, half.1 as f32), radius as f32) > 0.0
    }

    pub fn physical_in(&self, area: Size<i32, Physical>, scale: f64) -> [f32; 4] {
        let limit = f64::from(area.w.min(area.h)).max(0.0) / 2.0;
        [self.top_left, self.top_right, self.bottom_right, self.bottom_left].map(|radius| (radius * scale).clamp(0.0, limit) as f32)
    }
}

pub trait CornerCutoutRenderer: Renderer {
    fn corner_cutout_program(&mut self) -> Option<GlesTexProgram>;
    fn gles_frame<'a, 'frame, 'buffer>(frame: &'a mut Self::Frame<'frame, 'buffer>) -> &'a mut GlesFrame<'frame, 'buffer>
    where
        'buffer: 'frame;
}

struct CompiledCutoutProgram(Option<GlesTexProgram>);

fn compiled_program(renderer: &mut GlesRenderer) -> Option<GlesTexProgram> {
    if let Some(CompiledCutoutProgram(program)) = renderer.egl_context().user_data().get::<CompiledCutoutProgram>() {
        return program.clone();
    }
    let uniforms = [
        UniformName::new("cutout_matrix", UniformType::Matrix3x3),
        UniformName::new("cutout_rect", UniformType::_4f),
        UniformName::new("cutout_radii", UniformType::_4f),
    ];
    let program = renderer
        .compile_custom_texture_shader(CUTOUT_SHADER, &uniforms)
        .inspect_err(|error| warn!(?error, "the corner cutout shader did not compile, windows stay square"))
        .ok();
    renderer.egl_context().user_data().insert_if_missing(|| CompiledCutoutProgram(program.clone()));
    program
}

impl CornerCutoutRenderer for GlesRenderer {
    fn corner_cutout_program(&mut self) -> Option<GlesTexProgram> {
        compiled_program(self)
    }

    fn gles_frame<'a, 'frame, 'buffer>(frame: &'a mut GlesFrame<'frame, 'buffer>) -> &'a mut GlesFrame<'frame, 'buffer>
    where
        'buffer: 'frame,
    {
        frame
    }
}

type TtyGles = GbmGlesBackend<GlesRenderer, DrmDeviceFd>;

impl CornerCutoutRenderer for MultiRenderer<'_, '_, TtyGles, TtyGles> {
    fn corner_cutout_program(&mut self) -> Option<GlesTexProgram> {
        compiled_program(self.as_mut())
    }

    fn gles_frame<'a, 'frame, 'buffer>(frame: &'a mut MultiFrame<'_, '_, 'frame, 'buffer, TtyGles, TtyGles>) -> &'a mut GlesFrame<'frame, 'buffer>
    where
        'buffer: 'frame,
    {
        frame.as_mut()
    }
}

type Matrix3 = [f32; 9];

fn multiply(a: &Matrix3, b: &Matrix3) -> Matrix3 {
    let mut product = [0.0; 9];
    for column in 0..3 {
        for row in 0..3 {
            product[column * 3 + row] = (0..3).map(|k| a[k * 3 + row] * b[column * 3 + k]).sum();
        }
    }
    product
}

fn cross(u: [f64; 3], v: [f64; 3]) -> [f64; 3] {
    [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]]
}

fn inverse(matrix: &Matrix3) -> Option<Matrix3> {
    let m = matrix.map(f64::from);
    let columns = [[m[0], m[1], m[2]], [m[3], m[4], m[5]], [m[6], m[7], m[8]]];
    let rows = [cross(columns[1], columns[2]), cross(columns[2], columns[0]), cross(columns[0], columns[1])];
    let determinant = columns[0][0] * rows[0][0] + columns[1][0] * rows[1][0] + columns[2][0] * rows[2][0];
    (determinant.abs() > f64::EPSILON).then(|| std::array::from_fn(|index| (rows[index % 3][index / 3] / determinant) as f32))
}

fn fragment_to_output_matrix(projection: &Matrix3, viewport: Size<i32, Physical>) -> Option<Matrix3> {
    let fragment_to_device = [2.0 / viewport.w as f32, 0.0, 0.0, 0.0, 2.0 / viewport.h as f32, 0.0, -1.0, -1.0, 1.0];
    Some(multiply(&inverse(projection)?, &fragment_to_device))
}

fn cutout_uniforms(frame: &GlesFrame<'_, '_>, area: Rectangle<i32, Physical>, radii: [f32; 4]) -> Option<Vec<Uniform<'static>>> {
    let viewport = frame.transformation().transform_size(frame.output_size());
    let matrix = fragment_to_output_matrix(frame.projection(), viewport)?;
    Some(vec![
        Uniform::new("cutout_matrix", UniformValue::Matrix3x3 { matrices: vec![matrix], transpose: false }),
        Uniform::new("cutout_rect", (area.loc.x as f32, area.loc.y as f32, area.size.w as f32, area.size.h as f32)),
        Uniform::new("cutout_radii", radii),
    ])
}

fn opaque_inside(regions: &[Rectangle<i32, Physical>], area: Rectangle<i32, Physical>, radii: [f32; 4]) -> OpaqueRegions<i32, Physical> {
    let [top_left, top_right, bottom_right, bottom_left] = radii.map(|radius| if radius > 0.0 { radius.ceil() as i32 + 1 } else { 0 });
    let (left, top, right, bottom) = (area.loc.x, area.loc.y, area.loc.x + area.size.w, area.loc.y + area.size.h);
    let corners = [
        Rectangle::new((left, top).into(), (top_left, top_left).into()),
        Rectangle::new((right - top_right, top).into(), (top_right, top_right).into()),
        Rectangle::new((right - bottom_right, bottom - bottom_right).into(), (bottom_right, bottom_right).into()),
        Rectangle::new((left, bottom - bottom_left).into(), (bottom_left, bottom_left).into()),
    ];
    let inside = regions.iter().filter_map(|region| region.intersection(area));
    Rectangle::subtract_rects_many(inside, corners.into_iter().filter(|corner| !corner.is_empty())).into_iter().collect()
}

pub struct CornerCutoutElement<E> {
    inner: E,
    id: Id,
    area: Rectangle<i32, Physical>,
    radii: [f32; 4],
    program: GlesTexProgram,
}

impl<E: Element> Element for CornerCutoutElement<E> {
    fn id(&self) -> &Id {
        &self.id
    }

    fn current_commit(&self) -> CommitCounter {
        self.inner.current_commit()
    }

    fn src(&self) -> Rectangle<f64, BufferCoords> {
        self.inner.src()
    }

    fn transform(&self) -> Transform {
        self.inner.transform()
    }

    fn geometry(&self, scale: Scale<f64>) -> Rectangle<i32, Physical> {
        self.inner.geometry(scale)
    }

    fn location(&self, scale: Scale<f64>) -> Point<i32, Physical> {
        self.inner.location(scale)
    }

    fn damage_since(&self, scale: Scale<f64>, commit: Option<CommitCounter>) -> DamageSet<i32, Physical> {
        self.inner.damage_since(scale, commit)
    }

    fn opaque_regions(&self, scale: Scale<f64>) -> OpaqueRegions<i32, Physical> {
        let geometry = self.inner.geometry(scale);
        let regions: Vec<_> = self.inner.opaque_regions(scale).iter().map(|region| Rectangle::new(region.loc + geometry.loc, region.size)).collect();
        opaque_inside(&regions, self.area, self.radii)
            .into_iter()
            .map(|region| Rectangle::new(region.loc - geometry.loc, region.size))
            .collect()
    }

    fn alpha(&self) -> f32 {
        self.inner.alpha()
    }

    fn kind(&self) -> Kind {
        self.inner.kind()
    }
}

impl<R: CornerCutoutRenderer, E: RenderElement<R>> RenderElement<R> for CornerCutoutElement<E> {
    fn draw(
        &self,
        frame: &mut R::Frame<'_, '_>,
        src: Rectangle<f64, BufferCoords>,
        dst: Rectangle<i32, Physical>,
        damage: &[Rectangle<i32, Physical>],
        _opaque_regions: &[Rectangle<i32, Physical>],
        cache: Option<&smithay::utils::user_data::UserDataMap>,
    ) -> Result<(), R::Error> {
        let gles = R::gles_frame(frame);
        if let Some(uniforms) = cutout_uniforms(gles, self.area, self.radii) {
            gles.override_default_tex_program(self.program.clone(), uniforms);
        }
        let drawn = self.inner.draw(frame, src, dst, damage, &[], cache);
        R::gles_frame(frame).clear_tex_program_override();
        drawn
    }

    fn underlying_storage(&self, _renderer: &mut R) -> Option<UnderlyingStorage<'_>> {
        None
    }
}

#[derive(Clone, Copy, PartialEq)]
struct CutoutShape {
    area: Rectangle<i32, Physical>,
    radii: [f32; 4],
}

#[derive(Default)]
struct CutoutElementIds {
    by_inner: HashMap<(Id, String), (CutoutShape, Id)>,
}

fn cutout_element_ids(window: &Window) -> &RefCell<CutoutElementIds> {
    window.user_data().get_or_insert(RefCell::<CutoutElementIds>::default)
}

pub struct CornerCutout {
    area: Rectangle<i32, Physical>,
    radii: [f32; 4],
    program: GlesTexProgram,
}

impl CornerCutout {
    pub fn new<R: CornerCutoutRenderer>(renderer: &mut R, radius: CornerRadius, area: Rectangle<i32, Physical>, scale: f64) -> Option<Self> {
        if radius.is_square() || area.is_empty() {
            return None;
        }
        let program = renderer.corner_cutout_program()?;
        Some(Self { area, radii: radius.physical_in(area.size, scale), program })
    }

    pub fn cut<E: Element>(&self, window: &Window, output: &Output, elements: Vec<E>) -> Vec<CornerCutoutElement<E>> {
        let shape = CutoutShape { area: self.area, radii: self.radii };
        let output_name = output.name();
        let mut ids = cutout_element_ids(window).borrow_mut();
        let (previous, other_outputs): (HashMap<_, _>, HashMap<_, _>) =
            std::mem::take(&mut ids.by_inner).into_iter().partition(|((_, name), _)| *name == output_name);
        ids.by_inner = other_outputs;
        
        elements
            .into_iter()
            .map(|inner| {
                let key = (inner.id().clone(), output_name.clone());
                let id = match previous.get(&key) {
                    Some((shape_before, id)) if *shape_before == shape => id.clone(),
                    _ => Id::new(),
                };
                ids.by_inner.insert(key, (shape, id.clone()));
                CornerCutoutElement { inner, id, area: self.area, radii: self.radii, program: self.program.clone() }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn transform_point(m: &Matrix3, (x, y): (f32, f32)) -> (f32, f32) {
        (m[0] * x + m[3] * y + m[6], m[1] * x + m[4] * y + m[7])
    }

    fn fragment_of(projection: &Matrix3, viewport: Size<i32, Physical>, position: (f32, f32)) -> (f32, f32) {
        let (x, y) = transform_point(projection, position);
        (f32::midpoint(x, 1.0) * viewport.w as f32, f32::midpoint(y, 1.0) * viewport.h as f32)
    }

    fn assert_maps_back(projection: Matrix3, viewport: Size<i32, Physical>) {
        let matrix = fragment_to_output_matrix(&projection, viewport).unwrap();
        for position in [(0.5, 0.5), (10.5, 20.5), (799.5, 599.5), (400.25, 13.75)] {
            let (x, y) = transform_point(&matrix, fragment_of(&projection, viewport, position));
            assert!((x - position.0).abs() < 1e-3 && (y - position.1).abs() < 1e-3, "{position:?} came back as {:?}", (x, y));
        }
    }

    #[test]
    fn a_fragment_maps_back_to_the_output_pixel_it_was_drawn_for() {
        let (w, h) = (800.0, 600.0);
        assert_maps_back([2.0 / w, 0.0, 0.0, 0.0, 2.0 / h, 0.0, -1.0, -1.0, 1.0], Size::from((800, 600)));
    }

    #[test]
    fn a_rotated_output_maps_back_through_the_unrotated_viewport() {
        let (w, h) = (800.0, 600.0);
        let ortho = [2.0 / w, 0.0, 0.0, 0.0, -2.0 / h, 0.0, -1.0, 1.0, 1.0];
        let quarter_turn = [0.0, 1.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
        assert_maps_back(multiply(&quarter_turn, &ortho), Size::from((600, 800)));
    }

    #[test]
    fn a_flat_projection_has_no_inverse() {
        assert_eq!(inverse(&[1.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 1.0]), None);
    }

    fn covers(regions: &OpaqueRegions<i32, Physical>, (x, y): (i32, i32)) -> bool {
        regions.iter().any(|region| region.contains((x, y)))
    }

    #[test]
    fn opaque_regions_stop_at_the_box_and_leave_out_rounded_corners() {
        let area = Rectangle::new((10, 10).into(), (100, 50).into());
        let regions = opaque_inside(&[Rectangle::new((0, 0).into(), (200, 200).into())], area, [0.0, 0.0, 7.5, 7.5]);
        assert!(covers(&regions, (10, 10)) && covers(&regions, (109, 10)));
        assert!(covers(&regions, (60, 35)));
        assert!(!covers(&regions, (9, 30)) && !covers(&regions, (110, 30)) && !covers(&regions, (60, 60)));
        assert!(!covers(&regions, (109, 59)) && !covers(&regions, (102, 52)) && !covers(&regions, (10, 59)));
        assert!(covers(&regions, (100, 50)) && covers(&regions, (19, 50)) && covers(&regions, (100, 59)));
        assert!(!covers(&regions, (101, 51)) && !covers(&regions, (18, 51)));
    }

    #[test]
    fn only_points_outside_the_rounded_box_are_cut_away() {
        let area = Rectangle::new(Point::new(100.0, 50.0), Size::new(200.0, 100.0));
        let bottom_rounded = CornerRadius { top_left: 0.0, top_right: 0.0, bottom_right: 10.0, bottom_left: 10.0 };
        assert!(!bottom_rounded.cuts_away(area, Point::new(100.5, 50.5)));
        assert!(bottom_rounded.cuts_away(area, Point::new(100.5, 149.5)));
        assert!(bottom_rounded.cuts_away(area, Point::new(299.0, 149.0)));
        assert!(!bottom_rounded.cuts_away(area, Point::new(295.0, 145.0)));
        assert!(!bottom_rounded.cuts_away(area, Point::new(200.0, 149.5)));
        assert!(bottom_rounded.cuts_away(area, Point::new(200.0, 151.0)));
        assert!(!CornerRadius::default().cuts_away(area, Point::new(500.0, 500.0)));
    }

    #[test]
    fn each_radius_is_scaled_and_limited_to_half_the_shorter_side() {
        let radius = CornerRadius { top_left: 0.0, top_right: 8.0, bottom_right: 30.0, bottom_left: -1.0 };
        assert_eq!(radius.physical_in(Size::from((300, 60)), 1.5), [0.0, 12.0, 30.0, 0.0]);
        assert!(CornerRadius::default().is_square());
        assert!(!CornerRadius::all(0.5).is_square());
    }
}
