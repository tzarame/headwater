//! Fog, water, things that shine through, lights in the air and reflections.
//! Scenarios of `openspec/changes/living-map/specs/map-atmosphere/spec.md`.

use super::*;

/// `$fogcolor` of the water in these tests.
const WATER: Color = [40, 60, 120];

fn entity(keys: &[(&str, &str)]) -> String {
    let pairs = keys
        .iter()
        .map(|(key, value)| format!("\"{key}\" \"{value}\"\n"));
    format!("{{\n{}}}\n", pairs.collect::<String>())
}

/// The plain test map with more entities, and with other keys for its first door.
fn with(place: &Place, door: &str, entities: &[&[(&str, &str)]]) {
    let mut map = map();
    map.embedded.clear();
    map.static_props = static_props(&[]);
    let text = String::from_utf8(map.lumps[ENTITIES].clone()).unwrap();
    let model = "\"model\" \"*1\"\n";
    map.lumps[ENTITIES] = text.replace(model, &format!("{model}{door}")).into_bytes();
    for keys in entities {
        add_entities(&mut map, &entity(keys));
    }
    place.map(&map);
}

fn added(behind: Color, color: Color, share: f32) -> Color {
    [0, 1, 2].map(|n| (f32::from(behind[n]) + f32::from(color[n]) * share).min(255.0) as u8)
}

/// Scenario "Картинка меню": the share of the fog follows the distance.
#[test]
fn fog_covers_what_is_far_away() {
    const FOG: Color = [200, 40, 250];
    let place = Place::plain();
    let controller = |radial| {
        [
            ("classname", "env_fog_controller"),
            ("fogenable", "1"),
            ("fogcolor", "200 40 250"),
            ("fogstart", "100"),
            ("fogend", "500"),
            ("fogmaxdensity", "0.8"),
            ("fogradial", radial),
        ]
    };
    // Along x at the wall whose front is at 512.
    let from = |x: f32| View {
        position: Vec3::new(x, 250.0, 200.0),
        angles: [0.0; 3],
    };
    let views = [from(450.0), from(312.0), from(112.0)];
    let share = |distance: f32| ((distance - 100.0) / 400.0).clamp(0.0, 1.0) * 0.8;
    for (radial, is_radial) in [("0", false), ("1", true)] {
        with(&place, "", &[&controller(radial)]);
        let seen = place.draw(&views);
        // Half of a picture is as wide as 0.577 of the distance, and `at` counts whole ones.
        let aside = 0.4;
        let longer = if is_radial {
            (1.0_f32 + (2.0 * aside * 30.0_f32.to_radians().tan()).powi(2)).sqrt()
        } else {
            1.0
        };
        for (picture, distance) in seen.iter().zip([62.0, 200.0, 400.0]) {
            let expected = [distance, distance * longer].map(|d| mix(WALL, FOG, share(d)));
            assert_colors(&[picture.at(0.0, 0.0)], &expected[..1]);
            // From here the side of the picture still shows the same wall.
            if distance == 200.0 {
                assert_colors(&[picture.at(aside, 0.0)], &expected[1..]);
            }
        }
    }
}

#[test]
fn some_things_ignore_the_fog_and_others_only_get_weaker() {
    const FOG: Color = [100, 100, 100];
    let place = Place::plain();
    let fog = [
        ("classname", "env_fog_controller"),
        ("fogenable", "1"),
        ("fogcolor", "100 100 100"),
        ("fogstart", "-100"),
        ("fogend", "100"),
        ("fogmaxdensity", "0.5"),
    ];
    with(&place, "", &[&fog]);
    // At 100 and more it covers one half of everything.
    let at_wall = ([150.0, 50.0, 200.0], [0.0, 50.0, 200.0]);
    let at_sky = ([660.0, 64.0, 50.0], [660.0, 64.0, 128.0]);
    let wall = mix(WALL, FOG, 0.5);
    let alpha = f32::from(GLASS_ALPHA) / 255.0;
    // The glass is 40 away, so its own share is less than that of the wall behind it.
    let own = 0.5 * (40.0 + 100.0) / 200.0;
    let at_glass = ([220.0, 250.0, 60.0], [260.0, 250.0, 60.0]);
    for (shader, expected) in [
        ("$translucent 1", mix(wall, mix(GLASS, FOG, own), alpha)),
        ("$additive 1", added(wall, GLASS, 1.0 - own)),
    ] {
        let text = format!("UnlitGeneric {{ $basetexture test/glass {shader} }}");
        place.material("glass", &text);
        assert_colors(
            &place.see(&[at_glass, at_wall, at_sky]),
            &[expected, wall, SKY_UP],
        );
    }
    let text = "DecalModulate { $basetexture test/glass }";
    place.material("glass", text);
    let seen = place.see(&[at_glass]);
    let twice = |n: usize| {
        let factor = 2.0 * (f32::from(GLASS[n]) / 255.0 * (1.0 - own) + 0.5 * own);
        (f32::from(wall[n]) * factor).min(255.0) as u8
    };
    assert_colors(&seen, &[[0, 1, 2].map(twice)]);
    place.material("wall", "UnlitGeneric { $basetexture test/wall $nofog 1 }");
    assert_colors(&place.see(&[at_wall]), &[WALL]);
}

