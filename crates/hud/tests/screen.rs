//! What lies over the picture, for the test game with its own font of boxes. Scenarios of
//! `openspec/changes/combat/specs/hud/spec.md`.

use std::rc::Rc;

use glam::DVec3;
use headwater_files::Game as Files;
use headwater_formats::bsp::{Entity, Map};
use headwater_game::{Blow, Game, PLAYER, Wants, harm};
use headwater_hud::Hud;
use headwater_movement::{Controls, PLACEHOLDERS, Player};
use headwater_test_game::arms::arm;
use headwater_test_game::font::font;
use headwater_test_game::{GAME, MAP, PLAYER_START, TempDir, map_of_boxes, temporary, write_file};
use headwater_world::credits::{Credits, Line};
use headwater_world::models::Models;
use headwater_world::overlay::Overlay;
use headwater_world::placement::exact;
use headwater_world::solid::{EntityShape, Solids};

const SIZES: [[u32; 2]; 5] = [
    [640, 480],
    [1280, 720],
    [1920, 1080],
    [2560, 1080],
    [3840, 2160],
];

struct Screen {
    dir: TempDir,
    game: Game,
    player: Player,
    hud: Hud,
}

/// Four corners that belong together.
#[derive(Clone, Copy, Debug)]
struct Area {
    min: [f32; 2],
    max: [f32; 2],
    color: [f32; 4],
}

impl Area {
    fn is_inside(&self, other: &Self) -> bool {
        (0..2).all(|n| other.min[n] <= self.min[n] + 0.5 && self.max[n] <= other.max[n] + 0.5)
    }

    /// By more than the soft edge of a letter.
    fn overlaps(&self, other: &Self) -> bool {
        (0..2).all(|n| self.min[n] < other.max[n] - 1.5 && other.min[n] < self.max[n] - 1.5)
    }

    fn is_red(&self) -> bool {
        self.color[0] > 0.0 && self.color[1] == 0.0
    }
}

fn areas(overlay: &Overlay) -> Vec<Area> {
    let quads = overlay.corners.as_chunks::<6>().0.iter();
    let area = |quad: &[headwater_world::overlay::Corner; 6]| {
        let places = quad.iter().map(|corner| corner.place);
        let pick = |pick: fn(f32, f32) -> f32| {
            places
                .clone()
                .reduce(|a, b| [pick(a[0], b[0]), pick(a[1], b[1])])
                .unwrap()
        };
        Area {
            min: pick(f32::min),
            max: pick(f32::max),
            color: quad[0].color,
        }
    };
    quads.map(area).collect()
}

fn screen_with(language: &str, change: impl FnOnce(&TempDir)) -> Screen {
    let dir = temporary();
    arm(dir.path());
    change(&dir);
    let mut files = Files::open(dir.path(), GAME).unwrap();
    let map = Rc::new(files.open_map(MAP.as_ref()).unwrap());
    let models = Models::load(&files, &map);
    let mut game = Game::new(map.clone(), Solids::new(&map, &models), false);
    game.arms = models.arsenal.clone();
    let mut player = Player::new(PLACEHOLDERS, DVec3::from(PLAYER_START.map(f64::from)));
    player.stop_flying(&game.world);
    Screen {
        hud: Hud::load(&files, language),
        dir,
        game,
        player,
    }
}

fn screen() -> Screen {
    let mut screen = screen_with("english", |_| {});
    assert_eq!(screen.hud.warnings, [""; 0]);
    let kit = &mut screen.game.kit;
    (kit.has_suit, kit.armor) = (true, 100.0);
    kit.weapons = [
        ("weapon_crowbar".to_owned(), 0),
        ("weapon_pistol".to_owned(), 18),
    ]
    .into();
    kit.ammo = [("pistol".to_owned(), 150)].into();
    kit.in_hands = Some("weapon_pistol".to_owned());
    screen
}

impl Screen {
    fn wait(&mut self, seconds: f64) -> &mut Self {
        self.play(seconds, Wants::default())
    }

    fn play(&mut self, seconds: f64, wants: Wants) -> &mut Self {
        for _ in 0..((seconds * 100.0).round() as usize).max(1) {
            self.game.wants = wants;
            self.game
                .tick(&mut self.player, &Controls::default(), false);
            self.hud.tick(&self.game, &self.player, 0.0);
        }
        self
    }

    fn areas(&mut self, size: [u32; 2]) -> Vec<Area> {
        let overlay = self.hud.draw(&self.game, size);
        let [width, height] = overlay.sheet.size;
        assert_eq!(overlay.sheet.cover.len(), (width * height) as usize);
        for corner in &overlay.corners {
            let [x, y] = corner.on_sheet;
            assert!(x >= 0.0 && x <= width as f32 && y >= 0.0 && y <= height as f32);
            assert!(corner.color.iter().all(|value| (0.0..=1.0).contains(value)));
        }
        areas(&overlay)
    }
}

/// Backgrounds of the three panels: health, suit, ammunition. Each is made of seven areas.
fn panels(areas: &[Area]) -> Vec<Area> {
    let covering = areas.iter().filter(|area| area.color[3] > 0.0);
    let covering: Vec<_> = covering.copied().collect();
    let whole = covering.chunks(7).map(|parts| {
        let pick = |n: usize, pick: fn(f32, f32) -> f32, part: fn(&Area) -> [f32; 2]| {
            parts.iter().map(|own| part(own)[n]).reduce(pick).unwrap()
        };
        Area {
            min: [0, 1].map(|n| pick(n, f32::min, |own| own.min)),
            max: [0, 1].map(|n| pick(n, f32::max, |own| own.max)),
            color: parts[0].color,
        }
    });
    whole.collect()
}

/// Letters and numbers in a panel.
fn inside(areas: &[Area], panel: &Area) -> Vec<Area> {
    let signs = areas.iter().filter(|area| area.color[3] == 0.0);
    let signs = signs.filter(|area| {
        let middle = [0, 1].map(|n| (area.min[n] + area.max[n]) / 2.0);
        (0..2).all(|n| panel.min[n] <= middle[n] && middle[n] <= panel.max[n])
    });
    signs.copied().collect()
}

