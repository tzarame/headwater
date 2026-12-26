//! Where the bones of a model are, at rest and while it moves, and the vertices that follow them.
//! Rules: `docs/formats/animation.md`, sections 3 to 5.

use std::cell::OnceCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

use glam::{Affine3A, Mat3, Quat, Vec3, Vec4};
use headwater_files::Game;
use headwater_formats::GamePath;
use headwater_formats::model::{
    Attachment, Binding, Bone, Event, Helper, Joint, MAX_BONES, MAX_FILE, Rig, Sample, Sequence,
    Stretch, Vertex,
};

use crate::acting::{Act, Acts, Aims, Dial, EYES, MOUTH, Own, TURNS, Track, from_rows};
use crate::models::needed;
use crate::objects::{Choice, WALK, Wish};

/// How many joints, and stretches of a way, one sequence may have with everything that it consists of, in
/// all frames together: as many as a single movement may have, and 28 MB. Of the 20,012 sequences in HL2,
/// its episodes and Lost Coast the largest is `dog_advisor` with 190,092, `advisor_animations.mdl`.
const MOST_JOINTS: usize = 1 << 20;

/// Rows of a matrix that takes a vertex from the file to its place in the map.
pub type Matrix = [[f32; 4]; 3];

/// The files of movements that were read for one map. People share them.
pub(crate) struct Library<'a> {
    pub game: &'a Game,
    /// By name in lower case. `None` if a file cannot be used, which is reported once.
    sources: HashMap<Vec<u8>, Option<Rc<Source>>>,
    /// By the name of the file and the number of the sequence there.
    acts: HashMap<(Vec<u8>, usize), Option<Rc<Act>>>,
}

/// A MDL file as far as movements need it.
struct Source {
    name: GamePath,
    rig: Rig,
    data: Vec<u8>,
    /// The file next to it. Read when it is needed for the first time.
    ani: OnceCell<Option<Vec<u8>>>,
}

/// How the bones of a model stand when the map starts.
pub(crate) struct Pose {
    pub bones: Vec<Bone>,
    pub points: Vec<Attachment>,
    /// Each bone in the space of the model.
    pub places: Vec<Affine3A>,
    /// The same when its movement is over, if that ever ends.
    pub last_places: Option<Vec<Affine3A>>,
    /// `None` if it stays as it is.
    pub clip: Option<Clip>,
    /// The map names a sequence and there is one.
    pub is_as_asked: bool,
}

/// A movement of all bones of a model.
pub(crate) struct Clip {
    /// The joints of the first frame, then those of the second and so on. At least two frames.
    pub(crate) joints: Vec<Joint>,
    /// Frames in a second.
    rate: f32,
    loops: bool,
    /// How the model moves meanwhile, if whoever shows it moves it.
    pub(crate) stretches: Vec<Stretch>,
    pub(crate) events: Vec<Event>,
}

/// A model that the map lets move.
pub struct Motion {
    /// As they are in the file: far from their places until they follow the bones.
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) bones: Vec<Bone>,
    pub(crate) clip: Clip,
    /// A box around everything that the model ever reaches, in its own space.
    pub(crate) reach: [Vec3; 2],
    /// For each bone how far the vertices are that follow it. `None` if there are none.
    pub(crate) radii: Vec<Option<f32>>,
    /// Bones that vertices follow, and where each is in the file.
    followed: Vec<(usize, Vec3)>,
    /// The middle between these at the start, in the space of the model.
    middle: Vec3,
}

impl<'a> Library<'a> {
    pub fn new(game: &'a Game) -> Self {
        Self {
            game,
            sources: HashMap::new(),
            acts: HashMap::new(),
        }
    }

    fn source(&mut self, name: &GamePath, say: &mut impl FnMut(&str)) -> Option<Rc<Source>> {
        if let Some(known) = self.sources.get(name.lowercase()) {
            return known.clone();
        }
        let source = needed(self.game, name, MAX_FILE).and_then(|data| {
            let rig = Rig::read(&data)?;
            Ok(Rc::new(Source {
                name: name.clone(),
                rig,
                data,
                ani: OnceCell::new(),
            }))
        });
        let source = match source {
            Ok(source) => {
                let warnings = source.rig.warnings.iter();
                warnings.for_each(|warning| say(&format!("{name}: {warning}")));
                Some(source)
            }
            Err(reason) => {
                say(&format!("{name}: {reason}; its movements are not used"));
                None
            }
        };
        let name = name.lowercase().to_owned();
        self.sources.insert(name, source.clone());
        source
    }

