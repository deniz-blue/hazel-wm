use mlua::{Lua, Table};

use super::lua_with_points_and_rects;

const DWINDLE: &str = include_str!("../../../test/layouts/dwindle.lua");
const MASTER: &str = include_str!("../../../test/layouts/master.lua");

const CHECKS: &str = r#"
local function inside(rect, area)
    return rect.x >= area.x and rect.y >= area.y
        and rect.x + rect.width <= area.x + area.width and rect.y + rect.height <= area.y + area.height
end
local function apart(a, b, gap)
    return a.x + a.width + gap <= b.x or b.x + b.width + gap <= a.x
        or a.y + a.height + gap <= b.y or b.y + b.height + gap <= a.y
end
function check_tiling(layout, state, area, count, gap)
    local rects = layout.arrange(area, count, state, gap)
    assert(#rects == count, layout.name .. " gave " .. #rects .. " rects for " .. count .. " windows")
    local used = 0
    for index, rect in ipairs(rects) do
        assert(inside(rect, area), layout.name .. " put window " .. index .. " outside the area")
        assert(rect.width > 0 and rect.height > 0, layout.name .. " gave window " .. index .. " no room")
        for other = index + 1, count do
            assert(apart(rect, rects[other], gap), layout.name .. " left less than the gap between " .. index .. " and " .. other)
        end
        used = used + rect.width * rect.height
    end
    return rects, used
end
function same(rect, x, y, width, height)
    return rect.x == x and rect.y == y and rect.width == width and rect.height == height
end
"#;

fn lua_with_layouts() -> Lua {
    let lua = lua_with_points_and_rects();
    let dwindle: Table = lua.load(DWINDLE).set_name("=dwindle").eval().unwrap();
    let master: Table = lua.load(MASTER).set_name("=master").eval().unwrap();
    lua.globals().set("dwindle", dwindle).unwrap();
    lua.globals().set("master", master).unwrap();
    lua.load(CHECKS).exec().unwrap();
    lua
}

fn run(code: &str) {
    if let Err(error) = lua_with_layouts().load(code).exec() {
        panic!("{error}");
    }
}

#[test]
fn every_layout_keeps_windows_inside_the_area_and_apart() {
    run(r#"
        local area = Rect(12, 40, 1000, 700)
        for _, layout in ipairs({ dwindle, master }) do
            for count = 0, 9 do
                for _, gap in ipairs({ 0, 8 }) do check_tiling(layout, layout.new_state(), area, count, gap) end
            end
        end
    "#);
}

#[test]
fn without_gaps_the_windows_cover_the_whole_area() {
    run(r#"
        local area = Rect(0, 0, 801, 599)
        for _, layout in ipairs({ dwindle, master }) do
            for count = 1, 7 do
                local _, used = check_tiling(layout, layout.new_state(), area, count, 0)
                assert(used == area.width * area.height, layout.name .. " left a hole with " .. count .. " windows")
            end
        end
    "#);
}

#[test]
fn dwindle_splits_along_the_longer_side_each_time() {
    run(r#"
        local rects = dwindle.arrange(Rect(0, 0, 1000, 600), 3, dwindle.new_state(), 8)
        assert(same(rects[1], 0, 0, 496, 600))
        assert(same(rects[2], 504, 0, 496, 296))
        assert(same(rects[3], 504, 304, 496, 296))
    "#);
}

#[test]
fn dwindle_resizing_grows_the_window_on_either_side_of_its_split() {
    run(r#"
        local area = Rect(0, 0, 1000, 600)
        local state = dwindle.new_state()
        dwindle.resize(state, 1, 3, 0.1)
        assert(dwindle.arrange(area, 3, state, 0)[1].width == 600)
        local last = dwindle.new_state()
        dwindle.resize(last, 3, 3, 0.1)
        assert(dwindle.arrange(area, 3, last, 0)[3].height == 360)
        for _ = 1, 20 do dwindle.resize(state, 1, 3, 0.1) end
        assert(state.ratios[1] == 0.9)
        dwindle.resize(state, 1, 1, 0.1)
    "#);
}

#[test]
fn master_keeps_one_column_and_stacks_the_rest() {
    run(r#"
        local area = Rect(0, 0, 1000, 600)
        local state = master.new_state()
        local rects = master.arrange(area, 3, state, 0)
        assert(same(rects[1], 0, 0, 550, 600))
        assert(same(rects[2], 550, 0, 450, 300))
        assert(same(rects[3], 550, 300, 450, 300))
        assert(same(master.arrange(area, 1, state, 0)[1], 0, 0, 1000, 600))
        master.resize(state, 3, 3, 0.05)
        assert(master.arrange(area, 3, state, 0)[1].width == 500)
        master.change_masters(state, 1)
        local two = master.arrange(area, 3, state, 0)
        assert(same(two[1], 0, 0, 500, 300) and same(two[2], 0, 300, 500, 300) and same(two[3], 500, 0, 500, 600))
    "#);
}
