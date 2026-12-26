//! The only place that knows the collision library.

use std::rc::Rc;

use glam::{DAffine3, DVec3};
use headwater_world::attempt::attempt;
use headwater_world::keep;
use parry3d_f64::bounding_volume::{Aabb, BoundingVolume};
use parry3d_f64::math::{Pose, Vector};
use parry3d_f64::partitioning::{Bvh, BvhBuildStrategy};
use parry3d_f64::query::details::{
    cast_shapes_support_map_support_map, contact_support_map_support_map,
    intersection_test_support_map_support_map,
};
use parry3d_f64::query::{ShapeCastHit, ShapeCastOptions};
use parry3d_f64::shape::{Cuboid, SupportMap};

/// Queries use a body that is smaller by this much on each side, in units. So things may touch the
/// body, or reach into it by a rounding error, and are still seen from the outside. That matters:
/// the library misses many things that are closer than 0.00001 to what it moves. The distance that the
/// player keeps counts from the smaller body, so this has to be much less than [`GAP`](crate::GAP): it
/// is a power of two in the middle between both.
const TOUCH: f64 = 1.0 / 4096.0;
/// Something can end beside the smaller body all the same. Of what is closer to it than 0.000001 the library
/// misses a third on a way into it, and says of the most that it is inside already. So a way into something that
/// touches the body is looked at from this much farther back, and what reaches in by a tenth of it only touches.
const HAIR: f64 = 1e-4;

/// An upright box. Its place is the middle of its lower side, the feet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Body {
    pub width: f64,
    pub height: f64,
}
keep!(struct Body { width, height });

/// The first thing that a moving body meets.
#[derive(Clone, Copy, Debug)]
pub struct Hit {
    /// Share of the way that is free, from 0 to 1.
    pub share: f64,
    /// Looks from the thing to the body, length 1.
    pub normal: DVec3,
    /// The number of the thing if it can move, see [`Collision::add`].
    pub mover: Option<usize>,
    /// The number of its convex piece, among those of the thing or those that never move.
    pub piece: usize,
}

/// A thing that can move and that is next to a body.
#[derive(Clone, Copy, Debug)]
pub struct Touch {
    pub mover: usize,
    /// Looks from the thing to the body, length 1.
    pub away: DVec3,
    /// The place on the thing that is nearest to the body.
    pub point: DVec3,
}

/// Corners of convex pieces in the space of the thing they belong to.
pub type Pieces = Rc<Vec<Vec<DVec3>>>;

/// Who goes somewhere.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Who {
    #[default]
    Player,
    /// Anybody else.
    Person,
    /// What no wall for somebody holds.
    Thing,
}

/// What a player can stand on, run into and climb.
pub struct Collision {
    /// What never moves, with the box around each piece.
    pieces: Vec<Vec<DVec3>>,
    boxes: Vec<Aabb>,
    tree: Bvh,
    /// Those from this number on only hold the player.
    first_player_wall: usize,
    /// Who goes now.
    who: Who,
    /// `None` for what was taken away. There are hundreds at most, so they need no tree.
    movers: Vec<Option<Mover>>,
    /// The box around each of them, an empty one if it is not solid. Every query looks at all of
    /// these, and they lie close together.
    solid: Vec<Aabb>,
    /// Both ends of each ladder: places for the feet.
    pub ladders: Vec<[DVec3; 2]>,
    /// Where one can get off a ladder, places for the feet too.
    pub ladder_exits: Vec<DVec3>,
}

/// A thing that can change its place. Volumes that only notice the player are here too: they are
/// not solid.
struct Mover {
    shape: Pieces,
    place: DAffine3,
    /// The same corners in the map, with the box around each piece.
    pieces: Vec<(Vec<DVec3>, Aabb)>,
    bounds: Aabb,
    is_solid: bool,
    /// Whether it holds the player, and whether everybody else who walks. `None`: things too.
    holds: Option<[bool; 2]>,
}