    /// Names and activities of the sequences that a model has itself.
    pub fn activities(
        &mut self,
        name: &GamePath,
        say: &mut impl FnMut(&str),
    ) -> Vec<(String, String)> {
        let source = self.source(name, say);
        let sequences = source.iter().flat_map(|source| &source.rig.sequences);
        let text = |raw: &[u8]| String::from_utf8_lossy(raw).into_owned();
        let sequences = sequences.map(|(_, own)| (text(&own.name), text(&own.activity)));
        sequences.collect()
    }

    /// The first pose or movement that is wanted, see [`Self::search`].
    fn find(
        &mut self,
        model: &Rc<Source>,
        wanted: impl Fn(&Sequence) -> bool,
        say: &mut impl FnMut(&str),
    ) -> Option<(Rc<Source>, Sequence)> {
        let pick = |rig: &Rig| {
            let mut sequences = rig.sequences.iter().map(|(_, sequence)| sequence);
            sequences.find(|sequence| wanted(sequence)).cloned()
        };
        self.search(model, pick, say)
    }

    /// The first thing that is found: those of the model itself come first, then those of the
    /// models that it includes, then those that these include.
    fn search<T>(
        &mut self,
        model: &Rc<Source>,
        pick: impl Fn(&Rig) -> Option<T>,
        say: &mut impl FnMut(&str),
    ) -> Option<(Rc<Source>, T)> {
        let mut seen = HashSet::from([model.name.lowercase().to_owned()]);
        let mut waiting = VecDeque::from([model.clone()]);
        while let Some(source) = waiting.pop_front() {
            if let Some(found) = pick(&source.rig) {
                return Some((source, found));
            }
            for name in &source.rig.included {
                match GamePath::new(name) {
                    // Files can include each other in a circle.
                    Ok(name) if !seen.insert(name.lowercase().to_owned()) => {}
                    Ok(name) => waiting.extend(self.source(&name, say)),
                    Err(reason) => say(&reason),
                }
            }
        }
        None
    }

    /// What people with this model can show of what is wished. `None` if they cannot even turn their
    /// heads and play in no scene.
    pub fn acts(
        &mut self,
        name: &GamePath,
        wishes: &[Wish],
        say: &mut impl FnMut(&str),
    ) -> Option<Acts> {
        let model = self.source(name, say)?;
        let turns = TURNS.map(|name| self.act(&model, |s| s.is_always && s.name == name, say));
        let has_a_role = wishes.iter().any(|wish| matches!(wish, Wish::Act(_)));
        if !has_a_role && turns.iter().all(Option::is_none) {
            return None;
        }
        let mut named = HashMap::new();
        for wish in wishes {
            let name = match wish {
                Wish::Skin(_) | Wish::Body(..) | Wish::Hold(_) => continue,
                Wish::Movement(name) => String::from_utf8_lossy(name).into_owned(),
                Wish::Walk => WALK.to_owned(),
                Wish::Act(name) => name.clone(),
            };
            // A name of a sequence, or else what the sequence shows (`acting.md`, 2.2).
            let word = name.strip_prefix("act_").unwrap_or(&name);
            let activity = format!("act_{word}");
            let own = self.act(&model, |s| s.name == name.as_bytes(), say);
            let is_meant = |s: &Sequence| s.weight > 0 && s.activity == activity.as_bytes();
            let own = own.or_else(|| self.act(&model, is_meant, say));
            // Soldiers can only go with a rifle in their hands. For others that is the same run.
            let with_rifle = format!("{activity}_rifle");
            let is_near = |s: &Sequence| s.weight > 0 && s.activity == with_rifle.as_bytes();
            let own = own.or_else(|| self.act(&model, is_near, say));
            named.extend(own.map(|own| (name, own)));
        }
        let point = |name: &str| {
            let point = model.rig.points.iter().find(|point| point.name == name)?;
            Some((point.bone, from_rows(point.place)))
        };
        Some(Acts {
            named,
            turns,
            eyes: point(EYES),
            mouth: point(MOUTH),
            reach: [Vec3::ZERO; 2],
        })
    }

    /// What always lies on the poses of a model, if there is anything.
    pub fn always(&mut self, name: &GamePath) -> Option<Own> {
        let model = self.source(name, &mut |_| {})?;
        self.act(&model, |sequence| sequence.is_always, &mut |_| {})
    }

