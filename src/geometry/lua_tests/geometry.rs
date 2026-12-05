use crate::lua::tests::lua_with_points_and_rects;

fn text_of(code: &str) -> String {
    match lua_with_points_and_rects().load(code).eval::<mlua::Value>() {
        Ok(value) => value.to_string().unwrap(),
        Err(error) => panic!("{error}"),
    }
}

fn error_text(code: &str) -> String {
    lua_with_points_and_rects().load(code).eval::<mlua::Value>().err().map(|e| e.to_string()).unwrap_or_default()
}

#[test]
fn points_add_subtract_and_scale() {
    assert_eq!(text_of("return Point(1, 2) + Point(3, 4)"), "Point { x: 4, y: 6 }");
    assert_eq!(text_of("return Point(5, 9) - Point(3, 4)"), "Point { x: 2, y: 5 }");
    assert_eq!(text_of("return Point(1.5, -2) * 2"), "Point { x: 3, y: -4 }");
    assert_eq!(text_of("return 0.5 * Point(3, 4)"), "Point { x: 1.5, y: 2 }");
    assert_eq!(text_of("return Point(2, 3) * Point(4, 5)"), "Point { x: 8, y: 15 }");
}

#[test]
fn constraining_a_point_moves_it_to_the_nearest_pixel_inside() {
    assert_eq!(text_of("return Rect(10, 20, 100, 50):constrain(Point(40.5, 30))"), "Point { x: 40.5, y: 30 }");
    assert_eq!(text_of("return Rect(10, 20, 100, 50):constrain(Point(-5, 500))"), "Point { x: 10, y: 69 }");
    assert_eq!(text_of("return Rect(10, 20, 100, 50):constrain({ x = 110, y = 20 })"), "Point { x: 109, y: 20 }");
    assert_eq!(text_of("local r = Rect(10, 20, 100, 50) return r:contains(r:constrain(Point(999, -999)))"), "true");
}

#[test]
fn constraining_a_rect_moves_it_inside_and_shrinks_it_when_bigger() {
    assert_eq!(text_of("return Rect(0, 0, 800, 600):constrain(Rect(700, -50, 200, 100))"), "Rect { x: 600, y: 0, width: 200, height: 100 }");
    assert_eq!(text_of("return Rect(0, 0, 800, 600):constrain(Rect(100, 100, 2000, 50))"), "Rect { x: 0, y: 100, width: 800, height: 50 }");
    assert_eq!(text_of("return Rect(0, 0, 800, 600):constrain({ x = 5, y = 5, width = 10, height = 10 })"), "Rect { x: 5, y: 5, width: 10, height: 10 }");
}

#[test]
fn the_center_of_a_rect_can_be_fractional() {
    assert_eq!(text_of("return Rect(10, 20, 101, 50):center()"), "Point { x: 60.5, y: 45 }");
}

#[test]
fn adding_a_point_moves_a_rect_by_fractions_too() {
    assert_eq!(text_of("return Rect(10, 20, 30, 40) + Point(5, -5)"), "Rect { x: 15, y: 15, width: 30, height: 40 }");
    assert_eq!(text_of("return Point(0.4, 0.6) + Rect(10, 20, 30, 40)"), "Rect { x: 10.4, y: 20.6, width: 30, height: 40 }");
}

#[test]
fn scaling_a_rect_scales_position_and_size_and_neighbours_stay_touching() {
    assert_eq!(text_of("return Rect(10, 20, 30, 40) * 2"), "Rect { x: 20, y: 40, width: 60, height: 80 }");
    assert_eq!(text_of("local a, b = Rect(0, 0, 3, 3) * 0.5, Rect(3, 0, 3, 3) * 0.5 return a.x + a.width == b.x"), "true");
    assert_eq!(text_of("return 0.5 * Rect(0, 0, 3, 3)"), "Rect { x: 0, y: 0, width: 1.5, height: 1.5 }");
    assert_eq!(text_of("return Rect(10, 0, 4, 4) * -1"), "Rect { x: -14, y: -4, width: 4, height: 4 }");
    assert!(error_text("return Rect(0, 0, 3, 3) * Rect(0, 0, 1, 1)").contains("multiplied by a number"));
}

