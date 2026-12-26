//! What makes the face of a model move. `docs/formats/animation.md`, 4.10.

use super::{count, header, placed, records, text};
use crate::record::Record;

const HEADER: usize = 300;
/// Those of the game have about 70 shapes, 60 controls and 60 rules with 40 steps.
const MAX_COUNT: usize = 256;
const MAX_STEPS: usize = 256;
const MAX_VERTICES: usize = 65_536;
/// An edge as far away as this is none: no value gets there.
const OPEN_END: f32 = 11.0;

/// How the controls of a face, such as `jaw_drop`, become shares of its shapes. Which vertices each
/// shape moves is in [`Shape::shifts`](super::Shape::shifts).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Face {
    pub controls: Vec<Control>,
    /// Their names, raw, in lower case.
    pub shapes: Vec<Vec<u8>>,
    /// The shape that tells how far the lips are open. No vertex follows it.
    pub mouth: Option<usize>,
    rules: Vec<Rule>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Control {
    /// Raw, in lower case.
    pub name: Vec<u8>,
    pub limits: [f32; 2],
}

/// Tells the share of one shape. All that its steps refer to exists, and they leave one number.
#[derive(Clone, Debug, PartialEq)]
struct Rule {
    shape: usize,
    steps: Vec<Step>,
}

/// One step of a calculation with a stack.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Number(f32),
    Control(usize),
    Shape(usize),
    Add,
    Subtract,
    Multiply,
    Divide,
    Negate,
    Nothing,
    Larger,
    Smaller,
}

impl Step {
    /// How many numbers it takes away, before it leaves one.
    fn takes(self) -> usize {
        match self {
            Self::Number(_) | Self::Control(_) | Self::Shape(_) => 0,
            Self::Negate | Self::Nothing => 1,
            _ => 2,
        }
    }
}

/// Vertices that go somewhere else while a shape shows.
#[derive(Clone, Debug, PartialEq)]
pub struct Shift {
    /// Number of the shape for the right side of the face, and of the one for the left side.
    pub shapes: [usize; 2],
    /// It grows from the first to the second value of the shape, stays whole up to the third and is
    /// gone at the fourth.
    pub edges: [f32; 4],
    pub vertices: Vec<Shifted>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shifted {
    /// Number in its mesh, or in the [`Shape`](super::Shape) if that has the shift.
    pub vertex: u32,
    /// How much the shape of the left side counts, from 0 to 1. The other one gets the rest.
    pub left: f32,
    pub place: [f32; 3],
    pub normal: [f32; 3],
}

impl Face {
    /// `None` if the model has none.
    pub fn read(mdl: &[u8]) -> Result<Option<Self>, String> {
        let Ok(file) = header(mdl, HEADER, b"IDST", 44..=48) else {
            return Ok(None);
        };
        if file.i32(276) <= 0 {
            return Ok(None);
        }
        let table = |at: usize, size: usize, what: &str| {
            count(file.i32(at), MAX_COUNT, what)?;
            placed(mdl, file.i32(at + 4).into(), file.i32(at), size)
        };
        let name = |start: i64| text(mdl, start).map(|name| name.to_ascii_lowercase());
        let shapes = table(260, 4, "shapes of a face")?
            .map(|(place, record)| name(place + i64::from(record.i32(0))))
            .collect::<Result<Vec<_>, _>>()?;
        let controls = table(268, 20, "controls of a face")?
            .map(|(place, record)| {
                let limits = [12, 16].map(|at| record.f32(at));
                if !limits.iter().all(|limit| limit.is_finite()) || limits[0] > limits[1] {
                    return Err(format!("a control of the face has the limits {limits:?}"));
                }
                Ok(Control {
                    name: name(place + i64::from(record.i32(4)))?,
                    limits,
                })
            })
            .collect::<Result<Vec<_>, String>>()?;
        let rules = table(276, 12, "rules of a face")?
            .map(|(place, record)| {
                let shape = number(record.i32(0), shapes.len())?;
                count(record.i32(4), MAX_STEPS, "steps of a rule")?;
                let start = place + i64::from(record.i32(8));
                let steps = records(mdl, start, record.i32(4), 8)?;
                let steps = steps
                    .into_iter()
                    .map(|record| step(record, controls.len(), shapes.len()));
                let steps = steps.collect::<Result<Vec<_>, _>>()?;
                leaves_one_number(&steps)?;
                Ok(Rule { shape, steps })
            })
            .collect::<Result<_, String>>()?;
        // Without it only the teeth are too bright or too dark.
        let mouths = table(292, 20, "mouths").into_iter().flatten();
        let mouth = mouths
            .filter_map(|(_, record)| number(record.i32(16), shapes.len()).ok())
            .next();
        Ok(Some(Self {
            controls,
            shapes,
            mouth,
            rules,
        }))
    }

    /// Those of the shifts that can show. The lids go by the height of the lid, which no rule tells.
    /// Of them only what shuts the eye is used: how much of it there is has a shape of its own.
    pub fn usable(&self, shifts: Vec<Shift>) -> Vec<Shift> {
        let has_rule = |shape: usize| self.rules.iter().any(|rule| rule.shape == shape);
        let shuts = |shape: usize, edges: [f32; 4]| {
            let name = self.shapes.get(shape)?;
            let end = if name.starts_with(b"upper_") && edges[0] <= -OPEN_END {
                &b"_lowerer"[..]
            } else if name.starts_with(b"lower_") && edges[3] >= OPEN_END {
                b"_raiser"
            } else {
                return None;
            };
            let name = [name, end].concat();
            self.shapes.iter().position(|other| *other == name)
        };
        let usable = |mut shift: Shift| {
            if !shift.shapes.into_iter().all(has_rule) {
                let [right, left] = shift.shapes.map(|shape| shuts(shape, shift.edges));
                shift.shapes = [right?, left?];
                shift.edges = [0.0, 1.0, OPEN_END - 1.0, OPEN_END];
            }
            Some(shift)
        };
        shifts.into_iter().filter_map(usable).collect()
    }