    /// What turns the parts of a model for the values of its parameters, by their names: all of it
    /// always lies on its pose.
    pub fn dials(&mut self, name: &GamePath) -> Vec<Dial> {
        let Some(model) = self.source(name, &mut |_| {}) else {
            return Vec::new();
        };
        let all = model.rig.sequences.iter().chain(&model.rig.additions);
        // The mine that jumps has only one sequence, and that is what its parameter turns.
        let is_only = model.rig.sequences.len() == 1;
        let all = all.filter(|(_, own)| (own.is_always || is_only) && !own.parameter.is_empty());
        let all: Vec<_> = all.map(|(number, own)| (*number, &own.parameter)).collect();
        let dials = all.into_iter().filter_map(|(number, parameter)| {
            let numbers = (0..model.rig.bones.len()).map(Some).collect::<Vec<_>>();
            Some(Dial {
                parameter: String::from_utf8_lossy(parameter).into_owned(),
                own: Own {
                    act: self.read_act(&model, number, 0, &mut { MOST_JOINTS }, &mut |_| {})?,
                    numbers: numbers.into(),
                },
            })
        });
        dials.collect()
    }

    /// Where a point of a model is during one of its movements, and how it is turned: how many seconds that
    /// takes, and the places in its frames, never none.
    pub fn way_of(
        &mut self,
        name: &GamePath,
        movement: &str,
        point: &str,
    ) -> Option<(f64, Vec<Affine3A>)> {
        let choice = Choice::Named(movement.as_bytes().to_owned());
        let pose = self
            .pose(name, &choice, false, |_| Vec::new(), &mut |_| {})
            .ok()?;
        let clip = pose.clip.filter(|_| pose.is_as_asked)?;
        let point = pose.points.iter().find(|own| own.name == point)?;
        let frames = clip.joints.chunks(pose.bones.len());
        let ways = frames.map(|joints| {
            let place = places(&pose.bones, joints.to_vec(), &[])[point.bone];
            place * from_rows(point.place)
        });
        let ways: Vec<_> = ways.collect();
        let seconds = (ways.len() - 1) as f64 / f64::from(clip.rate);
        let is_usable = (0.0..=60.0).contains(&seconds) && ways.iter().all(|way| way.is_finite());
        is_usable.then_some((seconds, ways))
    }

    fn act(
        &mut self,
        model: &Rc<Source>,
        is_wanted: impl Fn(&Sequence) -> bool,
        say: &mut impl FnMut(&str),
    ) -> Option<Own> {
        let pick = |rig: &Rig| {
            let mut all = rig.sequences.iter().chain(&rig.additions);
            all.find(|(_, sequence)| is_wanted(sequence))
                .map(|(n, _)| *n)
        };
        let (source, number) = self.search(model, pick, say)?;
        let act = self.read_act(&source, number, 0, &mut { MOST_JOINTS }, say)?;
        let numbers = source.numbers(&model.rig.bones);
        // The other way round than for clips: these go from the file to the model.
        let mut own = vec![None; source.rig.bones.len()];
        for (bone, number) in numbers.into_iter().enumerate() {
            if let Some(number) = number {
                own[number] = Some(bone);
            }
        }
        Some(Own {
            act,
            numbers: own.into(),
        })
    }

    /// `depth` counts from the sequence that somebody has asked for: its layers can have layers.
    /// `left` is what may still be read for that one, see [`MOST_JOINTS`].
    fn read_act(
        &mut self,
        source: &Rc<Source>,
        number: usize,
        depth: usize,
        left: &mut usize,
        say: &mut impl FnMut(&str),
    ) -> Option<Rc<Act>> {
        let key = (source.name.lowercase().to_owned(), number);
        if let Some(known) = self.acts.get(&key) {
            return known.clone();
        }
        let rig = &source.rig;
        let is_it = |(own, _): &&(usize, Sequence)| *own == number;
        let addition = rig.additions.iter().find(is_it);
        let (_, sequence) = addition.or_else(|| rig.sequences.iter().find(is_it))?;
        let mut say_name = |warning: &str| {
            let name = String::from_utf8_lossy(&sequence.name);
            say(&format!("{}, {name}: {warning}", source.name));
        };
        let mut track = |animation: &usize, left: &mut usize| {
            let adds = addition.is_some();
            source.track(self.game, *animation, sequence, adds, left, &mut say_name)
        };
        let before = *left;
        let columns = sequence.row.iter();
        let columns: Option<Vec<_>> = columns.map(|n| track(n, left)).collect();
        let columns = match columns {
            Some(columns) => columns,
            // Without the other directions it can still be shown.
            None => {
                *left = before;
                vec![track(&sequence.animation, left)?]
            }
        };
        let mut act = Act::new(sequence, addition.is_some(), columns);
        if let Some(grid) = sequence.aim.as_ref().filter(|_| addition.is_some()) {
            let rows = grid.rows.iter().map(|row| {
                let row = row.iter().map(|n| track(n, left));
                row.collect::<Option<Vec<_>>>()
            });
            let rows: Option<Vec<_>> = rows.collect();
            act.aim = rows.map(|rows| Aims {
                rows,
                down: grid.down,
            });
        }
        // A layer cannot contain what it is a part of, and nothing useful lies deeper.
        const DEEPEST: usize = 3;
        for layer in sequence.layers.iter().filter(|_| depth < DEEPEST) {
            let part = self.read_act(source, layer.sequence, depth + 1, left, say);
            if let Some(part) = part.filter(|part| act.has_room_for(part)) {
                act.layers.push((layer.clone(), part));
            }
        }
        let act = Some(Rc::new(act));
        // What was cut off somewhere below is only right for this depth.
        if depth == 0 || sequence.layers.is_empty() {
            self.acts.insert(key, act.clone());
        }
        act
    }

