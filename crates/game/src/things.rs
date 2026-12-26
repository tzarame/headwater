//! Loose things: what the map lets fall, push, break and set free, and how the player meets them.
//! `docs/behaviour/map-physics.md`, sections 1.2, 1.3, 4 and 5.3 to 5.6.

use std::collections::BTreeSet;
use std::rc::Rc;

use glam::{DAffine3, DVec3};
use headwater_formats::bsp::Entity;
use headwater_movement::{Collision, Controls, Moves, Player, TICK, put};
use headwater_world::enemies::{FLOOR_TURRET, LOOSE_ENEMIES};
use headwater_world::items;
use headwater_world::keep;
use headwater_world::matter::Matter;
use headwater_world::vehicles::{AIRBOAT, JEEP, WALL};

use crate::Game;
use crate::bodies::{ALL_CORNERS, Handle, Loose, NO_CORNERS, STILL};
use crate::damage::{Blow, harm};
use crate::decisions::{
    BESIDE_THE_MIDDLE, BLAST_REACHES, BREAKS_AROUND, CALM_TIME, CALM_WAY, CREEPS,
    FASTEST_AFTER_BLAST, FASTEST_AFTER_BLOW, GRAVITY, HEAVIEST_LIFTED, HEAVIEST_PUSHED, MOST_AWAKE,
    MOST_PIECES, MOST_THINGS, PINCH, PLAYER_MASS, PUSH_FORCE, PUSH_OF_BLAST, PUSH_OF_HARM,
    RUNS_THROUGH, SETTLE_PACE, SETTLE_TIME, SLOWEST_HIT, STEEPEST_FLOOR, SWINGS_WITH,
};
use crate::enemies::Noise;
use crate::hands::Grip;
use crate::hoist::ROPE;
use crate::object::{Id, Keys, Kind, NOBODY, Object, PLAYER, number};
use crate::signals::{Signal, steps};
use crate::weapons::BULLET;

/// Kinds of harm that push.
const PUSHING_HARM: u32 = harm::BULLET | harm::CLUB | harm::BLAST;
/// Whoever is this near to a thing touches it, in units.
const NEAR: f64 = 0.1;
/// Things farther from the player than this do not notice where the player is.
const AROUND: f64 = 16.0;
/// shortcut: they would fly away from whatever comes, and cannot fly yet. Until then no loose thing meets
/// them, or a crow on a ramp stops the boat like a wall.
const BIRDS: [&str; 3] = ["npc_crow", "npc_pigeon", "npc_seagull"];

/// `prop_physics`, `prop_physics_override`, `func_physbox`, crates and all that the player can take.
pub struct Thing {
    pub matter: Matter,
    /// What is left of its health. `None`: nothing has happened to it yet.
    pub health: Option<f64>,
    /// Held where it is until something frees it.
    pub is_frozen: bool,
    is_asleep: bool,
    is_debris: bool,
    /// Hands that grab it free it, and so does the gravity gun.
    freed_by_hands: bool,
    pub freed_by_gun: bool,
    is_nailed_down: bool,
    /// The gravity gun cannot take it, but push it.
    pub is_nailed_for_gun: bool,
    tells_use: bool,
    breaks_when_touched: bool,
    breaks_under_feet: bool,
    /// Hits do not break it, only signals.
    pub only_signals_break: bool,
    /// To run into something does not break it.
    pub stands_hits: bool,
    /// Blows do not push it.
    stands_blows: bool,
    meets_world: bool,
    is_vehicle: bool,
    /// One that the hands take however heavy it is.
    is_for_hands: bool,
    /// A joint makes it pass through the world for now.
    pub is_let_through: bool,
    /// A hit with this force frees it, 0 if none does.
    freeing_force: f64,
    /// It gets loose with less health than this.
    freeing_health: f64,
}
keep!(struct Thing {
    matter, health, is_frozen, is_asleep, is_debris, freed_by_hands, freed_by_gun, is_nailed_down,
    is_nailed_for_gun, tells_use, breaks_when_touched, breaks_under_feet, only_signals_break, stands_hits,
    stands_blows, meets_world, is_let_through, freeing_force, freeing_health,
    is_vehicle, is_for_hands,
});