/// The SMG1 has grenades besides its rounds. They have a panel of their own, which goes with it.
#[test]
fn what_a_weapon_can_shoot_besides_has_its_own_panel() {
    let mut screen = screen_with("english", |dir| {
        let read = |name: &str| std::fs::read_to_string(dir.path().join(GAME).join(name)).unwrap();
        let write = |name: &str, text: String| write_file(&dir.path().join(GAME).join(name), text);
        let list = read("scripts/weapon_manifest.txt");
        let list = list.replace('}', "\"file\" \"scripts/weapon_smg1.txt\" }");
        write("scripts/weapon_manifest.txt", list);
        let smg = read("scripts/weapon_pistol.txt").replace("\"Pistol\"", "\"SMG1\"");
        let smg = smg.replace(
            "\"secondary_ammo\" \"None\"",
            "\"secondary_ammo\" \"SMG1_Grenade\"",
        );
        write("scripts/weapon_smg1.txt", smg);
        let panel = r#"HudAmmoSecondary
            {
                "xpos" "r88" "ypos" "422" "wide" "74" "tall" "44"
                "text_xpos" "6" "text_ypos" "27" "digit_xpos" "43" "digit_ypos" "5"
            }
            HudAmmo
            "#;
        let layout = read("scripts/hudlayout.res").replacen("HudAmmo\n", panel, 1);
        write("scripts/hudlayout.res", layout);
        let events = read("scripts/hudanimations.txt")
            + r#"
            event WeaponUsesSecondaryAmmo
            {
                Animate HudAmmoSecondary Alpha "240" Linear 0.0 0.2
                Animate HudAmmo Position "r250 422" Linear 0.0 0.6
            }
            event WeaponDoesNotUseSecondaryAmmo
            {
                Animate HudAmmoSecondary Alpha "0" Linear 0.0 0.2
                Animate HudAmmo Position "r174 422" Linear 0.0 0.6
            }
            "#;
        write("scripts/hudanimations.txt", events);
    });
    assert_eq!(screen.hud.warnings, [""; 0]);
    let kit = &mut screen.game.kit;
    kit.has_suit = true;
    let own = ["weapon_pistol", "weapon_smg1"].map(|class| (class.to_owned(), 18));
    kit.weapons = own.into();
    kit.ammo = [("smg1".to_owned(), 45), ("smg1_grenade".to_owned(), 2)].into();
    kit.in_hands = Some("weapon_smg1".to_owned());
    screen.wait(3.0);
    let size = [1280, 720];
    let areas = screen.areas(size);
    let shown = panels(&areas);
    // Health, no charge, rounds and grenades.
    let lefts: Vec<_> = shown.iter().map(|panel| panel.min[0] / 1.5).collect();
    let wide = 1280.0 / 1.5;
    assert_eq!(shown.len(), 3, "{lefts:?}");
    assert!((lefts[1] - (wide - 250.0)).abs() < 1.0 && (lefts[2] - (wide - 88.0)).abs() < 1.0);
    // `ALT` and `2`.
    assert_eq!(inside(&areas, &shown[2]).len(), 3 + 1);
    let wants = Wants {
        slot: Some(1),
        ..Wants::default()
    };
    screen.play(0.0, wants);
    let wants = Wants {
        attack: true,
        ..Wants::default()
    };
    screen.play(0.0, wants).wait(4.0);
    assert_eq!(screen.game.weapon().unwrap().0.class, "weapon_pistol");
    assert_eq!(panels(&screen.areas(size)).len(), 2);
}

/// The panel of the poison comes with the bite and goes when all of it is healed.
#[test]
fn poison_has_a_panel_until_it_is_healed() {
    let mut screen = screen_with("english", |dir| {
        let change = |name: &str, change: &dyn Fn(String) -> String| {
            let path = dir.path().join(GAME).join(name);
            let text = std::fs::read_to_string(&path).unwrap();
            write_file(&path, change(text));
        };
        let panel = r#"HudPoisonDamageIndicator [!$DECK]
            {
                "xpos" "10" "ypos" "324" "wide" "156" "tall" "43"
                "text_xpos" "6" "text_ypos" "9" "text_ygap" "16"
            }
            HudAmmo
            "#;
        change("scripts/hudlayout.res", &|text| {
            text.replacen("HudAmmo\n", panel, 1)
        });
        let events = r#"
            event PoisonDamageTaken
            {
                Animate HudPoisonDamageIndicator Alpha 240 Linear 0.0 0.2
            }
            event PoisonDamageCured
            {
                Animate HudPoisonDamageIndicator Alpha 0 Linear 0.0 0.2
            }
            "#;
        change("scripts/hudanimations.txt", &|text| text + events);
    });
    assert_eq!(screen.hud.warnings, [""; 0]);
    screen.game.kit.has_suit = true;
    let size = [640, 480];
    let is_shown = |screen: &mut Screen| {
        let areas = screen.areas(size);
        let all = panels(&areas);
        let own = all.iter().find(|panel| (panel.min[1] - 324.0).abs() < 1.0);
        own.map(|panel| inside(&areas, panel).len())
    };
    screen.wait(1.0);
    assert_eq!(is_shown(&mut screen), None);
    (screen.game.kit.health, screen.game.kit.poisoned) = (1.0, 10.0);
    screen.wait(0.5);
    // Two lines: `POISON IN THE BLOOD` and `THE SUIT IS CURING IT`.
    assert_eq!(is_shown(&mut screen), Some(19 + 21));
    screen.wait(6.0);
    assert_eq!(screen.game.kit.health, 11.0);
    assert_eq!(is_shown(&mut screen), None);
}

/// `docs/behaviour/flashlight-zoom.md`: it takes the energy of the suit, so it stands below that.
#[test]
fn the_flashlight_stands_below_the_energy_that_it_takes() {
    let mut screen = screen();
    let size = [640, 480];
    let shown = |screen: &mut Screen| {
        let areas = screen.areas(size);
        let all = panels(&areas);
        let own = all
            .iter()
            .find(|panel| (360.0..395.0).contains(&panel.min[1]));
        own.map(|panel| {
            let height = panel.max[1] - panel.min[1];
            (height.round() as u32, inside(&areas, panel))
        })
    };
    screen.wait(1.0);
    assert!(shown(&mut screen).is_none());
    let light = Wants {
        light: true,
        ..Wants::default()
    };
    screen.play(0.0, light).wait(3.0);
    let (height, signs) = shown(&mut screen).unwrap();
    // `AUX POWER` and `FLASHLIGHT`, and ten pieces, one of which is dark. A space counts too.
    assert_eq!((height, signs.len()), (35, 9 + 10 + 10));
    let bright = signs.iter().filter(|sign| sign.color[0] > 0.5).count();
    assert_eq!(bright, 28);
    // Whoever runs reads that as well.
    let runs = Controls {
        walk: [1.0, 0.0],
        is_fast: true,
        ..Controls::default()
    };
    for _ in 0..30 {
        screen.game.tick(&mut screen.player, &runs, false);
        screen.hud.tick(&screen.game, &screen.player, 0.0);
    }
    let (height, signs) = shown(&mut screen).unwrap();
    assert_eq!((height, signs.len()), (47, 9 + 10 + 6 + 10));
    screen.play(0.0, light).wait(0.5);
    let (height, signs) = shown(&mut screen).unwrap();
    assert_eq!((height, signs.len()), (24, 9 + 10));
}