    /// The bones of a model in the pose that the map wants. `turns` gives some of them another
    /// turn in the space of the model. An error means that the model has no usable bones. If it
    /// `acts`, there is always a movement.
    pub fn pose(
        &mut self,
        name: &GamePath,
        choice: &Choice,
        acts: bool,
        turns: impl FnOnce(&[Bone]) -> Vec<(usize, Mat3)>,
        say: &mut impl FnMut(&str),
    ) -> Result<Pose, String> {
        let model = self.source(name, say);
        let model = model.ok_or("its bones cannot be used")?;
        let bones = model.rig.bones.clone();
        let own = |number: usize| {
            let mut own = model.rig.sequences.iter();
            let found = own.find(|(own, _)| *own == number);
            found.map(|(_, sequence)| (model.clone(), sequence.clone()))
        };
        let found = match choice {
            Choice::First => None,
            Choice::Calm(activities) => activities.iter().find_map(|activity| {
                let is_calm = |s: &Sequence| s.activity == *activity && s.weight > 0;
                self.find(&model, is_calm, say)
            }),
            Choice::Walk => {
                let is_walk = |s: &Sequence| s.activity == WALK.as_bytes() && s.weight > 0;
                self.find(&model, is_walk, say)
            }
            Choice::Named(wanted) => {
                let number = std::str::from_utf8(wanted).ok();
                let number = number.and_then(|number| number.trim().parse().ok());
                let shows = |s: &Sequence| s.activity == *wanted && s.weight > 0;
                let found = self
                    .find(&model, |sequence| sequence.name == *wanted, say)
                    .or_else(|| own(number?))
                    .or_else(|| self.find(&model, shows, say));
                if found.is_none() {
                    let wanted = String::from_utf8_lossy(wanted);
                    say(&format!(
                        "there is no sequence {wanted}, the first is shown"
                    ));
                }
                found
            }
        };
        let moves = matches!(choice, Choice::Named(_) | Choice::Walk) && found.is_some();
        let is_as_asked = moves;
        let moves = moves || acts;
        let clip = found.or_else(|| own(0)).map(|(source, sequence)| {
            source.clip(
                &bones,
                &sequence,
                moves,
                &mut |warning| {
                    say(&format!("{}: {warning}", source.name));
                },
                self.game,
            )
        });
        let mut clip = clip.unwrap_or_else(|| Clip {
            joints: bones.iter().map(|bone| bone.rest).collect(),
            rate: 0.0,
            loops: false,
            stretches: Vec::new(),
            events: Vec::new(),
        });
        if acts && clip.joints.len() == bones.len() {
            clip.joints.extend_from_within(..);
        }
        let turns = turns(&bones);
        let frame = |joints: &[Joint]| places(&bones, joints.to_vec(), &turns);
        let last = clip.joints.len() - bones.len();
        Ok(Pose {
            places: frame(&clip.joints[..bones.len()]),
            last_places: (last == 0 || !clip.loops).then(|| frame(&clip.joints[last..])),
            clip: (clip.joints.len() > bones.len()).then_some(clip),
            is_as_asked,
            bones,
            points: model.rig.points.clone(),
        })
    }
}

