//! What soldiers and policemen say to each other, and when. `docs/behaviour/enemies.md`, 3.3 and 14.2; how a
//! sentence becomes words is in `docs/formats/sound.md`, 6.6.
//!
//! shortcut: of the groups of policemen those are silent for which they do nothing yet: arrests, mounted
//! guns, looks out of a cover. Give them their words together with that.

use std::collections::BTreeMap;

use glam::DVec3;
use headwater_formats::sound::{Sentence, is_group};
use headwater_world::keep;
use headwater_world::radio::{NAMES, Said, file_of, groups_of, made_of};

use super::goals::USUAL;
use super::numbers::*;
use super::police::{Does, Officer};
use super::{Enemy, Mind};
use crate::damage::{Blow, harm};
use crate::object::{Id, Kind, PLAYER};
use crate::signals::steps;
use crate::{Event, Game};

/// These are heard at once, whoever speaks.
const BREAKS_IN: [&str; 8] = [
    "pain",
    "pain_light",
    "pain_heavy",
    "on_fire",
    "die",
    "gren",
    "danger",
    "danger_vehicle",
];
/// In peace somebody says something after so many seconds.
const SILENCE: f64 = 30.0;
/// Groups of policemen.
const POLICE: &str = "metropolice_";
/// What a policeman says on his way to a point of an attack, and there.
const ATTACKS: [&str; 4] = [
    "as_adv_rally",
    "as_hit_rally",
    "as_adv_assault",
    "as_hit_assault",
];
/// What a policeman without a post says to the player who stays near him.
const MOVE_ALONG: [&str; 3] = ["move_along_a", "move_along_b", "move_along_c"];
/// A policeman tells of a new place that is farther away: 20 feet.
const FAR_PLACE: f64 = 240.0;
/// Of his health: above the first share he is hurt lightly, and below the second one badly.
const HURTS: [f64; 2] = [0.9, 0.25];
/// Units in a metre.
const METRE: f64 = 39.37;
/// Greater numbers have no words.
const GREATEST: usize = 399;
/// Squares of the map in which something is.
const SQUARES: f64 = 20.0;
/// The lowest pitch of a voice: no phrase takes longer than with it.
const LOWEST_PITCH: f64 = 0.95;

/// Seconds after which a squad says something of this kind again: the tables in 14.2 and 3.3.
fn pause_after(groups: &str, topic: &str) -> f64 {
    let is_police = groups == POLICE;
    match topic {
        "pain" | "pain_light" | "pain_heavy" | "on_fire" | "die" => 5.0,
        "gren" | "danger" | "danger_vehicle" if is_police => DANGER_LASTS,
        "playerhit" if is_police => 30.0,
        "flank" | "go_alert" if !is_police => 25.0,
        "so_begin" | "so_end" => 25.0,
        _ if ATTACKS.contains(&topic) => 25.0,
        "lost_short" | "lost_long" => 30.0,
        "kill_monst" if !is_police => 30.0,
        // Each of these answers something that has its own pause, or comes in a fixed order.
        _ if topic.contains("answer") || topic.contains("clear") => 0.0,
        _ if topic.starts_with("move_along") || topic.starts_with("back_up") => 0.0,
        "activate_baton" | "deactivate_baton" => 0.0,
        "quest" | "check" => 30.0,
        _ if topic.starts_with("idle") => 30.0,
        // Only once.
        "last_of_squad" | "player_dead" => 1e9,
        _ => 15.0,
    }
}

/// The same thing has another name for policemen.
fn topic_of(groups: &str, topic: &str) -> String {
    match topic {
        "danger_vehicle" if groups != POLICE => "danger".to_owned(),
        "alert_vehicle" if groups != POLICE => "alert".to_owned(),
        _ if groups != POLICE => topic.to_owned(),
        "alert" => "monst_player".to_owned(),
        "alert_vehicle" => "monst_player_vehicle".to_owned(),
        "gren" => "danger_gren".to_owned(),
        "player_dead" => "kill_player".to_owned(),
        _ => topic.to_owned(),
    }
}