#[test]
fn splitting_divides_the_room_left_after_the_gap() {
    assert_eq!(
        text_of("local a, b = Rect(0, 0, 108, 50):split('horizontal', 0.5, 8) return tostring(a) .. ' ' .. tostring(b)"),
        "Rect { x: 0, y: 0, width: 50, height: 50 } Rect { x: 58, y: 0, width: 50, height: 50 }"
    );
    assert_eq!(
        text_of("local a, b = Rect(0, 10, 50, 100):split('vertical', 0.25) return tostring(a) .. ' ' .. tostring(b)"),
        "Rect { x: 0, y: 10, width: 50, height: 25 } Rect { x: 0, y: 35, width: 50, height: 75 }"
    );
    assert!(error_text("return Rect(0, 0, 10, 10):split('sideways', 0.5)").contains("\"horizontal\" or \"vertical\""));
    assert!(error_text("return Rect(0, 0, 10, 10):split('vertical', 1.5)").contains("from 0 to 1"));
    assert!(error_text("return Rect(0, 0, 10, 10):split('vertical', 0.5, -1)").contains("0 or more"));
}

#[test]
fn insetting_each_side_and_growing_with_negative_amounts() {
    assert_eq!(text_of("return Rect(10, 10, 100, 100):inset(28, 2, 2, 2)"), "Rect { x: 12, y: 38, width: 96, height: 70 }");
    assert_eq!(text_of("return Rect(12, 38, 96, 70):inset(-28, -2, -2, -2)"), "Rect { x: 10, y: 10, width: 100, height: 100 }");
    assert_eq!(text_of("return Rect(10, 10, 100, 100):inset(5)"), "Rect { x: 15, y: 15, width: 90, height: 90 }");
    assert_eq!(text_of("return Rect(10, 10, 100, 100):inset(1, 2)"), "Rect { x: 12, y: 11, width: 96, height: 98 }");
    assert_eq!(text_of("return Rect(10, 10, 100, 100):inset(Insets{ top = 8 })"), "Rect { x: 10, y: 18, width: 100, height: 92 }");
    assert!(error_text("return Rect(0, 0, 10, 10):inset(1, 2, 3)").contains("takes 1 number for every side, 2"));
}

#[test]
fn a_rect_keeps_fractions_and_copies_another_rect() {
    assert_eq!(text_of("return Rect(1.5, 0.4, 10.6, 10)"), "Rect { x: 1.5, y: 0.4, width: 10.6, height: 10 }");
    assert!(error_text("return Rect(0 / 0, 0, 10, 10)").contains("coordinate of NaN"));
    assert_eq!(text_of("return Rect(Rect(1, 2, 3, 4))"), "Rect { x: 1, y: 2, width: 3, height: 4 }");
}

#[test]
fn a_rect_is_made_from_a_point_and_a_size() {
    assert_eq!(text_of("return Rect(Point(10.4, 20), { width = 30, height = 40.5 })"), "Rect { x: 10.4, y: 20, width: 30, height: 40.5 }");
    assert!(error_text("return Rect(Point(0, 0), { width = -1, height = 1 })").contains("negative"));
    assert!(error_text("return Rect(1, 2, 3)").contains("a Point and a Size"));
}

#[test]
fn contains_compares_fractional_points_without_truncating() {
    assert_eq!(text_of("return Rect(0, 0, 10, 10):contains(Point(-0.5, 5))"), "false");
    assert_eq!(text_of("return Rect(0, 0, 10, 10):contains(Point(9.5, 5))"), "true");
}