/// The same: a dark picture whose quarter is mirrored, two circles and dashes in place of the crosshair.
#[test]
fn glasses_leave_the_middle_of_the_screen_free() {
    let mut screen = screen();
    let zooms = Wants {
        zooms: true,
        ..Wants::default()
    };
    screen.wait(1.0);
    assert!(screen.game.in_hands(1.0).is_some());
    screen.play(1.0, zooms);
    assert!(screen.game.in_hands(1.0).is_none());
    for size in SIZES {
        let [width, height] = size.map(|side| side as f32);
        let overlay = screen.hud.draw(&screen.game, size);
        let dark = overlay
            .corners
            .iter()
            .filter(|corner| corner.color[3] > 0.6);
        let share = |place: [f32; 2]| (place[0] / width - 0.5).abs() * 2.0;
        assert!(dark.clone().all(|corner| share(corner.place) > 0.49));
        for (x, y) in [(0.0, 0.0), (width, 0.0), (0.0, height), (width, height)] {
            let is_there = |corner: &headwater_world::overlay::Corner| corner.place == [x, y];
            assert!(dark.clone().any(is_there), "{size:?} {x} {y}");
        }
        let lines = areas(&overlay).into_iter();
        let lines = lines.filter(|area| (area.color[0] - 100.0 / 255.0).abs() < 0.01);
        let lines: Vec<_> = lines.collect();
        // On the middle line: both circles on both sides, and dashes from 90 to the edge.
        let scale = height / 480.0;
        let on_line = lines.iter().filter(|area| {
            let middle = (area.min[1] + area.max[1]) / 2.0;
            (middle - height / 2.0).abs() < 1.0 && area.max[1] - area.min[1] < 5.0 * scale
        });
        let far = on_line.map(|area| {
            let middle = (area.min[0] + area.max[0]) / 2.0;
            ((middle - width / 2.0).abs() / scale).round() as u32
        });
        let far: Vec<_> = far.collect();
        for dash in [90, 106, 122] {
            assert_eq!(far.iter().filter(|own| own.abs_diff(dash) <= 1).count(), 2);
        }
        assert!(
            far.iter()
                .all(|own| *own > 88 && *own <= (width / 2.0 / scale) as u32)
        );
        // The crosshair is one sign in the middle.
        let is_middle = |area: &&Area| {
            (0..2).all(|n| area.min[n] < size[n] as f32 / 2.0 && area.max[n] > size[n] as f32 / 2.0)
        };
        assert_eq!(lines.iter().filter(is_middle).count(), 0);
    }
    screen.wait(1.0);
    let overlay = screen.hud.draw(&screen.game, SIZES[0]);
    assert!(overlay.corners.iter().all(|corner| corner.color[3] < 0.6));
}

/// Scenario "Маленький экран".
#[test]
fn panels_are_at_the_same_places_on_every_screen_and_hold_their_numbers() {
    let mut screen = screen();
    screen.wait(3.0);
    for size in SIZES {
        let scale = size[1] as f32 / 480.0;
        let wide = size[0] as f32 / scale;
        let areas = screen.areas(size);
        let panels = panels(&areas);
        let expected = [
            [10.0, 422.0, 124.0, 44.0],
            [152.0, 422.0, 118.0, 44.0],
            [wide - 174.0, 422.0, 152.0, 44.0],
        ];
        assert_eq!(panels.len(), 3, "{size:?}");
        for (panel, [x, y, width, height]) in panels.iter().zip(expected) {
            let whole = [[x, y], [x + width, y + height]].map(|p| p.map(|n| n * scale));
            for (seen, expected) in [(panel.min, whole[0]), (panel.max, whole[1])] {
                assert!(
                    (0..2).all(|n| (seen[n] - expected[n]).abs() <= 1.0),
                    "{size:?} {seen:?}"
                );
            }
            assert!(panel.max[0] <= size[0] as f32 && panel.max[1] <= size[1] as f32);
        }
        assert!(!panels[0].overlaps(&panels[1]) && !panels[1].overlaps(&panels[2]));
        // `LIFE`, `SUIT` and `AMMO`, then `100`, `100`, `18` and `150`.
        for (panel, count) in panels.iter().zip([4 + 3, 4 + 3, 4 + 2 + 3]) {
            let signs = inside(&areas, panel);
            assert_eq!(signs.len(), count, "{size:?}");
            // 700 of 1000 units of a font that is 30 high.
            let heights = signs.iter().map(|sign| sign.max[1] - sign.min[1]);
            let highest = heights.fold(0.0, f32::max);
            assert!((highest - 21.0 * scale).abs() <= 1.5, "{size:?} {highest}");
            for (number, sign) in signs.iter().enumerate() {
                assert!(sign.is_inside(panel), "{size:?} {sign:?} {panel:?}");
                // A digit is five pixels high at least.
                assert!(sign.max[1] - sign.min[1] >= 5.0);
                let others = signs[..number].iter();
                assert!(
                    !others.clone().any(|other| sign.overlaps(other)),
                    "{size:?} {signs:?}"
                );
            }
        }
    }
}

#[test]
fn without_a_suit_there_is_only_the_crosshair() {
    let mut screen = screen_with("english", |_| {});
    screen.wait(0.5);
    for size in SIZES {
        let areas = screen.areas(size);
        let [aim] = areas[..] else {
            panic!("{areas:?}");
        };
        for n in 0..2 {
            let middle = (aim.min[n] + aim.max[n]) / 2.0;
            assert!((middle - size[n] as f32 / 2.0).abs() <= 1.0);
        }
        // 400 of 1000 units of a sign that is 35 pixels high, or 70 on a large screen.
        let expected = if size[1] >= 1500 { 28.0 } else { 14.0 };
        assert!((aim.max[0] - aim.min[0] - expected).abs() <= 1.0, "{aim:?}");
    }
}

