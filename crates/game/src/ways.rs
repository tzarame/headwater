//! How people get from one place to another: straight ahead, or along the nodes that the game has for
//! each map. `docs/behaviour/acting.md`, 2.1 and section 5.

use std::cell::Cell;
use std::cmp::Reverse;
use std::collections::{BTreeSet, BinaryHeap, HashMap};

use glam::DVec3;
use headwater_formats::graph::{Graph, Means, Wild};
use headwater_movement::{Body, Collision};
use headwater_world::keep;

use crate::Game;
use crate::decisions::{
    CORNERS_OF_ENEMIES, FARTHEST_NODE, MOST_TRIED_NODES, NODES_OF_ENEMIES, STEP_OF_PEOPLE,
    STRIDES_OF_ENEMIES, WALKER, WITHIN_REACH,
};
use crate::object::{Id, Kind, Object};
use crate::things::gives_way;

/// The floor on the way of people is looked at this often, in units.
const STRIDE: f64 = 8.0;
/// Somebody walks so much farther to jump one unit less. So it is nearly always the shortest jump: that
/// is the one for which `d1_town_02a` has a script, 98 units and not 121.
const JUMPS_COST: f64 = 100.0;
/// Only the middle of the feet has to be on the floor.
pub const FEET: Body = Body {
    width: 4.0,
    height: 4.0,
};

/// The body above what one can step on, with the height of its lower end.
pub(crate) fn above_steps() -> (Body, DVec3) {
    let body = Body {
        height: WALKER.height - STEP_OF_PEOPLE,
        ..WALKER
    };
    (body, DVec3::Z * STEP_OF_PEOPLE)
}

impl Game {
    /// Whether somebody who walks has room there, if everybody else and what can be pushed aside were
    /// gone.
    pub(crate) fn has_room(&mut self, who: Id, feet: DVec3) -> bool {
        let (body, step) = above_steps();
        self.without_people(|game| {
            let is_free = |game: &Self| game.world.is_free(body, feet + step);
            if is_free(game) {
                return true;
            }
            let open = game.open_for(who);
            let mut open: Vec<_> = open.filter(|own| game.world.is_solid(*own)).collect();
            open.extend(game.yielding());
            open.iter().for_each(|n| game.world.set_solid(*n, false));
            let is_free = is_free(game);
            open.iter().for_each(|n| game.world.set_solid(*n, true));
            is_free
        })
    }

    /// Walls of the map that are none for somebody of this class (`docs/behaviour/map-logic.md`, 3.7).
    fn open_for(&self, who: Id) -> impl Iterator<Item = usize> {
        let class = self.objects.get(&who).map(|object| &object.class[..]);
        let own = self
            .exclusions
            .iter()
            .filter(move |(_, own)| Some(&own[..]) == class);
        own.filter_map(|(wall, _)| self.objects.get(wall)?.mover)
    }

    /// The corners of a way through the air for the middle of a body, without the start and the goal. It
    /// leads over the nodes in the air, or else over those on the ground, so high above them.
    pub(crate) fn way_through_air(
        &self,
        body: Body,
        from: DVec3,
        to: DVec3,
        above_ground: Option<f64>,
    ) -> Option<Vec<DVec3>> {
        let graph = match above_ground {
            Some(_) => self.timing.graph.as_ref()?,
            None => self.timing.air.as_ref()?,
        };
        let up = DVec3::Z * above_ground.unwrap_or_default();
        let ends = [from, to].map(|end| nodes_near(graph, end - up, 0, NODES_OF_ENEMIES));
        let is_open = |node, leads_away| {
            let end = if leads_away { from } else { to };
            Some(self.can_fly(body, end, node + up))
        };
        way_over_nodes(graph, |_, _| true, ends, is_open)
            .map(|way| way.into_iter().map(|node| node + up).collect())
    }