/// What it says about somebody who is not the player.
fn sort_of(class: &str) -> &'static str {
    match class {
        class if class.starts_with("npc_antlion") => "monst_bugs",
        class if class.starts_with("npc_headcrab") => "monst_parasites",
        class if class.contains("zombie") => "monst_zombies",
        class if class.starts_with("npc_citizen") => "monst_citizens",
        class if class.starts_with("npc_alyx") => "monst_character",
        "npc_barney" | "npc_monk" | "npc_eli" | "npc_mossman" | "npc_dog" => "monst_character",
        _ => "monst",
    }
}

/// What has been said by radio in this map.
#[derive(Default)]
pub struct Radios {
    /// By the name of the squad. Whoever has none talks to himself, under his number.
    squads: BTreeMap<String, Talk>,
    /// What everybody calls himself: a name and a number.
    names: BTreeMap<Id, [usize; 2]>,
    /// By group of words: the one for the whole map, or how many have been used.
    chosen: BTreeMap<String, usize>,
    /// From this step on a policeman can tease the player again.
    teases: u64,
}
keep!(struct Radios { squads, names, chosen, teases });

impl Radios {
    /// Whoever has no squad has only talked to himself, and is gone now.
    pub fn fall_silent(&mut self, id: Id) {
        self.squads.remove(&alone(id));
    }
}

/// Under this name somebody without a squad talks.
fn alone(id: Id) -> String {
    format!("#{id}")
}

#[derive(Default)]
struct Talk {
    speaker: Id,
    /// The step in which the last phrase is over.
    ends: u64,
    /// The last step in which there was a foe or something to say, and in which one of them saw a foe.
    rests: u64,
    seen: u64,
    /// By topic: from which step on it can be said again, and which sentence it was.
    said: BTreeMap<String, (u64, usize)>,
    /// Who says what as soon as nobody speaks.
    next: Option<(Id, String)>,
    /// What they have said about how long they have not seen him: for a while, and longer.
    lost: [bool; 2],
    /// Who of them has died last.
    fallen: Option<Id>,
}
keep!(struct Talk { speaker, ends, rests, seen, said, next, lost, fallen });

/// How everything was for somebody when he last thought about what to say.
#[derive(Default)]
pub struct Noted {
    /// Whom he has seen.
    foe: Option<Id>,
    /// He goes after something that he has heard.
    hears: bool,
    has_turn: bool,
    does: Does,
    /// How far he is in an attack, from 1 on, and whether the map has told him to hold a place.
    attacks: usize,
    defends: bool,
    /// What he has done to the player in this burst.
    harm: f64,
    /// He has told that he is hurt lightly, and badly.
    pains: [bool; 2],
    /// Since when the player has been too near, or since the last word about that.
    near: Option<u64>,
    /// How many words that were, and when the player was near last.
    words: (usize, u64),
}
keep!(struct Noted { foe, hears, has_turn, does, attacks, defends, harm, pains, near, words });

/// The place in the group of numbers of each word that a number takes.
fn spelled(number: usize) -> Vec<usize> {
    let number = number.min(GREATEST);
    let (hundreds, rest) = (number / 100, number % 100);
    let mut words = Vec::new();
    if hundreds > 0 {
        words.push(27 + hundreds);
    }
    match rest {
        0 if hundreds > 0 => {}
        0..=20 => words.push(rest),
        _ => {
            words.push(18 + rest / 10);
            if rest % 10 > 0 {
                words.push(rest % 10);
            }
        }
    }
    words
}