impl Thing {
    pub fn new(class: &str, entity: &Entity, matter: Matter) -> Self {
        let flags = entity.flags();
        let is_vehicle = [AIRBOAT, JEEP].contains(&class);
        // Of things for the player only the first bit is known: they stay where they are.
        let is_item = items::is_item(class) || class == items::GRENADE;
        let has = |of_prop: u32, of_brush: u32| {
            let bits = match class {
                "func_physbox" => of_brush,
                // An enemy has other bits.
                _ if is_item || is_vehicle || LOOSE_ENEMIES.contains(&class) => 0,
                _ => of_prop,
            };
            flags & bits != 0
        };
        let above_zero = |key: &str| entity.number(key).unwrap_or_default().max(0.0);
        let freeing_force = above_zero("forcetoenablemotion");
        let freeing_health = above_zero("damagetoenablemotion");
        let stays = is_item && flags & 1 != 0;
        Self {
            matter,
            health: None,
            is_frozen: stays || has(8, 32768) || freeing_force > 0.0 || freeing_health > 0.0,
            is_asleep: has(1, 4096),
            // The player goes through things that lie there to be taken.
            is_debris: is_item || has(4, 16384),
            freed_by_hands: has(64, 0),
            freed_by_gun: has(64, 131_072),
            is_nailed_down: has(512, 8192),
            is_nailed_for_gun: has(512, 0),
            tells_use: has(256, 524_288),
            breaks_when_touched: has(16, 0),
            breaks_under_feet: has(32, 4),
            only_signals_break: has(0, 1),
            stands_hits: has(2, 1024),
            stands_blows: entity.is_on("nodamageforces"),
            meets_world: !entity.is_on("notsolid"),
            is_vehicle,
            is_for_hands: class == FLOOR_TURRET,
            is_let_through: false,
            freeing_force,
            freeing_health,
        }
    }

    pub fn is_debris(&self) -> bool {
        self.is_debris
    }

    /// How it meets others.
    pub fn loose(&self) -> Loose {
        Loose {
            is_debris: self.is_debris,
            is_frozen: self.is_frozen,
            is_asleep: self.is_asleep,
            meets_world: self.meets_world && !self.is_let_through,
            is_vehicle: self.is_vehicle,
        }
    }

    pub fn can_be_lifted(&self) -> bool {
        (self.matter.mass <= HEAVIEST_LIFTED || self.is_for_hands)
            && !self.is_nailed_down
            && (!self.is_frozen || self.freed_by_hands)
    }

    /// Whether the use key does anything to it.
    pub fn is_usable(&self) -> bool {
        self.tells_use || self.can_be_lifted()
    }
}

impl Game {
    /// Gives something that is in the map a body for the loose things to meet, if it has a shape for
    /// them.
    pub(crate) fn add_body(&mut self, id: Id) {
        let object = &self.objects[&id];
        let Some(shape) = self.shapes.get(&object.entity).cloned() else {
            return;
        };
        let clips = self.clips.get(&object.entity).copied().unwrap_or_default();
        let count = shape.pieces.len().saturating_sub(clips);
        let pieces = &shape.pieces[..count];
        let is_barrier = matches!(object.kind, Kind::Barrier(_));
        let is_bird = BIRDS.contains(&&*object.class);
        if pieces.is_empty() || is_bird || !shape.is_solid && !is_barrier {
            return;
        }
        self.pieces += pieces.len();
        if self.pieces > MOST_PIECES || self.things.len() >= MOST_THINGS {
            self.warn_of_crowd();
            return;
        }
        let (place, is_there) = (object.place, object.is_visible);
        let corners = self.corners_of(id);
        let made;
        let thing = match &object.kind {
            Kind::Thing(thing) => Some(thing),
            // It was one before somebody threw it.
            Kind::Grenade(_) => {
                let text = &self.entities[object.entity];
                let matter = self.matter.get(&object.entity);
                made = matter.map(|matter| Thing::new(&object.class, text, *matter));
                made.as_ref()
            }
            _ => None,
        };
        let body = match thing {
            Some(thing) => {
                let loose = thing.loose();
                self.things.insert(id);
                let body = self
                    .bodies
                    .add_loose(id, pieces, place, &thing.matter, &loose);
                self.bodies.report_strikes(body);
                if let Some(vehicle) = self.vehicles.get(&object.entity) {
                    self.bodies.set_middle(body, vehicle.middle);
                }
                body
            }
            None => {
                if is_barrier {
                    self.barriers.insert(id);
                }
                let body = self.bodies.add_fixed(id, pieces, corners, place);
                if object.class == WALL {
                    self.bodies.stop_only_vehicles(body);
                }
                body
            }
        };
        self.bodies.set_solid(body, is_there);
        self.objects.get_mut(&id).expect("it is there").body = Some(body);
    }

    /// How exactly the simulation has to know the shape of something that is not loose.
    pub(crate) fn corners_of(&self, id: Id) -> usize {
        if self.people.contains(&id) {
            NO_CORNERS
        } else {
            ALL_CORNERS
        }
    }

    fn warn_of_crowd(&mut self) {
        if !std::mem::replace(&mut self.is_crowded, true) {
            let warning = "too many things with a weight, some of them never move";
            self.warnings.push(warning.to_owned());
        }
    }