impl Mover {
    fn put(&mut self, place: DAffine3) {
        self.place = place;
        self.bounds = Aabb::new_invalid();
        self.pieces.clear();
        for corners in self.shape.iter() {
            let corners: Vec<_> = corners.iter().map(|c| place.transform_point3(*c)).collect();
            let around = bounds(&corners);
            self.bounds.merge(&around);
            self.pieces.push((corners, around));
        }
    }
}

/// Corners of a convex piece as seen from the middle of a body.
struct Piece<'a> {
    corners: &'a [DVec3],
    middle: DVec3,
    number: usize,
}

impl Piece<'_> {
    /// The same piece for a body that has gone so far.
    fn passed(&self, way: DVec3) -> Self {
        Self {
            middle: self.middle + way,
            ..*self
        }
    }
}

impl SupportMap for Piece<'_> {
    fn local_support_point(&self, direction: Vector) -> Vector {
        let direction = from_library(direction);
        let along = |corner: &&DVec3| direction.dot(**corner);
        let farthest = self
            .corners
            .iter()
            .max_by(|a, b| along(a).total_cmp(&along(b)));
        to_library(farthest.expect("a piece has corners") - self.middle)
    }
}

fn to_library(vector: DVec3) -> Vector {
    vector.to_array().into()
}

fn from_library(vector: Vector) -> DVec3 {
    vector.to_array().into()
}

impl Body {
    fn middle(self, feet: DVec3) -> DVec3 {
        feet + DVec3::Z * self.height / 2.0
    }

    fn shape(self) -> Cuboid {
        let size = Vector::new(self.width, self.width, self.height);
        Cuboid::new(size / 2.0 - Vector::splat(TOUCH))
    }
}

impl Collision {
    /// Each piece is given by its corners: at least 3, all finite.
    pub fn new(pieces: Vec<Vec<DVec3>>) -> Self {
        let boxes: Vec<_> = pieces.iter().map(|corners| bounds(corners)).collect();
        Self {
            tree: Bvh::from_leaves(BvhBuildStrategy::Binned, &boxes),
            pieces,
            boxes,
            first_player_wall: usize::MAX,
            who: Who::Player,
            movers: Vec::new(),
            solid: Vec::new(),
            ladders: Vec::new(),
            ladder_exits: Vec::new(),
        }
    }

    /// Of the pieces that never move those from this number on only hold the player.
    pub fn set_player_walls(&mut self, first: usize) {
        self.first_player_wall = first;
    }

    /// Whether a thing that can move holds the player, and whether everybody else who walks. `None`: things
    /// too.
    pub fn set_holds(&mut self, mover: usize, holds: Option<[bool; 2]>) {
        self.mover_mut(mover).holds = holds;
    }

    /// Who goes from now on: walls for others are not there for them. Returns who it was.
    pub fn set_who(&mut self, who: Who) -> Who {
        std::mem::replace(&mut self.who, who)
    }

    /// Adds a thing that can move. Returns its number.
    pub fn add(&mut self, shape: Pieces, place: DAffine3, is_solid: bool) -> usize {
        let free = self.movers.iter().position(Option::is_none);
        let number = free.unwrap_or(self.movers.len());
        self.add_as(number, shape, place, is_solid);
        number
    }

    /// The same with a number that is free. Of two things that are hit at once the first one counts, so
    /// a game that goes on from a save needs the numbers that it had.
    pub fn add_as(&mut self, number: usize, shape: Pieces, place: DAffine3, is_solid: bool) {
        let count = self.movers.len().max(number + 1);
        self.movers.resize_with(count, || None);
        self.solid.resize_with(count, Aabb::new_invalid);
        let mut mover = Mover {
            shape,
            place,
            pieces: Vec::new(),
            bounds: Aabb::new_invalid(),
            is_solid,
            holds: None,
        };
        mover.put(place);
        self.movers[number] = Some(mover);
        self.note(number);
    }