/// The fog of the 3D sky counts in the units of the map, although the room is 16 times smaller.
#[test]
fn distant_buildings_have_a_fog_of_their_own() {
    let place = courtyard();
    let bare = place.see(&[TO_TOWER, THROUGH_WINDOW]);
    for radial in ["0", "1"] {
        let fog = format!(
            "\"scale\" \"16\"\n\"fogenable\" \"1\"\n\"fogcolor\" \"250 250 0\"\n\
             \"fogstart\" \"200\"\n\"fogend\" \"1000\"\n\"fogradial\" \"{radial}\"\n"
        );
        place.entities("\"scale\" \"16\"\n", &fog);
        let seen = place.see(&[TO_TOWER, THROUGH_WINDOW]);
        // The tower is in the middle of the picture, so both ways to count agree.
        let distance = Vec3::from(TO_TOWER.0).distance(TO_TOWER.1.into());
        let share = (distance - 200.0) / 800.0;
        assert_colors(&seen, &[mix(bare[0], [250, 250, 0], share), bare[1]]);
    }
}

/// Scenario "Лучи под крышей вокзала" and the modes of `docs/formats/materials.md`, 10.9.
#[test]
fn the_map_makes_things_shine_through() {
    let place = Place::plain();
    let door = ([100.0, 150.0, 50.0], [10.0, 150.0, 50.0]);
    for (keys, expected) in [
        ("\"renderamt\" \"0\"\n", BRICK),
        ("\"rendermode\" \"1\"\n\"renderamt\" \"0\"\n", WALL),
        (
            "\"rendermode\" \"1\"\n\"renderamt\" \"102\"\n",
            mix(WALL, BRICK, 0.4),
        ),
        ("\"rendermode\" \"2\"\n\"renderamt\" \"255\"\n", BRICK),
        (
            "\"rendermode\" \"5\"\n\"renderamt\" \"51\"\n",
            added(WALL, BRICK, 0.2),
        ),
        ("\"rendermode\" \"10\"\n", WALL),
        // The color does not count for brushes.
        ("\"rendercolor\" \"0 0 0\"\n", BRICK),
    ] {
        with(&place, keys, &[]);
        assert_colors(&place.see(&[door]), &[expected]);
    }

    // Crates in a row before the wall, each with keys of its own.
    let see = |material: &str, all: &[&[(&str, &str)]]| {
        let origins: Vec<_> = (0..all.len())
            .map(|n| format!("60 {} 120", 40 + 60 * n))
            .collect();
        let own = |origin| {
            [
                ("classname", "prop_dynamic"),
                ("model", CRATE),
                ("origin", origin),
            ]
        };
        let crates = origins.iter().zip(all);
        let crates: Vec<_> = crates
            .map(|(origin, keys)| [&own(origin)[..], keys].concat())
            .collect();
        let crates: Vec<_> = crates.iter().map(Vec::as_slice).collect();
        place.material_of_models(&format!(
            "UnlitGeneric {{ $basetexture test/solid {material} }}"
        ));
        with(&place, "", &crates);
        let front = |n: usize| {
            let y = 40.0 + 60.0 * n as f32;
            ([100.0, y, 136.0], [60.0, y, 136.0])
        };
        place.see(&(0..all.len()).map(front).collect::<Vec<_>>())
    };
    place.paint("solid", |_, _| opaque(GLASS));
    const TINT: (&str, &str) = ("rendercolor", "102 255 51");
    let seen = see(
        "",
        &[
            &[],
            &[("rendermode", "1"), ("renderamt", "51")],
            &[("rendermode", "1"), ("renderamt", "0")],
            &[TINT],
        ],
    );
    let tinted = in_light(GLASS, [0.4, 1.0, 0.2]);
    assert_colors(&seen, &[GLASS, mix(WALL, GLASS, 0.2), WALL, tinted]);
    // Light in the air ignores the opacity, and its color counts on the screen.
    let seen = see(
        "$additive 1",
        &[&[TINT, ("rendermode", "1"), ("renderamt", "10")]],
    );
    assert_colors(&seen, &[added(WALL, [16, 220, 46], 1.0)]);
}

