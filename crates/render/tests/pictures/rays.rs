//! Reflections that rays look up. Scenarios of `openspec/changes/ray-tracing/specs/rays/spec.md`.

use super::*;

/// How many of 100 pixels differ clearly.
fn difference(a: &Picture, b: &Picture) -> f32 {
    let differs = |(a, b): &(&Color, &Color)| (0..3).any(|n| a[n].abs_diff(b[n]) > 12);
    let count = a.colors().iter().zip(b.colors()).filter(differs).count();
    100.0 * count as f32 / a.colors().len() as f32
}

/// Over the pool, so flat that it mirrors a lot, in different directions.
fn over_the_pool() -> [View; 3] {
    [
        look([416.0, 158.0, 6.0], [400.0, 0.0, -10.0]),
        look([350.0, 96.0, 4.0], [500.0, 100.0, -12.0]),
        look([480.0, 40.0, 8.0], [300.0, 250.0, -10.0]),
    ]
}

/// Draws all of this with a mirror and with rays. Both have to come to the same.
fn compare(place: &mut Place, state: State) {
    place.size = [320, 240];
    let views = over_the_pool().map(|view| (0.25, view));
    let mut draw = |rays| {
        place.rays = if rays { RayLevel::All } else { RayLevel::Off };
        place.draw_states(&views, std::slice::from_ref(&state))
    };
    let (mirrored, traced) = (draw(false), draw(true));
    for (n, (a, b)) in mirrored.iter().zip(&traced).enumerate() {
        // The mirror of this driver has only half of the size, so edges differ.
        let share = difference(a, b);
        assert!(share < 4.0, "view {n}: {share}");
    }
}

/// Walls with their light, the sky, stickers, glass, holes, models with their own light.
#[test]
fn rays_show_in_water_what_a_mirror_shows() {
    compare(&mut Place::original(), State::Start);
}

/// Scenario "Дверь и человек", and what only shines through.
#[test]
fn rays_meet_people_doors_and_lights() {
    let mut place = Place::original();
    write_file(
        &place
            .dir
            .path()
            .join(format!("{GAME}/Materials/sprites/glow.vmt")),
        "Sprite { $basetexture test/glow }",
    );
    place.paint("glow", |_, _| [0, 255, 0, 255]);
    let start = "{\n\"classname\" \"info_player_start\"";
    let thing = |model: &str, origin: &str, keys: &str| {
        let kind = "\"classname\" \"prop_dynamic\"";
        format!("{{\n{kind}\n\"model\" \"{model}\"\n\"origin\" \"{origin}\"\n{keys}\n}}\n")
    };
    let waving = "\"DefaultAnim\" \"wave\"";
    let faint = "\"rendermode\" \"1\"\n\"renderamt\" \"100\"";
    let light = "{\n\"classname\" \"env_sprite\"\n\"model\" \"sprites/glow.spr\"\n\
                 \"origin\" \"440 60 30\"\n\"rendermode\" \"5\"\n\"scale\" \"0.3\"\n}\n";
    let all = [
        thing(PUPPET, "416 60 0", waving),
        thing(PUPPET, "390 90 0", "\"angles\" \"0 90 0\""),
        thing(CRATE, "370 60 10", faint),
        light.to_owned(),
        start.to_owned(),
    ];
    place.entities(start, &all.concat());
    // The door, the second entity before these four, hangs over the water.
    const DOOR: usize = 2 + 4;
    let away = Mat4::from_translation(Vec3::new(440.0, -60.0, 10.0));
    compare(&mut place, State::Moved(&[(DOOR, away)]));
}

/// The floor of the test map in its baked light, half of which comes from a lamp above this point.
const UNDER_LAMP: [f64; 3] = [110.0, 100.0, 0.0];

fn under_a_lamp() -> (Place, LampFile) {
    let mut place = Place::plain();
    place.light_up(&["floor", "wall"]);
    place.material_of_models("VertexLitGeneric { $basetexture test/brick }");
    place.rays = RayLevel::All;
    let [x, y, _] = UNDER_LAMP;
    // 9 is the square of the distance times the falloff.
    let power = light_of_map(UNDER_LAMP, [0.0, 0.0, 1.0]).map(|own| f64::from(own) * 0.5 * 9.0);
    let falloff = [0.0, 0.0, 0.0004];
    let lamp = LampFile {
        falloff,
        ..LampFile::new([x, y, 150.0], power)
    };
    (place, lamp)
}