impl Source {
    fn ani(&self, animation: usize, say: &mut dyn FnMut(&str), game: &Game) -> Option<&[u8]> {
        if !self.rig.needs_ani(animation) {
            return None;
        }
        let ani = self.ani.get_or_init(|| {
            let stem = self.name.lowercase();
            let stem = stem.strip_suffix(b".mdl").unwrap_or(stem);
            let ani = GamePath::new([stem, b".ani"].concat())
                .and_then(|name| needed(game, &name, MAX_FILE))
                .and_then(|ani| self.rig.check_ani(&ani).map(|()| ani));
            ani.map_err(|reason| say(&format!(".ani: {reason}"))).ok()
        });
        ani.as_deref()
    }

    /// For each of these bones the number of that with the same name here.
    fn numbers(&self, bones: &[Bone]) -> Vec<Option<usize>> {
        let own = (0..).zip(&self.rig.bones);
        let own: HashMap<_, _> = own.map(|(n, bone)| (&bone.name, n)).collect();
        let number = |bone: &Bone| own.get(&bone.name).copied();
        bones.iter().map(number).collect()
    }

    /// The part of an animation that a sequence shows. `None` if it cannot be read.
    fn track(
        &self,
        game: &Game,
        animation: usize,
        sequence: &Sequence,
        adds: bool,
        left: &mut usize,
        say: &mut dyn FnMut(&str),
    ) -> Option<Track> {
        let (frames, rate) = self.rig.pace(animation);
        // What shows nothing by itself has only a length.
        let is_seen = sequence.weights.iter().any(|weight| *weight > 0.0);
        let wanted = if is_seen { frames } else { 1 };
        let stretches = self.rig.stretches(animation);
        let Some(rest) = left.checked_sub(wanted * self.rig.bones.len() + stretches.len()) else {
            say("its movements are too long together");
            return None;
        };
        *left = rest;
        let ani = self.ani(animation, say, game);
        let read = self.rig.frames(&self.data, ani, animation, wanted);
        let (joints, warnings) = read.map_err(|reason| say(&reason)).ok()?;
        warnings.iter().for_each(|warning| say(warning));
        let count = self.rig.bones.len();
        let is_moved = |bone: &usize| {
            let mut own = joints.iter().skip(*bone).step_by(count);
            let nothing = [0.0, 0.0, 0.0, 1.0];
            sequence.weights[*bone] > 0.0
                && (!adds || own.any(|j| j.place != [0.0; 3] || j.turn != nothing))
        };
        let bones: Vec<_> = (0..count).filter(is_moved).collect();
        let joints = if bones.is_empty() {
            Vec::new()
        } else {
            let frames = joints.chunks(count);
            frames
                .flat_map(|frame| bones.iter().map(|bone| frame[*bone]))
                .collect()
        };
        Some(Track {
            bones,
            joints,
            frames,
            rate,
            stretches: stretches.to_vec(),
        })
    }

    /// A sequence of this file for the bones of a model that uses it, only its first frame unless
    /// it moves.
    fn clip(
        &self,
        bones: &[Bone],
        sequence: &Sequence,
        moves: bool,
        say: &mut impl FnMut(&str),
        game: &Game,
    ) -> Clip {
        let animation = sequence.animation;
        let ani = self.ani(animation, say, game);
        let wanted = if moves { usize::MAX } else { 1 };
        let frames = self.rig.frames(&self.data, ani, animation, wanted);
        let joints = match frames {
            Ok((joints, warnings)) => {
                warnings.iter().for_each(|warning| say(warning));
                joints
            }
            Err(reason) => {
                say(&reason);
                self.rig.bones.iter().map(|bone| bone.rest).collect()
            }
        };
        let numbers = self.numbers(bones);
        let frames = joints.chunks(self.rig.bones.len());
        let joints = frames.flat_map(|frame| {
            let own = bones.iter().zip(&numbers);
            own.map(|(bone, number)| number.map_or(bone.rest, |number| frame[number]))
        });
        let (_, rate) = self.rig.pace(animation);
        Clip {
            joints: joints.collect(),
            rate,
            loops: sequence.loops,
            stretches: self.rig.stretches(animation).to_vec(),
            events: sequence.events.clone(),
        }
    }
}

