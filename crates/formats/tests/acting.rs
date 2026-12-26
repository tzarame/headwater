//! The nodes of a map and the texts of what people say: whole, damaged and random.
//! `docs/behaviour/acting.md`, 5.1 and 6.2.

use headwater_formats::captions::Captions;
use headwater_formats::graph::{Graph, Means, Wild};
use headwater_test_game::acting::{GraphFile, captions};

fn nodes() -> GraphFile {
    GraphFile {
        nodes: vec![
            ([1.0, 2.0, 3.0], 0.5, 2),
            ([4.0, 5.0, 6.0], -1.0, 2),
            // In the air, on a ladder, and unknown.
            ([0.0; 3], 0.0, 3),
            ([0.0; 3], 0.0, 4),
            ([0.0; 3], 0.0, 1),
        ],
        links: vec![
            (0, 1, 1),
            (1, 0, 3),
            (0, 1, 2),
            (0, 1, 0),
            (0, 2, 1),
            (1, 1, 1),
            (3, 4, 1),
        ],
    }
}

#[test]
fn a_graph_has_what_somebody_on_foot_can_use() {
    let graph = Graph::read(&nodes().encode()).unwrap();
    let feet = [
        Some([1.0, 2.0, 3.5]),
        Some([4.0, 5.0, 5.0]),
        None,
        None,
        None,
    ];
    assert_eq!(graph.nodes, feet);
    assert_eq!(graph.links, [[0, 1], [1, 0]]);
    assert_eq!(
        Graph::read(&GraphFile::default().encode()),
        Ok(Graph::default())
    );
}

/// Whoever climbs and leaps knows more places and ways. Where one can walk nobody does anything else.
#[test]
fn a_graph_tells_where_to_leap_and_climb() {
    let mut file = nodes();
    file.links
        .extend([(3, 0, 8), (3, 1, 8 | 2), (3, 1, 4), (2, 3, 8)]);
    let wild = Wild::read(&file.encode()).unwrap();
    assert!(wild.graph.nodes[3].is_some());
    assert!([2, 4].iter().all(|node| wild.graph.nodes[*node].is_none()));
    let links: Vec<_> = wild.graph.links.iter().zip(&wild.means).collect();
    let wanted = [
        ([0, 1], Means::Walk),
        ([1, 0], Means::Walk),
        ([0, 1], Means::Leap),
        ([3, 0], Means::Climb),
        ([3, 1], Means::Climb),
    ];
    assert_eq!(
        links,
        wanted.iter().map(|(a, b)| (a, b)).collect::<Vec<_>>()
    );
    assert_eq!(wild.walls.len(), 5);
    // Those on foot see nothing of it.
    let graph = Graph::read(&file.encode()).unwrap();
    assert_eq!(graph.links, [[0, 1], [1, 0]]);
    assert!(Wild::read(&file.encode()[..100]).is_err());
}

#[test]
fn damaged_graphs_are_refused_with_a_reason() {
    let whole = nodes().encode();
    let links = 12 + 5 * 61;
    let refused = |at: usize, bytes: &[u8]| {
        let mut data = whole.clone();
        data[at..at + bytes.len()].copy_from_slice(bytes);
        Graph::read(&data).err().unwrap_or_default()
    };
    for (at, bytes, reason) in [
        (0, &[36][..], "version 36"),
        (8, &[0xff; 4], "nodes"),
        (8, &[0, 1], "nodes are cut off"),
        (links, &[0xff; 4], "links"),
        (links, &[100], "links are cut off"),
        (links + 4, &[5], "not there"),
        (links + 4, &[0xff, 0xff], "not there"),
    ] {
        let error = refused(at, bytes);
        assert!(error.contains(reason), "{reason}: {error}");
    }
    for length in 0..links + 4 {
        assert!(Graph::read(&whole[..length]).is_err(), "{length}");
    }
    // A place that is no number costs only its node.
    let mut data = whole.clone();
    data[12..16].copy_from_slice(&f32::NAN.to_le_bytes());
    let graph = Graph::read(&data).unwrap();
    assert_eq!((graph.nodes[0], graph.links.len()), (None, 0));
}

