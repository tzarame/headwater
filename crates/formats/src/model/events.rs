//! What happens at certain moments of a movement, and points of a model with a name.
//! `docs/formats/animation.md`, sections 4.9 and 7.

use super::{count, header, placed, point, text};
use crate::record::Record;

const HEADER: usize = 360;
const MAX_EVENTS: usize = 1024;
const MAX_POINTS: usize = 1024;
/// Bit of the kind of an event: it has a name in place of a number.
const HAS_NAME: i32 = 0x400;

#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    /// When, as a share of the length of the movement, from 0 to 1.
    pub share: f32,
    /// Its name in lower case, or its number.
    pub name: String,
    /// What belongs to it, for example the name of a sound.
    pub text: String,
}

/// A point of a model, for example the end of a barrel.
#[derive(Clone, Debug, PartialEq)]
pub struct Attachment {
    /// In lower case.
    pub name: String,
    /// Number of its bone. Not checked.
    pub bone: usize,
    /// Rows of the matrix from its space, which looks along x, to that of the bone.
    pub place: [[f32; 4]; 3],
}

fn name(data: &[u8], start: i64) -> Result<String, String> {
    let name = text(data, start)?;
    Ok(String::from_utf8_lossy(&name).to_ascii_lowercase())
}

/// Those of one sequence, whose record lies at `place`.
pub(super) fn events_of(data: &[u8], place: i64, record: Record) -> Result<Vec<Event>, String> {
    let number = record.i32(24);
    count(number, MAX_EVENTS, "events")?;
    let start = place + i64::from(record.i32(28));
    let mut events = Vec::new();
    for (place, record) in placed(data, start, number, 80)? {
        let own: [u8; 64] = record.bytes(12);
        let own = own.split(|&byte| byte == 0).next().unwrap_or_default();
        events.push(Event {
            share: record.f32(0).clamp(0.0, 1.0),
            name: if record.i32(8) & HAS_NAME != 0 {
                name(data, place + i64::from(record.i32(76)))?
            } else {
                record.i32(4).to_string()
            },
            text: String::from_utf8_lossy(own).into_owned(),
        });
    }
    events.retain(|event| !event.share.is_nan());
    events.sort_by(|a, b| a.share.total_cmp(&b.share));
    Ok(events)
}

pub(super) fn attachments(data: &[u8]) -> Result<Vec<Attachment>, String> {
    let file = header(data, HEADER, b"IDST", 44..=48)?;
    count(file.i32(240), MAX_POINTS, "points")?;
    let points = placed(data, file.i32(244).into(), file.i32(240), 92)?;
    points
        .map(|(place, record)| {
            let row = |row: usize| [0, 4, 8, 12].map(|at| record.f32(12 + 16 * row + at));
            let rows = [0, 1, 2].map(row);
            for [x, y, z, shift] in rows {
                point([x, y, z]).and(point([shift; 3]))?;
            }
            Ok(Attachment {
                name: name(data, place + i64::from(record.i32(0)))?,
                bone: usize::try_from(record.i32(8)).unwrap_or(usize::MAX),
                place: rows,
            })
        })
        .collect()
}
