//! What the map wants of the program: saves, the end of a game that is lost, and lines of text. And when a
//! save would help nobody. `docs/behaviour/menu-saves.md`, section 3.

use glam::DVec3;
use headwater_formats::bsp::Entity;
use headwater_movement::Player;
use headwater_world::keep;

use crate::object::{Keys, Kind, Object, PLAYER, number};
use crate::signals::steps;
use crate::sounds::Event;
use crate::{Game, Id};

/// Whoever falls faster, in units per second, may not survive that.
const FALLS_FAST: f64 = 400.0;
/// A save has to wait for so many seconds until a fall is over, until somebody lets the player go or there
/// is air again, and until something has exploded (3.3).
const FALL: f64 = 5.0;
const GRIP: f64 = 10.0;
const FUSE: f64 = 3.0;
/// Whoever is killed within this time where they stand is as good as dead, in seconds.
const DOOMED: f64 = 5.0;

/// `logic_autosave`, and the same of `trigger_autosave`.
pub struct Autosave {
    /// Nobody with less health is saved, neither at the beginning nor after the danger.
    least: f64,
    commits: f64,
    /// Seconds that the player has to survive before the save counts, 0 for none.
    danger: f64,
}
keep!(struct Autosave { least, commits, danger });

/// The map wants a save.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Ask {
    /// It counts only if the player lives for so many seconds more, and has so much health then.
    pub danger: Option<[f64; 2]>,
}

/// `player_loadsaved`: the picture gets dark, and then the last save is loaded.
#[derive(Clone, Copy, Debug)]
pub struct Defeat {
    /// The step of the signal, 0 before.
    since: u64,
    /// In seconds after it: when it is dark, and when a save is loaded.
    dark: f64,
    loads: f64,
    /// Red, green, blue and how opaque, up to 1.
    color: [f64; 4],
}
keep!(struct Defeat { since, dark, loads, color });

/// Why this is no moment for a save.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hindrance {
    /// The game is over here, one way or the other.
    End,
    /// It passes, or is given up after so many seconds.
    Passes(f64),
    /// The same, but whoever asks for a save by a key gets one.
    OnlyForMaps(f64),
}

/// All that the player hears of this.
pub const SOUNDS: [&str; 1] = [DENIES];
const DENIES: &str = "HL2Player.UseDeny";

impl Autosave {
    pub fn new(entity: &Entity) -> Self {
        let number = |key: &str| entity.number(key).unwrap_or_default().max(0.0);
        Self {
            least: number("MinimumHitPoints"),
            commits: number("MinHitPointsToCommit"),
            danger: number("DangerousTimer"),
        }
    }
}

impl Defeat {
    pub fn new(entity: &Entity) -> Self {
        let number = |key: &str| entity.number(key).unwrap_or_default().max(0.0);
        let [r, g, b] = entity.numbers::<3>("rendercolor").unwrap_or_default();
        let color = [
            f64::from(r),
            f64::from(g),
            f64::from(b),
            number("renderamt"),
        ];
        Self {
            since: 0,
            // It always stays dark until then: `holdtime` ends within the last fraction of a second.
            dark: number("duration"),
            loads: number("loadtime"),
            color: color.map(|part| (part / 255.0).clamp(0.0, 1.0)),
        }
    }
}

impl Game {
    /// Returns `false` for signals that such a thing does not know.
    pub(crate) fn tell_autosave(
        &mut self,
        own: &mut Autosave,
        input: &str,
        parameter: &str,
    ) -> bool {
        match input {
            "setminhitpointsthreshold" => own.least = number(parameter).unwrap_or_default(),
            "save" => _ = self.ask_for_save(own),
            "savedangerous" => {
                let danger = number(parameter).unwrap_or_default().max(0.0);
                self.ask_for_save(&Autosave { danger, ..*own });
            }
            _ => return false,
        }
        true
    }