/// Where the joints put each bone in the space of the model.
pub(crate) fn places(
    bones: &[Bone],
    mut joints: Vec<Joint>,
    turns: &[(usize, Mat3)],
) -> Vec<Affine3A> {
    let mut places: Vec<Affine3A> = Vec::with_capacity(bones.len());
    for (number, bone) in bones.iter().enumerate() {
        if let Some(helper) = &bone.helper {
            joints[number] = follow(helper, bone.rest, joints[helper.control].turn);
        }
        let joint = joints[number];
        let own =
            Affine3A::from_rotation_translation(Quat::from_array(joint.turn), joint.place.into());
        // Parents always come first.
        let parent = bone
            .parent
            .map_or(Affine3A::IDENTITY, |parent| places[parent]);
        let mut place = parent * own;
        if let Some((_, turn)) = turns.iter().find(|(bone, _)| *bone == number) {
            place.matrix3 = (*turn).into();
            // For the bones that follow this one.
            let turn = parent.matrix3.transpose() * place.matrix3;
            joints[number].turn = Quat::from_mat3a(&turn).into();
        }
        places.push(place);
    }
    places
}

/// Where a bone goes that no animation moves, such as that of a sleeve, when the bone that it follows
/// is turned like this. `docs/formats/animation.md`, 3.3.
fn follow(helper: &Helper, rest: Joint, control: [f32; 4]) -> Joint {
    let control = Quat::from_array(control);
    let weight = |sample: &Sample| {
        let way = control.conjugate() * Quat::from_array(sample.control);
        // Exact for small angles too, unlike the arc cosine.
        let angle = 2.0 * way.xyz().length().atan2(way.w.abs());
        (1.0 - angle * sample.sharpness).max(0.0)
    };
    let samples = helper.samples.iter();
    let mut parts: Vec<_> = samples.map(|own| (own.joint, weight(own))).collect();
    let sum: f32 = parts.iter().map(|(_, weight)| weight).sum();
    // What the samples leave goes to the pose at rest.
    parts.push((rest, (1.0 - sum).max(0.0)));
    let heaviest = parts.iter().max_by(|a, b| a.1.total_cmp(&b.1));
    let heaviest = heaviest.map_or(rest, |(joint, _)| *joint).turn;
    let mut place = Vec3::ZERO;
    let mut turn = Quat::from_array([0.0; 4]);
    for (joint, weight) in parts {
        place += Vec3::from(joint.place) * (weight / sum.max(1.0));
        let own = Quat::from_array(joint.turn);
        // Two quaternions stand for each turn.
        let is_near = own.dot(Quat::from_array(heaviest)) >= 0.0;
        turn += own * if is_near { weight } else { -weight };
    }
    Joint {
        place: place.into(),
        turn: turn.normalize().into(),
    }
}

/// Joints mixed by shares whose sum is 1.
pub(crate) fn blend(joints: impl Iterator<Item = (Joint, f32)>) -> Joint {
    let mut place = Vec3::ZERO;
    let mut turn = Quat::from_array([0.0; 4]);
    for (joint, share) in joints {
        place += Vec3::from(joint.place) * share;
        let own = Quat::from_array(joint.turn);
        // Two quaternions stand for each turn. The nearer one gives the shorter way.
        turn = turn + own * if turn.dot(own) < 0.0 { -share } else { share };
    }
    Joint {
        place: place.into(),
        turn: turn.normalize().into(),
    }
}

impl Clip {
    fn frames(&self, bones: usize) -> usize {
        self.joints.len() / bones
    }

    /// The joints after so many seconds, somewhere between two frames.
    pub(crate) fn at(&self, bones: usize, seconds: f64) -> Vec<Joint> {
        // The last frame of a circle is the first one again.
        let last = (self.frames(bones) - 1) as f64;
        let passed = seconds.max(0.0) * f64::from(self.rate);
        let passed = if self.loops {
            passed % last
        } else {
            passed.min(last)
        };
        let frame = passed.min(last - 1.0) as usize;
        let share = (passed - frame as f64) as f32;
        let mut frames = self.joints[frame * bones..].chunks(bones);
        let [Some(before), Some(after)] = [frames.next(), frames.next()] else {
            unreachable!("a clip has two frames or more");
        };
        let pairs = before.iter().zip(after);
        pairs
            .map(|(a, b)| blend([(*a, 1.0 - share), (*b, share)].into_iter()))
            .collect()
    }
}