    /// Whether nothing but people is between two places for the middle of a body.
    pub(crate) fn can_fly(&self, body: Body, from: DVec3, to: DVec3) -> bool {
        let half = DVec3::Z * body.height / 2.0;
        let Some(first) = self.world.sweep(body, from - half, to - from) else {
            return true;
        };
        // Only then it matters what is behind it.
        self.is_somebody(first.mover) && {
            let hits = self.world.all_on_way(body, from - half, to - from);
            hits.iter().all(|hit| self.is_somebody(hit.mover))
        }
    }
}

/// The places of the feet after each stride on a straight way, as far as one gets. `floors` are
/// things that hold somebody but stop nobody.
fn straight(world: &Collision, floors: &[usize], from: DVec3, to: DVec3) -> Vec<DVec3> {
    let (body, step) = above_steps();
    let floors: Vec<_> = floors
        .iter()
        .copied()
        .filter(|floor| {
            let [min, max] = world.bounds(*floor).map(DVec3::truncate);
            let [a, b] = [from, to].map(DVec3::truncate);
            a.min(b).cmple(max).all() && a.max(b).cmpge(min).all()
        })
        .collect();
    let strides = ((to - from).truncate().length() / STRIDE).ceil().max(1.0) as usize;
    let mut way = vec![from];
    // A stride is shorter than a body is wide: whoever has room after each meets no wall.
    for n in 1..=strides {
        let height = way[n - 1].z;
        let there = from.lerp(to, n as f64 / strides as f64).with_z(height);
        let down = -2.0 * step;
        let own = world.sweep(FEET, there + step, down).map(|hit| hit.share);
        let others = floors.iter();
        let others = others.filter_map(|floor| world.meet(*floor, FEET, there + step, down));
        // Whatever is as high as the feet already is no floor.
        let others = others.filter(|share| *share > 0.0);
        let Some(share) = own.into_iter().chain(others).reduce(f64::min) else {
            break;
        };
        let feet = there + step + down * share;
        if !world.is_free(body, feet + step) {
            break;
        }
        way.push(feet);
    }
    way
}

/// Whether a straight way can be open at all: nothing is between two places at the height of a chest.
/// That costs much less than to walk there, and enemies look for ways all the time. A hump in the
/// ground may look like a wall, then they take another way.
fn may_be_open(world: &Collision, from: DVec3, to: DVec3) -> bool {
    let up = DVec3::Z * WALKER.height * 0.7;
    world.is_open(from + up, to + up)
}

fn place_of(graph: &Graph, node: usize) -> Option<DVec3> {
    graph.nodes[node].map(|place| DVec3::from(place.map(f64::from)))
}

/// Some of the nearest nodes that can be used, with their distances. `turn` 1 is for those that come
/// after the first ones, and so on.
fn nodes_near(graph: &Graph, there: DVec3, turn: usize, count: usize) -> Vec<(f64, usize)> {
    let all = (0..graph.nodes.len()).filter_map(|n| Some((place_of(graph, n)?.distance(there), n)));
    let mut all: Vec<_> = all.filter(|(far, _)| *far <= FARTHEST_NODE).collect();
    all.sort_by(|a, b| a.partial_cmp(b).expect("places are numbers"));
    all.into_iter().skip(turn * count).take(count).collect()
}

/// The places of the nodes on the shortest way over the links, from one of the first nodes to one of
/// the second ones. To look whether one can get somewhere takes long, so `is_open` is only asked about
/// the ends of the best way, with `true` for its start, and without those that are closed there is
/// another best way. It answers `None` to give up. `leads`: whether a link between two places can be used now.
fn way_over_nodes(
    graph: &Graph,
    leads: impl Fn(DVec3, DVec3) -> bool,
    [mut starts, mut ends]: [Vec<(f64, usize)>; 2],
    is_open: impl Fn(DVec3, bool) -> Option<bool>,
) -> Option<Vec<DVec3>> {
    let place =
        |node: usize| place_of(graph, node).expect("links only lead to nodes that are used");
    let mut neighbors = vec![Vec::new(); graph.nodes.len()];
    for [a, b] in &graph.links {
        if leads(place(*a), place(*b)) {
            neighbors[*a].push(*b);
            neighbors[*b].push(*a);
        }
    }
    let mut open = None;
    loop {
        let length = |a: usize, b: usize| place(a).distance(place(b));
        let nodes = shortest(&starts, &ends, &neighbors, length)?;
        let (first, last) = (nodes[0], nodes[nodes.len() - 1]);
        if open != Some(first) {
            if !is_open(place(first), true)? {
                starts.retain(|(_, node)| *node != first);
                continue;
            }
            open = Some(first);
        }
        if is_open(place(last), false)? {
            return Some(nodes.into_iter().map(place).collect());
        }
        ends.retain(|(_, node)| *node != last);
    }
}