    /// Its number can be given to another thing later.
    pub fn remove(&mut self, mover: usize) {
        self.movers[mover] = None;
        self.note(mover);
    }

    /// Keeps [`Self::solid`] right after every change of a thing.
    fn note(&mut self, number: usize) {
        let mover = self.movers[number].as_ref().filter(|mover| mover.is_solid);
        self.solid[number] = mover.map_or_else(Aabb::new_invalid, |mover| mover.bounds);
    }

    fn mover(&self, number: usize) -> &Mover {
        self.movers[number].as_ref().expect("the thing is there")
    }

    fn mover_mut(&mut self, number: usize) -> &mut Mover {
        self.movers[number].as_mut().expect("the thing is there")
    }

    pub fn place(&self, mover: usize) -> DAffine3 {
        self.mover(mover).place
    }

    /// Puts a thing somewhere, whoever is there. [`crate::Player::make_way`] looks after the player.
    pub fn put(&mut self, mover: usize, place: DAffine3) {
        self.mover_mut(mover).put(place);
        self.note(mover);
    }

    /// The shape in its own space, and whom it holds, see [`Self::set_holds`].
    pub fn shape(&self, mover: usize) -> (&Pieces, Option<[bool; 2]>) {
        let mover = self.mover(mover);
        (&mover.shape, mover.holds)
    }

    pub fn is_solid(&self, mover: usize) -> bool {
        self.mover(mover).is_solid
    }

    pub fn set_solid(&mut self, mover: usize, is_solid: bool) {
        self.mover_mut(mover).is_solid = is_solid;
        self.note(mover);
    }

    /// Lowest and highest corner of the box around a thing.
    pub fn bounds(&self, mover: usize) -> [DVec3; 2] {
        let Aabb { mins, maxs } = self.mover(mover).bounds;
        [from_library(mins), from_library(maxs)]
    }

    /// Height of the lowest solid point, `None` if nothing is solid.
    pub fn bottom(&self) -> Option<f64> {
        (!self.pieces.is_empty()).then(|| self.tree.root_aabb().mins.z)
    }

    /// What a body meets on a straight way. Things that it moves away from do not count, even if
    /// they touch it.
    pub fn sweep(&self, body: Body, feet: DVec3, way: DVec3) -> Option<Hit> {
        let shape = body.shape();
        let start = body.middle(feet);
        cast(&shape, way, self.near(&shape, start, way))
    }

    /// Every piece that a body would meet on a straight way if the others were not there, the
    /// nearest first.
    pub fn all_on_way(&self, body: Body, feet: DVec3, way: DVec3) -> Vec<Hit> {
        let shape = body.shape();
        let near = self.near(&shape, body.middle(feet), way);
        let hits = near.filter_map(|piece| cast(&shape, way, [piece].into_iter()));
        let mut hits: Vec<_> = hits.collect();
        hits.sort_by(|a, b| a.share.total_cmp(&b.share));
        hits
    }

    /// Like [`Collision::sweep`] for one thing alone, solid or not. The share is 0 if the body is already inside.
    pub fn meet(&self, mover: usize, body: Body, feet: DVec3, way: DVec3) -> Option<f64> {
        let shape = body.shape();
        let start = body.middle(feet);
        let near = || self.mover(mover).near(area(&shape, start, way), start);
        if near().any(|piece| is_inside(&shape, &piece)) {
            return Some(0.0);
        }
        let hit = cast(&shape, way, near().map(|piece| (Some(mover), piece)))?;
        Some(hit.share)
    }

    /// The nearest thing that is closer than the limit: its distance and the direction away from it.
    /// Measured from the smaller body that all queries use, see [`TOUCH`]. The distance is negative
    /// for something that reaches into the body.
    pub fn nearest(&self, body: Body, feet: DVec3, limit: f64) -> Option<(f64, DVec3)> {
        let shape = body.shape();
        let mut wide = shape;
        wide.half_extents += Vector::splat(limit);
        let distances = self
            .near(&wide, body.middle(feet), DVec3::ZERO)
            .filter_map(|(_, piece)| {
                contact_support_map_support_map(&Pose::IDENTITY, &shape, &piece, limit)
            })
            .map(|contact| (contact.dist, -from_library(contact.normal1)));
        distances
            .filter(|(distance, _)| *distance < limit)
            .min_by(|(a, _), (b, _)| a.total_cmp(b))
    }