    /// Lets barriers pass whom they do not want to hold, as far as one of both is new.
    pub(crate) fn sort_out(&mut self, made: &[Id]) {
        for barrier in self.barriers.clone() {
            let Kind::Barrier(filter) = &self.objects[&barrier].kind else {
                continue;
            };
            let filter = filter.clone();
            let is_new = |id: &Id| made.contains(id);
            let things = self.things.iter().copied();
            let things: Vec<_> = if is_new(&barrier) {
                things.collect()
            } else {
                things.filter(is_new).collect()
            };
            for id in things.into_iter().filter(|_| !filter.is_empty()) {
                if let [Some(one), Some(other)] = [barrier, id].map(|id| self.objects[&id].body)
                    && !self.passes(&filter, id)
                {
                    self.bodies.keep_apart([one, other]);
                }
            }
        }
    }

    /// Lets everything find its place before anybody sees the map (4.4). Nobody hears of it.
    pub(crate) fn let_settle(&mut self) {
        // What has come into the map in the middle of its flight waits until it goes on.
        let flying = self.things.iter().filter_map(|id| {
            let object = &self.objects[id];
            let body = object.body.filter(|body| self.bodies.is_loose(*body))?;
            let speeds = [self.bodies.velocity(body), self.bodies.spin(body)];
            (speeds != [DVec3::ZERO; 2]).then_some((*id, body, object.place, speeds))
        });
        let flying: Vec<_> = flying.collect();
        for (_, body, ..) in &flying {
            self.bodies.sleep(*body);
        }
        self.bodies.set_hurry(true);
        for _ in 0..steps(SETTLE_TIME) / SETTLE_PACE {
            if self.bodies.is_idle() {
                break;
            }
            self.float_things();
            self.drive_boats(&Controls::default());
            self.drive_joints();
            self.bodies.step();
            self.take_steps(None);
        }
        self.bodies.set_hurry(false);
        self.settle_limps();
        for (id, body, place, [along, around]) in flying {
            if self.things.contains(&id) {
                self.put(id, place);
                self.bodies.set_velocity(body, along, around);
            }
        }
        self.awake = self.bodies.awake().into_iter().map(|(id, _)| id).collect();
        for object in self.objects.values_mut() {
            object.before = object.place;
        }
        self.moved.clear();
    }

    /// One step of all loose things.
    pub(crate) fn simulate(&mut self, player: &mut Player, controls: &Controls) {
        self.hold(player, controls.look);
        let way = player.feet() - self.player_moves[0];
        self.player_moves = [player.feet(), way / TICK.as_secs_f64()];
        if self.things.is_empty() && self.limps.is_empty() {
            return;
        }
        self.lean(player, controls);
        self.weigh(player);
        self.float_things();
        self.drive_boats(controls);
        self.drive_joints();
        if self.bodies.is_idle() {
            return;
        }
        let strikes = self.bodies.step();
        let objects = &self.objects;
        let entity_of = |id| objects.get(&id).map(|own| own.entity);
        let mut clatter = self.bodies.clatter(entity_of);
        for strike in strikes {
            let by = self.objects.get(&strike.by);
            let mass = by.and_then(|by| by.body).map(|by| self.bodies.mass(by));
            let force = mass.unwrap_or_default() * strike.speed / TICK.as_secs_f64();
            if let Some(struck) = strike.struck
                && strike.speed > SLOWEST_HIT
            {
                self.with_kind(struck, |game, kind| {
                    if let Kind::Thing(thing) = kind
                        && thing.is_frozen
                        && thing.freeing_force > 0.0
                        && force > thing.freeing_force
                    {
                        game.free(struck, thing, strike.by);
                    }
                });
            }
            self.meet(&strike);
        }
        // What has just broken makes another sound, and a boat has its own. What is held does not scrape.
        clatter
            .retain(|own| self.objects.contains_key(&own.id) && !self.boats.contains_key(&own.id));
        let held = self.held.as_ref();
        for own in clatter
            .iter_mut()
            .filter(|own| held.is_some_and(|held| held.is(own.id)))
        {
            own.slide = None;
        }
        // Enemies hear what the player holds or has sent on its way (`enemies.md`, 2.3).
        let known = clatter.iter().filter(|own| {
            let is_held = self.held.as_ref().is_some_and(|held| held.is(own.id));
            is_held || self.is_thrown_by_player(own.id)
        });
        let hits = known.filter_map(|own| own.hit.map(|hit| (hit.loudness(), hit.at)));
        let loudest = hits.max_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((share, at)) = loudest.filter(|own| own.0 > 0.0) {
            self.make_low_noise(Noise::Thing, at, share);
        }
        self.clatter = clatter;
        // Whoever runs into something loses the speed that it gets.
        let left = self.bodies.player_velocity();
        if self.leaning != DVec3::ZERO && left.distance(self.leaning) > 1e-3 {
            player.set_speed(left.clamp_length_max(self.leaning.length()));
        }
        self.take_steps(Some(player));
        // The engines say it anew in each step.
        self.bodies.pulled.clear();
        self.follow_limps();
        self.check_joints();

        let awake: BTreeSet<_> = self.bodies.awake().into_iter().map(|(id, _)| id).collect();
        let before = std::mem::replace(&mut self.awake, awake);
        for id in self.awake.clone() {
            if !before.contains(&id) {
                self.fire(id, "OnAwakened", "", PLAYER);
            }
        }
        self.forget_hits();
        self.still_tremblers();
        if self.awake.len() > MOST_AWAKE {
            self.calm(player.feet());
        }
    }