/// Scenario "Урон": the number changes at once, and one sees it.
#[test]
fn harm_changes_the_number_and_its_color_at_once() {
    const SIZE: [u32; 2] = [640, 480];
    let mut screen = screen();
    screen.wait(2.0);
    let number = |screen: &mut Screen| {
        let areas = screen.areas(SIZE);
        let panel = panels(&areas)[0];
        let signs = inside(&areas, &panel);
        // The digits come after the label, and the shine before them.
        *signs.last().unwrap()
    };
    let calm = number(&mut screen);
    let hurt = |screen: &mut Screen, amount: f64| {
        let blow = Blow {
            amount,
            kind: harm::FALL,
            from: None,
            at: None,
            by: PLAYER,
        };
        screen.game.hurt(PLAYER, blow);
        screen.wait(0.1);
    };
    hurt(&mut screen, 80.0);
    let bright = number(&mut screen);
    assert!(bright.color[0] > 2.0 * calm.color[0], "{calm:?} {bright:?}");
    // Two digits in place of three.
    assert!(bright.max[0] < calm.max[0]);
    screen.wait(2.0);
    let settled = number(&mut screen);
    assert_eq!(settled.color, calm.color);
    assert!(!settled.is_red(), "20 is not little");
    hurt(&mut screen, 1.0);
    assert!(number(&mut screen).is_red(), "19 is");
    screen.game.kit.health = 50.0;
    screen.wait(0.1);
    assert!(!number(&mut screen).is_red());
}

#[test]
fn a_blow_shows_its_side_and_death_the_whole_screen() {
    const SIZE: [u32; 2] = [1280, 720];
    let mut screen = screen();
    screen.wait(1.0);
    let red = |screen: &mut Screen| {
        let areas = screen.areas(SIZE).into_iter().filter(Area::is_red);
        areas
            .map(|area| [area.min[0], area.max[0]])
            .collect::<Vec<_>>()
    };
    let mut hit = |x: f64, y: f64| {
        let from = Some(screen.player.eyes() + DVec3::new(x, y, 0.0));
        let blow = Blow {
            amount: 1.0,
            kind: harm::CLAWS,
            from,
            at: None,
            by: PLAYER,
        };
        screen.game.hurt(PLAYER, blow);
        // Before the events of this step are gone.
        screen.hud.tick(&screen.game, &screen.player, 0.0);
        let seen = red(&mut screen);
        screen.wait(1.5);
        assert_eq!(red(&mut screen), [[0.0; 2]; 0]);
        seen
    };
    // Looking along x, y is to the left.
    let [left, right] = [[36.0, 99.0], [1181.0, 1244.0]];
    assert_eq!(hit(0.0, 100.0), [left]);
    assert_eq!(hit(0.0, -100.0), [right]);
    assert_eq!(hit(-100.0, 0.0), [left, right]);
    assert_eq!(hit(100.0, 10.0), [[0.0; 2]; 0]);
    screen.game.kit.health = 1.0;
    let blow = Blow {
        amount: 5.0,
        kind: harm::FALL,
        from: None,
        at: None,
        by: PLAYER,
    };
    screen.game.hurt(PLAYER, blow);
    screen.wait(0.5);
    let areas = screen.areas(SIZE);
    assert_eq!(areas.len(), 1, "nothing else is left: {areas:?}");
    assert_eq!((areas[0].min, areas[0].max), ([0.0; 2], [1280.0, 720.0]));
    assert!(areas[0].is_red());
}

/// `docs/behaviour/menu-saves.md`, 3.1: the game is lost, and the whole picture gets dark.
#[test]
fn a_lost_game_gets_dark() {
    const SIZE: [u32; 2] = [640, 480];
    let mut screen = screen();
    let text = r#"{ "classname" "worldspawn" }
        { "classname" "player_loadsaved" "targetname" "lost" "duration" "2" "loadtime" "3"
          "renderamt" "255" "rendercolor" "0 0 0" }
        { "classname" "logic_auto" "OnMapSpawn" "lost,Reload,,0,-1" }"#;
    let floor = vec![[[-999.0, -999.0, -16.0], [999.0, 999.0, 0.0]]];
    let map = Map::read(&map_of_boxes(&[floor], text).encode()).unwrap();
    let solids = Solids::new(&map, &Models::default());
    screen.game = Game::new(map.into(), solids, true);
    let mut dark = |seconds| {
        screen.wait(seconds);
        let areas = screen.areas(SIZE).into_iter();
        let whole = areas.filter(|area| area.max == [640.0, 480.0] && area.color[3] > 0.0);
        whole.map(|area| area.color[3]).next_back()
    };
    assert!((0.4..0.6).contains(&dark(1.0).unwrap()));
    assert_eq!(dark(1.5), Some(1.0));
}

/// `docs/behaviour/enemies.md`, 8: the flash of a scanner makes the screen white for 0.9 seconds.
#[test]
fn a_flash_blinds_for_a_moment() {
    const SIZE: [u32; 2] = [1280, 720];
    let mut screen = screen();
    let text = r#"{ "classname" "worldspawn" }
        { "classname" "npc_cscanner" "origin" "150 0 104" "ShouldInspect" "1" }"#;
    let floor = vec![[[-999.0, -999.0, -16.0], [999.0, 999.0, 0.0]]];
    let map = Map::read(&map_of_boxes(&[floor], text).encode()).unwrap();
    let solids = Solids::new(&map, &Models::default());
    screen.game = Game::new(map.into(), solids, true);
    screen.player = Player::new(PLACEHOLDERS, DVec3::Z);
    screen.player.stop_flying(&screen.game.world);
    let mut whites = Vec::new();
    for _ in 0..300 {
        screen.wait(0.01);
        let whole = screen.areas(SIZE).into_iter();
        let whole = whole.filter(|area| area.max == [1280.0, 720.0] && area.color[0] > 0.0);
        whites.extend(whole.map(|area| area.color));
    }
    assert!((85..=91).contains(&whites.len()), "{}", whites.len());
    let [r, g, b, cover] = whites[0];
    assert!(r > 0.9 && [g, b, cover] == [r; 3], "{:?}", whites[0]);
    assert!(whites.is_sorted_by(|a, b| a[3] > b[3]), "it fades");
}

#[test]
fn the_list_of_weapons_comes_with_a_key_and_fades_away() {
    const SIZE: [u32; 2] = [640, 480];
    let mut screen = screen();
    screen.wait(1.0);
    let list = |screen: &mut Screen| {
        let areas = screen.areas(SIZE).into_iter();
        areas
            .filter(|area| area.max[1] < 200.0 && area.color[3] > 0.0)
            .count()
    };
    assert_eq!(list(&mut screen), 0);
    let wants = Wants {
        slot: Some(0),
        ..Wants::default()
    };
    screen.play(0.01, wants).wait(0.3);
    // Six columns of seven areas each.
    assert_eq!(list(&mut screen), 6 * 7);
    screen.wait(5.0);
    assert_eq!(list(&mut screen), 0);
}