const TEXTS: [(&str, &str); 4] = [
    (
        "Yard.Hello",
        "<clr:255,170,170>Привет,<cr><I>Гордон<I>!<norepeat:5>",
    ),
    ("yard.plain", "  2 < 3"),
    ("yard.marks", "<sfx><clr:1,2,3>"),
    ("yard.bad", "é \u{1f600}"),
];

#[test]
fn captions_are_found_by_the_name_of_the_sound_and_lose_their_marks() {
    let captions = Captions::read(captions(&TEXTS)).unwrap();
    assert_eq!((captions.len(), captions.is_empty()), (4, false));
    let get = |name: &str| captions.get(name);
    assert_eq!(get("yard.HELLO").as_deref(), Some("Привет,\nГордон!"));
    // A mark that never ends hides the rest.
    assert_eq!(get("yard.plain").as_deref(), Some("2"));
    assert_eq!((get("yard.marks"), get("yard.nothing")), (None, None));
    assert_eq!(get("yard.bad").as_deref(), Some("é \u{1f600}"));
}

#[test]
fn damaged_captions_do_no_harm() {
    let whole = captions(&TEXTS);
    let with = |at: usize, bytes: &[u8]| {
        let mut data = whole.clone();
        data[at..at + bytes.len()].copy_from_slice(bytes);
        Captions::read(data)
    };
    for (at, bytes, reason) in [
        (0, &b"VCCX"[..], "signature"),
        (4, &[2], "version 2"),
        (8, &[0xff; 4], "cut off"),
        (12, &[1], "bytes"),
        (16, &[0xff; 4], "cut off"),
        (20, &[0xff; 4], "cut off"),
    ] {
        let error = with(at, bytes).err().unwrap_or_default();
        assert!(error.contains(reason), "{reason}: {error}");
    }
    for length in [0, 23, 60, whole.len() - 1] {
        assert!(
            Captions::read(whole[..length].to_vec()).is_err(),
            "{length}"
        );
    }
    // The first entry: its block, its place there and its length.
    for (at, bytes) in [
        (28, &[0xff; 4][..]),
        (28, &[4]),
        (32, &[0, 0x20]),
        (34, &[0xff, 0xff]),
    ] {
        let captions = with(at, bytes).unwrap();
        assert_eq!(captions.get("yard.hello"), None, "{at}");
        assert_eq!(captions.get("yard.plain").as_deref(), Some("2"));
    }
}

#[test]
fn random_damage_never_panics() {
    let mut seed = 0x6772_6170_6821_2121_u64;
    let mut below = |limit: usize| {
        seed ^= seed << 13;
        seed ^= seed >> 7;
        seed ^= seed << 17;
        (seed >> 16) as usize % limit
    };
    let files = [nodes().encode(), captions(&TEXTS[..2])];
    let mut read = [0; 2];
    for round in 0..4000 {
        let mut data = files[round % 2].clone();
        // The tables come first.
        let end = data.len().min(400);
        for _ in 0..=below(3) {
            data[below(end)] = [0, 1, 0x7f, 0xff, below(256) as u8][below(5)];
        }
        data.truncate(data.len() - below(2) * below(30));
        if round % 2 == 0 {
            if let Ok(graph) = Graph::read(&data) {
                let count = graph.nodes.len();
                assert!(graph.links.iter().flatten().all(|node| *node < count));
                assert!(
                    graph
                        .nodes
                        .iter()
                        .flatten()
                        .flatten()
                        .all(|value| value.is_finite())
                );
                read[0] += 1;
            }
        } else if let Ok(captions) = Captions::read(data) {
            for (name, _) in TEXTS {
                let _ = captions.get(name);
            }
            read[1] += 1;
        }
    }
    assert!(
        read.iter().all(|count| (100..1990).contains(count)),
        "{read:?}"
    );
}