    /// The share of each shape for a value of each control. Those without a rule stay 0, and so does
    /// one whose rule comes later than the one that asks for it.
    pub fn shares(&self, controls: &[f32]) -> Vec<f32> {
        let mut shares = vec![0.0; self.shapes.len()];
        let mut stack = Vec::new();
        for rule in &self.rules {
            stack.clear();
            for step in &rule.steps {
                let value = match step {
                    Step::Number(number) => *number,
                    Step::Control(number) => controls[*number],
                    Step::Shape(number) => shares[*number],
                    _ => {
                        let mut take = || stack.pop().expect("checked while the file is read");
                        let b: f32 = take();
                        let a = if step.takes() == 2 { take() } else { 0.0 };
                        match step {
                            Step::Negate => -b,
                            Step::Nothing => b,
                            Step::Larger => a.max(b),
                            Step::Smaller => a.min(b),
                            Step::Add => a + b,
                            Step::Subtract => a - b,
                            Step::Multiply => a * b,
                            _ if b == 0.0 => 0.0,
                            _ => a / b,
                        }
                    }
                };
                stack.push(value);
            }
            let share = stack.first().copied().filter(|share| share.is_finite());
            shares[rule.shape] = share.unwrap_or(0.0);
        }
        shares
    }
}

fn number(value: i32, limit: usize) -> Result<usize, String> {
    let number = usize::try_from(value).ok();
    let number = number.filter(|number| *number < limit);
    number.ok_or_else(|| format!("a rule of the face refers to number {value}"))
}

fn step(record: Record, controls: usize, shapes: usize) -> Result<Step, String> {
    Ok(match record.i32(0) {
        1 => Step::Number(record.f32(4)),
        2 => Step::Control(number(record.i32(4), controls)?),
        3 => Step::Shape(number(record.i32(4), shapes)?),
        4 => Step::Add,
        5 => Step::Subtract,
        6 => Step::Multiply,
        7 => Step::Divide,
        8 => Step::Negate,
        10 => Step::Nothing,
        13 => Step::Larger,
        14 => Step::Smaller,
        kind => return Err(format!("steps of kind {kind} are unknown")),
    })
}

fn leaves_one_number(steps: &[Step]) -> Result<(), String> {
    let fail = || "a rule of the face does not lead to one number".to_owned();
    let mut left = 0_usize;
    for step in steps {
        left = left.checked_sub(step.takes()).ok_or_else(fail)? + 1;
    }
    if left == 1 { Ok(()) } else { Err(fail()) }
}

/// The shifts of a mesh, whose record starts at `place`. Only models with a face have them. `left` is
/// how many bytes the shifts of the whole model may still take in the file. If all start with its
/// length, tables that many meshes share cannot fill the memory; those of the game share none.
pub(super) fn shifts(
    data: &[u8],
    place: i64,
    mesh: Record,
    left: &mut usize,
) -> Result<Vec<Shift>, String> {
    if data
        .get(276..280)
        .is_none_or(|rules| Record(rules).i32(0) <= 0)
    {
        return Ok(Vec::new());
    }
    let start = place + i64::from(mesh.i32(20));
    let mut take = |count: usize, size: usize| -> Result<(), String> {
        let rest = left.checked_sub(count * size);
        *left = rest.ok_or("its shapes take more than the whole file")?;
        Ok(())
    };
    take(count(mesh.i32(16), MAX_COUNT, "shapes of one mesh")?, 60)?;
    let read = |(place, record): (i64, Record)| {
        let shape = count(record.i32(0), MAX_COUNT, "as a shape of the face")?;
        let pair = count(record.i32(28), MAX_COUNT, "as a shape of the face")?;
        let edges = [4, 8, 12, 16].map(|at| record.f32(at));
        if !edges.iter().all(|edge| edge.is_finite()) || !edges.is_sorted() {
            return Err(format!("a shape of the face has the edges {edges:?}"));
        }
        let vertices = count(record.i32(20), MAX_VERTICES, "vertices of one shape")?;
        take(vertices, 16)?;
        let start = place + i64::from(record.i32(24));
        let vertices = records(data, start, record.i32(20), 16)?;
        let vertices = vertices.into_iter().map(|record| {
            let numbers = |at: usize| {
                let values = [0, 2, 4].map(|n| super::motion::half(record.u16(at + n)));
                super::point(values)
            };
            Ok(Shifted {
                vertex: record.u16(0).into(),
                left: f32::from(record.u8(3)) / 255.0,
                place: numbers(4)?,
                normal: numbers(10)?,
            })
        });
        Ok(Shift {
            shapes: [shape, if pair == 0 { shape } else { pair }],
            edges,
            vertices: vertices.collect::<Result<_, String>>()?,
        })
    };
    placed(data, start, mesh.i32(16), 60)?.map(read).collect()
}

impl Shift {
    /// How much of it there is for each side, for the shares of the shapes.
    pub fn sides(&self, shares: &[f32]) -> [f32; 2] {
        let [rises, whole, falls, gone] = self.edges;
        self.shapes.map(|shape| {
            let value = shares.get(shape).copied().unwrap_or(0.0);
            if value <= rises || value >= gone {
                0.0
            } else if value < whole {
                (value - rises) / (whole - rises)
            } else if value <= falls {
                1.0
            } else {
                (gone - value) / (gone - falls)
            }
        })
    }
}