/// The files of the game have names with two lines, in every language: `ПП\\n(ПИСТОЛЕТ-ПУЛЕМЁТ)`.
#[test]
fn a_name_of_two_lines_stays_in_the_box_of_its_weapon() {
    let mut screen = screen_with("english", |dir| {
        let file = dir.path().join(GAME).join("resource/valve_english.txt");
        let text = std::fs::read_to_string(&file).unwrap();
        let long = text.replace("\"LAMP\"", "\"LAMP\\nLIFELIFELIFELIFELIFELIFE\"");
        assert_ne!(long, text);
        write_file(&file, long);
    });
    screen.game.kit.has_suit = true;
    screen.game.kit.weapons = [("weapon_pistol".to_owned(), 18)].into();
    screen.wait(1.0);
    let wants = Wants {
        slot: Some(1),
        ..Wants::default()
    };
    screen.play(0.01, wants).wait(0.3);
    for size in SIZES {
        let areas = screen.areas(size);
        let scale = size[1] as f32 / 480.0;
        let panels = panels(&areas);
        let tall = |panel: &&Area| panel.max[1] - panel.min[1] > 80.0 * scale;
        let own = panels.iter().find(tall).expect("one is chosen");
        let below = own.min[1] + 60.0 * scale;
        let letters: Vec<_> = (inside(&areas, own).into_iter())
            .filter(|sign| sign.min[1] > below)
            .collect();
        assert_eq!(letters.len(), 4 + 24, "{size:?}");
        assert!(
            letters.iter().all(|letter| letter.is_inside(own)),
            "{size:?}"
        );
        let (first, second) = letters.split_at(4);
        let end = first.iter().map(|sign| sign.max[1]).fold(0.0, f32::max);
        assert!(second.iter().all(|sign| sign.min[1] >= end), "{size:?}");
        // Besides them there are the number of the slot and both looks of the sign.
        let rows = areas.iter().filter(|area| area.color[3] == 0.0);
        assert_eq!(
            rows.filter(|sign| sign.is_inside(own)).count(),
            letters.len() + 3
        );
    }
}

#[test]
fn labels_are_those_of_the_language_and_leave_room_for_the_number() {
    let count = |language: &str| {
        let mut screen = screen_with(language, |_| {});
        screen.game.kit.has_suit = true;
        screen.wait(1.0);
        let areas = screen.areas([640, 480]);
        let panel = panels(&areas)[0];
        let signs = inside(&areas, &panel);
        let (label, number) = signs.split_at(signs.len() - 3);
        let end = label.iter().map(|sign| sign.max[0]).fold(0.0, f32::max);
        assert!(end <= number[0].min[0], "{language}: {end} {number:?}");
        label.len()
    };
    assert_eq!(count("english"), "LIFE".len());
    assert_eq!(count("russian"), "ЗДОРОВЬЕ".chars().count());
    assert_eq!(count("klingon"), "LIFE".len());
}

/// `docs/behaviour/menu-saves.md`, 1.3: "по середине, на 0,58 высоты; буквы появляются по 0,01 с,
/// держатся 3,5, гаснут 1,5"
#[test]
fn a_chapter_shows_its_title_for_some_seconds() {
    let mut screen = screen_with("english", |_| {});
    let titles = screen.dir.path().join(GAME).join("scripts/titles.txt");
    write_file(
        &titles,
        "$holdtime 3.5\n\nCELLAR_TITLE\n{\nIN THE CELLAR\n}\n",
    );
    let long = "\nLONG_TITLE\n{\nTHE WAY FROM THE CELLAR INTO THE ATTIC AND BACK\n}\n";
    write_file(&titles, std::fs::read_to_string(&titles).unwrap() + long);
    let files = Files::open(screen.dir.path(), GAME).unwrap();
    for size in SIZES {
        // Without a suit there is only the crosshair besides. A space is a letter without a size.
        let before = screen.wait(0.1).areas(size).len();
        let letters = |screen: &mut Screen| {
            let mut areas = screen.areas(size).split_off(before);
            areas.retain(|area| area.max[0] > area.min[0]);
            areas
        };
        screen.hud.show_title(&files, "cellar_title");
        let some = letters(screen.wait(0.05)).len();
        assert!((3..=6).contains(&some), "{some}");
        let all = letters(screen.wait(1.0));
        assert_eq!(all.len(), "INTHECELLAR".len());
        let [width, height] = size.map(|side| side as f32);
        let ends = [all[0].min[0], width - all[10].max[0]];
        assert!((ends[0] - ends[1]).abs() < height * 0.02, "{ends:?}");
        for letter in &all {
            let share = letter.min[1] / height;
            assert!((0.58..0.66).contains(&share), "{share}");
            assert!(!letter.is_red(), "{letter:?}");
        }
        assert_eq!(letters(screen.wait(2.4)).len(), all.len());
        assert!(letters(screen.wait(1.0))[0].color[0] < all[0].color[0]);
        assert!(letters(screen.wait(1.0)).is_empty());

        screen.hud.show_title(&files, "long_title");
        let is_inside = |letter: &Area| letter.min[0] > 0.0 && letter.max[0] < width;
        assert!(letters(screen.wait(1.0)).iter().all(is_inside));
        screen.hud.show_title(&files, "no_title");
        assert!(letters(&mut screen).is_empty());
    }
}

/// `docs/behaviour/hud.md`, 5.1.
#[test]
fn a_hint_shows_keys_beside_their_words_for_some_seconds() {
    const PANEL: &str = r#"
	HudHintKeyDisplay
	{
		"xpos" "r131" [$WIN32] "xpos" "r310" [$X360] "ypos" "r326" "wide" "105" "tall" "190"
		"text_xpos" "7" "text_ypos" "6" "text_xgap" "7" "text_ygap" "6" "TextColor" "230 140 50 200"
	}
}"#;
    const EVENT: &str = "