    /// Puts to sleep what goes nowhere.
    fn still_tremblers(&mut self) {
        self.lingers.retain(|id, _| self.awake.contains(id));
        let ridden = self.ridden();
        for id in &self.awake {
            let object = &self.objects[id];
            let place = object.place;
            let (since, from) = self.lingers.entry(*id).or_insert((self.now, place));
            // How far a point near the thing can have gone, turns included.
            let far = [DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z].map(|side| {
                let point = side * AROUND;
                place
                    .transform_point3(point)
                    .distance(from.transform_point3(point))
            });
            let is_held = self.held.as_ref().is_some_and(|held| held.is(*id));
            let is_held = is_held || ridden == Some(*id);
            if is_held || far.into_iter().any(|far| far > CALM_WAY) {
                (*since, *from) = (self.now, place);
            } else if self.now - *since > steps(CALM_TIME)
                && let Some(body) = object.body
            {
                self.bodies.sleep(body);
            }
        }
    }

    /// Stops those that are farthest away.
    fn calm(&mut self, from: DVec3) {
        let far = |id: &Id| self.objects[id].place.translation.distance_squared(from);
        let mut awake: Vec<_> = self.awake.iter().map(|id| (far(id), *id)).collect();
        awake.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (_, id) in awake.split_off(MOST_AWAKE) {
            if let Some(body) = self.objects[&id].body {
                self.bodies.sleep(body);
            }
        }
        if !std::mem::replace(&mut self.is_busy, true) {
            let warning = "too many things move at once, those far away are stopped";
            self.warnings.push(warning.to_owned());
        }
    }

    /// Puts everything where the simulation has moved it.
    fn take_steps(&mut self, mut player: Option<&mut Player>) {
        for id in self.bodies.failed() {
            self.lose(id, "its place is no number");
        }
        for (id, body) in self.bodies.awake() {
            let Some(object) = self.objects.get(&id) else {
                continue;
            };
            let place = self.bodies.place(body);
            let [min, max] = self.limits;
            // One of them can be far away from the body itself.
            let points = [place.translation, self.bodies.middle(body)];
            let is_inside = |point: &DVec3| point.cmpge(min).all() && point.cmple(max).all();
            let has_fallen = points.iter().all(|point| point.z < min.z);
            // What hangs on a train leaves the map with it and comes back with it, unless it falls.
            let is_lost = has_fallen || !self.bodies.is_tied(body);
            if is_lost && !points.iter().any(is_inside) {
                self.lose(id, "it left the map");
                continue;
            }
            let old = object.place;
            if place == old {
                continue;
            }
            let family = self.family(id, place);
            let movers = self.movers(&family);
            let has_room = if let Some(player) = &mut player {
                if self.bodies.driven.contains(&id) || self.bodies.pulled.contains(&id) {
                    // It pushes the player along, and waits if there is no room (3.7).
                    player.make_way(&mut self.world, &movers, false)
                } else {
                    make_room(&mut self.world, player, &movers)
                }
            } else {
                put(&mut self.world, &movers);
                true
            };
            if !has_room {
                // The thing gives way, not the player, but not without a blow.
                let velocity = self.bodies.velocity(body);
                self.bodies.put(body, old);
                if let Some(player) = &player {
                    let reach = place.translation.distance(old.translation) + NEAR;
                    self.bump(id, velocity, player, reach);
                }
                continue;
            }
            self.take_places(&family);
        }
    }

    /// Takes a thing out of the play that can do nothing good there any more.
    fn lose(&mut self, id: Id, reason: &str) {
        let Some(object) = self.objects.get_mut(&id) else {
            return;
        };
        let (entity, place) = (object.entity, object.place.translation);
        object.is_visible = false;
        let body = object.body.take();
        self.set_solid(id, false);
        if let Some(body) = body {
            self.bodies.remove(body);
        }
        self.things.remove(&id);
        let name = self.label(entity);
        self.notes.push(format!(
            "{name} is stopped, {reason}, last seen at {place:.0}"
        ));
    }

    // The player and the things around.