/// `docs/formats/materials.md`, 9.1: what water shows for a way to look at it.
fn water(cosine: f32, below: Color, mirrored: Color) -> Color {
    let share = (1.0 - cosine).powi(5);
    mix(mix(below, WATER, 0.8), mirrored, share)
}

/// Scenario "Море": the flatter one looks, the more the shore is seen in it, and never what is on
/// the other side.
#[test]
fn water_mirrors_what_is_above_it() {
    let mut place = Place::plain();
    place.size = [200, 150];
    place.material("water", "Water { $fogcolor \"{40 60 120}\" }");
    let red: Color = [250, 20, 20];
    place.paint("poster", |_, _| opaque(red));
    place.material("poster", "UnlitGeneric { $basetexture test/poster }");
    // On the wall behind the pool, and on the floor in front of that wall.
    let mut map = map();
    map.embedded.clear();
    map.lumps[OVERLAYS] = stickers(&[Sticker {
        corners: sized(40.0, 40.0),
        ..Sticker::new(
            POSTER,
            [400.0, 0.0, 50.0],
            [0.0, 1.0, 0.0],
            [-1.0, 0.0, 0.0],
        )
    }]);
    // It lies under the water, right where the eyes of the mirror are, and must not hide anything.
    map.static_props = static_props(&[Prop::new(CRATE, [400.0, 130.0, -48.0])]);
    place.map(&map);
    // The water is at -8. The images of the poster and of the wall next to it are below that.
    let eyes = Vec3::new(400.0, 156.0, 20.0);
    let image = |x: f32, height: f32| Vec3::new(x, 0.0, -16.0 - height);
    let see = |to: Vec3| (eyes.to_array(), to.to_array());
    let cosine = |to: Vec3| (eyes.z - to.z) / eyes.distance(to);
    let [poster, wall] = [image(400.0, 50.0), image(440.0, 50.0)];
    let steep = Vec3::new(450.0, 140.0, -48.0);
    let expected = [
        water(cosine(poster), FLOOR, red),
        water(cosine(wall), FLOOR, WALL),
        water(cosine(steep), FLOOR, WALL),
    ];
    let points = [see(poster), see(wall), see(steep)];
    assert_colors(&place.see(&points), &expected);
    assert!(!is_near(&expected[0], &expected[1]));
    // The same poster below the middle of a picture: a mirror turns up and down around.
    let view = View {
        position: eyes,
        angles: [15.0, -90.0, 0.0],
    };
    let down = ((eyes.z - poster.z) / eyes.y).atan() - 15.0_f32.to_radians();
    let down = down.tan() / (2.0 * 30.0_f32.to_radians().tan());
    let picture = &place.draw(&[view])[0];
    assert_colors(&[picture.at(0.0, down)], &expected[..1]);

    // Without a mirror and without cubemaps its own color is left.
    place.options.is_dull = true;
    let below = mix(FLOOR, WATER, 0.8);
    assert_colors(&place.see(&points), &[below; 3]);
}