impl Game {
    /// Somebody with a radio tells the others what he does and sees.
    pub(super) fn talk_over(&mut self, id: Id, enemy: &Enemy, officer: &mut Officer) {
        let Some(groups) = groups_of(enemy.breed.class).filter(|_| enemy.corpse.is_none()) else {
            return;
        };
        let is_police = groups == POLICE;
        let near = officer.comes_to();
        let (does, has_turn, is_burst_over) = (officer.does, officer.has_turn, officer.left == 0);
        let mut noted = std::mem::take(&mut officer.noted);
        let squad = &enemy.squad;
        let has_begun = std::mem::replace(&mut noted.does, does) != does;
        self.talk_of_foe(id, enemy, &mut noted, (is_burst_over, has_turn, near));
        // A soldier says such things at other times.
        if is_police {
            if has_begun {
                self.tell_deed(id, enemy, officer);
            }
            let attacks = officer
                .attack
                .as_ref()
                .map_or(0, |attack| attack.progress());
            if std::mem::replace(&mut noted.attacks, attacks) != attacks && attacks > 0 {
                self.say_soon(id, squad, ATTACKS[attacks - 1]);
            }
            self.mind_player(id, squad, &mut noted);
            let defends = officer.manner != USUAL;
            if std::mem::replace(&mut noted.defends, defends) != defends {
                self.say_soon(id, squad, if defends { "so_begin" } else { "so_end" });
            }
        }
        officer.noted = noted;
    }

    /// Before the flight: the player gets on the nerves of a policeman who has no post.
    fn mind_player(&mut self, id: Id, squad: &str, noted: &mut Noted) {
        let own = self.objects[&id].place.translation;
        let has_post = self.persons.get(&id).is_some_and(|own| own.post.is_some());
        let is_near = own.distance(self.player_feet) < PERSONAL_SPACE;
        if has_post || !is_near || !self.is_innocent() || self.is_dead() {
            noted.near = None;
            if self.now >= noted.words.1 + steps(FORGIVES_AFTER) {
                noted.words.0 = 0;
            }
            return;
        }
        noted.words.1 = self.now;
        let since = *noted.near.get_or_insert(self.now);
        let word = MOVE_ALONG.get(noted.words.0);
        let is_annoyed = self.was_annoyed(id);
        let word = word.filter(|_| is_annoyed || self.now >= since + steps(MINDS_EVERY));
        if let Some(word) = word {
            noted.near = Some(self.now);
            noted.words.0 += 1;
            self.radio(id, squad, word);
        }
    }

    /// Whether the player passes by a policeman who does not look for anybody, and is seen.
    fn passes_by(&self, id: Id, enemy: &Enemy) -> bool {
        let own = self.objects[&id].place.translation;
        let range = PERSONAL_SPACE..TEASES_WITHIN;
        self.is_innocent()
            && !self.is_dead()
            && self.now >= self.radios.teases
            && range.contains(&own.distance(self.player_feet))
            && self.is_visible(self.eyes_of(id, enemy), self.player_eyes)
    }

    /// He begins to do something else.
    fn tell_deed(&mut self, id: Id, enemy: &Enemy, officer: &Officer) {
        let own = self.objects[&id].place.translation;
        let topic = match officer.does {
            Does::Deploys => "deploy_manhack",
            Does::Moves if officer.place.distance(own) > FAR_PLACE => "flank",
            _ => return,
        };
        self.say_soon(id, &enemy.squad, topic);
    }

    /// Until when somebody of this squad speaks, if he does.
    pub(super) fn speaks_until(&self, id: Id, squad: &str) -> Option<u64> {
        let talk = if squad.is_empty() {
            self.radios.squads.get(&alone(id))?
        } else {
            self.radios.squads.get(squad)?
        };
        (talk.speaker == id && self.now < talk.ends).then_some(talk.ends)
    }

