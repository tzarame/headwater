//! Faces of models as described in `docs/formats/animation.md`, 4.10, and what they are asked to say.

use crate::arms::number;
use crate::model::{Blob, Point};
use crate::rig::half;

/// What makes the first mesh of a model a face.
#[derive(Clone, Debug, Default)]
pub struct FaceFile {
    /// With their limits.
    pub controls: Vec<(&'static str, [f64; 2])>,
    pub shapes: Vec<&'static str>,
    /// Number of a shape and the steps that lead to its share: a kind, and what belongs to it.
    pub rules: Vec<(usize, Vec<(usize, StepValue)>)>,
    pub shifts: Vec<ShiftFile>,
    /// Number of the shape that tells how far the lips are open.
    pub mouth: Option<usize>,
}

#[derive(Clone, Copy, Debug)]
pub enum StepValue {
    Number(f64),
    Place(usize),
}

#[derive(Clone, Debug)]
pub struct ShiftFile {
    /// The second one is 0 if both sides have the same.
    pub shapes: [usize; 2],
    pub edges: [f64; 4],
    /// Number in the mesh, how much of it is left, and where its place and its normal go.
    pub vertices: Vec<(u16, u8, [Point; 2])>,
}

/// The usual edges: all of the shape, as much as it has.
pub const PLAIN: [f64; 4] = [0.0, 1.0, 10.0, 11.0];

impl FaceFile {
    /// The file of a model with this face. It has none yet.
    pub fn add_to(&self, mdl: Vec<u8>) -> Vec<u8> {
        let mut file = Blob(mdl);
        let table = file.table(0, 260, self.shapes.len(), 4);
        for (at, name) in (table..).step_by(4).zip(&self.shapes) {
            let place = file.text(name);
            file.int(at, place - at);
        }
        let table = file.table(0, 268, self.controls.len(), 20);
        for (at, (name, limits)) in (table..).step_by(20).zip(&self.controls) {
            let kind = file.text("mouth");
            file.int(at, kind - at);
            let place = file.text(name);
            file.int(at + 4, place - at);
            file.put(at + 8, &[0xff; 4]);
            file.floats(at + 12, limits);
        }
        let table = file.table(0, 276, self.rules.len(), 12);
        for (at, (shape, steps)) in (table..).step_by(12).zip(&self.rules) {
            file.int(at, *shape);
            let first = file.table(at, 4, steps.len(), 8);
            for (at, (kind, value)) in (first..).step_by(8).zip(steps) {
                file.int(at, *kind);
                match value {
                    StepValue::Number(number) => file.floats(at + 4, &[*number]),
                    StepValue::Place(place) => file.int(at + 4, *place),
                }
            }
        }

        if let Some(shape) = self.mouth {
            let at = file.table(0, 292, 1, 20);
            // A bone and a direction, which tell nothing.
            file.floats(at + 4, &[0.0, 1.0, 0.0]);
            file.int(at + 16, shape);
        }

        let part = number(&file.0, 236);
        let variant = part + number(&file.0, part + 12);
        let mesh = variant + number(&file.0, variant + 76);
        let table = file.table(mesh, 16, self.shifts.len(), 60);
        for (at, shift) in (table..).step_by(60).zip(&self.shifts) {
            file.int(at, shift.shapes[0]);
            file.floats(at + 4, &shift.edges);
            file.int(at + 28, shift.shapes[1]);
            file.put(at + 32, &[0]);
            let first = file.table(at, 20, shift.vertices.len(), 16);
            for (at, (vertex, left, ways)) in (first..).step_by(16).zip(&shift.vertices) {
                file.put(at, &vertex.to_le_bytes());
                file.put(at + 3, &[*left]);
                for (n, value) in ways.as_flattened().iter().enumerate() {
                    file.put(at + 4 + 2 * n, &half(*value).to_le_bytes());
                }
            }
        }
        let length = file.0.len();
        file.int(76, length);
        file.0
    }
}

/// `expressions/phonemes.txt` with one control for each sound: its sign, the control and its value.
/// The sound with the sign `a` is called `aa`.
pub fn visemes(faces: &[(&str, &str, f64)]) -> String {
    let mut keys: Vec<_> = faces.iter().map(|face| face.1).collect();
    keys.dedup();
    let mut text = format!("$keys {}\n$hasweighting\n", keys.join(" "));
    for (sign, control, value) in faces {
        let numbers = keys.iter().map(|key| {
            let value = if key == control { *value } else { 0.0 };
            format!("{value:.3} 1.000 ")
        });
        let numbers: String = numbers.collect();
        let name = if *sign == "a" { "aa" } else { "name" };
        text += &format!("\"{name}\" \"{sign}\" {numbers}\"Word : what it is\"\n");
    }
    text
}

/// The chunk of a sound that tells what is said: number, start and end of each sound of speech.
pub fn said(phonemes: &[(u32, f64, f64)]) -> String {
    let mut text = "VERSION 1.0\nPLAINTEXT\n{\nHello 5 6 7\n}\nWORDS\n{\n".to_owned();
    text += "WORD Hello 0.100 0.500\n{\n";
    for (code, start, end) in phonemes {
        text += &format!("{code} ab {start:.3} {end:.3} 1.000\n");
    }
    text + "}\n}\nEMPHASIS\n{\n}\nCLOSECAPTION\n{\n}\nOPTIONS\n{\nvoice_duck 1\n}\n"
}