    /// Solid things that can move and are closer than the limit, each once.
    pub fn touches(&self, body: Body, feet: DVec3, limit: f64) -> Vec<Touch> {
        let shape = body.shape();
        let mut wide = shape;
        wide.half_extents += Vector::splat(limit);
        let start = body.middle(feet);
        let area = area(&wide, start, DVec3::ZERO);
        let movers = (0..).zip(&self.movers);
        let solid = movers.filter_map(|(number, mover)| Some((number, mover.as_ref()?)));
        let solid = solid.filter(|(_, mover)| mover.is_solid);
        let touch = |(number, mover): (usize, &Mover)| {
            let contacts = mover.near(area, start).filter_map(|piece| {
                contact_support_map_support_map(&Pose::IDENTITY, &shape, &piece, limit)
            });
            let nearest = contacts.min_by(|a, b| a.dist.total_cmp(&b.dist))?;
            Some(Touch {
                mover: number,
                away: -from_library(nearest.normal1),
                point: start + from_library(nearest.point2),
            })
        };
        solid.filter_map(touch).collect()
    }

    /// Whether a piece of one thing reaches into a piece of another, solid or not.
    pub fn do_overlap(&self, one: usize, other: usize) -> bool {
        let (one, other) = (self.mover(one), self.mover(other));
        let middle = from_library(one.bounds.center());
        one.near(other.bounds, middle).any(|piece| {
            let around = Aabb::from_points(piece.corners.iter().map(|c| to_library(*c)));
            other.near(around, middle).any(|other| {
                intersection_test_support_map_support_map(&Pose::IDENTITY, &piece, &other)
            })
        })
    }

    /// Whether nothing solid is inside the body. Things may touch it.
    pub fn is_free(&self, body: Body, feet: DVec3) -> bool {
        let shape = body.shape();
        self.near(&shape, body.middle(feet), DVec3::ZERO)
            .all(|(_, piece)| !is_inside(&shape, &piece))
    }

    /// Whether nothing that never moves lies between two points. Nobody sees the walls that only stop
    /// the player.
    pub fn is_open(&self, from: DVec3, to: DVec3) -> bool {
        // Thin, but not without any size.
        let point = Cuboid::new(Vector::splat(TOUCH));
        self.lets_through(&point, from, to - from)
    }

    /// The same for a body on a straight way: whatever moves and whoever goes, the answer never changes.
    pub fn is_open_for(&self, body: Body, feet: DVec3, way: DVec3) -> bool {
        self.lets_through(&body.shape(), body.middle(feet), way)
    }

    fn lets_through(&self, shape: &Cuboid, start: DVec3, way: DVec3) -> bool {
        let fixed = self.near(shape, start, way);
        let fixed =
            fixed.filter(|(mover, piece)| mover.is_none() && piece.number < self.first_player_wall);
        cast(shape, way, fixed).is_none()
    }