    /// Numbers in [`Game::world`] of the things that give way when the player pushes them.
    pub fn yielding(&self) -> Vec<usize> {
        let things = self.things.iter().map(|id| &self.objects[id]);
        let yields = things.filter(|object| gives_way(object));
        let movers = yields.filter_map(|object| object.mover);
        movers.filter(|mover| self.world.is_solid(*mover)).collect()
    }

    /// Tells the simulation where the player is and pushes against what is in the way.
    fn lean(&mut self, player: &Player, controls: &Controls) {
        let (body, feet) = (player.body(), player.feet());
        let is_near = |id: &Id| {
            let mover = self.objects[id].mover;
            mover.is_some_and(|mover| {
                let [min, max] = self.world.bounds(mover);
                let reach = DVec3::new(body.width, body.width, body.height) + AROUND;
                self.world.is_solid(mover)
                    && feet.cmpgt(min - reach).all()
                    && feet.cmplt(max + reach).all()
            })
        };
        if player.is_apart() || !self.things.iter().any(is_near) {
            self.bodies.place_player(None, DVec3::ZERO);
            self.leaning = DVec3::ZERO;
            return;
        }
        let time = TICK.as_secs_f64();
        let most = PUSH_FORCE / PLAYER_MASS * time;
        let mut velocity = player.velocity().with_z(0.0);
        if player.is_on_floor() {
            velocity += (player.wanted(controls) - velocity).clamp_length_max(most);
        }
        // Running against something does not push harder than walking.
        let reach = velocity.length() * time + NEAR;
        for touch in self.world.touches(body, feet, reach) {
            if let Some((_, thing)) = self.thing_with(touch.mover) {
                let towards = (-touch.away).with_z(0.0).normalize_or_zero();
                let own = self.bodies.velocity_at(thing, touch.point).dot(towards);
                let limit = own.max(0.0) + most;
                velocity -= towards * (velocity.dot(towards) - limit).max(0.0);
            }
        }
        self.bodies.place_player(Some((body, feet)), velocity);
        self.leaning = velocity;
    }

    /// The player weighs on the thing below the feet.
    fn weigh(&mut self, player: &Player) {
        let touches = self.world.touches(player.body(), player.feet(), NEAR);
        // On several things of one height the weight stays on the same one: they would rock forever.
        let old = self.stands.and_then(|(id, _)| self.objects.get(&id)?.mover);
        let old = old.filter(|old| {
            let mut below = touches.iter().filter(|touch| touch.away.z > 0.5);
            player.is_on_floor() && below.any(|touch| touch.mover == *old)
        });
        let below = old.or_else(|| player.stands_on(&self.world));
        let below = below.and_then(|mover| Some((mover, self.thing_with(mover)?)));
        self.bodies.below_player = below.map(|(_, (id, _))| id);
        let Some((mover, (id, body))) = below else {
            self.stands = None;
            return;
        };
        let feet = player.feet();
        let is_same = |(old, place): (Id, DVec3)| old == id && place.distance(feet) < STILL;
        if !self.stands.is_some_and(is_same) {
            self.stands = Some((id, feet));
            self.bodies.wake(body);
        }
        let is_below = |place| {
            let down = DVec3::NEG_Z * 4.0;
            self.world.meet(mover, BULLET, place, down).is_some()
        };
        let point = if is_below(feet) {
            feet
        } else {
            let touch = touches.iter().find(|touch| touch.mover == mover);
            touch.map_or(feet, |touch| touch.point)
        };
        let is_loose = self.bodies.is_loose(body);
        if is_loose && !self.bodies.is_asleep(body) {
            let weight = DVec3::NEG_Z * GRAVITY * PLAYER_MASS;
            self.bodies.press(body, weight, point);
        }
        self.with_kind(id, |game, kind| {
            if let Kind::Thing(thing) = kind
                && thing.breaks_under_feet
            {
                game.break_thing(id, PLAYER);
            }
        });
    }

    /// What the player pushes and what gives way does not stop the player.
    pub(crate) fn follow(&mut self, player: &mut Player, controls: &Controls) {
        let wanted = player.wanted(controls);
        if player.is_apart() {
            return;
        }
        for touch in self.world.touches(player.body(), player.feet(), NEAR) {
            let Some((id, body)) = self.thing_with(touch.mover) else {
                self.tread_on(touch.mover, touch.away);
                if wanted.dot(-touch.away) > RUNS_THROUGH {
                    self.run_through(touch.mover, touch.point);
                }
                continue;
            };
            let towards = (-touch.away).with_z(0.0).normalize_or_zero();
            let speed = self.bodies.velocity_at(body, touch.point).dot(towards);
            let speed = speed.min(wanted.dot(towards));
            if speed > 0.0 {
                player.keep_speed(towards, speed);
            }
            self.with_kind(id, |game, kind| {
                if let Kind::Thing(thing) = kind
                    && thing.breaks_when_touched
                {
                    game.break_thing(id, PLAYER);
                }
            });
        }
    }