/// A picture of the surroundings in the first room, or nothing of the map would count as shiny.
fn add_surroundings(place: &Place, file: &mut MapFile) {
    let mut cube = TextureFile::paint(4, Encoding::Bgra8888, |_, _| [0; 4]);
    (cube.flags, cube.levels) = (0x4000, 1);
    cube.image = [60, 60, 60, 255].repeat(7 * 4 * 4);
    let name = format!("{GAME}/Materials/maps/{MAP}/c100_100_100.vtf");
    write_file(&place.dir.path().join(name), cube.encode());
    const CUBEMAPS: usize = 42;
    file.lumps[CUBEMAPS] = [100_i32, 100, 100, 0].map(i32::to_le_bytes).concat();
}

/// Fills the map with these lamps, still crates, and crates that move.
fn furnish(place: &Place, all: &[LampFile], still: &[[f64; 3]], moving: &[[f64; 3]]) {
    let mut file = map();
    file.embedded.clear();
    add_surroundings(place, &mut file);
    file.lumps[WORLDLIGHTS] = lamps(all);
    let still: Vec<_> = still
        .iter()
        .map(|origin| Prop::new(CRATE, *origin))
        .collect();
    file.static_props = static_props(&still);
    for [x, y, z] in moving {
        let kind = "\"classname\" \"prop_dynamic\"";
        let text = format!("{{\n{kind}\n\"model\" \"{CRATE}\"\n\"origin\" \"{x} {y} {z}\"\n}}\n");
        add_entities(&mut file, &text);
    }
    place.map(&file);
}

/// What the screen shows of the floor there, if so much of its light is left.
fn floor_with(share: f32, point: [f64; 3]) -> Color {
    in_light(
        FLOOR,
        light_of_map(point, [0.0, 0.0, 1.0]).map(|own| own * share),
    )
}

/// Scenario "Тень под вещью".
#[test]
fn what_moves_keeps_the_light_of_a_lamp_off_the_floor() {
    let (place, lamp) = under_a_lamp();
    let [x, y, _] = UNDER_LAMP;
    let (above, aside) = ([x, y, 50.0], [x + 80.0, y, 0.0]);
    let from = |x: f64| [x as f32, y as f32 - 40.0, 20.0];
    let points = [UNDER_LAMP, aside].map(|to| (from(to[0]), to.map(|value| value as f32)));
    furnish(&place, &[lamp], &[], &[above]);
    assert_colors(
        &place.see(&points),
        &[floor_with(0.5, UNDER_LAMP), floor_with(1.0, aside)],
    );
    // Where something still is in the way too, the baked light already has its shadow.
    furnish(&place, &[lamp], &[[x, y, 100.0]], &[above]);
    assert_colors(&place.see(&points[..1]), &[floor_with(1.0, UNDER_LAMP)]);
}

/// Scenario "Касание": the floor is darker right beside a thing, without grain, and not farther away.
#[test]
fn the_floor_is_darker_where_something_stands_on_it() {
    let (mut place, _) = under_a_lamp();
    let [x, y, _] = UNDER_LAMP;
    furnish(&place, &[], &[], &[[x, y, 0.0]]);
    // The crate ends at 16.
    let points = [19.0, 60.0].map(|right| [x + right, y, 0.0]);
    let views = points.map(|[x, y, _]| {
        let y = y as f32;
        look([x as f32 + 2.0, y, 30.0], [x as f32, y, 0.0])
    });
    place.size = [320, 240];
    let pictures = place.draw(&views);
    let [near, far] = [0, 1].map(|n| pictures[n].at(0.0, 0.0));
    assert_colors(&[far], &[floor_with(1.0, points[1])]);
    let [least, most] = [0.3, 0.9].map(|share| floor_with(share, points[0]));
    assert!(
        (0..3).all(|n| (least[n]..most[n]).contains(&near[n])),
        "{near:?} {least:?} {most:?}"
    );
    // A row beside the crate, as far from it everywhere, or almost.
    let row: Vec<_> = (-8..20)
        .map(|n| pictures[0].at(n as f32 / 100.0, 0.0))
        .collect();
    let step = row
        .windows(2)
        .map(|two| two[0][2].abs_diff(two[1][2]))
        .max();
    assert!(step <= Some(4), "{row:?}");
}