#[test]
fn water_and_what_floats_above_it_come_in_the_right_order() {
    let place = Place::plain();
    place.material("water", "Water { $fogcolor \"{40 60 120}\" }");
    place.paint("glow", |_, _| [0, 255, 0, 255]);
    let name = format!("{GAME}/Materials/sprites/glow.vmt");
    write_file(
        &place.dir.path().join(name),
        "Sprite { $basetexture test/glow }",
    );
    let light = |origin| {
        [
            ("classname", "env_sprite"),
            ("model", "sprites/glow.spr"),
            ("origin", origin),
            ("rendermode", "5"),
            ("rendercolor", "255 255 255"),
            ("renderamt", "128"),
            ("scale", "0.1"),
        ]
    };
    // Both farther away than the middle of the pool, but on different sides of its surface.
    let eyes = [416.0, 150.0, 60.0];
    let share = 128.0 / 255.0;
    let green = [0, 255, 0];
    for (origin, to, is_above) in [
        ("416 45 -5", [416.0, 45.0, -5.0], true),
        ("416 45 -20", [416.0, 45.0, -20.0], false),
    ] {
        with(&place, "", &[]);
        let [bare] = place.see(&[(eyes, to)])[..] else {
            unreachable!();
        };
        with(&place, "", &[&light(origin)]);
        let expected = if is_above {
            added(bare, green, share)
        } else {
            // Through the water, which hides four fifths of it.
            added(bare, green, share * 0.2)
        };
        let seen = place.see(&[(eyes, to)]);
        assert_colors(&seen, &[expected]);
    }
}

#[test]
fn decals_lie_on_walls_doors_and_glass() {
    let place = Place::plain();
    place.paint("poster", |x, y| opaque(part_of(x, y)));
    place.material(
        "poster",
        "UnlitGeneric { $basetexture test/poster $decalscale .5 }",
    );
    let decal = |origin| {
        [
            ("classname", "infodecal"),
            ("texture", "lantern/poster"),
            ("origin", origin),
        ]
    };
    let mut hidden = decal("0 330 200").to_vec();
    hidden.push(("targetname", "later"));
    with(
        &place,
        "\"movedir\" \"0 90 0\"\n",
        &[
            &decal("1 60 100"),
            &decal("11 150 60"),
            // The side of the glass that looks at the second half of the room.
            &decal("264 250 60"),
            &hidden,
        ],
    );
    const DOOR: usize = 2;
    let see = |x: f32, y: f32, z: f32| look([x + 60.0, y, z], [x, y, z]);
    // A quarter of 32 units to each side of the middle. Right is along y on such a wall.
    let around = |x: f32, y: f32, z: f32| {
        [(-8.0, 8.0), (8.0, 8.0), (-8.0, -8.0), (8.0, -8.0)]
            .map(|(right, up)| (0.0, see(x, y + right, z + up)))
    };
    let views = [
        &around(0.0, 60.0, 100.0)[..],
        &around(10.0, 150.0, 60.0),
        &around(10.0, 230.0, 60.0),
        &around(264.0, 250.0, 60.0),
        &around(0.0, 330.0, 200.0)[..1],
    ]
    .concat();
    let moved = [(DOOR, Mat4::from_translation(Vec3::Y * 80.0))];
    let pictures = place.draw_states(&views, &[State::Start, State::Moved(&moved)]);
    let seen: Vec<_> = pictures.iter().map(|p| p.at(0.0, 0.0)).collect();
    let (start, later) = seen.split_at(views.len());
    assert_colors(&start[..8], &[PARTS, PARTS].concat());
    // Not on the wall behind, where the door comes to only later.
    assert_colors(&start[8..12], &[WALL; 4]);
    assert_colors(&start[12..], &[&PARTS[..], &[WALL]].concat());
    assert_colors(&later[8..12], &PARTS);
}