impl Motion {
    pub(crate) fn new(vertices: Vec<Vertex>, bones: Vec<Bone>, clip: Clip) -> Self {
        // A vertex is never farther from a bone that it follows than at rest, and lies between
        // the places where these put it.
        let mut radii: Vec<Option<f32>> = vec![None; bones.len()];
        for vertex in &vertices {
            for (bone, _) in used(&vertex.binding, bones.len()) {
                let place = to_bone(&bones[bone]).transform_point3(vertex.position.into());
                let radius = radii[bone].get_or_insert(0.0);
                *radius = radius.max(place.length());
            }
        }
        let mut reach = [Vec3::INFINITY, Vec3::NEG_INFINITY];
        // shortcut: between two frames a bone can leave this box a little, by less than anyone
        // sees; add a margin if a movement ever turns far in one frame.
        for frame in 0..clip.frames(bones.len()) {
            let joints = &clip.joints[frame * bones.len()..][..bones.len()];
            for (place, radius) in places(&bones, joints.to_vec(), &[]).iter().zip(&radii) {
                if let Some(radius) = radius {
                    let middle = Vec3::from(place.translation);
                    reach[0] = reach[0].min(middle - *radius);
                    reach[1] = reach[1].max(middle + *radius);
                }
            }
        }
        let followed = (0..).zip(&radii).filter(|(_, radius)| radius.is_some());
        let place = |bone: usize| Vec3::from(to_bone(&bones[bone]).inverse().translation);
        let mut motion = Self {
            followed: followed.map(|(bone, _)| (bone, place(bone))).collect(),
            middle: Vec3::ZERO,
            vertices,
            bones,
            clip,
            reach,
            radii,
        };
        motion.middle = motion.middle(&motion.matrices(Affine3A::IDENTITY, 0.0));
        motion
    }

    /// The middle between the bones that vertices follow. `matrices` come from
    /// [`Self::matrices`].
    fn middle(&self, matrices: &[Matrix]) -> Vec3 {
        let places = self.followed.iter().map(|(bone, place)| {
            let place = place.extend(1.0);
            Vec3::from(matrices[*bone].map(|row| Vec4::from(row).dot(place)))
        });
        places.sum::<Vec3>() / self.followed.len().max(1) as f32
    }

    /// How far a model that stands at `place` has moved there since the start of its movement.
    pub(crate) fn way(&self, place: Affine3A, matrices: &[Matrix]) -> Vec3 {
        self.middle(matrices) - place.transform_point3(self.middle)
    }

    /// The place of a bone in the map. `matrices` come from [`Self::matrices`].
    pub(crate) fn bone(&self, number: usize, matrices: &[Matrix]) -> Affine3A {
        let [x, y, z] = matrices[number].map(Vec4::from);
        let turn = Mat3::from_cols(x.truncate(), y.truncate(), z.truncate()).transpose();
        let matrix = Affine3A::from_mat3_translation(turn, Vec3::new(x.w, y.w, z.w));
        matrix * to_bone(&self.bones[number]).inverse()
    }

    pub(crate) fn frames(&self) -> usize {
        self.clip.frames(self.bones.len())
    }

    pub fn bones(&self) -> usize {
        self.bones.len()
    }

    /// How many seconds it takes, `None` if it goes on for ever.
    pub(crate) fn length(&self) -> Option<f64> {
        (!self.clip.loops).then(|| self.round())
    }

    /// How many seconds it takes from the first to the last frame.
    pub(crate) fn round(&self) -> f64 {
        let last = self.clip.frames(self.bones.len()) - 1;
        last as f64 / f64::from(self.clip.rate)
    }

    /// Units in a second at which the feet do not slide over the floor.
    pub(crate) fn speed(&self) -> f64 {
        let end = self.clip.stretches.last();
        let way = end.map_or(0.0, |end| Vec3::from(end.place).length());
        f64::from(way) / self.round()
    }

    /// One matrix for each bone, after so many seconds, for a model that stands at `place`. One more
    /// holds in its first row how far the eyes turn: sine and cosine to the left, then down.
    pub fn matrices(&self, place: Affine3A, seconds: f64) -> Vec<Matrix> {
        let joints = self.clip.at(self.bones.len(), seconds);
        self.placed(place, &places(&self.bones, joints, &[]), [0.0; 2])
    }

    /// The same for bones that are at these places in the space of the model, and eyes that turn by
    /// these angles to the left and down.
    pub(crate) fn placed(
        &self,
        place: Affine3A,
        places: &[Affine3A],
        eyes: [f32; 2],
    ) -> Vec<Matrix> {
        let [left, down] = eyes.map(f32::sin_cos);
        let eyes = [[left.0, left.1, down.0, down.1], [0.0; 4], [0.0; 4]];
        let matrix = |(own, bone): (&Affine3A, &Bone)| {
            let matrix = place * *own * to_bone(bone);
            let rows = matrix.matrix3.transpose();
            let shift = matrix.translation;
            [
                (rows.x_axis, shift.x),
                (rows.y_axis, shift.y),
                (rows.z_axis, shift.z),
            ]
            .map(|(row, shift)| Vec3::from(row).extend(shift).into())
        };
        let bones = places.iter().zip(&self.bones).map(matrix);
        // Files have fewer bones than the shader has room for.
        let has_room = self.bones.len() < MAX_BONES;
        bones.chain(has_room.then_some(eyes)).collect()
    }
}