/// Scenario "Одна вещь в тени другой".
#[test]
fn a_thing_stands_in_the_shadow_of_another() {
    let (place, lamp) = under_a_lamp();
    let lamp = LampFile {
        place: [30.0, 100.0, 20.0],
        ..lamp
    };
    let point = [94.0, 100.0, 20.0];
    // The west side of the crate, from above whatever is before it.
    let views = [([75.0, 60.0, 25.0], point)];
    let seen = |still: &[[f64; 3]], moving: &[[f64; 3]]| {
        let moving = [&[[110.0, 100.0, 4.0]], moving].concat();
        furnish(&place, &[lamp], still, &moving);
        place.see(&views)[0]
    };
    let (alone, behind_still, behind_moving) = (
        seen(&[], &[]),
        seen(&[[62.0, 100.0, 4.0]], &[]),
        seen(&[], &[[62.0, 100.0, 4.0]]),
    );
    assert_colors(&[behind_still], &[behind_moving]);
    assert!(
        alone[0] > behind_still[0] + 20,
        "{alone:?} {behind_still:?}"
    );
}

/// Scenario "Выстрел у стены": what is in the way casts a shadow, and the wall gives some light back.
#[test]
fn a_shot_casts_shadows_and_its_light_comes_back() {
    let (place, _) = under_a_lamp();
    let [x, y, _] = UNDER_LAMP;
    furnish(&place, &[], &[], &[[x, y, 0.0]]);
    let glare = |strength| Glare {
        place: Vec3::new(x as f32 - 60.0, y as f32, 60.0),
        radius: 400.0,
        strength,
    };
    // Behind the crate, and as far from the light to its side.
    let views = [[x + 40.0, y, 0.0], [x - 60.0, y + 100.0, 0.0]].map(|to| {
        (
            0.0,
            look(
                [to[0] as f32 + 30.0, to[1] as f32, 30.0],
                to.map(|value| value as f32),
            ),
        )
    });
    let seen = place.draw_states(&views, &[State::Start, State::Shines(glare(1.0))]);
    let [behind, beside, lit_behind, lit_beside] = [0, 1, 2, 3].map(|n| seen[n].at(0.0, 0.0));
    let added = |lit: Color, dark: Color| lit[0].saturating_sub(dark[0]);
    let (shade, light) = (added(lit_behind, behind), added(lit_beside, beside));
    assert!(light > 15 && shade * 3 < light, "{shade} {light}");
}

/// A beam that shines already when rays are switched on. A crate keeps it off the wall behind it.
#[test]
fn a_beam_casts_shadows_with_rays_too() {
    let (mut place, _) = under_a_lamp();
    let shiny = "VertexLitGeneric { $basetexture test/brick $envmap env_cubemap }";
    place.material_of_models(shiny);
    furnish(&place, &[], &[], &[[260.0, 250.0, 44.0]]);
    let from = |x: f32| View {
        position: Vec3::new(x, 250.0, 60.0),
        angles: [0.0; 3],
    };
    let beam = Beam {
        from: from(210.0),
        field: 60.0,
        reach: 1000.0,
        ends: 10.0,
        color: [1.0; 3],
        full: 1000.0,
        grazes: 1.0,
    };
    for level in [RayLevel::Reflections, RayLevel::All] {
        place.rays = level;
        let states = [State::Beam(beam), State::Start];
        let [lit, dark] = &place.draw_states(&[(0.0, from(300.0))], &states)[..] else {
            panic!("one picture for each");
        };
        let added = |right: f32| lit.at(right, 0.0)[0].saturating_sub(dark.at(right, 0.0)[0]);
        // The wall is at 512: the shadow is 105 units wide to each side there.
        let (shade, light) = (added(0.1), added(0.6));
        assert!(light > 5 && shade * 3 < light, "{shade} {light}");
    }
}

const DOOR: usize = 2;