/// For each node the number of the first one from which one can walk to it.
fn islands(wild: &Wild) -> Vec<usize> {
    let mut islands: Vec<_> = (0..wild.graph.nodes.len()).collect();
    let links = wild.graph.links.iter().zip(&wild.means);
    let links = links.filter(|(_, means)| **means == Means::Walk);
    let links: Vec<_> = links.map(|(link, _)| *link).collect();
    // Few rounds are enough: links stand in the file near those of their neighbors.
    loop {
        let mut is_done = true;
        for [a, b] in &links {
            let first = islands[*a].min(islands[*b]);
            is_done &= islands[*a] == first && islands[*b] == first;
            (islands[*a], islands[*b]) = (first, first);
        }
        if is_done {
            return islands;
        }
    }
}

/// A wall or a gap on the way of somebody who climbs and leaps, or with [`Means::Walk`] the place where
/// nothing leads farther.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Pass {
    pub from: DVec3,
    pub to: DVec3,
    pub means: Means,
    /// The direction to the wall, in degrees.
    pub wall: f64,
}
keep!(struct Pass { from, to, means, wall });

/// The longest gap for a leap: as fast and as long as a fast zombie flies at most (`docs/behaviour/enemies.md`,
/// 12.3).
const WIDEST_GAP: f64 = 600.0 * 0.8;
/// What is higher is climbed: `climbdismount` of `zombie/fast.mdl` alone leads up so far.
pub(crate) const HIGHEST_LEAP: f64 = 106.6;

/// Whether a way ends where it should: on the same floor and near enough.
fn arrives(way: &[DVec3], to: DVec3, within: f64) -> bool {
    let left = to - way[way.len() - 1];
    left.truncate().length() <= within && left.z.abs() <= STEP_OF_PEOPLE
}

impl Game {
    /// The places of the feet, at most [`STRIDE`] from each other, and whether they lie on a straight
    /// line. `None` if one cannot walk there. If the goal itself has no room the way ends as near as
    /// possible. For an enemy only people and light things get out of the way, and it waits at closed doors.
    /// `enemy` is who that is, how many times it has looked for a way in vain, and whether something has
    /// stood in its way: then it goes around people and light things too.
    pub(crate) fn way_to(
        &mut self,
        from: DVec3,
        to: DVec3,
        enemy: Option<(Id, usize, bool)>,
    ) -> Option<(Vec<DVec3>, bool)> {
        let vain = enemy.map(|(_, vain, _)| vain);
        let find = |game: &Self, floors: &[usize]| {
            let can_try = enemy.is_none() || may_be_open(&game.world, from, to);
            let walk = || straight(&game.world, floors, from, to);
            let way = can_try.then(walk);
            if let Some(way) = way.as_ref().filter(|way| arrives(way, to, 1.0)) {
                return Some((way.clone(), true));
            }
            let around = game.way_around(floors, from, to, vain);
            let around = around.map(|way| (way, false));
            around.or_else(|| {
                let way = way.unwrap_or_else(walk);
                arrives(&way, to, WITHIN_REACH).then_some((way, true))
            })
        };
        if let Some((who, _, was_held)) = enemy {
            let open: Vec<_> = self.open_for(who).collect();
            let is_kept = |id: Id, object: &Object| {
                let is_person = headwater_world::objects::is_person(object.class.as_bytes());
                let is_person = is_person && (!was_held || id == who);
                let is_light = !was_held && gives_way(object);
                let is_open = object.mover.is_some_and(|mover| open.contains(&mover));
                !is_person && !is_light && !is_open && !matches!(object.kind, Kind::Door(_))
            };
            return self.without_openings(is_kept, find);
        }
        // Whoever gets on or off a train that stands goes through its doors, if that is possible.
        let is_boarded = |object: &Object| {
            let Kind::Train(train) = &object.kind else {
                return false;
            };
            let bounds = object.mover.map(|mover| self.world.bounds(mover));
            let is_in = |[min, max]: [DVec3; 2]| {
                let mut ends = [from, to].into_iter();
                ends.any(|end| end.cmpge(min).all() && end.cmple(max).all())
            };
            !train.is_moving && bounds.is_some_and(is_in)
        };
        let mut found = None;
        if self.objects.values().any(is_boarded) {
            let is_kept = |object: &Object| match &object.kind {
                Kind::Door(door) => door.stands_open(),
                _ => is_boarded(object),
            };
            let kept = self.objects.iter().filter(|(_, object)| is_kept(object));
            let kept: Vec<_> = kept.map(|(id, _)| *id).collect();
            found = self.without_openings(|id, _| kept.contains(&id), find);
        }
        found.or_else(|| self.without_openings(|_, _| false, find))
    }