    /// Pieces that something can meet on its way, with the numbers of those that can move.
    fn near(
        &self,
        shape: &Cuboid,
        start: DVec3,
        way: DVec3,
    ) -> impl Iterator<Item = (Option<usize>, Piece<'_>)> {
        let area = area(shape, start, way);
        let found = self.tree.intersect_aabb(&area);
        // The box around a long way is large, and most of what is in it is nowhere near the way.
        let half = from_library(shape.half_extents) + 0.01;
        let is_near = |number: &u32| {
            let number = *number as usize;
            let is_open = self.who != Who::Player && number >= self.first_player_wall;
            !is_open && passes(&self.boxes[number], half, start, way)
        };
        let found: Vec<_> = found.filter(is_near).collect();
        let fixed = found.into_iter().map(move |number| {
            let number = number as usize;
            let piece = Piece {
                corners: &self.pieces[number],
                middle: start,
                number,
            };
            (None, piece)
        });
        let solid = (0..).zip(&self.solid);
        let solid = solid.filter(move |(_, bounds)| bounds.intersects(&area));
        let solid = solid.map(|(number, _)| (number, self.mover(number)));
        let solid = solid.filter(|(_, mover)| {
            mover.holds.is_none_or(|[player, others]| match self.who {
                Who::Player => player,
                Who::Person => others,
                Who::Thing => false,
            })
        });
        fixed.chain(solid.flat_map(move |(number, mover)| {
            let pieces = mover.near(area, start);
            pieces.map(move |piece| (Some(number), piece))
        }))
    }
}

impl Mover {
    fn near(&self, area: Aabb, start: DVec3) -> impl Iterator<Item = Piece<'_>> {
        let is_near = self.bounds.intersects(&area);
        let pieces = self.pieces.iter().enumerate().filter(move |_| is_near);
        pieces
            .filter(move |(_, (_, bounds))| bounds.intersects(&area))
            .map(move |(number, (corners, _))| Piece {
                corners,
                middle: start,
                number,
            })
    }
}

/// Where a shape meets one piece.
///
/// The library panics if rounding leaves it with a triangle of no size, about once in millions of ways
/// along the walls of a map. A way that is a hair different leads around that.
fn touch(
    shape: &Cuboid,
    way: DVec3,
    piece: &Piece,
    options: ShapeCastOptions,
) -> Option<ShapeCastHit> {
    let aside = DVec3::new(way.z, way.x, way.y);
    let tries = [1e-9, -1e-9, 1e-6, -1e-6].map(|hair| way + aside * hair);
    let tries = [way].into_iter().chain(tries);
    let mut results = tries.map(|way| {
        let way = to_library(-way);
        // Nothing outside is changed, so nothing is left half done.
        attempt(|| cast_shapes_support_map_support_map(&Pose::IDENTITY, way, shape, piece, options))
    });
    results.find_map(|result| result).flatten()
}

fn is_inside(shape: &Cuboid, piece: &Piece) -> bool {
    let smaller = Cuboid::new(shape.half_extents - Vector::splat(HAIR / 10.0));
    intersection_test_support_map_support_map(&Pose::IDENTITY, &smaller, piece)
}

/// Like [`touch`] for a piece that the shape touches already and the library has missed.
fn missed(
    shape: &Cuboid,
    way: DVec3,
    piece: &Piece,
    options: ShapeCastOptions,
) -> Option<ShapeCastHit> {
    let wider = Cuboid::new(shape.half_extents + Vector::splat(HAIR / 10.0));
    if !intersection_test_support_map_support_map(&Pose::IDENTITY, &wider, piece) {
        return None;
    }
    let length = way.length();
    let back = way * (HAIR / length);
    let all = ShapeCastOptions {
        max_time_of_impact: 1.0,
        ..options
    };
    let hit = touch(shape, way + back, &piece.passed(-back), all)?;
    let made = ((hit.time_of_impact * (length + HAIR) - HAIR) / length).max(0.0);
    let hit = ShapeCastHit {
        time_of_impact: made,
        ..hit
    };
    (made <= options.max_time_of_impact).then_some(hit)
}

/// Whether a shape is away from a piece. Without an answer of the library it is not.
fn is_apart(shape: &Cuboid, piece: &Piece) -> bool {
    /// Distances up to this are measured, in units.
    const NEAR: f64 = 1.0;
    let contact = contact_support_map_support_map(&Pose::IDENTITY, shape, piece, NEAR);
    contact.is_some_and(|contact| contact.dist > TOUCH)
}

