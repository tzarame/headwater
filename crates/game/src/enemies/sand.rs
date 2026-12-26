//! Where antlions come from and where they do not go: whoever tells the map that the player stands on sand,
//! `npc_antlion_template_maker`, thumpers, and places that repel them. `docs/behaviour/enemies.md`, 13.2 and
//! 13.8, `docs/behaviour/way-coast.md`, 2.2.

use glam::{DAffine3, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::{Body, Player, TICK};
use headwater_world::keep;
use headwater_world::sand::{LETTER, THUMPS};
use headwater_world::timing::Pace;

use super::antlion::{Circle, looking};
use super::makers::Spawner;
use super::{box_of_body, do_touch};
use crate::Game;
use crate::object::{Id, Keys, Kind, PLAYER, number};
use crate::shakes::Shake;
use crate::signals::steps;
use crate::sounds::Event;

pub const THUMPER: &str = "prop_thumper";
pub const MAKER: &str = "npc_antlion_template_maker";

const AMBIENT: &str = "coast.thumper_ambient";
const STARTS: &str = "coast.thumper_startup";
const STOPS: &str = "coast.thumper_shutdown";
/// A small one and a large one.
const HITS: [&str; 2] = ["coast.thumper_hit", "coast.thumper_large_hit"];
const DUST: &str = "coast.thumper_dust";
const LETS_GO: &str = "coast.thumper_top";
pub const SOUNDS: [&str; 7] = [AMBIENT, STARTS, STOPS, HITS[0], HITS[1], DUST, LETS_GO];
const THUMP_EVENT: &str = "ae_thumper_thump";
/// How long a round takes and when the hammer hits, if the file does not tell it.
const ROUND: f64 = 2.83;
const HITS_AT: f64 = 2.77;
/// So long it takes until the hammer goes at full speed, and until it stands. As long as these sounds.
const SETS_OUT: f64 = 2.81;
const COMES_TO_REST: f64 = 3.44;
/// What the map switches off so soon has never run.
const AT_THE_START: f64 = 0.1;
/// `dustscale` of the large ones. The others have a text there.
const LARGE: f64 = 256.0;
/// How far one is felt if the map does not say it.
const USUAL_REACH: f64 = 1000.0;

/// Bits of `spawnflags` of a maker: on sand near its target, and at any of its points.
const ON_SAND: u32 = 2048;
const ANY_POINT: u32 = 1024;
/// `hinttype` of the points where antlions come out.
const HOLE: i64 = 400;
/// How many places on the sand are tried, and how near they may be to the target.
const TRIES: usize = 12;
const LEAST: f64 = 128.0;
const USUAL_RADIUS: f64 = 512.0;
/// The steepest sand, as the height of its normal: 30 degrees.
const STEEPEST: f64 = 0.866;
/// The ground is looked for from so far above a place to so far below it.
const ABOVE: f64 = 256.0;
const BELOW: f64 = 1024.0;
/// How far below the feet the sand counts on which somebody stands.
const UNDER_FEET: f64 = 8.0;
/// What has to be free around a point of the map, how far away the player has to be, for it comes out 90 ahead, and the
/// weight of an antlion: it throws aside what is lighter.
const ROOM: Body = Body {
    width: 80.0,
    height: 64.0,
};
const LEAST_TO_PLAYER: f64 = 128.0;
const HEAVIEST_LIFTED_OFF: f64 = 115.0;
const POINT: Body = Body {
    width: 4.0,
    height: 4.0,
};

pub struct Thumper {
    is_on: bool,
    reach: f64,
    is_large: bool,
    /// Where its hammer is, in seconds of the round, and how fast it goes, from 0 to 1.
    second: f64,
    speed: f64,
    hums: bool,
}
keep!(struct Thumper { is_on, reach, is_large, second, speed, hums });

pub enum Sand {
    Thumper(Thumper),
    /// `point_antlion_repellant`: nobody comes out nearer than this.
    Repellant(f64),
    /// `env_player_surface_trigger`, and whether the player stood on sand the last time.
    Trigger {
        is_on: bool,
        was_there: bool,
    },
    /// `point_bugbait`: it tells the map when bait is there. What the bits mean stands in `bait`.
    Lure {
        is_on: bool,
        radius: f64,
        flags: u32,
    },
}
keep!(enum Sand {
    Thumper(thumper),
    Repellant(radius),
    Trigger { is_on, was_there },
    Lure { is_on, radius, flags },
});

impl Sand {
    pub fn of(class: &str, entity: &Entity) -> Option<Self> {
        Some(match class {
            THUMPER => Self::Thumper(Thumper {
                is_on: true,
                reach: entity.number("EffectRadius").unwrap_or(USUAL_REACH),
                is_large: entity.number("dustscale").is_some_and(|own| own >= LARGE),
                second: 0.0,
                speed: 1.0,
                hums: false,
            }),
            "point_antlion_repellant" => {
                Self::Repellant(entity.number("repelradius").unwrap_or_default())
            }
            "point_bugbait" => Self::Lure {
                is_on: entity.is_on("Enabled"),
                radius: entity.number("radius").unwrap_or_default(),
                flags: entity.flags(),
            },
            // No map asks for another letter.
            "env_player_surface_trigger" if entity.whole("gamematerial") == LETTER => {
                Self::Trigger {
                    is_on: true,
                    was_there: false,
                }
            }
            _ => return None,
        })
    }
}

/// What makers of antlions have besides what all have.
pub struct Nest {
    is_on_sand: bool,
    takes_any: bool,
    /// Near whom they come out, at the points of which group, and how far away.
    target: String,
    group: String,
    radius: f64,
    /// Where they shall fight.
    fights_at: String,
    /// They go with the player.
    follows: bool,
    /// How many can wait below at most. Then `MaxNPCCount` does not count. How many come every so many steps.
    pool: Option<i64>,
    gains: i64,
    every: u64,
    next: u64,
}
keep!(struct Nest {
    is_on_sand, takes_any, target, group, radius, fights_at, follows, pool, gains, every, next,
});

impl Nest {
    /// The same, and with how many it begins if it has a pool.
    pub fn new(entity: &Entity) -> (Self, Option<i64>) {
        let flags = entity.flags();
        let count = |key: &str| entity.number(key).unwrap_or_default().max(0.0) as i64;
        let most = count("pool_max");
        let pool = (most > 0).then_some(most);
        let every = steps(
            entity
                .number("pool_regen_time")
                .unwrap_or_default()
                .max(0.0),
        )
        .max(1);
        let own = Self {
            is_on_sand: flags & ON_SAND != 0,
            takes_any: flags & ANY_POINT != 0,
            target: entity.name("spawntarget"),
            group: entity.name("spawngroup"),
            radius: entity.number("spawnradius").unwrap_or(USUAL_RADIUS),
            fights_at: entity.name("fighttarget"),
            follows: !entity.name("followtarget").is_empty(),
            pool,
            gains: count("pool_regen_amount"),
            every,
            next: every,
        };
        (own, pool.map(|most| count("pool_start").min(most)))
    }

    /// Those who have come to it from below by this step.
    pub fn fill(&mut self, left: &mut Option<i64>, now: u64) {
        if let (Some(most), Some(left)) = (self.pool, left)
            && now >= self.next
        {
            *left = left.saturating_add(self.gains).min(most);
            self.next = now + self.every;
        }
    }

    /// Whether it lets them out where the map has points for that.
    pub fn is_at_points(&self) -> bool {
        !self.is_on_sand && !self.group.is_empty()
    }

    pub fn has_pool(&self) -> bool {
        self.pool.is_some()
    }

    pub fn tell(&mut self, input: &str, parameter: &str, now: u64) -> bool {
        let given = number(parameter).map(|own| own.max(0.0));
        match (input, given) {
            ("setpoolregenamount", Some(own)) => self.gains = own as i64,
            ("setpoolregentime", Some(own)) => {
                self.every = steps(own).max(1);
                self.next = self.next.min(now + self.every);
            }
            ("setspawnradius", Some(own)) => self.radius = own,
            ("setfighttarget", _) => self.fights_at = parameter.trim().to_ascii_lowercase(),
            _ => return false,
        }
        true
    }
}

impl Game {
    pub(crate) fn run_sand(&mut self, id: Id, sand: &mut Sand, player: &Player) {
        match sand {
            Sand::Thumper(thumper) => self.thump(id, thumper),
            Sand::Trigger { is_on, was_there } if *is_on => {
                let is_there = player.is_on_floor() && self.is_sand(player.feet());
                if std::mem::replace(was_there, is_there) != is_there {
                    let output = if is_there {
                        "OnSurfaceChangedToTarget"
                    } else {
                        "OnSurfaceChangedFromTarget"
                    };
                    self.fire(id, output, "", PLAYER);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn tell_sand(&mut self, id: Id, sand: &mut Sand, input: &str) -> bool {
        match sand {
            Sand::Thumper(thumper) => {
                let was_on = thumper.is_on;
                if !crate::logic::switch(&mut thumper.is_on, input) {
                    return false;
                }
                if !thumper.is_on && self.now <= steps(AT_THE_START) {
                    thumper.speed = 0.0;
                } else if thumper.is_on != was_on {
                    let sound = if thumper.is_on { STARTS } else { STOPS };
                    self.tell(id, Event::Plays(sound.to_owned()));
                }
                true
            }
            Sand::Trigger { is_on, was_there } => {
                *was_there &= input != "disable";
                crate::logic::switch(is_on, input)
            }
            Sand::Repellant(_) => false,
            Sand::Lure { is_on, .. } => crate::logic::switch(is_on, input),
        }
    }

    /// The hammer goes up and down.
    fn thump(&mut self, id: Id, thumper: &mut Thumper) {
        let step = TICK.as_secs_f64();
        let change = if thumper.is_on {
            step / SETS_OUT
        } else {
            -step / COMES_TO_REST
        };
        thumper.speed = (thumper.speed + change).clamp(0.0, 1.0);
        let runs = thumper.is_on && thumper.speed >= 1.0;
        if std::mem::replace(&mut thumper.hums, runs) != runs {
            let ambient = AMBIENT.to_owned();
            let event = if runs { Event::Hums } else { Event::Quiet };
            self.tell(id, event(ambient));
        }
        let pace = self.pace(id, THUMPS).filter(|pace| pace.seconds > 0.0);
        let round = pace.map_or(ROUND, |pace| pace.seconds);
        let before = thumper.second / round;
        let now = before + thumper.speed * step / round;
        let mut sounds = Vec::new();
        let mut hits = false;
        if runs {
            let is_due = |time: f64| Pace::is_due(time, [before, now]);
            hits = match pace {
                Some(pace) => super::events(pace, &[THUMP_EVENT]).any(is_due),
                None => is_due(HITS_AT / ROUND),
            };
            let own = pace.iter().flat_map(|pace| &pace.sounds);
            let own = own.filter(|(time, _)| is_due(*time));
            sounds.extend(own.map(|(_, sound)| sound.clone()));
        }
        let is_known = pace.is_some();
        thumper.second = now.fract() * round;
        if let Some(object) = self.objects.get_mut(&id) {
            if is_known && object.movement.is_none() {
                object.movement = Some((THUMPS.to_owned(), self.now));
            }
            object.held_at = Some(thumper.second);
        }
        for sound in sounds {
            self.tell(id, Event::Sounds { sound });
        }
        if hits {
            for sound in [HITS[usize::from(thumper.is_large)], DUST] {
                self.tell(id, Event::Plays(sound.to_owned()));
            }
            self.thump_dust(id, thumper.is_large);
            // It is felt as far as the antlions feel it.
            let shake = Shake {
                amplitude: if thumper.is_large { 3.0 } else { 2.0 },
                frequency: 32.0,
                duration: 0.5,
                radius: 1000.0,
                flags: 0,
            };
            self.shake(Some(id), self.objects[&id].place.translation, shake);
            self.fire(id, "OnThumped", "", id);
        }
    }

    /// Around each thumper that is on.
    pub(super) fn circles_of_thumpers(&self) -> Vec<Circle> {
        let all = self.objects.values();
        let circles = all.filter_map(|object| match &object.kind {
            Kind::Sand(Sand::Thumper(own)) if own.is_on => {
                Some((object.place.translation, own.reach))
            }
            _ => None,
        });
        circles.collect()
    }

    /// Whether whoever stands there stands on sand.
    pub(super) fn is_sand(&self, feet: DVec3) -> bool {
        let from = feet + DVec3::Z * POINT.height;
        let way = DVec3::NEG_Z * (POINT.height + UNDER_FEET);
        let mut hits = self.world.all_on_way(POINT, from, way).into_iter();
        // Nobody stands on walls that are only there for the player.
        let first =
            hits.find(|hit| hit.mover.is_some() || !self.sieves.contains(&(None, hit.piece)));
        first.is_some_and(|hit| hit.mover.is_none() && self.sand.contains(&hit.piece))
    }

    /// The ground somewhere, also if it is much higher or lower than that, and whether it is sand out of
    /// which somebody can come.
    pub(super) fn ground(&self, place: DVec3) -> Option<(DVec3, bool)> {
        let from = place + DVec3::Z * ABOVE;
        let way = DVec3::NEG_Z * (ABOVE + BELOW);
        let hit = self.world.sweep(POINT, from, way)?;
        let is_sand = hit.mover.is_none() && self.sand.contains(&hit.piece);
        Some((from + way * hit.share, is_sand && hit.normal.z >= STEEPEST))
    }

    /// Places where a nest can let one out, the best first.
    pub(super) fn holes(&mut self, id: Id, nest: &Nest, player: &Player) -> Vec<DAffine3> {
        let own = self.objects[&id].place;
        // Without a target that is the maker itself.
        let target = self.find(&nest.target).first().copied();
        let to = target.map_or(own.translation, |target| self.feet_of(target, player));
        if nest.is_on_sand {
            return self.holes_in_sand(nest, to);
        }
        if nest.group.is_empty() {
            return vec![own];
        }
        let points = self.objects.values().filter(|object| {
            let entity = &self.entities[object.entity];
            matches!(object.kind, Kind::Hint(true))
                && entity.whole("hinttype") == HOLE
                && entity.name("Group") == nest.group
        });
        let mut points: Vec<_> = points.map(|object| object.place.translation).collect();
        if nest.takes_any {
            let first = (self.random() * points.len() as f64) as usize;
            points.rotate_left(first);
        } else {
            points.sort_by(|a, b| a.distance(to).total_cmp(&b.distance(to)));
        }
        points.retain(|point| !self.is_hole_blocked(*point, player));
        points.into_iter().map(|point| looking(point, to)).collect()
    }

    /// Whether no antlion can come out at a point of the map (13.2). Walls and the ground do not count: some of these
    /// points are in narrow holes.
    fn is_hole_blocked(&self, point: DVec3, player: &Player) -> bool {
        let room = box_of_body(ROOM, point);
        let meets = |who: Id| do_touch(room, self.box_around(who, player), 0.0);
        let is_near = !player.is_flying() && player.feet().distance(point) < LEAST_TO_PLAYER;
        let people = self.people.iter().chain(self.boats.keys());
        let is_somebody_there = is_near || people.copied().any(meets);
        let is_heavy = |id: &&Id| {
            let object = &self.objects[id];
            let is_fixed = matches!(&object.kind, Kind::Thing(own) if own.is_frozen);
            let mass = object.body.map_or(0.0, |body| self.bodies.mass(body));
            is_fixed || mass > HEAVIEST_LIFTED_OFF
        };
        let mut things = self.things.iter().filter(is_heavy);
        let is_repelled =
            |(middle, radius): &Circle| (point - *middle).truncate().length() < *radius;
        is_somebody_there
            || things.any(|thing| meets(*thing))
            || self.circles_without_antlions().iter().any(is_repelled)
    }

    /// Around each thumper that is on, and around what keeps them away.
    fn circles_without_antlions(&self) -> Vec<Circle> {
        let repellants = self
            .objects
            .values()
            .filter_map(|object| match object.kind {
                Kind::Sand(Sand::Repellant(radius)) => Some((object.place.translation, radius)),
                _ => None,
            });
        repellants.chain(self.circles_of_thumpers()).collect()
    }

    /// Where an antlion of the player can come out beside him.
    pub(super) fn way_up_near(&mut self, player: DVec3) -> Option<DAffine3> {
        const WITHIN: f64 = 800.0;
        let nest = Nest {
            radius: WITHIN / 2.0,
            ..Nest::new(&Entity::default()).0
        };
        let first = self.holes_in_sand(&nest, player).into_iter().next();
        let points = self.objects.values().filter(|object| {
            let is_open = matches!(object.kind, Kind::Hint(true));
            let is_hole = self.entities[object.entity].whole("hinttype") == HOLE;
            is_open && is_hole && object.place.translation.distance(player) < WITHIN
        });
        let points = points.map(|object| object.place.translation);
        let nearest = points.min_by(|a, b| a.distance(player).total_cmp(&b.distance(player)));
        first.or(nearest.map(|from| looking(from, player)))
    }

    fn holes_in_sand(&mut self, nest: &Nest, to: DVec3) -> Vec<DAffine3> {
        // OUR CHOICE: a map that asks for a smaller circle (`dock_antlion_spawner` of `d2_coast_04`: 64) gets
        // them anywhere in it.
        let least = if nest.radius > LEAST { LEAST } else { 0.0 };
        let repelled = self.circles_without_antlions();
        let mut holes = Vec::new();
        for _ in 0..TRIES {
            let angle = self.random() * std::f64::consts::TAU;
            let [a, b] = [least, nest.radius].map(|far| far * far);
            let far = (a + (b - a) * self.random()).sqrt();
            let aside = DVec3::new(angle.cos(), angle.sin(), 0.0) * far;
            let Some((feet, true)) = self.ground(to + aside) else {
                continue;
            };
            let is_repelled =
                |(middle, radius): &Circle| (feet - *middle).truncate().length() < *radius;
            if !repelled.iter().any(is_repelled) {
                holes.push(looking(feet, to));
            }
        }
        holes
    }

    /// A maker has made one: it comes out of the ground.
    pub(super) fn hide_below(&mut self, child: Id, maker: &Spawner) {
        let Some(nest) = &maker.nest else {
            return;
        };
        self.set_hidden(child, true);
        self.with_kind(child, |_, kind| {
            if let Kind::Enemy(enemy) = kind
                && let super::Mind::Antlion(lion) = &mut enemy.mind
            {
                lion.call(&nest.fights_at, nest.follows);
            }
        });
    }
}

pub fn is_known(class: &str) -> bool {
    let others = [
        "point_antlion_repellant",
        "point_bugbait",
        "env_player_surface_trigger",
    ];
    class == THUMPER || class == MAKER || others.contains(&class)
}

pub fn sounds(class: &str) -> &'static [&'static str] {
    if class == THUMPER { &SOUNDS } else { &[] }
}