    /// Boards and panes that break as soon as the player touches them, or some time after the player has
    /// stepped on them.
    fn tread_on(&mut self, mover: usize, away: DVec3) {
        let id = self.of_mover(mover);
        let Some((id, object)) = id.and_then(|id| Some((id, self.objects.get_mut(&id)?))) else {
            return;
        };
        let (number, Kind::Breakable(own)) = (object.entity, &mut object.kind) else {
            return;
        };
        let entity = &self.entities[number];
        let flags = entity.flags();
        let is_on_top = away.z > STEEPEST_FLOOR.to_radians().cos();
        let delay = if flags & 2 != 0 {
            0.0
        } else if flags & 4 != 0 && is_on_top {
            entity.number("pressuredelay").unwrap_or_default().max(0.0)
        } else {
            return;
        };
        if own.only_signals || std::mem::replace(&mut own.gives_way, true) {
            return;
        }
        let signal = Signal {
            target: "!self".to_owned(),
            input: "break".to_owned(),
            parameter: String::new(),
            activator: PLAYER,
            sender: id,
            sender_entity: number,
            is_delayed: false,
            chain: Rc::default(),
        };
        self.queue.push(self.now + steps(delay), signal);
    }

    /// Whoever runs breaks a pane with the body.
    fn run_through(&mut self, mover: usize, point: DVec3) {
        if let Some(id) = self.of_mover(mover).filter(|id| self.is_pane(*id)) {
            self.with_kind(id, |game, kind| match kind {
                Kind::Breakable(own) if !own.only_signals => {
                    let eyes = game.player_eyes;
                    game.crack(id, own, (Some(point), Some(eyes)), BREAKS_AROUND, PLAYER)
                }
                _ => false,
            });
        }
    }

    /// The same if it is a loose one.
    fn thing_with(&self, mover: usize) -> Option<(Id, Handle)> {
        let id = self.of_mover(mover)?;
        let id = Some(id).filter(|id| self.things.contains(id))?;
        Some((id, self.objects[&id].body?))
    }

    /// Who is pressed into something that the logic moves, so that it should stop.
    pub(crate) fn pinched_by(&self, id: Id, next: DAffine3) -> Option<Id> {
        let family = self.family(id, next);
        let mut bodies = family
            .iter()
            .filter_map(|(id, place)| Some((self.objects[id].body?, *place)));
        bodies.find_map(|(body, place)| self.bodies.pinched(body, place, PINCH))
    }

    /// Loose things that lie on any of these, or on something that does.
    pub(crate) fn riders(&self, carriers: &[(Id, DAffine3)]) -> Vec<Id> {
        let mut found: Vec<Id> = Vec::new();
        let mut waiting: Vec<Id> = carriers.iter().map(|(id, _)| *id).collect();
        while let Some(id) = waiting.pop() {
            let body = self.objects.get(&id).and_then(|object| object.body);
            for id in body.into_iter().flat_map(|body| self.bodies.touching(body)) {
                if !found.contains(&id) {
                    found.push(id);
                    waiting.push(id);
                }
            }
        }
        found
    }

    /// Whether something loose carries it. Then it is not in the way of others: it could not give way
    /// to them, and it would push the very thing it hangs on.
    pub(crate) fn hangs_on_a_thing(&self, id: Id) -> bool {
        let parent = |id: Id| self.objects.get(&id)?.parent.map(|(id, _)| id);
        std::iter::successors(parent(id), |id| parent(*id)).any(|id| self.things.contains(&id))
    }

    /// Things that hang on something else do not fall.
    pub(crate) fn hang_up(&mut self, id: Id, does_hang: bool) {
        for (id, _) in self.family(id, DAffine3::IDENTITY) {
            let object = &self.objects[&id];
            let is_other = object.has_solid_body && !self.things.contains(&id);
            if let Some(body) = object.body.filter(|_| is_other) {
                let is_solid = object.is_solid && !self.hangs_on_a_thing(id);
                self.bodies.set_solid(body, is_solid);
            }
        }
        let object = &self.objects.get(&id);
        if let Some(Kind::Thing(thing)) = object.map(|object| &object.kind)
            && let Some(body) = object.and_then(|object| object.body)
        {
            self.bodies.set_frozen(body, does_hang || thing.is_frozen);
        }
    }

    // Signals.

    pub(crate) fn tell_thing(
        &mut self,
        id: Id,
        thing: &mut Thing,
        input: &str,
        parameter: &str,
        activator: Id,
    ) -> bool {
        let body = self.objects.get(&id).and_then(|object| object.body);
        match input {
            "enablemotion" => self.free(id, thing, activator),
            "disablemotion" => self.hold_still(id, thing, true),
            "wake" => body.into_iter().for_each(|body| self.bodies.wake(body)),
            "sleep" => body.into_iter().for_each(|body| self.bodies.sleep(body)),
            "break" => self.break_thing(id, activator),
            "forcedrop" => self.let_go_of(id),
            "sethealth" => {
                if let Some(health) = number(parameter) {
                    self.set_health_of_thing(id, thing, health, activator);
                }
            }
            _ => return false,
        }
        true
    }