    fn talk_of_foe(
        &mut self,
        id: Id,
        enemy: &Enemy,
        noted: &mut Noted,
        (is_burst_over, has_turn, near): (bool, bool, f64),
    ) {
        let squad = &enemy.squad;
        let hits = self.events.iter().filter_map(|(who, event)| match event {
            Event::Hurt(blow) if *who == PLAYER && blow.by == id => Some(blow),
            _ => None,
        });
        let hits = hits.filter(|blow| blow.kind & harm::BULLET != 0);
        noted.harm += hits.map(|blow| blow.amount).sum::<f64>();
        if is_burst_over && std::mem::take(&mut noted.harm) >= HARMED_BADLY {
            self.radio(id, squad, "playerhit");
        }

        let talk = self.talk(id, squad);
        if let Some((_, topic)) = talk.next.take_if(|(who, _)| *who == id) {
            self.say_soon(id, squad, &topic);
        }
        let hears = enemy.senses.lead.is_some();
        let has_heard = hears && !std::mem::replace(&mut noted.hears, hears);
        noted.hears = hears;
        let Some(foe) = enemy.senses.foe else {
            let was_there = noted.foe.take().is_some();
            noted.has_turn = false;
            let mut mates = self.with_radio(id, squad);
            let is_last = mates.all(|(_, mate)| mate.senses.foe.is_none());
            drop(mates);
            if has_heard && !was_there {
                self.radio(id, squad, "heard_something");
            }
            if was_there && is_last && hears {
                self.miss(id, squad);
                // Policemen have such a group too, but its authors say that they do not use it.
                if groups_of(enemy.breed.class) != Some(POLICE) {
                    self.say_soon(id, squad, "go_alert");
                }
            } else if was_there && self.is_dead() {
                self.radio(id, squad, "player_dead");
            }
            if noted.does == Does::Ready && !hears {
                self.pass_time(id, enemy);
            }
            return;
        };
        let now = self.now;
        let talk = self.talk(id, squad);
        (talk.rests, talk.seen) = (now, talk.seen.max(foe.seen));
        if foe.is_seen {
            let was_lost = std::mem::take(&mut talk.lost)[0];
            let is_new = noted.foe.replace(foe.id) != Some(foe.id);
            if was_lost {
                self.radio(id, squad, "refind_enemy");
            } else if is_new {
                let class = self.objects.get(&foe.id).map(|object| &object.class[..]);
                let topic = class.filter(|_| foe.id != PLAYER).map_or("alert", sort_of);
                let is_riding = foe.id == PLAYER && self.ride.is_some();
                let topic = if is_riding { "alert_vehicle" } else { topic };
                self.radio(id, squad, topic);
            }
        } else {
            self.miss(id, squad);
        }
        if has_turn && !std::mem::replace(&mut noted.has_turn, has_turn) {
            self.radio(id, squad, "announce");
        }
        noted.has_turn = has_turn;
        let distance = self.objects[&id].place.translation.distance(foe.place);
        // Not always the same one.
        let has_spoken = self.talk(id, squad).speaker == id;
        if foe.is_seen
            && distance < near
            && (!has_spoken || self.with_radio(id, squad).next().is_none())
        {
            self.radio(id, squad, "assault");
        }
    }

    /// Tells once for how long none of them has seen their foe.
    fn miss(&mut self, id: Id, squad: &str) {
        let now = self.now;
        for (which, topic) in ["lost_short", "lost_long"].into_iter().enumerate() {
            let talk = self.talk(id, squad);
            let is_time = now >= talk.seen + steps(LOST_FOR[which]);
            if is_time && !std::mem::replace(&mut talk.lost[which], true) {
                self.say_soon(id, squad, topic);
            }
        }
    }