    /// Whether the player has enough health for that.
    pub(crate) fn ask_for_save(&mut self, own: &Autosave) -> bool {
        let has_enough = self.kit.health >= own.least;
        if has_enough {
            let danger = (own.danger > 0.0).then_some([own.danger, own.commits]);
            // Of two in the same step the one without conditions counts.
            let is_sure = self.asks.is_some_and(|ask| ask.danger.is_none());
            self.asks = Some(Ask {
                danger: danger.filter(|_| !is_sure),
            });
        }
        has_enough
    }

    pub(crate) fn lose_game(&mut self, own: Defeat) {
        let since = self.now;
        self.defeat.get_or_insert(Defeat { since, ..own });
    }

    /// Whether nobody listens to the keys of the player any more.
    pub(crate) fn is_helpless(&self) -> bool {
        self.is_dead() || self.defeat.is_some()
    }

    /// Whether the last save has to be loaded now, because the map says that the game is lost.
    pub fn is_lost(&self) -> bool {
        let ends = |own: &Defeat| self.now >= own.since + steps(own.loads);
        self.defeat.as_ref().is_some_and(ends)
    }

    /// What lies over the picture then: red, green, blue and how opaque, up to 1.
    pub fn darkness(&self) -> Option<[f64; 4]> {
        let own = self.defeat.as_ref()?;
        let passed = crate::seconds(self.now - own.since);
        let [r, g, b, alpha] = own.color;
        Some([r, g, b, alpha * (passed / own.dark.max(1e-3)).min(1.0)])
    }

    /// The player hears in the next step that something is not possible.
    pub fn deny(&mut self) {
        self.is_denied = true;
    }

    pub(crate) fn tell_denied(&mut self) {
        if std::mem::take(&mut self.is_denied) {
            self.tell(PLAYER, Event::Plays(DENIES.to_owned()));
        }
    }

    /// Why this is no moment for a save, if it is none.
    /// shortcut: the scene of `d1_trainstation_04` that ends with a blow is not known here. No map asks
    /// for a save there, and one by a key leads back into the scene.
    pub fn hindrance(&self, player: &Player) -> Option<Hindrance> {
        if self.is_helpless() || self.exit.is_some() || self.is_doomed() {
            return Some(Hindrance::End);
        }
        if self.gaze.is_some() || self.intro().is_some() || self.is_veiled() {
            return Some(Hindrance::Passes(f64::INFINITY));
        }
        if player.velocity().z < -FALLS_FAST && !player.is_flying() {
            return Some(Hindrance::Passes(FALL));
        }
        if self.leaders.contains_key(&PLAYER) || self.breath.air <= 0.0 {
            return Some(Hindrance::Passes(GRIP));
        }
        let middle = player.feet().midpoint(player.eyes());
        self.is_mined(middle)
            .then_some(Hindrance::OnlyForMaps(FUSE))
    }

    /// Whether the player stands in something that kills within a few seconds.
    fn is_doomed(&self) -> bool {
        let triggers = self.acting.iter().filter_map(|id| self.objects.get(id));
        let harm = triggers.filter_map(|object| match &object.kind {
            Kind::Trigger(trigger) => trigger.harm_until(self.now, self.now + steps(DOOMED)),
            _ => None,
        });
        // Not less than usual: some kinds of harm are as bad for everybody.
        let share = self
            .difficulty
            .share_for_player(0, &self.arms.skill)
            .max(1.0);
        harm.sum::<f64>() * share >= self.kit.health && !self.is_player_safe()
    }

    /// Whether something is about to explode that reaches this place.
    fn is_mined(&self, place: DVec3) -> bool {
        let reaches = |(id, object): (&Id, &Object)| {
            let radius = match &object.kind {
                Kind::Grenade(grenade) => Some(grenade.charge.radius),
                _ if self.burning.contains_key(id) => {
                    let bursts = self.toughness(*id).map(|own| own.bursts);
                    bursts.map(|[_, radius]| radius)
                }
                _ => None,
            };
            radius.is_some_and(|radius| object.place.translation.distance(place) < radius)
        };
        self.objects.iter().any(reaches)
    }

    /// `ShowMessage` of `env_message`: what the text of this name says.
    pub(crate) fn show_text(&mut self, id: Id, name: &str) {
        self.tell(id, Event::Titled(name.to_owned()));
    }
}