/// Lets the door lie in the air with its middle there.
fn door_at(middle: [f32; 3]) -> Mat4 {
    Mat4::from_translation(middle.into())
        * Mat4::from_rotation_y(std::f32::consts::FRAC_PI_2)
        * Mat4::from_translation(Vec3::new(-6.0, -152.0, -56.0))
}

/// Scenarios "Та же тень" and "Закрытая дверь": half of the light of the floor comes from the lamp above.
#[test]
fn only_the_difference_between_two_shadows_counts() {
    let (mut place, lamp) = under_a_lamp();
    place.direct = true;
    let [x, y, _] = UNDER_LAMP;
    // The door is 64 wide this way, and its shadow 137.
    let aside = [x, y + 90.0, 0.0];
    let views = [UNDER_LAMP, aside].map(|to| {
        let to = to.map(|value| value as f32);
        (0.0, look([to[0], to[1] - 40.0, 20.0], to))
    });
    // Between the lamp and the floor. The baked light knows nothing of doors.
    let doors = [(DOOR, door_at([x as f32, y as f32, 80.0]))];
    let see = |place: &Place| {
        let states = [State::Moved(&doors), State::Start];
        let seen = place.draw_states(&views, &states);
        let middles = seen.iter().map(|picture| picture.at(0.0, 0.0));
        middles.collect::<Vec<_>>()
    };
    furnish(&place, &[lamp], &[], &[]);
    let (below, beside) = (
        |share| floor_with(share, UNDER_LAMP),
        floor_with(1.0, aside),
    );
    assert_colors(&see(&place), &[below(0.5), beside, below(1.0), beside]);
    // The shadow of a crate that never moves was baked, whatever else is in the way.
    furnish(&place, &[lamp], &[[x, y, 90.0]], &[]);
    assert_colors(&see(&place), &[below(1.0), beside, below(1.0), beside]);
}

/// Scenario "Доска перед лампой": a thing is as light as the walls around it, whose baked light knows nothing
/// of doors.
#[test]
fn a_door_keeps_a_lamp_off_things_only_if_it_does_so_on_walls() {
    let (mut place, lamp) = under_a_lamp();
    let [x, y, _] = UNDER_LAMP.map(|value| value as f32);
    furnish(&place, &[lamp], &[], &[[UNDER_LAMP[0], UNDER_LAMP[1], 0.0]]);
    // Down to the top of the crate, from below the door.
    let views = [(0.0, look([x, y - 20.0, 50.0], [x, y, 20.0]))];
    let between = [(DOOR, door_at([x, y, 80.0]))];
    let mut see = |direct| {
        place.direct = direct;
        let seen = place.draw_states(&views, &[State::Moved(&between), State::Start]);
        [0, 1].map(|number| seen[number].at(0.0, 0.0))
    };
    let [with_door, without] = see(false);
    assert_colors(&[with_door], &[without]);
    let [with_door, without] = see(true);
    assert!(with_door[0] + 20 < without[0], "{with_door:?} {without:?}");
}

/// Scenario "Только отражения": nothing but the reflections is another than without rays.
#[test]
fn each_level_shows_what_the_menu_says() {
    let (mut place, lamp) = under_a_lamp();
    let [x, y, _] = UNDER_LAMP;
    let points = [(
        [x as f32, y as f32 - 40.0, 20.0],
        UNDER_LAMP.map(|value| value as f32),
    )];
    furnish(&place, &[lamp], &[], &[[x, y, 50.0]]);
    for (level, share) in [
        (RayLevel::Reflections, 1.0),
        (RayLevel::Shadows, 0.5),
        (RayLevel::All, 0.5),
    ] {
        place.rays = level;
        assert_colors(&place.see(&points), &[floor_with(share, UNDER_LAMP)]);
    }
}

/// Scenario "Старая видеокарта".
#[test]
fn a_device_without_rays_says_why() {
    let options = Options {
        baseline: true,
        ..CHECKED
    };
    let gpu = Gpu::open(options, None).unwrap();
    let reason = gpu.why_no_rays().expect("the weakest cards have none");
    assert!(reason.contains("every device"), "{reason}");
    let able = Gpu::open(CHECKED, None).unwrap();
    assert_eq!(able.why_no_rays(), None);
}