/// Scenario "Мелкие детали": lights, and ropes that hide what is behind them.
#[test]
fn lights_and_ropes_are_seen_in_their_places() {
    let place = Place::plain();
    place.paint("glow", |_, _| [200, 100, 50, 255]);
    let folder = place.dir.path().join(format!("{GAME}/Materials"));
    write_file(
        &folder.join("sprites/glow.vmt"),
        "Sprite { $basetexture test/glow }",
    );
    write_file(
        &folder.join("cable/cable.vmt"),
        "Cable { $basetexture test/glow $minlight 0 $maxlight 0 }",
    );
    let light = |origin, mode| {
        [
            ("classname", "env_sprite"),
            ("model", "sprites/glow.vmt"),
            ("origin", origin),
            ("rendermode", mode),
            ("rendercolor", "255 128 0"),
            ("renderamt", "128"),
            ("scale", "0.5"),
        ]
    };
    let rope = [
        ("classname", "move_rope"),
        ("origin", "100 40 200"),
        ("NextKey", "hook"),
        ("RopeMaterial", "cable/cable"),
        ("Width", "4"),
        ("Slack", "150"),
    ];
    let hook = [
        ("classname", "keyframe_rope"),
        ("targetname", "hook"),
        ("origin", "100 140 200"),
        ("RopeMaterial", "cable/cable"),
    ];
    with(
        &place,
        "",
        &[
            &light("20 60 100", "5"),
            // Half of it is in the wall: one kind is cut off there, the other is not.
            &light("0.5 330 100", "9"),
            &rope,
            &hook,
        ],
    );
    let strength = 128.0 / 255.0;
    let glow = added(WALL, [200, 50, 0], strength);
    let see = |y: f32, z: f32| ([120.0, y, z], [0.0, y, z]);
    // 50 longer than its 100: it hangs down by a little more than half of that.
    let seen = place.see(&[
        see(60.0, 100.0),
        see(80.0, 100.0),
        see(330.0, 100.0),
        see(90.0, 150.5),
        see(90.0, 170.0),
    ]);
    assert_colors(&seen, &[glow, WALL, glow, [0; 3], WALL]);
}

/// The glow of a lamp lies over everything, so it is asked before whether something hides the lamp: a model does,
/// but not the one that carries it, and a fence hides nothing.
#[test]
fn a_model_hides_the_glow_of_a_lamp_behind_it() {
    const BOX: Color = [90, 20, 60];
    let place = Place::plain();
    place.paint("glow", |_, _| [200, 100, 50, 255]);
    let sprite = "Sprite { $basetexture test/glow }";
    let folder = place.dir.path().join(format!("{GAME}/Materials"));
    write_file(&folder.join("sprites/glow.vmt"), sprite);
    place.paint("box", |_, _| opaque(BOX));
    let seen = |lamp_at: &str, box_at: [f64; 3], keys: &str| {
        place.material_of_models(&format!("UnlitGeneric {{ $basetexture test/box {keys} }}"));
        let mut map = map();
        map.embedded.clear();
        map.static_props = static_props(&[Prop::new(CRATE, box_at)]);
        let lamp = [
            ("classname", "env_sprite"),
            ("model", "sprites/glow.vmt"),
            ("origin", lamp_at),
            ("rendermode", "9"),
            ("rendercolor", "255 128 0"),
            ("renderamt", "128"),
            ("scale", "0.5"),
        ];
        add_entities(&mut map, &entity(&lamp));
        place.map(&map);
        place.see(&[([160.0, 60.0, 100.0], [0.0, 60.0, 100.0])])
    };
    let glow = |behind: Color| added(behind, [200, 50, 0], 128.0 / 255.0);
    // The box is 32 units wide, and its place is the middle of its bottom.
    let between = [100.0, 60.0, 84.0];
    let lamp = "40 60 100";
    assert_colors(&seen(lamp, between, ""), &[BOX]);
    assert_colors(&seen(lamp, between, "$alphatest 1"), &[glow(BOX)]);
    assert_colors(&seen(lamp, [40.0, 60.0, 84.0], ""), &[glow(BOX)]);
    let aside = [100.0, 100.0, 84.0];
    assert_colors(&seen(lamp, aside, ""), &[glow(WALL)]);
    // The wall in which a lamp stands does not hide it either.
    assert_colors(&seen("-6 60 100", aside, ""), &[glow(WALL)]);
}