/// From the space of the model at rest to that of the bone.
pub(crate) fn to_bone(bone: &Bone) -> Affine3A {
    from_rows(bone.to_bone)
}

/// The bones that a vertex really follows. Numbers of bones that do not exist mean the first one.
pub(crate) fn used(binding: &Binding, bones: usize) -> impl Iterator<Item = (usize, f32)> {
    let numbers = binding.bones.map(usize::from);
    let is_wrong = numbers.iter().any(|bone| *bone >= bones);
    let binding = if is_wrong { Binding::ROOT } else { *binding };
    let pairs = binding
        .bones
        .map(usize::from)
        .into_iter()
        .zip(binding.shares);
    pairs.filter(|(_, share)| *share > 0.0)
}

impl Pose {
    /// Puts vertices from the file where the bones say.
    pub fn apply(&self, vertices: &mut [Vertex]) {
        let matrices = self.places.iter().zip(&self.bones);
        let matrices: Vec<_> = matrices
            .map(|(place, bone)| *place * to_bone(bone))
            .collect();
        for vertex in vertices {
            let (position, normal) = (Vec3::from(vertex.position), Vec3::from(vertex.normal));
            let mut place = Vec3::ZERO;
            let mut direction = Vec3::ZERO;
            for (bone, share) in used(&vertex.binding, matrices.len()) {
                place += matrices[bone].transform_point3(position) * share;
                direction += matrices[bone].transform_vector3(normal) * share;
            }
            vertex.position = place.into();
            vertex.normal = direction.normalize_or(normal).into();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Around x, in degrees.
    fn around(angle: f32) -> [f32; 4] {
        Quat::from_rotation_x(angle.to_radians()).into()
    }

    fn joint(up: f32, angle: f32) -> Joint {
        Joint {
            place: [0.0, 0.0, up],
            turn: around(angle),
        }
    }

    /// Samples with a limit of 90 degrees: the angle of the other bone, then place and angle of the
    /// own one. At rest it is 9 up and turned by 40. Checks both when the other bone is at `control`.
    #[track_caller]
    fn check(samples: &[(f32, f32, f32)], control: f32, expected: (f32, f32)) {
        let samples = samples.iter().map(|(control, up, angle)| Sample {
            sharpness: std::f32::consts::FRAC_2_PI,
            control: around(*control),
            joint: joint(*up, *angle),
        });
        let helper = Helper {
            control: 0,
            samples: samples.collect(),
        };
        let seen = follow(&helper, joint(9.0, 40.0), around(control));
        let (up, angle) = expected;
        assert!((seen.place[2] - up).abs() < 1e-4, "{seen:?}");
        let near = Quat::from_array(seen.turn).dot(Quat::from_array(around(angle)));
        assert!(near.abs() > 1.0 - 1e-6, "{seen:?} is not {angle}");
    }

    #[test]
    fn a_helper_goes_evenly_from_sample_to_sample() {
        let elbow = [(0.0, 0.0, 0.0), (-90.0, 3.0, -45.0)];
        check(&elbow, 0.0, (0.0, 0.0));
        check(&elbow, -45.0, (1.5, -22.5));
        check(&elbow, -90.0, (3.0, -45.0));
        // The same turn, written the other way.
        check(&elbow, 360.0 - 90.0, (3.0, -45.0));
    }

    #[test]
    fn the_rest_pose_gets_what_the_samples_leave() {
        let one = [(0.0, 0.0, 0.0)];
        // One third of the sample, two thirds of the rest pose.
        let (sin, cos) = 20_f32.to_radians().sin_cos();
        let angle = 2.0 * (2.0 * sin).atan2(1.0 + 2.0 * cos).to_degrees();
        check(&one, 60.0, (6.0, angle));
        check(&one, 90.0, (9.0, 40.0));
        check(&one, 170.0, (9.0, 40.0));
    }

    #[test]
    fn near_samples_share_and_leave_nothing_to_the_rest_pose() {
        check(&[(0.0, 0.0, 0.0), (30.0, 3.0, 60.0)], 15.0, (1.5, 30.0));
        // Their quaternions point away from each other, though the turns are near.
        check(
            &[(0.0, 0.0, 170.0), (30.0, 3.0, -170.0)],
            15.0,
            (1.5, 180.0),
        );
    }
}
