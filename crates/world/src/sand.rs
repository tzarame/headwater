//! The sand out of which antlions come: not a place on the map but a kind of surface.
//! `docs/behaviour/way-coast.md`, 2.2.

use std::collections::HashSet;

use headwater_files::Game;
use headwater_formats::bsp::Map;

use crate::materials::read_patched;
use crate::objects::Wish;
use crate::solid::{Part, Solids};

/// The only surface with the letter `N`, for which the maps ask by its number.
const SAND: &str = "antlionsand";
pub const LETTER: i64 = 78;
/// What asks for it. No other map needs to look.
const ASKS: [&[u8]; 3] = [
    b"env_player_surface_trigger",
    b"npc_antlion",
    b"npc_antlion_template_maker",
];

/// A side of a brush is ground if it looks up at least this much.
const LOOKS_UP: f32 = 0.5;

/// Numbers of the texture data of a map that are sand.
pub(crate) fn find(game: &Game, map: &Map) -> HashSet<usize> {
    let asks = |class: &[u8]| ASKS.iter().any(|own| class.eq_ignore_ascii_case(own));
    if !map.entities.iter().any(|entity| asks(entity.class())) {
        return HashSet::new();
    }
    let data = map.texture_data.iter().enumerate();
    let sand = data.filter(|(_, data)| {
        let path = map.material(data);
        path.is_some_and(|path| {
            // What is wrong with it is told when it is loaded to be drawn.
            let vmt = read_patched(game, &path, &mut |_, _| {}).ok();
            let own = vmt.as_ref().and_then(|vmt| vmt.text("$surfaceprop"));
            own.is_some_and(|own| own.eq_ignore_ascii_case(SAND))
        })
    });
    sand.map(|(number, _)| number).collect()
}

/// Numbers of those of [`Solids::pieces`] on which one stands on sand.
pub(crate) fn pieces(map: &Map, solids: &Solids, sand: &HashSet<usize>) -> HashSet<usize> {
    if sand.is_empty() {
        return HashSet::new();
    }
    let is_sand =
        |info: Option<usize>| info.is_some_and(|info| sand.contains(&map.texture_infos[info].data));
    let parts = solids.parts.iter().enumerate();
    let pieces = parts.filter(|(_, part)| match part {
        Part::Ground(info) => is_sand(*info),
        Part::Brush(brush) => {
            let mut sides = map.brush_sides[map.brushes[*brush].sides.clone()].iter();
            sides.any(|side| {
                map.planes[side.plane].normal[2] > LOOKS_UP && is_sand(side.texture_info)
            })
        }
        Part::Model(_) => false,
    });
    pieces.map(|(number, _)| number).collect()
}

/// What a `prop_thumper` shows while it is on, round and round (`docs/behaviour/enemies.md`, 13.8).
pub const THUMPS: &str = "idle";

pub(crate) fn wishes(class: &[u8]) -> Option<Wish> {
    (class == b"prop_thumper").then(|| Wish::Movement(THUMPS.as_bytes().to_owned()))
}