event KeyHintMessageShow
{
	StopPanelAnimations HudHintKeyDisplay 0.0
	Animate HudHintKeyDisplay Alpha 240 Linear 0.0 0.4
	Animate HudHintKeyDisplay Alpha 0 Linear 9.0 0.8
}
";
    const WORDS: &str = r#"lang { Tokens {
        "Hint_One" "%+use% take it"
        "Hint_Long" "%+use% take it with both hands and put it down where nobody will ever look for it again"
        "Hint_Two" "ahead %+forward%back %+back%" [$WIN32]
        "Hint_Two" "%xmove% walk" [$X360]
    } }"#;
    let mut screen = screen_with("english", |dir| {
        let game = dir.path().join(GAME);
        let add = |name: &str, change: &dyn Fn(String) -> String| {
            let text = std::fs::read_to_string(game.join(name)).unwrap();
            write_file(&game.join(name), change(text));
        };
        let layout = |text: String| text.trim_end().trim_end_matches('}').to_owned() + PANEL;
        add("scripts/hudlayout.res", &layout);
        add("scripts/hudanimations.txt", &|text| text + EVENT);
        write_file(&game.join("resource/valve_english.txt"), WORDS);
    });
    let files = Files::open(screen.dir.path(), GAME).unwrap();
    let key = |command: &str| {
        let keys = [
            ("+use", "E"),
            ("+forward", "W"),
            ("+back", "S"),
            ("xmove", "Stick"),
        ];
        let own = keys.iter().find(|(own, _)| *own == command);
        own.map(|(_, key)| (*key).to_owned())
    };
    for size in SIZES {
        let [width, height] = size.map(|side| side as f32);
        let unit = height / 480.0;
        screen.hud.reset();
        // Without a suit nothing else has a panel.
        assert!(panels(&screen.wait(0.1).areas(size)).is_empty());
        let mut show = |name: &str, by_pad: bool, seconds: f64| {
            screen.hud.show_hint(&files, name, by_pad, key);
            let areas = screen.wait(seconds).areas(size);
            let [panel] = panels(&areas)[..] else {
                panic!("one panel: {areas:?}");
            };
            let letters: Vec<_> = inside(&areas, &panel)
                .into_iter()
                .filter(|area| area.max[0] > area.min[0])
                .collect();
            assert!(
                (panel.max[0] - (width - 26.0 * unit)).abs() < 2.0,
                "{panel:?}"
            );
            assert!(
                (panel.min[1] - (height - 326.0 * unit)).abs() < 2.0,
                "{panel:?}"
            );
            assert!(letters.iter().all(|letter| letter.is_inside(&panel)));
            for (n, letter) in letters.iter().enumerate() {
                // An "f" reaches over the next letter by less than a unit.
                let reach = unit.max(1.5);
                let near = letters[..n].iter().find(|other| {
                    let meets = |n: usize| {
                        letter.min[n] < other.max[n] - reach && other.min[n] < letter.max[n] - reach
                    };
                    meets(0) && meets(1)
                });
                assert!(near.is_none(), "{name} {size:?}: {near:?} and {letter:?}");
            }
            (panel, letters)
        };
        let (short, letters) = show("hint_one", false, 1.0);
        assert_eq!(letters.len(), "Etakeit".len());
        // The key is first, in another color than its words.
        assert!(
            letters[1..]
                .iter()
                .all(|own| own.min[0] > letters[0].max[0])
        );
        assert_ne!(letters[0].color, letters[1].color);
        let (long, letters) = show("hint_long", false, 1.0);
        assert!(long.min[0] < short.min[0] && long.max[1] > short.max[1]);
        assert!(long.max[0] - long.min[0] <= 250.0 * unit, "{long:?}");
        assert_eq!(letters.len(), 65);
        let (two, letters) = show("hint_two", false, 1.0);
        assert!(two.max[1] > short.max[1]);
        assert_eq!(letters.len(), "WaheadSback".len());
        assert!(letters[6].min[1] > letters[0].max[1]);
        // Whoever has a gamepad reads something else.
        let (_, letters) = show("hint_two", true, 1.0);
        assert_eq!(letters.len(), "Stickwalk".len());
        // It stays for nine seconds, and the same one again for nine more.
        show("hint_one", false, 8.9);
        show("hint_one", false, 8.9);
        assert!(panels(&screen.wait(1.2).areas(size)).is_empty());
        // What nobody knows is not shown.
        screen.hud.show_hint(&files, "no_hint", false, key);
        assert!(panels(&screen.wait(0.1).areas(size)).is_empty());
    }
}

/// The box behind the words, and all that lies in it.
fn said(screen: &mut Screen, words: &str, size: [u32; 2]) -> (Area, usize) {
    screen.hud.said = words.to_owned();
    let areas = screen.areas(size);
    let is_black = |area: &&Area| area.color == [0.0, 0.0, 0.0, 1.0];
    let boxes: Vec<_> = areas.iter().filter(is_black).collect();
    let min = [0, 1].map(|n| boxes.iter().map(|a| a.min[n]).fold(f32::INFINITY, f32::min));
    let max = [0, 1].map(|n| boxes.iter().map(|a| a.max[n]).fold(0.0, f32::max));
    let whole = Area {
        min,
        max,
        color: [0.0; 4],
    };
    let is_letter = |area: &&Area| area.color == [1.0, 1.0, 1.0, 0.0] && area.min != area.max;
    let letters = areas.iter().filter(is_letter);
    let is_inside = |area: &&Area| {
        [0, 1]
            .iter()
            .all(|&n| area.min[n] >= min[n] && area.max[n] <= max[n])
    };
    let inside = letters.clone().filter(is_inside).count();
    assert_eq!(letters.count(), inside, "{words}");
    (whole, inside)
}

/// Scenario "Субтитры включены" of `openspec/changes/acting/specs/speech/spec.md`, the picture of it.
#[test]
fn words_stand_above_the_panels_and_every_letter_is_there() {
    let mut screen = screen();
    for only_says in [false, true] {
        screen.hud.only_says = only_says;
        for words in ["[ХИХИКАНЬЕ] Hello!", "ЄІЇҐєіїґ", "ŹŻŤȚÆŒ¿«»—…"]
        {
            let count = words.chars().filter(|letter| *letter != ' ').count();
            assert_eq!(said(&mut screen, words, [1280, 720]).1, count, "{words}");
        }
        for size in [[640, 480], [1280, 720], [1920, 1080], [3840, 2160]] {
            let scale = size[1] as f32 / 480.0;
            let long = "Проснитесь и пойте, мистер Фримен. ".repeat(30);
            let (whole, _) = said(&mut screen, &long, size);
            assert!(whole.min[1] > 270.0 * scale && whole.max[1] <= 400.0 * scale + 1.0);
            assert!(whole.min[0] > 0.0 && whole.max[0] < size[0] as f32);
        }
        screen.hud.said.clear();
    }
    assert!(screen.areas([1280, 720]).is_empty());
}