    /// `ConvertTarget` of a `phys_convert`: what it names is a loose thing from now on. It lets go of
    /// everything, and everything lets go of it.
    pub(crate) fn convert(&mut self, id: Id) {
        let target = self.entities[self.objects[&id].entity].name("target");
        for thing in self.find(&target) {
            let object = &self.objects[&thing];
            let matter = self.matter.get(&object.entity).copied();
            let Some(matter) = matter.filter(|_| !self.things.contains(&thing)) else {
                continue;
            };
            for hanging in [&[thing][..], &object.children.clone()].concat() {
                self.take_off(hanging);
            }
            let Some(object) = self.objects.get_mut(&thing) else {
                continue;
            };
            // None of the keys of its own class means anything for a thing.
            object.kind = Kind::Thing(Thing::new("func_physbox", &Entity::default(), matter));
            if let Some(body) = object.body.take() {
                self.bodies.remove(body);
            }
            self.add_body(thing);
            self.sort_out(&[thing]);
        }
    }

    /// Holds a thing where it is, or does not.
    pub(crate) fn hold_still(&mut self, id: Id, thing: &mut Thing, is_frozen: bool) {
        thing.is_frozen = is_frozen;
        self.let_go_of(id);
        if let Some(body) = self.objects.get(&id).and_then(|object| object.body) {
            self.bodies.set_frozen(body, is_frozen);
        }
    }

    pub(crate) fn free(&mut self, id: Id, thing: &mut Thing, activator: Id) {
        let object = &self.objects[&id];
        let was_frozen = std::mem::replace(&mut thing.is_frozen, false);
        if let Some(body) = object.body
            && object.parent.is_none()
        {
            self.bodies.set_frozen(body, false);
            self.bodies.wake(body);
        }
        if was_frozen {
            self.fire(id, "OnMotionEnabled", "", activator);
        }
    }

    /// Returns whether that was its end.
    pub(crate) fn set_health_of_thing(
        &mut self,
        id: Id,
        thing: &mut Thing,
        health: f64,
        activator: Id,
    ) -> bool {
        thing.health = Some(health);
        self.fire(
            id,
            "OnHealthChanged",
            &health.max(0.0).to_string(),
            activator,
        );
        if health <= 0.0 {
            self.break_thing(id, activator);
        } else if thing.is_frozen && health < thing.freeing_health {
            self.free(id, thing, activator);
        }
        health <= 0.0
    }

    /// Pushes a thing along a blow.
    pub(crate) fn shove(&mut self, id: Id, thing: &mut Thing, blow: &Blow) {
        let body = self.objects.get(&id).and_then(|object| object.body);
        let (Some(body), Some(from)) = (body, blow.from) else {
            return;
        };
        if thing.stands_blows || blow.kind & PUSHING_HARM == 0 {
            return;
        }
        let at = blow.at.unwrap_or_else(|| self.bodies.middle(body));
        let push = blow.weight() * PUSH_OF_HARM;
        let most = FASTEST_AFTER_BLOW * self.bodies.mass(body);
        let force = push / TICK.as_secs_f64();
        if thing.is_frozen && thing.freeing_force > 0.0 && force > thing.freeing_force {
            self.free(id, thing, blow.by);
        }
        if self.bodies.is_loose(body) {
            let along = (at - from).normalize_or_zero();
            self.bodies.strike(body, along * push.min(most), at);
            if blow.kind & harm::BLAST != 0 {
                self.fling(id, blow.by);
            }
        }
    }