#[test]
fn rect_operations_keep_fractions() {
    assert_eq!(text_of("return Rect(0, 0, 10, 10):inset(0.5)"), "Rect { x: 0.5, y: 0.5, width: 9, height: 9 }");
    assert_eq!(
        text_of("local a, b = Rect(0, 0, 11, 4):split('horizontal', 0.5, 2) return tostring(a) .. ' ' .. tostring(b)"),
        "Rect { x: 0, y: 0, width: 4.5, height: 4 } Rect { x: 6.5, y: 0, width: 4.5, height: 4 }"
    );
    assert_eq!(text_of("return Rect(0.5, 0, 2, 2):merge(Rect(4, 1.25, 1, 1))"), "Rect { x: 0.5, y: 0, width: 4.5, height: 2.25 }");
    assert_eq!(text_of("return Rect(0, 0, 10, 10):constrain(Rect(8.5, 0, 3, 3))"), "Rect { x: 7, y: 0, width: 3, height: 3 }");
}

#[test]
fn points_divide_and_negate() {
    assert_eq!(text_of("return Point(3, -8) / 2"), "Point { x: 1.5, y: -4 }");
    assert_eq!(text_of("return -Point(3, -8)"), "Point { x: -3, y: 8 }");
    assert_eq!(text_of("return -Point(0, 0) + Point(1, 1)"), "Point { x: 1, y: 1 }");
}

#[test]
fn sizes_are_made_like_points() {
    assert_eq!(text_of("return Size(800, 600)"), "Size { width: 800, height: 600 }");
    assert_eq!(text_of("return Size({ width = 1, height = 2 })"), "Size { width: 1, height: 2 }");
    assert_eq!(text_of("return Size({ 3, 4 })"), "Size { width: 3, height: 4 }");
    assert!(error_text("return Size(-1, 5)").contains("cannot be negative"));
}

#[test]
fn sizes_add_subtract_scale_and_divide() {
    assert_eq!(text_of("return Size(800, 600) + Size(10, 20)"), "Size { width: 810, height: 620 }");
    assert_eq!(text_of("return Size(800, 600) - { width = 800, height = 100 }"), "Size { width: 0, height: 500 }");
    assert_eq!(text_of("return Size(800, 600) * 0.5"), "Size { width: 400, height: 300 }");
    assert_eq!(text_of("return 2 * Size(1.5, 2)"), "Size { width: 3, height: 4 }");
    assert_eq!(text_of("return Size(9, 6) / 2"), "Size { width: 4.5, height: 3 }");
}

#[test]
fn size_arithmetic_that_goes_below_zero_is_an_error() {
    assert!(error_text("return Size(10, 10) - Size(20, 5)").contains("cannot be negative"));
    assert!(error_text("return Size(10, 10) * -1").contains("cannot be negative"));
    assert!(error_text("return Size(10, 10) * Size(2, 2)").contains("multiplied by a number"));
}

#[test]
fn a_rect_reads_and_writes_its_position_and_size() {
    assert_eq!(text_of("return Rect(10, 20, 300, 200).position"), "Point { x: 10, y: 20 }");
    assert_eq!(text_of("return Rect(10, 20, 300, 200).size"), "Size { width: 300, height: 200 }");
    assert_eq!(text_of("local r = Rect(10, 20, 300, 200) r.position = Point(-5, 7) return r"), "Rect { x: -5, y: 7, width: 300, height: 200 }");
    assert_eq!(text_of("local r = Rect(10, 20, 300, 200) r.size = { width = 40, height = 50 } return r"), "Rect { x: 10, y: 20, width: 40, height: 50 }");
    assert_eq!(
        text_of("local r = Rect(0, 0, 300, 200) r.size = r.size / 2 r.position = -r.position + Point(4, 4) return r"),
        "Rect { x: 4, y: 4, width: 150, height: 100 }"
    );
    assert!(error_text("local r = Rect(0, 0, 3, 2) r.size = Size(1, 1) - Size(2, 2)").contains("cannot be negative"));
}