    /// Nothing happens.
    fn pass_time(&mut self, id: Id, enemy: &Enemy) {
        // Our own: up to this much longer, or all squads of a map would speak in the same moment.
        let longer = f64::from(id % 8);
        if self.now < self.talk(id, &enemy.squad).rests + steps(SILENCE + longer) {
            return;
        }
        let other = self.with_radio(id, &enemy.squad).map(|(mate, _)| mate);
        let other = other.filter(|mate| !self.is_led(*mate)).min();
        let mut topics = [["idle", ""], ["quest", "answer"], ["check", "clear"]]
            .map(|own| own.map(str::to_owned));
        if groups_of(enemy.breed.class) == Some(POLICE) {
            // Whether the player is wanted by now.
            let end = if self.is_innocent() { "" } else { "_cr" };
            topics = [
                ["idle", ""],
                ["idle_quest", "idle_answer"],
                ["idle_check", "idle_clear"],
            ]
            .map(|own| own.map(|topic| format!("{topic}{end}")));
        }
        let what = (self.random() * 3.0) as usize;
        let [topic, answer] = &topics[if other.is_some() { what } else { 0 }];
        if groups_of(enemy.breed.class) == Some(POLICE) && self.passes_by(id, enemy) {
            self.radios.teases = self.now + steps(TEASES_EVERY);
            self.talk(id, &enemy.squad).rests = self.now;
            self.radio(id, &enemy.squad, "idle_harass_player");
            return;
        }
        self.radio(id, &enemy.squad, topic);
        let now = self.now;
        let talk = self.talk(id, &enemy.squad);
        // Also if the game has no words for it.
        talk.rests = now;
        if let Some(other) = other.filter(|_| topic != &topics[0][0]) {
            talk.next = Some((other, answer.clone()));
        }
    }

    /// Somebody with a radio is hurt, and has this share of his health left.
    pub(super) fn cry(&mut self, id: Id, enemy: &mut Enemy, blow: &Blow, share: f64) {
        let Some(groups) = groups_of(enemy.breed.class) else {
            return;
        };
        let by_hand = blow.by == PLAYER && self.flies_from_hand();
        let Mind::Police(officer) = &mut enemy.mind else {
            return;
        };
        let mut is_new = |which: usize| !std::mem::replace(&mut officer.noted.pains[which], true);
        let topic = match blow.kind {
            _ if groups != POLICE => "pain",
            kind if kind & harm::FIRE != 0 => "on_fire",
            kind if kind & harm::CRUSH != 0 && by_hand => "hit_by_physobject",
            _ if share > HURTS[0] && is_new(0) => "pain_light",
            _ if share < HURTS[1] && is_new(1) => "pain_heavy",
            _ => "pain",
        };
        self.radio(id, &enemy.squad, topic);
    }

    /// Somebody dies. His squad and whoever has killed him have something to say about it.
    pub(super) fn report_death(&mut self, id: Id, enemy: &Enemy, by: Id, is_silent: bool) {
        if by != id
            && let Some((groups, squad)) = self.radio_of(by)
        {
            let sort = sort_of(enemy.breed.class);
            let topic = match sort {
                "monst" => "kill_monst".to_owned(),
                _ if groups != POLICE => "kill_monst".to_owned(),
                sort => sort.replace("monst", "kill"),
            };
            self.say_soon(by, &squad, &topic);
        }
        if enemy.breed.class == "npc_manhack" {
            // shortcut: nobody knows whose it was. Take the one who has let it go if two of a squad do so.
            let whose = self.with_radio(id, &enemy.squad).next().map(|(who, _)| who);
            if let Some(whose) = whose {
                self.say_soon(whose, &enemy.squad, "manhack_killed");
            }
        }
        if groups_of(enemy.breed.class).is_none() {
            return;
        }
        let place = self.objects[&id].place.translation;
        let mates = self.with_radio(id, &enemy.squad);
        let mut mates: Vec<_> = mates
            .map(|(mate, own)| (self.objects[&mate].place.translation, mate, own))
            .collect();
        mates.sort_by(|a, b| a.0.distance(place).total_cmp(&b.0.distance(place)));
        let chest = place + DVec3::Z * enemy.breed.body.height * CHEST;
        let next = match &mates[..] {
            [] => None,
            [(_, last, _)] => Some((*last, "last_of_squad")),
            _ => {
                let mut mates = mates.iter();
                let sees = mates.find(|(.., own)| self.is_visible(self.eyes_of(id, own), chest));
                sees.map(|(_, mate, _)| (*mate, "man_down"))
            }
        };
        if !is_silent {
            self.radio(id, &enemy.squad, "die");
        }
        let talk = self.talk(id, &enemy.squad);
        talk.fallen = Some(id);
        if let Some((mate, topic)) = next {
            talk.next = Some((mate, topic.to_owned()));
        }
    }