/// "пропажа любого из файлов: движок жив, прицел рисуется простыми точками"
#[test]
fn a_game_without_any_of_the_files_still_shows_a_crosshair() {
    for file in [
        "scripts/hudlayout.res",
        "resource/clientscheme.res",
        "scripts/hudanimations.txt",
        "resource/hl2crosshairs.ttf",
        "resource/halflife2.ttf",
    ] {
        let remove =
            |dir: &TempDir| std::fs::remove_file(dir.path().join(GAME).join(file)).unwrap();
        let mut screen = screen_with("english", remove);
        assert_eq!(screen.hud.warnings.len(), 1, "{:?}", screen.hud.warnings);
        screen.game.kit.has_suit = true;
        screen.wait(0.5);
        let middle = |areas: &[Area]| {
            let is_middle = |area: &&Area| {
                (0..2).all(|n| (area.min[n] + area.max[n] - [640.0, 480.0][n]).abs() < 60.0)
            };
            areas.iter().filter(is_middle).count()
        };
        let count = middle(&screen.areas([640, 480]));
        if file.ends_with("halflife2.ttf") {
            assert_eq!(count, 5, "five dots");
        } else {
            assert!(count >= 1, "{file}");
        }
    }
}

#[test]
fn damaged_files_are_no_reason_to_stop() {
    let good = font(&headwater_test_game::arms::signs());
    let mut seed = 77_u32;
    let mut random = |count: usize| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (seed >> 8) as usize % count
    };
    let mut screen = screen();
    let game = screen.dir.path().join(GAME);
    for round in 0..60 {
        let mut data = good.clone();
        for _ in 0..1 + random(6) {
            let place = random(data.len());
            data[place] = random(256) as u8;
        }
        if round % 5 == 0 {
            data.truncate(random(good.len()));
        }
        write_file(&game.join("resource/halflife2.ttf"), data);
        for name in ["scripts/hudanimations.txt", "scripts/hudlayout.res"] {
            let mut text = std::fs::read(game.join(name)).unwrap();
            let place = random(text.len());
            text[place] = b"\"{} 9n["[random(7)];
            write_file(&game.join(name), text);
        }
        let files = Files::open(screen.dir.path(), GAME).unwrap();
        screen.hud = Hud::load(&files, "english");
        screen.game.kit.health = 100.0 - random(99) as f64;
        screen.wait(0.05);
        screen.hud.draw(&screen.game, [640, 480]);
    }
}

/// `docs/behaviour/opening.md`, 3.2, and `docs/behaviour/way-citadel.md`, 4.
#[test]
fn those_who_made_the_game_are_named() {
    const SIZE: [u32; 2] = [640, 480];
    let mut screen = screen();
    let text = r#"{ "classname" "worldspawn" }
        { "classname" "env_credits" "targetname" "credits" }"#;
    let floor = vec![[[-999.0, -999.0, -16.0], [999.0, 999.0, 0.0]]];
    let map = Map::read(&map_of_boxes(&[floor], text).encode()).unwrap();
    let solids = Solids::new(&map, &Models::default());
    screen.game = Game::new(map.into(), solids, true);
    let line = |text: &str| Line {
        text: text.to_owned(),
        font: "none".to_owned(),
    };
    screen.game.timing.credits = Some(Credits {
        logo: "AB".to_owned(),
        // Three of them belong together.
        names: "ABCD".chars().map(|own| line(&own.to_string())).collect(),
        end: vec![line("AB"), line(" "), line("C")],
        color: [255.0, 255.0, 255.0, 128.0],
        logo_times: [2.0, 1.0, 1.0],
        name_times: [1.0, 1.0, 1.0, 1.0],
        next_name: 1.0,
        place: [96.0, 360.0],
        scroll: 10.0,
        separation: 10.0,
    });
    let before = screen.wait(0.1).areas(SIZE).len();
    let shown = |screen: &mut Screen, seconds: f64| {
        let mut areas = screen.wait(seconds).areas(SIZE).split_off(before);
        areas.retain(|area| area.max[0] > area.min[0] && area.color[3].max(area.color[0]) > 0.0);
        areas
    };
    let middle = |areas: &[Area]| {
        let left = areas
            .iter()
            .map(|area| area.min[0])
            .fold(f32::MAX, f32::min);
        let right = areas.iter().map(|area| area.max[0]).fold(0.0, f32::max);
        (left + right) / 2.0
    };

    screen.game.signal("credits", "ShowLogo");
    let faint = shown(&mut screen, 0.5);
    let whole = shown(&mut screen, 2.0);
    assert_eq!((faint.len(), whole.len()), (2, 2));
    assert!(faint[0].color[0] < whole[0].color[0]);
    assert!((middle(&whole) - 320.0).abs() < 8.0);
    assert!(whole[0].min[1] > 200.0 && whole[0].max[1] < 280.0);
    assert!(shown(&mut screen, 2.0).is_empty());

    screen.game.signal("credits", "RollCredits");
    // One after the other, and all are gone after five seconds.
    assert_eq!(shown(&mut screen, 0.5).len(), 1);
    assert_eq!(shown(&mut screen, 1.0).len(), 2);
    let all = shown(&mut screen, 2.0);
    assert_eq!(all.len(), 3);
    assert!(all.is_sorted_by(|a, b| a.min[1] < b.min[1]));
    assert!((90.0..110.0).contains(&all[0].min[0]) && all[0].min[1] >= 355.0);
    assert!(shown(&mut screen, 2.0).is_empty());
    assert_eq!(shown(&mut screen, 2.0).len(), 1);
    assert!(shown(&mut screen, 5.0).is_empty());

    screen.game.signal("credits", "RollOutroCredits");
    let low = shown(&mut screen, 1.0);
    let higher = shown(&mut screen, 1.0);
    assert!(higher[0].min[1] < low[0].min[1] - 30.0);
    assert!((middle(&higher[..2]) - 320.0).abs() < 8.0);
    assert!(shown(&mut screen, 8.2).is_empty());
}

