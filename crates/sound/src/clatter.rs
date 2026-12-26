//! Things that hit something or slide over it. `docs/behaviour/sound.md`, 6.6.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::rc::Rc;

use headwater_game::{Game, Id, Touch};
use headwater_movement::TICK;

use crate::decisions::{
    LOUDEST_SCRAPE, MOST_HITS, MOST_SCRAPES, QUIET_AFTER_FALL, QUIET_AFTER_HIT, SCRAPE_CHANGE,
    SCRAPES_AFTER, SETTLING, SO_MUCH_LOUDER,
};
use crate::floors::Floors;
use crate::library::{Cue, Library};
use crate::stage::{Place, Source, Stage, Start, VoiceId};

/// Keys of the sounds of a kind of surface, for something hard, soft, rough and smooth.
const SOUNDS: [&str; 4] = ["impacthard", "impactsoft", "scraperough", "scrapesmooth"];

struct Kind {
    /// In the order of [`SOUNDS`]. Only those of things that can move are there.
    cues: [Option<Rc<Cue>>; 4],
    /// What it is for others.
    hardness: f64,
    roughness: f64,
    /// From where on others are hard and rough for it.
    hard_from: f64,
    rough_from: f64,
    /// Slower than this nothing is hard for it.
    hard_speed: f64,
}

impl Kind {
    fn new(name: &str, is_of_thing: bool, library: &mut Library) -> Self {
        let own = &library.surfaces;
        let number = |key, usual| own.number(name, key).unwrap_or(usual);
        let [hardness, roughness] =
            ["audiohardnessfactor", "audioroughnessfactor"].map(|key| number(key, 1.0));
        let [hard_from, rough_from] =
            ["impacthardthreshold", "scraperoughthreshold"].map(|key| number(key, 0.5));
        let hard_speed = number("audiohardminvelocity", 0.0);
        let names = SOUNDS.map(|key| own.text(name, key).filter(|_| is_of_thing));
        let names = names.map(|name| name.map(str::to_owned));
        Self {
            cues: names.map(|name| library.cue(&name?)),
            hardness,
            roughness,
            hard_from,
            rough_from,
            hard_speed,
        }
    }

    fn hit(&self, other: &Self, speed: f64) -> Option<&Rc<Cue>> {
        let is_hard = other.hardness >= self.hard_from && speed >= self.hard_speed;
        self.cues[usize::from(!is_hard)].as_ref()
    }

    fn scrape(&self, other: &Self) -> Option<&Rc<Cue>> {
        let is_rough = other.roughness >= self.rough_from;
        self.cues[2 + usize::from(!is_rough)].as_ref()
    }
}

/// A thing that slides, or has done so a moment ago.
#[derive(Default)]
struct Scrape {
    voice: Option<VoiceId>,
    /// Seconds that it has slid without a pause.
    slid: f64,
    volume: f64,
}

pub struct Clatters {
    floors: Rc<Floors>,
    /// By the name of the surface.
    kinds: HashMap<String, Kind>,
    /// Until when each thing makes only sounds that are much louder than this one.
    hits: BTreeMap<Id, (f64, f64)>,
    scrapes: BTreeMap<Id, Scrape>,
}

impl Clatters {
    pub fn new(floors: Rc<Floors>, library: &mut Library) -> Self {
        let of_things: HashSet<_> = floors.of_things().collect();
        let names: HashSet<_> = floors.names().collect();
        let kinds = names.into_iter().map(|name| {
            let kind = Kind::new(name, of_things.contains(name), library);
            (name.to_owned(), kind)
        });
        Self {
            kinds: kinds.collect(),
            hits: BTreeMap::new(),
            scrapes: BTreeMap::new(),
            floors,
        }
    }

    pub fn tick(&mut self, stage: &mut Stage, game: &Game) {
        let now = game.time(1.0);
        // Things still find their places.
        if now >= SETTLING {
            self.hit(stage, game, now);
            self.scrape(stage, game);
        }
    }

    /// The kinds of a thing and of what it touches.
    fn both(&self, entity: usize, touch: &Touch, game: &Game) -> Option<[&Kind; 2]> {
        let own = self.kinds.get(self.floors.of_thing(entity))?;
        let other = match touch.other {
            Some(other) => self.floors.of_thing(other),
            None => self.floors.wall(game, touch.at, touch.towards),
        };
        Some([own, self.kinds.get(other)?])
    }

    fn hit(&mut self, stage: &mut Stage, game: &Game, now: f64) {
        self.hits.retain(|_, (until, _)| now < *until);
        let mut heard = Vec::new();
        for own in &game.clatter {
            let Some(touch) = &own.hit else {
                continue;
            };
            let volume = touch.loudness();
            let last = self.hits.get(&own.id);
            if last.is_some_and(|(_, last)| volume < last * SO_MUCH_LOUDER) {
                continue;
            }
            let both = self.both(own.entity, touch, game);
            if let Some(cue) = both.and_then(|[kind, other]| kind.hit(other, touch.speed)) {
                let loudness = volume * stage.share_at(cue.attenuation(), touch.at);
                heard.push((loudness, volume, own, touch.at, cue.clone()));
            }
        }
        heard.sort_by(|a, b| b.0.total_cmp(&a.0));
        for (_, volume, own, at, cue) in heard.into_iter().take(MOST_HITS) {
            let pause = if own.is_fallen {
                QUIET_AFTER_FALL
            } else {
                QUIET_AFTER_HIT
            };
            self.hits.insert(own.id, (now + pause, volume));
            let start = Start {
                volume,
                adds: true,
                ..Start::new(&cue, Source::Thing(own.id), Place::Point(at))
            };
            stage.start(start, game);
        }
    }

    fn scrape(&mut self, stage: &mut Stage, game: &Game) {
        let mut scrapes = std::mem::take(&mut self.scrapes);
        let voices = scrapes.values().filter(|own| own.voice.is_some());
        let mut count = voices.count();
        let slides = game.clatter.iter();
        let slides = slides.filter_map(|own| Some((own.id, (own.entity, own.slide.as_ref()?))));
        let slides: BTreeMap<_, _> = slides.collect();
        for id in slides.keys() {
            scrapes.entry(*id).or_default();
        }
        let change = TICK.as_secs_f64() / SCRAPE_CHANGE;
        scrapes.retain(|id, own| {
            let slide = slides.get(id);
            let goal = slide.map_or(0.0, |(_, touch)| (touch.speed / LOUDEST_SCRAPE).min(1.0));
            own.slid += TICK.as_secs_f64();
            // Some sounds have no point from where on they repeat: those begin again after their end.
            let sounds = own.voice.is_some_and(|voice| stage.is_on(voice));
            if let Some((entity, touch)) = slide
                && !sounds
                && own.slid > SCRAPES_AFTER
                && (own.voice.is_some() || count < MOST_SCRAPES)
            {
                let both = self.both(*entity, touch, game);
                if let Some(cue) = both.and_then(|[kind, other]| kind.scrape(other)) {
                    let start = Start {
                        volume: own.volume,
                        adds: true,
                        ..Start::new(cue, Source::Thing(*id), Place::Point(touch.at))
                    };
                    count += usize::from(own.voice.is_none());
                    own.voice = stage.start(start, game);
                }
            }
            let Some(voice) = own.voice else {
                return slide.is_some();
            };
            own.volume += (goal - own.volume).clamp(-change, change);
            stage.set_volume(voice, own.volume);
            if let Some((_, touch)) = slide {
                stage.put(voice, touch.at);
            } else if own.volume == 0.0 {
                stage.stop(voice);
                return false;
            }
            true
        });
        self.scrapes = scrapes;
    }
}