    /// The first wall or gap on the way of somebody who climbs and leaps, if one can walk to it. If no way
    /// leads there, that is where one gets nearest along the ground.
    /// `shut`: links from place to place that do not count.
    pub(crate) fn way_over_walls(
        &mut self,
        who: Id,
        from: DVec3,
        to: DVec3,
        shut: &[[DVec3; 2]],
    ) -> Option<Pass> {
        self.without_people(|game| {
            let wild = game.timing.wild.as_ref()?;
            let graph = &wild.graph;
            let place =
                |node: usize| place_of(graph, node).expect("links lead to nodes that are used");
            let mut neighbors = vec![Vec::new(); graph.nodes.len()];
            let mut means = HashMap::new();
            for ([a, b], own) in graph.links.iter().zip(&wild.means) {
                for [a, b] in [[*a, *b], [*b, *a]] {
                    let way = place(b) - place(a);
                    let is_far = way.length() > WIDEST_GAP || way.z > HIGHEST_LEAP;
                    let is_shut = shut.contains(&[place(a), place(b)]);
                    if *own != Means::Leap || !is_far && !is_shut {
                        neighbors[a].push(b);
                        means.insert([a, b], *own);
                    }
                }
            }
            let open = game.open_for(who).collect::<Vec<_>>();
            let near = |end: DVec3, leads_away: bool| {
                let near = nodes_near(graph, end, 0, NODES_OF_ENEMIES).into_iter();
                let near = near.filter(|(_, node)| {
                    let node = place(*node);
                    let (a, b) = if leads_away { (end, node) } else { (node, end) };
                    let way = straight(&game.world, &open, a, b);
                    arrives(&way, b, WITHIN_REACH)
                });
                near.collect::<Vec<_>>()
            };
            let starts = near(from, true);
            if starts.is_empty() {
                // It stands on a gravestone or a fence. From there it leaps to a node beside it.
                let beside = nodes_near(graph, from, 0, NODES_OF_ENEMIES).into_iter();
                let beside = beside.map(|(_, node)| place(node)).filter(|node| {
                    let way = *node - from;
                    let is_far = way.length() > WIDEST_GAP || way.z > HIGHEST_LEAP;
                    !is_far && !shut.contains(&[from, *node])
                });
                let far = |node: &DVec3| node.distance(to);
                let next = beside.min_by(|a, b| far(a).total_cmp(&far(b)))?;
                return Some(Pass {
                    from,
                    to: next,
                    means: Means::Leap,
                    wall: 0.0,
                });
            }
            let islands = islands(wild);
            let length = |a: usize, b: usize| {
                let far = place(a).distance(place(b));
                // Our choice: nobody leaps to where one can run.
                if means[&[a, b]] == Means::Leap && islands[a] == islands[b] {
                    far * JUMPS_COST
                } else {
                    far
                }
            };
            let find = |ends: &[(f64, usize)]| shortest(&starts, ends, &neighbors, length);
            let nodes = find(&near(to, false)).or_else(|| {
                let mut reached: BTreeSet<_> = starts.iter().map(|(_, node)| *node).collect();
                let mut waiting: Vec<_> = reached.iter().copied().collect();
                while let Some(node) = waiting.pop() {
                    let new = neighbors[node].iter().filter(|next| reached.insert(**next));
                    waiting.extend(new);
                }
                let far = |node: &usize| (place(*node) - to).truncate().length();
                let nearest = reached.into_iter().min_by(|a, b| far(a).total_cmp(&far(b)));
                find(&[(0.0, nearest?)])
            })?;
            let last = nodes[nodes.len() - 1];
            // Some nodes at a wall are there twice, with a link to climb between them.
            let is_pass = |pair: &&[usize]| {
                means[&[pair[0], pair[1]]] != Means::Walk
                    && place(pair[0]).distance(place(pair[1])) > STEP_OF_PEOPLE
            };
            let pair = nodes.windows(2).find(is_pass);
            let (a, b) = pair.map_or((last, last), |pair| (pair[0], pair[1]));
            Some(Pass {
                from: place(a),
                to: place(b),
                means: means.get(&[a, b]).copied().unwrap_or(Means::Walk),
                wall: wild.walls[a].into(),
            })
        })
    }