/// `docs/behaviour/enemies.md`, 21.1.1: whoever joins gets a figure, that of a medic has a cross, and a word tells
/// whether they come along. Everybody fades at his own place.
#[test]
fn the_squad_has_a_panel_with_a_figure_for_everybody() {
    let mut screen = screen_with("english", |dir| {
        let change = |name: &str, change: &dyn Fn(String) -> String| {
            let path = dir.path().join(GAME).join(name);
            let text = std::fs::read_to_string(&path).unwrap();
            write_file(&path, change(text));
        };
        let panel = r#"HudSquadStatus [!$DECK]
            {
                "xpos" "r133" "ypos" "366" "wide" "118" "tall" "51" "text_xpos" "6" "text_ypos" "38"
                "SquadIconColor" "240 160 40 150" "IconInsetX" "7" "IconInsetY" "2" "IconGap" "27"
            }
            HudAmmo
            "#;
        change("scripts/hudlayout.res", &|text| {
            text.replacen("HudAmmo\n", panel, 1)
        });
        let events = r#"
            event SquadMemberAdded
            {
                StopEvent SquadMemberDied 0.0
                StopEvent SquadMemberLeft 0.0
                Animate HudSquadStatus LastMemberColor "240 160 40 230" Linear 0.0 0.2
                Animate HudSquadStatus LastMemberColor "240 160 40 150" Linear 0.2 0.1
            }
            event SquadMemberLeft
            {
                StopEvent SquadMemberDied 0.0
                StopEvent SquadMemberAdded 0.0
                Animate HudSquadStatus LastMemberColor "240 160 40 0" Linear 0.0 0.4
            }
            event SquadMemberDied
            {
                StopEvent SquadMemberAdded 0.0
                StopEvent SquadMemberLeft 0.0
                Animate HudSquadStatus LastMemberColor "230 0 0 240" Linear 0.0 0.15
                Animate HudSquadStatus LastMemberColor "230 0 0 0" Linear 1.5 1.0
            }
            event SquadMembersFollowing
            {
                StopEvent SquadMembersStationed 0.0
                Animate HudSquadStatus SquadTextColor "240 160 40 220" Linear 0.0 0.1
                Animate HudSquadStatus SquadTextColor "240 160 40 150" Linear 0.1 0.2
            }
            "#;
        change("scripts/hudanimations.txt", &|text| text + events);
    });
    assert_eq!(screen.hud.warnings, [""; 0]);
    let mut files = Files::open(screen.dir.path(), GAME).unwrap();
    let mut map = files.open_map(MAP.as_ref()).unwrap();
    let before = map.entities.len();
    for (place, name, flags) in [
        ("256 380 16", "medic", "131072"),
        ("300 336 16", "one", "0"),
    ] {
        let pairs = [
            ("classname", "npc_citizen"),
            ("additionalequipment", "weapon_smg1"),
            ("origin", place),
            ("targetname", name),
            ("spawnflags", flags),
        ];
        let pairs = pairs.map(|(key, value)| (key.into(), value.into()));
        map.entities.push(Entity {
            pairs: pairs.into(),
            model: None,
        });
    }
    let people = before..map.entities.len();
    let ends = [
        ("classname", "logic_relay"),
        ("targetname", "end"),
        ("OnTrigger", "medic,SetHealth,0,0,-1"),
    ];
    let leaves = [
        ("classname", "logic_relay"),
        ("targetname", "leaves"),
        ("OnTrigger", "one,RemoveFromPlayerSquad,,0,-1"),
    ];
    map.entities.extend([ends, leaves].map(|own| Entity {
        pairs: own.map(|(key, value)| (key.into(), value.into())).into(),
        model: None,
    }));
    let mut solids = Solids::new(&map, &Models::load(&files, &map));
    let corners = (0..8).map(|n| {
        let pick = |axis: usize, ends: [f64; 2]| ends[n >> axis & 1];
        DVec3::new(
            pick(0, [-8.0, 8.0]),
            pick(1, [-8.0, 8.0]),
            pick(2, [0.0, 70.0]),
        )
    });
    let corners: Vec<_> = corners.collect();
    solids.entities.extend(people.map(|entity| EntityShape {
        entity,
        pieces: vec![corners.clone()],
        place: exact(&map.entities[entity]),
        is_solid: true,
        stands: true,
    }));
    screen.game = Game::new(Rc::new(map), solids, false);
    screen.game.kit.has_suit = true;
    let size = [640, 480];
    // The figures on the panel from left to right: where each stands, how many bars it has, which are four and two more
    // for the cross, and its color. Then the color of the words.
    type Row = (Vec<(f32, usize, [f32; 4])>, [f32; 4]);
    let shown = |screen: &mut Screen| -> Option<Row> {
        let areas = screen.areas(size);
        let all = panels(&areas);
        let mut panels = all.iter();
        let panel = panels.find(|panel| (panel.min[1] - 366.0).abs() < 1.0)?;
        let signs = inside(&areas, panel).into_iter();
        // `SQUAD FOLLOWING`.
        let (mut bars, words): (Vec<_>, Vec<_>) = signs.partition(|sign| sign.min[1] < 397.0);
        assert_eq!(words.len(), 15);
        bars.sort_by(|a, b| a.min[0].total_cmp(&b.min[0]));
        let mut figures: Vec<(f32, usize, [f32; 4])> = Vec::new();
        for bar in bars {
            // Its body reaches 5 units into its cell.
            let left = bar.min[0] - panel.min[0] - 7.0 - 5.0;
            match figures.last_mut() {
                Some((at, count, _)) if left - *at < 15.0 => *count += 1,
                _ => figures.push((left, 1, bar.color)),
            }
        }
        Some((figures, words[0].color))
    };
    let places = |own: &Option<Row>| -> Vec<(f32, usize)> {
        let figures = own.iter().flat_map(|(figures, _)| figures);
        figures.map(|(left, bars, _)| (*left, *bars)).collect()
    };
    assert_eq!(shown(&mut screen), None);
    // They are there from the start, so nothing flashes.
    screen.wait(0.05);
    let calm = shown(&mut screen);
    assert_eq!(places(&calm), [(0.0, 6), (27.0, 4)]);
    let (figures, words) = calm.clone().unwrap();
    assert!(figures.iter().all(|own| own.2 == words), "{figures:?}");
    screen.wait(0.5);
    assert_eq!(shown(&mut screen), calm);
    // The first one is dead: he turns red where he stands and fades, and only then the other one moves.
    screen.game.signal("end", "Trigger");
    for _ in 0..3 {
        screen.wait(0.6);
        let now = shown(&mut screen);
        assert_eq!(places(&now), [(0.0, 6), (27.0, 4)]);
        let (figures, own) = now.unwrap();
        assert!(figures[0].2[0] > 0.0 && figures[0].2[1] == 0.0);
        assert_eq!((figures[1].2, own), (words, words));
    }
    screen.wait(0.79);
    let now = shown(&mut screen);
    let [(left, 4)] = places(&now)[..] else {
        panic!("{now:?}");
    };
    assert!(left > 0.0 && left < 27.0, "it is on the way: {left}");
    screen.wait(0.3);
    assert_eq!(places(&shown(&mut screen)), [(0.0, 4)]);
    // The last one leaves: he fades without red, and the words with him.
    screen.game.signal("leaves", "Trigger");
    screen.wait(0.2);
    let (figures, own) = shown(&mut screen).unwrap();
    let color = figures[0].2;
    assert!(color[1] > 0.0 && color[0] < words[0], "{color:?}");
    assert!((color[0] - own[0]).abs() < 0.02, "{color:?} {own:?}");
    screen.wait(0.4);
    assert_eq!(shown(&mut screen), None);
}