/// Scenario "Плитка вокзала".
#[test]
fn shiny_things_reflect_the_cubemap_of_their_place() {
    let mut place = Place::plain();
    // A color for each side of the cube: +x, -x, +y, -y, +z, -z.
    let sides: [Color; 6] = [
        [200, 0, 0],
        [0, 200, 0],
        [0, 0, 200],
        [200, 200, 0],
        [0, 200, 200],
        [200, 0, 200],
    ];
    let mut cube = TextureFile::paint(16, Encoding::Bgra8888, |_, _| [0; 4]);
    cube.flags = 0x4000;
    cube.levels = 1;
    // The seventh side is not used.
    let pixels = |[r, g, b]: Color| [b, g, r, 255].repeat(16 * 16);
    cube.image = sides
        .iter()
        .copied()
        .chain([[255; 3]])
        .flat_map(pixels)
        .collect();
    place.texture("cube", &cube);
    let grey: Color = [90, 90, 90];
    place.paint("shiny", |_, _| [grey[0], grey[1], grey[2], 51]);
    // Straight at the wall at x = 0, which mirrors +x, and at the floor from above.
    let points = [
        ([100.0, 50.0, 200.0], [0.0, 50.0, 200.0]),
        ([300.0, 150.0, 100.0], [300.0, 150.5, 0.0]),
    ];
    // Half of the light that comes back is shown, see `REFLECTIONS`.
    let light = |value: u8| (f32::from(value) / 255.0).powf(2.2);
    let reflect = |side: usize, share: f32, contrast: f32| {
        [0, 1, 2].map(|n| {
            let own = light(sides[side][n]);
            let own = own + (own * own - own) * contrast;
            let sum = light(grey[n]) + 0.5 * share * own;
            (255.0 * sum.powf(1.0 / 2.2)).min(255.0) as u8
        })
    };
    for (more, share, contrast) in [
        ("", 1.0, 0.0),
        ("$envmapcontrast 1 $envmaptint \"[.5 .5 .5]\"", 0.5, 1.0),
        ("$basealphaenvmapmask 1", 0.8, 0.0),
    ] {
        let text = format!("UnlitGeneric {{ $basetexture test/shiny $envmap test/cube {more} }}");
        place.material("wall", &text);
        place.material("floor", &text);
        let expected = [reflect(0, share, contrast), reflect(4, share, contrast)];
        assert_colors(&place.see(&points), &expected);
    }
    // The same on a model that is turned.
    let text = "UnlitGeneric { $basetexture test/shiny $envmap test/cube }";
    place.material_of_models(text);
    place.models(&[Prop {
        angles: [0.0, 90.0, 0.0],
        ..Prop::new(CRATE, [60.0, 60.0, 60.0])
    }]);
    let front = ([140.0, 60.0, 76.0], [60.0, 60.0, 76.0]);
    assert_colors(&place.see(&[front]), &[reflect(0, 1.0, 0.0)]);
    place.options = Options {
        baseline: true,
        ..CHECKED
    };
    assert_colors(&place.see(&[front]), &[reflect(0, 1.0, 0.0)]);
    place.options.is_dull = true;
    assert_colors(&place.see(&[points[0], front]), &[grey, grey]);
}

/// Water with these keys besides its color.
fn pool(place: &Place, keys: &str) {
    let text = format!("Water {{ $fogcolor \"{{40 60 120}}\" {keys} }}");
    place.material("water", &text);
}

/// Down on the pool, whose ground is 40 units below its surface.
const DOWN: ([f32; 3], [f32; 3]) = ([416.0, 96.0, 60.0], [416.0, 96.0, -48.0]);

/// `docs/formats/materials.md`, 9.1: what counts is the way through the water and not its depth.
#[test]
fn the_longer_the_way_through_water_the_less_of_the_ground_is_seen() {
    let place = Place::plain();
    pool(&place, "$fogstart 0 $fogend 160");
    // Half a right angle: the way is longer by the root of 2.
    let slanted = ([370.0, 96.0, 40.0], [418.0, 96.0, -8.0]);
    let seen = place.see(&[DOWN, slanted]);
    let below = |share| mix(FLOOR, WATER, share);
    assert_colors(&seen, &[below(0.5), below(0.5 * 2.0_f32.sqrt())]);
    // Near the surface nothing is hidden, and after half of the way to the end everything.
    pool(&place, "$fogstart 50 $fogend 100");
    assert_colors(&place.see(&[DOWN]), &[FLOOR]);
    pool(&place, "$fogstart 0 $fogend 60");
    assert_colors(&place.see(&[DOWN]), &[WATER]);
}