/// Like [`touch`], but only where they really meet: goes on from where they do not.
fn touch_surely(
    shape: &Cuboid,
    way: DVec3,
    piece: &Piece,
    mut options: ShapeCastOptions,
) -> Option<ShapeCastHit> {
    /// It needs one or two of them.
    const MOST_TRIES: usize = 8;
    let most = options.max_time_of_impact;
    let mut hit = touch(shape, way, piece, options)?;
    for _ in 0..MOST_TRIES {
        let made = hit.time_of_impact;
        let there = piece.passed(way * made);
        if !is_apart(shape, &there) {
            break;
        }
        options.max_time_of_impact = most - made;
        hit = touch(shape, way, &there, options)?;
        hit.time_of_impact += made;
    }
    Some(hit)
}

/// The first of the pieces that a shape meets.
fn cast<'a>(
    shape: &Cuboid,
    way: DVec3,
    pieces: impl Iterator<Item = (Option<usize>, Piece<'a>)>,
) -> Option<Hit> {
    if way == DVec3::ZERO {
        return None;
    }
    let pieces: Vec<_> = pieces.collect();
    let first = |touch: fn(&Cuboid, DVec3, &Piece, ShapeCastOptions) -> Option<ShapeCastHit>| {
        let mut options = ShapeCastOptions {
            max_time_of_impact: 1.0,
            stop_at_penetration: false,
            ..ShapeCastOptions::default()
        };
        let mut first = None;
        for (mover, piece) in &pieces {
            let hit = touch(shape, way, piece, options);
            if let Some(hit) = hit.or_else(|| missed(shape, way, piece, options)) {
                options.max_time_of_impact = hit.time_of_impact;
                first = Some((*mover, piece, hit));
            }
        }
        first
    };
    // Where the numbers of a large piece hide a small distance the library gives up, and tells the last
    // place that it was sure of: a step that one has just left would still hold.
    let is_false = |(_, piece, hit): &(_, &Piece, ShapeCastHit)| {
        let made = way * hit.time_of_impact;
        // Nearly always these are the same point, which is much faster to tell than a distance.
        let [own, other] = [hit.witness1, hit.witness2].map(from_library);
        own.distance(other - made) > TOUCH && is_apart(shape, &piece.passed(made))
    };
    let mut hit = first(touch);
    if hit.as_ref().is_some_and(is_false) {
        hit = first(touch_surely);
    }
    hit.map(|(mover, piece, hit)| Hit {
        share: hit.time_of_impact.clamp(0.0, 1.0),
        normal: -from_library(hit.normal1),
        mover,
        piece: piece.number,
    })
}

/// Whether a box with these half sides comes near another box on its way.
fn passes(other: &Aabb, half: DVec3, start: DVec3, way: DVec3) -> bool {
    let low = from_library(other.mins) - half - start;
    let high = from_library(other.maxs) + half - start;
    let (mut enter, mut leave) = (0.0_f64, 1.0_f64);
    for axis in 0..3 {
        let (low, high, way) = (low[axis], high[axis], way[axis]);
        // Too short to divide by: such a way stays between the sides or outside of them.
        if way.abs() < 1e-6 {
            if low > 1e-6 || high < -1e-6 {
                return false;
            }
            continue;
        }
        let [a, b] = [low / way, high / way];
        enter = enter.max(a.min(b));
        leave = leave.min(a.max(b));
    }
    enter <= leave
}

/// The box around the way of a shape.
fn area(shape: &Cuboid, start: DVec3, way: DVec3) -> Aabb {
    // A little more, or rounding could lose a wall that is just touched.
    let half = from_library(shape.half_extents) + 0.01;
    let end = start + way;
    Aabb::new(
        to_library(start.min(end) - half),
        to_library(start.max(end) + half),
    )
}

fn bounds(corners: &[DVec3]) -> Aabb {
    let min = corners.iter().copied().reduce(DVec3::min);
    let max = corners.iter().copied().reduce(DVec3::max);
    Aabb::new(
        to_library(min.expect("a piece has corners")),
        to_library(max.expect("a piece has corners")),
    )
}