    /// The same from the floor below one place to that below another one.
    pub fn find_way(&mut self, from: DVec3, to: DVec3) -> Option<(Vec<DVec3>, bool)> {
        let [from, to] = self.without_openings(
            |_, _| false,
            |game, _| [from, to].map(|place| game.floor_at(place).unwrap_or(place)),
        );
        self.way_to(from, to, None)
    }

    /// Whether nothing is in the way of somebody who walks straight there.
    pub(crate) fn can_walk(&self, from: DVec3, to: DVec3) -> bool {
        arrives(&straight(&self.world, &[], from, to), to, 1.0)
    }

    /// The nearest node, and those to which one can walk from there.
    pub(crate) fn places_beside(&self, from: DVec3) -> Vec<DVec3> {
        let Some(graph) = &self.timing.graph else {
            return Vec::new();
        };
        let nodes = (0..graph.nodes.len()).filter_map(|n| Some((place_of(graph, n)?, n)));
        let nearest = nodes.min_by(|a, b| a.0.distance(from).total_cmp(&b.0.distance(from)));
        let nearest = nearest.map(|(_, node)| node);
        let links = graph.links.iter().filter_map(|[a, b]| match nearest {
            Some(node) if node == *a => Some(*b),
            Some(node) if node == *b => Some(*a),
            _ => None,
        });
        let nodes = nearest.into_iter().chain(links);
        nodes.filter_map(|node| place_of(graph, node)).collect()
    }

    /// The places of all nodes near by, the nearest first.
    pub(crate) fn places_around(&self, from: DVec3) -> Vec<DVec3> {
        let Some(graph) = &self.timing.graph else {
            return Vec::new();
        };
        let nodes = nodes_near(graph, from, 0, usize::MAX).into_iter();
        nodes
            .filter_map(|(_, node)| place_of(graph, node))
            .collect()
    }