#[test]
fn waves_bend_what_is_seen_through_water() {
    let mut place = Place::plain();
    // Stripes, so that every shift is seen.
    place.paint("floor", |u, v| {
        opaque([(u * 255.0) as u8, 90, (v * 255.0) as u8])
    });
    // They all lean along u.
    place.paint("waves", |_, _| [255, 128, 255, 255]);
    let keys = "$normalmap test/waves $refractamount";
    let picture = |place: &Place| place.draw(&[look(DOWN.0, DOWN.1)]).remove(0);
    pool(&place, &format!("{keys} 0"));
    let calm = picture(&place);
    pool(&place, &format!("{keys} 0.25"));
    let bent = picture(&place);
    // A quarter of half of the picture.
    let [width, height] = SIZE.map(|side| side as usize);
    let shift = width / 8;
    let row = height / 2 * width;
    let middle = row + width / 2 - 6..row + width / 2 + 6;
    let shifted = middle.start + shift..middle.end + shift;
    assert_colors(&bent.colors()[middle.clone()], &calm.colors()[shifted]);
    let is_same = |other: &Picture| {
        let pairs = bent.colors()[middle.clone()].iter();
        let mut pairs = pairs.zip(&other.colors()[middle.clone()]);
        pairs.all(|(a, b)| is_near(a, b))
    };
    assert!(!is_same(&calm));
    // The weakest cards show the ground as it is. Their pictures differ a little from the others.
    place.options.baseline = true;
    let weak = picture(&place);
    pool(&place, &format!("{keys} 0"));
    let calm = picture(&place);
    assert_colors(&weak.colors()[middle.clone()], &calm.colors()[middle]);
}

#[test]
fn waves_move_and_come_back() {
    let place = Place::plain();
    place.paint("floor", |u, v| {
        opaque([(u * 255.0) as u8, 90, (v * 255.0) as u8])
    });
    let view = look(DOWN.0, DOWN.1);
    let check = |proxies: &str, half: f64| {
        let keys = "$normalmap test/waves $refractamount 0.25";
        pool(&place, &format!("{keys} Proxies {{ {proxies} }}"));
        let times = [0.0, half, 2.0 * half].map(|seconds| (seconds, view));
        let pictures = place.draw_at(&times);
        assert!(pictures[0].pixels != pictures[1].pixels, "{proxies}");
        assert!(pictures[0].pixels == pictures[2].pixels, "{proxies}");
    };
    // One half of the picture leans, the other one does not.
    let (leaning, flat) = ([255, 128, 255, 255], [128, 128, 255, 255]);
    place.paint("waves", |u, _| if u < 0.5 { leaning } else { flat });
    let keys = "texturescrollvar $bumptransform texturescrollrate 0.5 texturescrollangle 0";
    check(&format!("TextureScroll {{ {keys} }}"), 1.0);
    // The same as two frames.
    let mut waves = TextureFile::paint(1, Encoding::Bgra8888, |_, _| leaning);
    let second = TextureFile::paint(1, Encoding::Bgra8888, |_, _| flat);
    waves.frames = 2;
    waves.image.extend(second.image);
    place.texture("waves", &waves);
    let keys = "animatedtexturevar $normalmap animatedtextureframenumvar $bumpframe";
    let proxy = format!("AnimatedTexture {{ {keys} animatedtextureframerate 2 }}");
    check(&proxy, 0.5);
}

/// A lamp shines on what makes water dark, and through clear water on the ground.
#[test]
fn a_beam_lights_water_and_the_ground_below_it() {
    let mut place = Place::plain();
    place.light_up(&["floor"]);
    let view = look(DOWN.0, DOWN.1);
    let beam = Beam {
        from: view,
        field: 40.0,
        reach: 1000.0,
        ends: 10.0,
        color: [1.0; 3],
        full: 1000.0,
        grazes: 1.0,
    };
    let color = [0.0; 3];
    let states = [State::Beam(Beam { color, ..beam }), State::Beam(beam)];
    let mut seen = |keys: &str, baseline: bool| {
        pool(&place, keys);
        place.options.baseline = baseline;
        let pictures = place.draw_states(&[(0.0, view)], &states);
        [0, 1].map(|n: usize| pictures[n].at(0.0, 0.0))
    };
    // As much light again as such water shows by itself.
    let twice = WATER.map(|value| (f32::from(value) * 2.0_f32.powf(1.0 / 2.2)).round() as u8);
    assert_colors(&seen("$fogstart 0 $fogend 60", false), &[WATER, twice]);
    for baseline in [false, true] {
        let [dark, lit] = seen("$fogstart 50 $fogend 100", baseline);
        assert!(lit[0] > dark[0] + 10, "{baseline}: {dark:?} {lit:?}");
    }
}