    /// `Explode` of an `env_physexplosion` (`docs/behaviour/map-physics.md`, 2.12): brings what it names, or
    /// everything loose that is near, up to a speed away from itself.
    pub(crate) fn blast(&mut self, id: Id, target: &str, magnitude: f64, radius: f64) {
        let from = self.objects[&id].place.translation;
        let (meant, usual) = if target.is_empty() {
            let all = self.things.iter().chain(self.limps.keys());
            (all.copied().collect(), BLAST_REACHES)
        } else {
            (self.find(target), f64::INFINITY)
        };
        let radius = if radius > 0.0 { radius } else { usual };
        // A little push for what hangs on ropes shall make it swing, however heavy it is.
        let is_rope = |own: &Object| {
            own.class == ROPE
                && matches!(&own.kind, Kind::Joint(own) if own.ends.iter().any(|end| end == target))
        };
        let swings = magnitude < 1.0 && !target.is_empty() && self.objects.values().any(is_rope);
        for thing in meant {
            // All parts of somebody who lies there get the same speed.
            let parts = match self.limps.get(&thing) {
                Some(limp) => limp.parts.clone(),
                None => self.objects[&thing].body.into_iter().collect(),
            };
            let bodies = &self.bodies;
            let parts: Vec<_> = parts.into_iter().filter(|b| bodies.is_loose(*b)).collect();
            let mass: f64 = parts.iter().map(|part| bodies.mass(*part)).sum();
            let mean = |of: &dyn Fn(Handle) -> DVec3| -> DVec3 {
                let all = parts.iter().map(|part| of(*part) * bodies.mass(*part));
                all.sum::<DVec3>() / mass
            };
            let middle = mean(&|part| bodies.middle(part));
            if parts.is_empty() || middle.distance(from) > radius {
                continue;
            }
            let along = (middle - from).normalize_or_zero();
            let speed = mean(&|part| bodies.velocity(part)).dot(along);
            let wanted = if swings {
                magnitude * SWINGS_WITH
            } else {
                (magnitude * PUSH_OF_BLAST / mass).min(FASTEST_AFTER_BLAST)
            };
            let more = wanted - speed;
            if more <= 0.0 {
                continue;
            }
            let aside = along.cross(DVec3::Z).normalize_or_zero() * BESIDE_THE_MIDDLE;
            for part in parts {
                let push = along * more * self.bodies.mass(part);
                let at = self.bodies.middle(part) + aside;
                self.bodies.strike(part, push, at);
            }
            self.fling(thing, NOBODY);
        }
    }

    /// Brings a thing up to the speed of a wind, however heavy it is, and only along the wind. What a hand or
    /// the gravity gun holds stays there.
    pub(crate) fn blow_away(&mut self, id: Id, wind: DVec3) {
        let body = self.objects.get(&id).and_then(|own| own.body);
        let is_held = self.held.as_ref().is_some_and(|held| held.is(id));
        let Some(body) = body.filter(|body| !is_held && self.bodies.is_loose(*body)) else {
            return;
        };
        let along = wind.normalize_or_zero();
        let more = wind.length() - self.bodies.velocity(body).dot(along);
        if more > 0.0 {
            let push = along * more * self.bodies.mass(body);
            self.bodies.strike(body, push, self.bodies.middle(body));
        }
    }

    /// The use key on a thing that is in reach.
    pub(crate) fn use_thing(&mut self, id: Id, thing: &mut Thing, look: [f32; 2]) {
        if thing.tells_use {
            self.fire(id, "OnPlayerUse", "", PLAYER);
        }
        if thing.can_be_lifted() {
            if thing.is_frozen {
                self.free(id, thing, PLAYER);
            }
            self.grab(id, thing, look, Grip::Hands);
        }
    }
}

/// Whether a loose thing is light enough to be pushed aside.
pub(crate) fn gives_way(object: &Object) -> bool {
    matches!(&object.kind, Kind::Thing(thing)
        if !thing.is_frozen && thing.matter.mass <= HEAVIEST_PUSHED)
}

/// Moves a thing with all that hangs on it in the collision world. What is below the feet takes the
/// player along. Returns `false`, and moves nothing, if the player is in the way.
fn make_room(world: &mut Collision, player: &mut Player, moves: &Moves) -> bool {
    let (body, feet) = (player.body(), player.feet());
    let is_solid = |world: &Collision| moves.iter().any(|(mover, _)| world.is_solid(*mover));
    let is_near = |world: &Collision| {
        let reach = DVec3::new(body.width, body.width, body.height + 1.0);
        moves.iter().any(|(mover, _)| {
            let [min, max] = world.bounds(*mover);
            feet.cmpgt(min - reach).all() && feet.cmplt(max + reach).all()
        })
    };
    let was_near = is_near(world);
    let old: Vec<_> = moves.iter().map(|(n, _)| (*n, world.place(*n))).collect();
    put(world, moves);
    if player.is_apart() || !is_solid(world) || !was_near && !is_near(world) {
        return true;
    }
    put(world, &old);
    let below = player.stands_on(world);
    if moves.iter().any(|(mover, _)| Some(*mover) == below) {
        return player.make_way(world, moves, false);
    }
    put(world, moves);
    let is_inside = moves.iter().any(|(mover, _)| {
        world.is_solid(*mover) && world.meet(*mover, body, feet, DVec3::ZERO).is_some()
    });
    if !is_inside {
        return true;
    }
    put(world, &old);
    // It comes out of a wall, for example, into which the player has pushed it.
    let creeps = moves.iter().zip(&old).all(|((_, new), (_, old))| {
        let way = new.translation.distance(old.translation);
        way < CREEPS
    });
    creeps && player.make_way(world, moves, false)
}