    /// The groups and the squad of somebody who lives. `None` for whoever has no radio.
    fn radio_of(&self, id: Id) -> Option<(&'static str, String)> {
        let Kind::Enemy(own) = &self.objects.get(&id)?.kind else {
            return None;
        };
        let groups = groups_of(own.breed.class).filter(|_| own.corpse.is_none())?;
        Some((groups, own.squad.clone()))
    }

    /// The others of a squad who live and have a radio.
    fn with_radio<'a>(&'a self, id: Id, squad: &'a str) -> impl Iterator<Item = (Id, &'a Enemy)> {
        let others = self.people.iter().copied();
        others.filter_map(move |other| {
            let Kind::Enemy(own) = &self.objects[&other].kind else {
                return None;
            };
            let is_mate = other != id && !squad.is_empty() && own.squad == squad;
            let has_radio = is_mate && groups_of(own.breed.class).is_some();
            has_radio.then_some((other, &**own))
        })
    }

    fn talk(&mut self, id: Id, squad: &str) -> &mut Talk {
        let own = if squad.is_empty() {
            alone(id)
        } else {
            squad.to_owned()
        };
        self.radios.squads.entry(own).or_default()
    }

    /// The same for those who do not think in here: people at a post, or with a baton.
    pub(crate) fn speak(&mut self, id: Id, topic: &str) {
        if let Some((_, squad)) = self.radio_of(id) {
            self.say_soon(id, &squad, topic);
        }
    }

    /// Now, or as soon as the others are silent.
    pub(super) fn say_soon(&mut self, id: Id, squad: &str, topic: &str) {
        let now = self.now;
        let talk = self.talk(id, squad);
        if now < talk.ends && !BREAKS_IN.contains(&topic) {
            talk.next = Some((id, topic.to_owned()));
        } else {
            self.radio(id, squad, topic);
        }
    }

    /// Somebody says something, if nobody of his squad speaks and none of them has just said the same. Whoever
    /// has no radio is silent.
    pub(super) fn radio(&mut self, id: Id, squad: &str, topic: &str) {
        let now = self.now;
        let class = self.objects.get(&id).map_or("", |own| &own.class);
        let Some(groups) = groups_of(class) else {
            return;
        };
        let group = format!("{groups}{}", topic_of(groups, topic));
        let count = self.timing.radio.sentences.group(&group).len();
        let talk = self.talk(id, squad);
        let last = talk.said.get(topic).copied();
        let is_busy = now < talk.ends && !BREAKS_IN.contains(&topic);
        if count == 0 || is_busy || last.is_some_and(|(again, _)| now < again) {
            return;
        }
        // Another one than the last time.
        let last = last.map(|(_, number)| number).filter(|_| count > 1);
        let others = count - usize::from(last.is_some());
        let mut number = (self.random() * others as f64) as usize;
        number += usize::from(last.is_some_and(|last| number >= last));
        let sentence = self.timing.radio.sentences.group(&group)[number].clone();
        let fallen = self.talk(id, squad).fallen;
        let words = self.spell(id, &sentence, fallen);
        let seconds = words
            .iter()
            .filter_map(|word| self.timing.radio.seconds(word));
        let seconds = seconds.sum::<f64>() / LOWEST_PITCH;
        let talk = self.talk(id, squad);
        let again = now + steps(pause_after(groups, topic));
        talk.said.insert(topic.to_owned(), (again, number));
        talk.rests = now;
        let interrupted = Some(talk.speaker).filter(|other| now < talk.ends && *other != id);
        (talk.speaker, talk.ends) = (id, now + steps(seconds));
        if let Some(other) = interrupted {
            self.tell(other, Event::Hushes);
        }
        if words.is_empty() {
            return;
        }
        let caption = sentence.caption;
        let event = Event::Radios {
            group,
            words,
            caption,
            seconds,
        };
        self.tell(id, event);
    }

    /// The recordings that make up a sentence. Those that the game does not have are left out.
    fn spell(&mut self, id: Id, sentence: &Sentence, fallen: Option<Id>) -> Vec<Said> {
        let mut said = Vec::new();
        for word in &sentence.words {
            let names = if is_group(&word.name) {
                self.words_of(id, &word.name, fallen)
            } else {
                vec![word.name.clone()]
            };
            for name in names {
                said.push(Said {
                    file: file_of(&sentence.folder, &name),
                    volume: word.volume,
                    pitch: word.pitch,
                    part: word.part,
                });
            }
        }
        said.retain(|word| self.timing.radio.seconds(word).is_some());
        said
    }

    /// What takes the place of a word that stands for others.
    fn words_of(&mut self, id: Id, group: &str, fallen: Option<Id>) -> Vec<String> {
        let radio = &self.timing.radio;
        let group = &radio.local(group)[..];
        let count = |group: &str| radio.sentences.group(group).len();
        let parts = made_of(group);
        let is_own = |own: &[&str; 2]| own.contains(&group) || own[..] == *parts;
        let places: Vec<(&str, usize)> = match NAMES.iter().find(|own| is_own(own)) {
            Some(own) => {
                let who = if group.starts_with("v_whodied") {
                    fallen
                } else {
                    Some(id)
                };
                let sizes = own.map(count);
                let names = who.map(|who| self.name_of(who, sizes));
                let names = names
                    .into_iter()
                    .flat_map(|names| own.iter().copied().zip(names));
                let is_wanted = |own: &(&str, usize)| own.0 == group || !parts.is_empty();
                names.filter(is_wanted).collect()
            }
            None if !parts.is_empty() => {
                let way = self.player_feet - self.objects[&id].place.translation;
                let number = match group {
                    "v_dists" | "v_distp" => way.length() / METRE,
                    // Like a compass: from the north, which is +y, to the east.
                    "v_dirs" => way.x.atan2(way.y).to_degrees().round().rem_euclid(360.0),
                    _ => 1.0 + (self.random() * SQUARES).floor(),
                };
                let words = spelled(number.round() as usize);
                words.into_iter().map(|place| (parts[0], place)).collect()
            }
            // What these stand for nobody knows.
            None if group.starts_with("v_idied") => Vec::new(),
            None => {
                let count = count(group).max(1);
                let one = (self.random() * count as f64) as usize;
                let place = if group.starts_with("v_seq") {
                    let used = self.radios.chosen.entry(group.to_owned()).or_default();
                    *used += 1;
                    (*used - 1) % count
                } else if group.as_bytes().get(2) == Some(&b'g') {
                    *self.radios.chosen.entry(group.to_owned()).or_insert(one)
                } else {
                    one
                };
                vec![(group, place)]
            }
        };
        let words = places.into_iter().filter_map(|(group, place)| {
            let one = self.timing.radio.sentences.group(group).get(place)?;
            Some(one.words.first()?.name.clone())
        });
        words.collect()
    }

    fn name_of(&mut self, id: Id, sizes: [usize; 2]) -> [usize; 2] {
        if let Some(names) = self.radios.names.get(&id) {
            return *names;
        }
        let names = sizes.map(|size| (self.random() * size as f64) as usize);
        self.radios.names.insert(id, names);
        names
    }
}

#[cfg(test)]
mod tests {
    use super::spelled;

    /// The words are 0 to 20, 30 to 90, 100, 200 and 300.
    #[test]
    fn numbers_are_said_in_words() {
        let words: Vec<_> = (0..=20)
            .chain((30..100).step_by(10))
            .chain([100, 200, 300])
            .collect();
        let say = |number| {
            spelled(number)
                .iter()
                .map(|place| words[*place])
                .collect::<Vec<_>>()
        };
        assert_eq!(say(0), [0]);
        assert_eq!(say(20), [20]);
        assert_eq!(say(21), [20, 1]);
        assert_eq!(say(245), [200, 40, 5]);
        assert_eq!(say(300), [300]);
        assert_eq!(say(317), [300, 17]);
        assert_eq!(say(5000), [300, 90, 9]);
    }
}