    /// Where somebody has to jump on the way from one place to another one, if nobody can walk there: the
    /// last place before it, and the first one after it.
    pub(crate) fn jump_on_the_way(&mut self, from: DVec3, to: DVec3) -> Option<[DVec3; 2]> {
        self.without_openings(
            |_, _| false,
            |game, floors| {
                let wild = game.timing.wild.as_ref()?;
                let graph = &wild.graph;
                let place = |node: usize| place_of(graph, node).expect("it is used by a link");
                let is_open = |from: DVec3, to: DVec3, within: f64| {
                    arrives(&straight(&game.world, floors, from, to), to, within)
                };
                let starts = nodes_near(graph, from, 0, MOST_TRIED_NODES);
                let start = starts
                    .into_iter()
                    .find(|(_, node)| is_open(from, place(*node), 1.0))?;
                let mut ends = nodes_near(graph, to, 0, MOST_TRIED_NODES);
                ends.retain(|(_, node)| is_open(place(*node), to, WITHIN_REACH));
                let mut neighbors = vec![Vec::new(); graph.nodes.len()];
                for ([a, b], means) in graph.links.iter().zip(&wild.means) {
                    if *means != Means::Climb {
                        neighbors[*a].push(*b);
                        neighbors[*b].push(*a);
                    }
                }
                let islands = islands(wild);
                let length = |a: usize, b: usize| {
                    let far = place(a).distance(place(b));
                    // Where the map lets somebody jump it is a short one.
                    if islands[a] == islands[b] {
                        far
                    } else {
                        far * JUMPS_COST
                    }
                };
                let nodes = shortest(&[start], &ends, &neighbors, length)?;
                let mut pairs = nodes.windows(2);
                let jump = pairs.find(|pair| islands[pair[0]] != islands[pair[1]]);
                jump.map(|pair| [place(pair[0]), place(pair[1])])
            },
        )
    }

    /// What can be driven. It does not get out of the way of people: they go around it.
    pub(crate) fn vehicles(&self) -> impl Iterator<Item = &Id> {
        self.boats.keys().chain(self.apcs.keys())
    }

    /// Whether no vehicle stands between two places for the feet.
    pub(crate) fn is_past_vehicles(&self, from: DVec3, to: DVec3) -> bool {
        let (body, step) = above_steps();
        let movers = self.vehicles().filter_map(|id| self.objects.get(id)?.mover);
        let mut solid = movers.filter(|mover| self.world.is_solid(*mover));
        !solid.any(|own| (self.world.meet(own, body, from + step, to - from)).is_some())
    }

    fn way_around(
        &self,
        floors: &[usize],
        from: DVec3,
        to: DVec3,
        enemy: Option<usize>,
    ) -> Option<Vec<DVec3>> {
        let (tried_nodes, corners_ahead) = if enemy.is_some() {
            (NODES_OF_ENEMIES, CORNERS_OF_ENEMIES)
        } else {
            (MOST_TRIED_NODES, usize::MAX)
        };
        let graph = self.timing.graph.as_ref()?;
        // The nearest ones may all be behind something. Then the next ones have their turn, first at the
        // start of the way.
        let vain = enemy.unwrap_or(0);
        let ends = [(from, vain % 4), (to, vain / 4 % 2)];
        let ends = ends.map(|(end, turn)| nodes_near(graph, end, turn, tried_nodes));
        // Where nobody gets to at all, every node would be tried. The next search begins with others.
        let left = Cell::new(enemy.map_or(usize::MAX, |_| STRIDES_OF_ENEMIES));
        let leads = |a, b| self.is_past_vehicles(a, b);
        let mut corners = way_over_nodes(graph, leads, ends, |node, leads_away| {
            let (a, b, within) = if leads_away {
                (from, node, 1.0)
            } else {
                (node, to, WITHIN_REACH)
            };
            if enemy.is_some() && !may_be_open(&self.world, a, b) {
                return Some(false);
            }
            let way = straight(&self.world, floors, a, b);
            left.set(left.get().checked_sub(way.len())?);
            Some(arrives(&way, b, within))
        })?;
        corners.push(to);

        // Straight to the farthest corner that one can get to from here.
        let mut way = vec![from];
        let mut left = &corners[..];
        while !left.is_empty() {
            let here = way[way.len() - 1];
            let within = |n: usize| {
                if n + 1 == left.len() {
                    WITHIN_REACH
                } else {
                    1.0
                }
            };
            // The way along the nodes is trusted, only shorter ones have to be tried. After each
            // that is closed only half as many corners are left out.
            let near = left
                .iter()
                .take(corners_ahead)
                .take_while(|corner| here.distance(**corner) <= FARTHEST_NODE);
            let mut n = near.count().max(1) - 1;
            let part = loop {
                let part = straight(&self.world, floors, here, left[n]);
                if n == 0 || arrives(&part, left[n], within(n)) {
                    break part;
                }
                n /= 2;
            };
            if arrives(&part, left[n], within(n)) {
                way.extend(&part[1..]);
            } else {
                // A link of the game that looks closed to us.
                let far = here.distance(left[n]);
                let strides = (far / STRIDE).ceil().max(1.0) as usize;
                let stride = |k: usize| here.lerp(left[n], k as f64 / strides as f64);
                way.extend((1..=strides).map(stride));
            }
            left = &left[n + 1..];
        }
        Some(way)
    }

