//! The ways that people know on a map: `maps/graphs/<map>.ain`. Layout: `docs/behaviour/acting.md`,
//! 5.1.

use crate::record::Record;

const VERSION: u32 = 37;
const HEADER: usize = 12;
const NODE: usize = 61;
const LINK: usize = 14;

const MOST_NODES: usize = 16_384;
const MOST_LINKS: usize = 131_072;
/// Nothing in a map is farther away, see `Map::read`.
const FARTHEST: f32 = 1e6;

/// The kinds of nodes on the ground and in the air, and the bits of a link on which one can walk and
/// fly.
const ON_THE_GROUND: u8 = 2;
const IN_THE_AIR: u8 = 3;
const AT_A_WALL: u8 = 4;
const WALK: u8 = 1;
const LEAP: u8 = 2;
const FLY: u8 = 4;
const CLIMB: u8 = 8;
/// Which of the ten sizes of bodies a person has, and a manhack. The second one is a HYPOTHESIS
/// (`docs/behaviour/enemies.md`, 2.6).
const PERSON: usize = 0;
const MANHACK: usize = 6;

/// Only what somebody on foot can use, or else what a manhack can.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Graph {
    /// Where the feet of a person are, or the middle of who flies, by the number of the node. `None`
    /// for nodes of other kinds.
    pub nodes: Vec<Option<[f32; 3]>>,
    /// Pairs of nodes that exist, in both directions the same.
    pub links: Vec<[usize; 2]>,
}

/// How one gets over a link.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Means {
    Walk,
    Leap,
    Climb,
}

/// What somebody of the size of a person can use who also leaps and climbs.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wild {
    pub graph: Graph,
    /// For each of its links.
    pub means: Vec<Means>,
    /// For each of its nodes the direction to the wall where one climbs, in degrees.
    pub walls: Vec<f32>,
}

impl Wild {
    pub fn read(data: &[u8]) -> Result<Self, String> {
        let kinds = [ON_THE_GROUND, AT_A_WALL];
        let (graph, means, walls) = read_for(data, &kinds, PERSON, WALK | LEAP | CLIMB)?;
        let means = means.into_iter().map(|bits| match bits {
            bits if bits & WALK != 0 => Means::Walk,
            bits if bits & CLIMB != 0 => Means::Climb,
            _ => Means::Leap,
        });
        Ok(Self {
            graph,
            means: means.collect(),
            walls,
        })
    }
}

impl Graph {
    pub fn read(data: &[u8]) -> Result<Self, String> {
        Ok(read_for(data, &[ON_THE_GROUND], PERSON, WALK)?.0)
    }

    /// The same for whoever flies: places in the air.
    pub fn read_air(data: &[u8]) -> Result<Self, String> {
        Ok(read_for(data, &[IN_THE_AIR], MANHACK, FLY)?.0)
    }
}

/// Nodes of some kinds and links on which a body of a size can go in one of these ways, with the bits
/// of each link and the direction of each node.
fn read_for(
    data: &[u8],
    kinds: &[u8],
    size: usize,
    ways: u8,
) -> Result<(Graph, Vec<u8>, Vec<f32>), String> {
    let number = |at: usize| {
        let bytes = data.get(at..at + 4).ok_or("it is cut off")?;
        Ok::<_, String>(Record(bytes).u32(0))
    };
    let version = number(0)?;
    if version != VERSION {
        return Err(format!("unsupported version {version}"));
    }
    // The revision of the map at 4 is behind in six maps of the game, and that does no harm.
    let table = |at: usize, most: usize, size: usize, what: &str| {
        let count = number(at)? as usize;
        if count > most {
            return Err(format!("it has {count} {what}"));
        }
        let records = data.get(at + 4..at + 4 + count * size);
        records.ok_or_else(|| format!("its {what} are cut off"))
    };
    let nodes = table(HEADER - 4, MOST_NODES, NODE, "nodes")?;
    let links = table(HEADER + nodes.len(), MOST_LINKS, LINK, "links")?;
    let node = |record: &[u8; NODE]| {
        let record = Record(record);
        let [x, y, z] = record.vec3(0);
        let place = [x, y, z + record.f32(16 + 4 * size)];
        let is_usable = place.iter().all(|value| value.abs() <= FARTHEST);
        (is_usable && kinds.contains(&record.u8(56))).then_some(place)
    };
    let turns = nodes.as_chunks::<NODE>().0.iter();
    let turns = turns.map(|record| Record(record).f32(12));
    let turns = turns.map(|turn| if turn.is_finite() { turn } else { 0.0 });
    let turns = turns.collect();
    let nodes: Vec<_> = nodes.as_chunks::<NODE>().0.iter().map(node).collect();
    let is_there = |number: i16| {
        let number = usize::try_from(number).ok()?;
        (number < nodes.len()).then_some(number)
    };
    let (mut usable, mut bits) = (Vec::new(), Vec::new());
    for link in links.as_chunks::<LINK>().0 {
        let link = Record(link);
        let ends = [0, 2].map(|at| is_there(link.i16(at)));
        let [Some(a), Some(b)] = ends else {
            return Err("a link leads to a node that is not there".to_owned());
        };
        let own = link.u8(4 + size) & ways;
        if own != 0 && a != b && nodes[a].is_some() && nodes[b].is_some() {
            usable.push([a, b]);
            bits.push(own);
        }
    }
    let graph = Graph {
        nodes,
        links: usable,
    };
    Ok((graph, bits, turns))
}