    /// Does something as if everything that opens, moves or walks were out of the way: scenes open
    /// their doors in time, and people wait in front of them (5.2). Except for vehicles and for what is
    /// kept. Tells which of these things are large enough to stand on.
    fn without_openings<T>(
        &mut self,
        is_kept: impl Fn(Id, &Object) -> bool,
        act: impl FnOnce(&Self, &[usize]) -> T,
    ) -> T {
        let vehicles: Vec<_> = self.vehicles().collect();
        let is_opening = |(id, object): (&Id, &Object)| {
            let is_open = self.people.contains(id)
                || matches!(
                    object.kind,
                    Kind::Door(_)
                        | Kind::Wheel(_)
                        | Kind::Rotor(_)
                        | Kind::Train(_)
                        | Kind::Brush(_)
                )
                || self.things.contains(id)
                || object.movement.is_some()
                || self.timing.movements.contains_key(&object.entity);
            object
                .mover
                .filter(|mover| is_open && self.world.is_solid(*mover) && !is_kept(*id, object))
                .filter(|_| !vehicles.contains(&id))
        };
        let openings: Vec<_> = self.objects.iter().filter_map(is_opening).collect();
        openings
            .iter()
            .for_each(|n| self.world.set_solid(*n, false));
        let is_floor = |mover: &&usize| {
            let [min, max] = self.world.bounds(**mover);
            (max - min).truncate().min_element() >= WALKER.width
        };
        let floors: Vec<_> = openings.iter().filter(is_floor).copied().collect();
        let result = act(self, &floors);
        openings.iter().for_each(|n| self.world.set_solid(*n, true));
        result
    }
}

/// The nodes of the shortest way over the links, whose `length` is asked, from one of `starts` to one of
/// `ends`, which come with how far they are from where one is and from where one wants to be. The number of the node
/// decides between equal ones, so that the same map always has the same ways.
fn shortest(
    starts: &[(f64, usize)],
    ends: &[(f64, usize)],
    neighbors: &[Vec<usize>],
    length: impl Fn(usize, usize) -> f64,
) -> Option<Vec<usize>> {
    let mut rests = vec![None; neighbors.len()];
    ends.iter()
        .for_each(|(far, node)| rests[*node] = Some(*far));
    let mut costs = vec![f64::INFINITY; neighbors.len()];
    let mut before = vec![None; neighbors.len()];
    let mut open = BinaryHeap::new();
    // Costs are positive, and then their bits are in the same order as they are.
    for (far, node) in starts {
        costs[*node] = *far;
        open.push(Reverse((far.to_bits(), *node)));
    }
    let mut best: Option<(f64, usize)> = None;
    while let Some(Reverse((cost, node))) = open.pop() {
        let cost = f64::from_bits(cost);
        if cost > costs[node] {
            continue;
        }
        if best.is_some_and(|(best, _)| best <= cost) {
            break;
        }
        if let Some(rest) = rests[node]
            && best.is_none_or(|(best, _)| cost + rest < best)
        {
            best = Some((cost + rest, node));
        }
        for next in &neighbors[node] {
            let cost = cost + length(node, *next);
            if cost < costs[*next] {
                costs[*next] = cost;
                before[*next] = Some(node);
                open.push(Reverse((cost.to_bits(), *next)));
            }
        }
    }
    let mut nodes = vec![best?.1];
    while let Some(node) = before[nodes[nodes.len() - 1]] {
        nodes.push(node);
    }
    nodes.reverse();
    Some(nodes)
}
