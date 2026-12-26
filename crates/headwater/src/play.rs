//! Turns what the user does into movement of the player, at a pace that does not depend on how
//! often pictures are drawn.

use std::collections::VecDeque;
use std::time::Duration;

use glam::{DAffine3, DVec3, Vec3};
use headwater_game::{Dust, Event, Game, Jump, Strike, Wants};
use headwater_hud::Hud;
use headwater_movement::{Controls, Landing, Numbers, PLACEHOLDERS, Player, TICK};
use headwater_sound::Sounds;
use headwater_world::decisions::DEAD_EYES;
use headwater_world::particles::{self, Source};
use headwater_world::placement::View;

use crate::captions::Captions;
use crate::keys::{Action, Key};

/// Degrees for each step of the mouse.
const MOUSE: f32 = 0.05;
/// Straight up and down would leave no way to tell where forward is.
const MAX_PITCH: f32 = 89.0;

/// A button that turns the view does so with this share of its speed at first, and with all of it after
/// so many seconds. Choices of the engine.
const SLOW_TURN: f32 = 0.25;
const FULL_TURN: f32 = 0.6;

/// After a longer break the game goes on from where it stopped instead of catching up.
const LONGEST_FRAME: Duration = Duration::from_millis(250);

/// Someone who falls this far below everything solid has left the map.
const LOST: f64 = 512.0;

const KEYS: usize = Key::Zoom as usize + 1;

/// Where the player appears.
#[derive(Clone, Copy, Debug)]
pub struct Start {
    /// From the eyes.
    pub view: View,
    /// The user chose the place: fly there if the player does not fit, instead of moving away.
    pub is_exact: bool,
    pub is_flying: bool,
}

/// Plays a session, but not while nobody plays: what passes behind the menu or while a map is loaded
/// does not count.
pub struct Clock {
    /// Until when it was played.
    until: Duration,
    is_paused: bool,
}

impl Clock {
    /// Nothing has begun yet: the time before the first step does not count either.
    pub fn new(now: Duration) -> Self {
        Self {
            until: now,
            is_paused: true,
        }
    }

    pub fn pause(&mut self) {
        self.is_paused = true;
    }

    /// Nobody has played since the last step.
    pub fn is_paused(&self) -> bool {
        self.is_paused
    }

    /// Goes on up to this moment, which is never before the last one.
    pub fn advance(
        &mut self,
        session: &mut Session,
        now: Duration,
        actions: Vec<(Duration, Action)>,
    ) {
        let now = now.max(self.until);
        if std::mem::take(&mut self.is_paused) {
            session.pause(now - self.until);
        }
        session.advance(now, actions);
        self.until = now;
    }
}

/// The key has to be held for so many ticks to skip the opening, then it is dark for so many.
const HELD_TO_SKIP: u32 = 100;
const DARK_BEFORE_SKIP: u32 = 30;
/// The opening of the game has 6100. In ticks.
const LONGEST_SKIP: u32 = 30_000;

pub struct Session {
    pub game: Game,
    /// `None` if nobody would hear them.
    pub sounds: Option<Sounds>,
    /// See `Stage::volumes`.
    pub volumes: [f64; 2],
    /// `None` if nobody wants to read them.
    pub captions: Option<Captions>,
    /// `None` for a game without weapons.
    pub hud: Option<Hud>,
    /// Blows and bullets that met something since somebody has taken them out.
    pub strikes: Vec<Strike>,
    /// What has sent out particles once since then.
    pub bursts: Vec<Source<'static>>,
    /// Dust, and when it flew up.
    pub dusts: Vec<(Dust, f64)>,
    /// The name of a text that the map shows since somebody has taken it out.
    pub title: Option<String>,
    /// The same of a text that tells what a key does.
    pub hint: Option<String>,
    /// The player is dead and wants to begin the map again.
    pub restarts: bool,
    pub player: Player,
    /// Pitch and yaw.
    look: [f32; 2],
    /// Keys in the order of [`Key`].
    held: [bool; KEYS],
    /// How far the stick for walking is pushed.
    walk: [f32; 2],
    /// How the view goes on turning, see [`Action::Look`], and for how many ticks it has done so.
    turning: ([f32; 2], bool),
    turning_for: u32,
    /// How far a boat has turned the view in the last tick.
    sway: [f32; 2],
    was_jump_pressed: bool,
    was_use_pressed: bool,
    /// For how many ticks the key was held that skips the opening of the game.
    skipping: u32,
    /// What was pressed since the last tick, for the hands.
    wants: Wants,
    /// Time of the last tick.
    time: Duration,
    /// Not yet used, in order.
    actions: VecDeque<(Duration, Action)>,
    /// The eyes one tick earlier.
    eyes_before: DVec3,
    /// How much of the next tick has passed, from 0 to 1.
    share: f64,
    messages: Vec<String>,
}

impl Session {
    pub fn new(game: Game, numbers: Numbers, start: Start, now: Duration) -> Self {
        let eyes = start.view.position.as_dvec3();
        let feet = eyes - DVec3::Z * numbers.standing_eyes;
        let [pitch, yaw, _] = start.view.angles;
        let mut session = Self::with(game, Player::new(numbers, feet), [pitch, yaw], now);
        session.settle(&start);
        session
    }

    /// With a player who is in the map already. `look` is pitch and yaw.
    pub fn with(game: Game, player: Player, [pitch, yaw]: [f32; 2], now: Duration) -> Self {
        Self {
            game,
            sounds: None,
            volumes: [1.0; 2],
            captions: None,
            hud: None,
            strikes: Vec::new(),
            bursts: Vec::new(),
            dusts: Vec::new(),
            title: None,
            hint: None,
            restarts: false,
            eyes_before: player.eyes(),
            player,
            look: [pitch.clamp(-MAX_PITCH, MAX_PITCH), yaw],
            held: [false; KEYS],
            walk: [0.0; 2],
            turning: ([0.0; 2], false),
            turning_for: 0,
            sway: [0.0; 2],
            was_jump_pressed: false,
            was_use_pressed: false,
            skipping: 0,
            wants: Wants::default(),
            time: now,
            actions: VecDeque::new(),
            share: 0.0,
            messages: Vec::new(),
        }
    }

    fn settle(&mut self, start: &Start) {
        let (body, feet) = (self.player.body(), self.player.feet());
        if start.is_flying || (start.is_exact && !self.game.world.is_free(body, feet)) {
            self.player.start_flying();
            self.say("the fly mode is on, V turns it off");
        } else if !start.is_exact {
            self.stop_flying();
        }
    }

    /// The same map again from its start, with a new player.
    pub fn start_again(&mut self, game: Game, sounds: Option<Sounds>, start: Start) {
        let eyes = start.view.position.as_dvec3();
        let feet = eyes - DVec3::Z * PLACEHOLDERS.standing_eyes;
        self.player = Player::new(PLACEHOLDERS, feet);
        let [pitch, yaw, _] = start.view.angles;
        self.look = [pitch.clamp(-MAX_PITCH, MAX_PITCH), yaw];
        self.enter(game, sounds);
        self.settle(&start);
    }

    /// Pitch and yaw.
    pub fn look(&self) -> [f32; 2] {
        self.look
    }

    pub fn turn_to(&mut self, look: [f32; 2]) {
        self.look = look;
    }

    fn say(&mut self, message: impl Into<String>) {
        self.messages.push(message.into());
    }

    /// What the user should know, in order.
    pub fn take_messages(&mut self) -> Vec<String> {
        std::mem::take(&mut self.messages)
    }

    /// The player is in another map now. The keys that are held stay so.
    pub fn enter(&mut self, game: Game, sounds: Option<Sounds>) {
        self.game = game;
        self.sounds = sounds;
        if let Some(captions) = &mut self.captions {
            captions.clear();
        }
        self.strikes.clear();
        self.bursts.clear();
        self.dusts.clear();
        self.wants = Wants::default();
        self.eyes_before = self.player.eyes();
    }

    /// Nobody played for so long. What happened just before that still has its time.
    pub fn pause(&mut self, length: Duration) {
        self.time += length;
        for (time, _) in &mut self.actions {
            *time += length;
        }
    }

    /// Goes on until `now`, or until the player leaves the map. Actions count from the first tick after their time.
    pub fn advance(&mut self, now: Duration, actions: Vec<(Duration, Action)>) {
        // An action cannot be later than now, whatever its mark says.
        let actions = actions.into_iter();
        self.actions
            .extend(actions.map(|(time, action)| (time.min(now), action)));
        self.time = self.time.max(now.saturating_sub(LONGEST_FRAME));
        while self.time + TICK <= now && self.game.exit.is_none() {
            self.time += TICK;
            // As it was shown until now, before anything changes the speed.
            self.look = self.turned_by(1.0);
            self.turning_for = self.turning_for.saturating_add(1);
            while let Some((_, action)) = self.actions.pop_front_if(|(time, _)| *time <= self.time)
            {
                self.apply(action);
            }
            self.tick();
        }
        let share = now.saturating_sub(self.time).as_secs_f64() / TICK.as_secs_f64();
        self.share = share.min(1.0);
    }

    /// Whether the picture is black because the opening is about to be skipped.
    pub fn is_dark(&self) -> bool {
        self.skipping > HELD_TO_SKIP
    }

    /// Follows the key that skips the opening, or the names at the end: `docs/behaviour/opening.md`, 5.
    fn follow_skipping(&mut self) {
        let is_wanted = self.held[Key::Use as usize] || self.is_dark();
        let can_skip = self.game.is_opening() || self.game.is_ending();
        if !(is_wanted && can_skip) {
            self.skipping = 0;
            return;
        }
        self.skipping += 1;
        if self.skipping > HELD_TO_SKIP + DARK_BEFORE_SKIP {
            self.skip();
        }
    }

    /// Everything happens as always, but nobody sees or hears it: the map changes much meanwhile.
    fn skip(&mut self) {
        self.skipping = 0;
        if self.game.is_ending() {
            return self.game.end_credits();
        }
        for _ in 0..LONGEST_SKIP {
            if !self.game.is_opening() {
                break;
            }
            let controls = Controls {
                look: self.look,
                ..Controls::default()
            };
            if let Some(Jump { look }) = self.game.tick(&mut self.player, &controls, false) {
                self.look = look.unwrap_or(self.look);
            }
        }
        self.eyes_before = self.player.eyes();
        if let Some(sounds) = &mut self.sounds {
            sounds.begin_again(&self.game);
        }
        if let Some(captions) = &mut self.captions {
            captions.clear();
        }
    }

    fn tick(&mut self) {
        self.follow_skipping();
        let axis = |more: Key, less: Key| {
            let held = |key: Key| f32::from(u8::from(self.held[key as usize]));
            held(more) - held(less)
        };
        let keys = [axis(Key::Forward, Key::Back), axis(Key::Left, Key::Right)];
        let controls = Controls {
            walk: [0, 1].map(|n| (keys[n] + self.walk[n]).clamp(-1.0, 1.0)),
            is_fast: self.held[Key::Fast as usize],
            jump: std::mem::take(&mut self.was_jump_pressed),
            crouch: self.held[Key::Down as usize],
            up: axis(Key::Up, Key::Down),
            look: self.look,
        };
        self.eyes_before = self.player.eyes();
        let wants = std::mem::take(&mut self.wants);
        self.game.wants = Wants {
            attack: wants.attack || self.held[Key::Hit as usize],
            attack2: wants.attack2 || self.held[Key::Other as usize],
            zooms: self.held[Key::Zoom as usize],
            ..wants
        };
        let is_using = std::mem::take(&mut self.was_use_pressed) || self.held[Key::Use as usize];
        if let Some(Jump { look }) = self.game.tick(&mut self.player, &controls, is_using) {
            self.eyes_before = self.player.eyes();
            self.look = look.unwrap_or(self.look);
        }
        let [pitch, yaw] = self.look;
        let [down, left] = self.game.sway();
        let tilted = (pitch + down).clamp(-MAX_PITCH, MAX_PITCH);
        self.look = [tilted, (yaw + left).rem_euclid(360.0)];
        self.sway = [tilted - pitch, left];
        if let Some(sounds) = &mut self.sounds {
            sounds.set_volumes(self.volumes);
            sounds.tick(&self.game, &self.player, self.look[1]);
        }
        if let Some(captions) = &mut self.captions {
            let (ears, _) = self.game.ears(&self.player, self.look[1]);
            captions.tick(&self.game, ears);
        }
        if let Some(hud) = &mut self.hud {
            hud.tick(&self.game, &self.player, self.look[1]);
        }
        for (_, event) in self.game.events() {
            match event {
                Event::Titled(name) => self.title = Some(name.clone()),
                Event::Hinted(name) => self.hint = Some(name.clone()),
                _ => {}
            }
        }
        self.restarts |= self.game.is_lost();
        let strikes = self.game.events().iter();
        self.strikes
            .extend(strikes.filter_map(|(_, event)| match event {
                Event::Struck(strike) => Some(*strike),
                Event::Exploded { floor, .. } => *floor,
                _ => None,
            }));

        let now = self.game.time(0.0);
        for (_, event) in self.game.events() {
            match event {
                Event::Splashed(splash) => {
                    let effect = particles::of_splash(splash.is_slime, splash.is_bullet);
                    let place = DAffine3::from_translation(splash.place);
                    self.bursts.push(Source {
                        size: splash.size,
                        ..Source::new(effect, place, now)
                    });
                }
                Event::Dusts(dust) => self.dusts.push((*dust, now)),
                Event::Sprays { effect, place } => {
                    let place = DAffine3::from_translation(*place);
                    self.bursts.push(Source::new(effect, place, now));
                }
                Event::Sparks {
                    place,
                    magnitude,
                    length,
                    shines,
                } => {
                    self.bursts.push(Source {
                        strength: *magnitude,
                        stretch: *length,
                        ..Source::new(particles::SPARKS, *place, now)
                    });
                    if *shines {
                        self.bursts.push(Source::new(particles::FLARE, *place, now));
                    }
                }
                _ => {}
            }
        }

        let bottom = self.game.world.bottom().unwrap_or(f64::INFINITY);
        if !self.player.is_flying() && self.player.feet().z < bottom - LOST {
            self.player.start_flying();
            self.say("the player fell out of the map, the fly mode is on");
        }
    }

    fn apply(&mut self, action: Action) {
        if self.game.is_over() && matches!(action, Action::Press(_) | Action::Slot(_)) {
            self.restarts = true;
            return;
        }
        match action {
            Action::Press(Key::FlyMode) if self.player.is_flying() => self.stop_flying(),
            Action::Press(Key::FlyMode) => {
                self.player.start_flying();
                self.say("the fly mode is on");
            }
            Action::Press(key) => {
                self.held[key as usize] = true;
                self.was_jump_pressed |= key == Key::Up;
                self.was_use_pressed |= key == Key::Use;
                self.wants.attack |= key == Key::Hit;
                self.wants.attack2 |= key == Key::Other;
                self.wants.reload |= key == Key::Reload;
            }
            Action::Release(key) => self.held[key as usize] = false,
            Action::ReleaseAll => {
                self.held = [false; KEYS];
                self.walk = [0.0; 2];
                self.turning.0 = [0.0; 2];
            }
            Action::Walk(walk) => self.walk = walk,
            Action::Look { rate, is_button } => {
                if self.turning.0 == [0.0; 2] {
                    self.turning_for = 0;
                }
                self.turning = (rate, is_button);
            }
            Action::Column(by) => self.wants.slot = self.column(by),
            Action::Slot(slot) => self.wants.slot = Some(slot),
            Action::Scroll(steps) => {
                self.wants.scroll = self.wants.scroll.saturating_add(steps);
            }
            Action::Swap => self.wants.swap = true,
            Action::Light => self.wants.light = !self.wants.light,
            Action::Command => self.wants.command = true,
            Action::Turn(way) => self.look = turned(self.look, self.slowed(way)),
        }
    }

    /// The next column of the list that has a weapon, from the one that is open or in the hands.
    fn column(&self, by: i32) -> Option<u32> {
        let column = |number: usize| self.game.arms.weapons[number].script.slot[0];
        let own = self.game.own_weapons().into_iter().map(column);
        let mut columns: Vec<_> = own.collect();
        columns.dedup();
        let open = self.game.choice().map(|choice| column(choice.weapon));
        let now = open.or_else(|| Some(self.game.weapon()?.0.script.slot[0]));
        let place = columns.iter().position(|own| Some(*own) == now);
        let next = place.map_or(0, |place| place as i32 + by);
        let next = next.rem_euclid(columns.len().max(1) as i32);
        columns.get(next as usize).copied()
    }

    /// Through a sight the same movement of the mouse turns the view less, as much as everything is larger. It
    /// does not turn it at all while the view turns by itself.
    fn slowed(&self, way: [f32; 2]) -> [f32; 2] {
        if self.game.turns_player() {
            return [0.0; 2];
        }
        let zoom = self.game.zoom(1.0);
        way.map(|way| way * (1.0 + (zoom.turns - 1.0) * zoom.share))
    }

    /// Pitch and yaw after this share of a tick.
    fn turned_by(&self, share: f32) -> [f32; 2] {
        if self.game.turns_player() {
            return self.look;
        }
        let (rate, is_button) = self.turning;
        let [right, down] = self.slowed(rate);
        let speed = if is_button {
            let time = self.turning_for as f32 * TICK.as_secs_f32() / FULL_TURN;
            (SLOW_TURN + (1.0 - SLOW_TURN) * time).min(1.0)
        } else {
            1.0
        };
        let degrees = speed * share * TICK.as_secs_f32();
        let [pitch, yaw] = self.look;
        [
            (pitch + down * degrees).clamp(-MAX_PITCH, MAX_PITCH),
            (yaw - right * degrees).rem_euclid(360.0),
        ]
    }

    fn stop_flying(&mut self) {
        let was_flying = self.player.is_flying();
        match self.player.stop_flying(&self.game.world) {
            Landing::Here if was_flying => self.say("the fly mode is off"),
            Landing::Here => {}
            Landing::Moved(distance) => self.say(format!(
                "there is no room for the player here, the nearest free place is {distance:.0} \
                 units away"
            )),
            Landing::StillFlying => {
                self.say("there is no place for the player near, the fly mode stays on");
            }
        }
        self.eyes_before = self.player.eyes();
    }

    /// How much of the step after the last one has passed at the moment that [`Session::view`] shows.
    pub fn share(&self) -> f64 {
        self.share
    }

    /// Between the last two ticks, so that the picture moves smoothly. Only turning is shown at
    /// once.
    pub fn view(&self) -> View {
        if let Some(view) = self.game.gaze(self.share) {
            return view;
        }
        let mut position = self.eyes_before.lerp(self.player.eyes(), self.share);
        position += self.game.shaken(self.share);
        // The dead sink to the floor.
        let floor = self.player.feet().z + DEAD_EYES;
        position.z += (floor - position.z) * self.game.collapse(self.share);
        let turns = self.actions.iter().filter_map(|(_, action)| match action {
            Action::Turn(way) => Some(self.slowed(*way)),
            _ => None,
        });
        let look = self.turned_by(self.share as f32);
        let [pitch, yaw] = turns.fold(look, turned);
        // A boat turns it as smoothly as it moves it.
        let left = 1.0 - self.share as f32;
        let [pitch, yaw] = [pitch - self.sway[0] * left, yaw - self.sway[1] * left];
        let [down, aside, roll] = self.game.jolted(self.share);
        View {
            position: Vec3::new(position.x as f32, position.y as f32, position.z as f32),
            angles: [pitch + down, yaw + aside, roll],
        }
    }
}

/// Pitch and yaw after a movement of the mouse.
fn turned([pitch, yaw]: [f32; 2], [right, down]: [f32; 2]) -> [f32; 2] {
    [
        (pitch + down * MOUSE).clamp(-MAX_PITCH, MAX_PITCH),
        (yaw - right * MOUSE).rem_euclid(360.0),
    ]
}

#[cfg(test)]
mod tests {
    use headwater_formats::bsp::{Map, StaticProps};
    use headwater_test_game::{PLAYER_START, map, map_of_boxes};
    use headwater_world::arms::{Arsenal, Script, Weapon};
    use headwater_world::decisions::ZOOM_TURNS;
    use headwater_world::matter::Matter;
    use headwater_world::models::Models;
    use headwater_world::placement::exact;
    use headwater_world::solid::{EntityShape, Solids};
    use headwater_world::vehicles::{AIRBOAT, Vehicle};

    use super::*;

    const START: Duration = Duration::from_secs(5);

    /// The player in the test map, feet at the given place, looking along y.
    fn session(feet: [f32; 3]) -> Session {
        session_with(feet, "")
    }

    /// The same with more keys for the door of the closet.
    fn session_with(feet: [f32; 3], keys: &str) -> Session {
        session_as(feet, "func_door", keys)
    }

    /// The same if the door is something else.
    fn session_as(feet: [f32; 3], class: &str, keys: &str) -> Session {
        let mut file = map();
        let text = String::from_utf8(file.lumps[0].clone()).unwrap();
        let door = "\"func_door\"\n\"model\" \"*3\"\n";
        assert!(text.contains(door));
        let other = door.replace("func_door", class) + keys;
        file.lumps[0] = text.replace(door, &other).into();
        let mut map = Map::read(&file.encode()).unwrap();
        // Their files are not read here.
        map.static_props = StaticProps::default();
        let solids = Solids::new(&map, &Models::default());
        let game = Game::new(map.into(), solids, true);
        let start = Start {
            view: View {
                position: Vec3::from(feet) + Vec3::Z * PLACEHOLDERS.standing_eyes as f32,
                angles: [0.0, 90.0, 0.0],
            },
            is_exact: false,
            is_flying: false,
        };
        Session::new(game, PLACEHOLDERS, start, START)
    }

    /// Seconds after the start and what happens then.
    type Record = Vec<(f64, Action)>;

    /// Plays a record with this many pictures per second. Returns all shown views.
    fn play(session: &mut Session, record: &Record, rate: f64, seconds: f64) -> Vec<View> {
        let from = session.time;
        let mut left = record.iter().peekable();
        let mut views = Vec::new();
        for frame in 1..=(seconds * rate).round() as usize {
            let now = from + Duration::from_secs_f64(frame as f64 / rate);
            let mut actions = Vec::new();
            // Compared as exact times: a rounded one could come a picture too late.
            let at = |time: f64| from + Duration::from_secs_f64(time);
            while let Some((time, action)) = left.next_if(|(time, _)| at(*time) <= now) {
                actions.push((at(*time), *action));
            }
            session.advance(now, actions);
            views.push(session.view());
        }
        assert!(left.next().is_none());
        views
    }

    /// `docs/behaviour/opening.md`, 5.
    #[test]
    fn the_opening_can_be_skipped_with_a_long_press() {
        let keys = r#""targetname" "door"
            }
            { "classname" "point_viewcontrol" "targetname" "camera" "origin" "300 60 60" "spawnflags" "28" }
            { "classname" "script_intro" "targetname" "intro" }
            { "classname" "logic_auto" "OnNewGame" "camera,Enable,,0,-1" "OnNewGame" "intro,Activate,,0,-1"
              "OnNewGame" "camera,Disable,,20,-1" "OnNewGame" "intro,Deactivate,,25,-1"
        "#;
        let mut session = session_with(PLAYER_START, keys);
        let there = session.player.eyes();
        let record = vec![
            (0.2, Press(Key::Forward)),
            (0.5, Press(Key::Use)),
            // Not long enough.
            (1.3, Release(Key::Use)),
            (1.5, Press(Key::Use)),
        ];
        let views = play(&mut session, &record, 60.0, 2.6);
        assert_eq!(views.last().unwrap().position, Vec3::new(300.0, 60.0, 60.0));
        assert!(session.is_dark() && session.game.time(1.0) < 3.0);
        play(&mut session, &Vec::new(), 60.0, 0.4);
        assert!(!session.is_dark() && !session.game.is_opening());
        let now = session.game.time(1.0);
        assert!((20.0..20.4).contains(&now), "{now}");
        // Nobody could walk before.
        let [x, y, _] = (session.player.eyes() - there).to_array();
        assert!(x.hypot(y) < 60.0);
        assert!(session.view().position.distance(there.as_vec3()) < 60.0);
    }

    /// Scenario "Меню во время игры" of `openspec/changes/menu-saves/specs/menu/spec.md`: the game goes
    /// on in the same instant.
    #[test]
    fn a_break_changes_nothing() {
        let millis = Duration::from_millis;
        let play = |breaks: &[(u64, u64)]| {
            let mut session = session(PLAYER_START);
            let mut clock = Clock::new(START);
            let mut shift = millis(0);
            let mut views = Vec::new();
            // 7 milliseconds are no whole number of steps.
            for frame in 1..200 {
                if let Some((_, length)) = breaks.iter().find(|(at, _)| *at == frame) {
                    clock.pause();
                    shift += millis(*length);
                }
                let now = START + millis(frame * 7) + shift;
                let actions = match frame {
                    20 => vec![(now, Press(Key::Forward))],
                    // Shorter than a picture.
                    60 => vec![(now - millis(3), Press(Key::Up)), (now, Release(Key::Up))],
                    _ => Vec::new(),
                };
                // The first one shows from where it begins.
                clock.advance(&mut session, now, actions);
                if !breaks.iter().any(|(at, _)| *at == frame) {
                    views.push((frame, session.view(), session.game.time(session.share())));
                }
            }
            views
        };
        let plain = play(&[]);
        for breaks in [&[(50, 3)][..], &[(30, 5000), (61, 40), (62, 100_000)]] {
            // A break takes the place of the picture after it.
            let count = breaks.len() as f64;
            let broken = play(breaks);
            let (_, last, time) = broken.last().unwrap();
            let (_, expected, whole) = plain.last().unwrap();
            assert!(
                (time + count * 0.007 - whole).abs() < 1e-6,
                "{time} {whole}"
            );
            let way = (last.position - expected.position).length();
            assert!(way <= 400.0 * 0.007 * count as f32, "{way}");
        }
    }

    #[test]
    fn sticks_walk_slowly_or_fast_and_turn_the_same_way_at_any_rate_of_pictures() {
        let record = vec![
            (0.1, Action::Walk([0.5, 0.0])),
            (
                0.3,
                Action::Look {
                    rate: [90.0, -30.0],
                    is_button: false,
                },
            ),
            (
                0.8,
                Action::Look {
                    rate: [0.0; 2],
                    is_button: false,
                },
            ),
            (1.0, ReleaseAll),
        ];
        let mut ends = Vec::new();
        for rate in [30.0, 144.0, 1000.0] {
            let mut session = session(PLAYER_START);
            let views = play(&mut session, &record, rate, 1.0);
            // Half a second to the right and up, smoothly.
            assert!(
                (session.look()[1] - 45.0).abs() < 1.0,
                "{:?}",
                session.look()
            );
            assert!(
                (session.look()[0] + 15.0).abs() < 0.4,
                "{:?}",
                session.look()
            );
            let turns = views
                .windows(2)
                .map(|pair| (pair[0].angles[1] - pair[1].angles[1]).abs());
            let most = turns.fold(0.0, f32::max);
            assert!(most < 90.0 / rate as f32 * 1.5 + 0.01, "{rate}: {most}");
            ends.push(session.player.feet());
            // Afterwards it stands still.
            let before = session.view();
            play(&mut session, &vec![], rate, 1.0);
            assert_eq!(session.look()[1], before.angles[1]);
        }
        assert!(
            ends.iter().all(|end| end.distance(ends[0]) < 1.0),
            "{ends:?}"
        );
        // Half as far as with the whole stick, and that as far as with a key.
        let speed = |action: Action| {
            let mut session = session(PLAYER_START);
            play(&mut session, &vec![(0.0, action)], 100.0, 0.25);
            session.player.velocity().length()
        };
        let [half, whole] = [0.5, 1.0].map(|far| speed(Action::Walk([far, 0.0])));
        assert!((half * 2.0 - whole).abs() < 2.0, "{half} {whole}");
        assert!((speed(Press(Key::Forward)) - whole).abs() < 0.1);
    }

    /// `docs/behaviour/flashlight-zoom.md`, 2.2.
    #[test]
    fn the_view_turns_slowly_through_the_glasses_of_the_suit() {
        let turned = |zooms: bool, rate: f64| {
            let mut session = session(PLAYER_START);
            session.game.kit.has_suit = true;
            let key = if zooms { Key::Zoom } else { Key::Reload };
            let look = Action::Look {
                rate: [20.0, 0.0],
                is_button: false,
            };
            play(&mut session, &vec![(0.0, Press(key))], rate, 0.5);
            let before = session.view().angles[1];
            let record = vec![(0.0, look), (0.3, turn(-10.0))];
            play(&mut session, &record, rate, 0.5);
            (before - session.view().angles[1]).rem_euclid(360.0)
        };
        for rate in [30.0, 144.0] {
            let [usual, slow] = [false, true].map(|zooms| turned(zooms, rate));
            assert!((usual - 20.0).abs() < 0.3, "{usual}");
            assert!((slow - usual * ZOOM_TURNS).abs() < 0.2, "{slow} {usual}");
        }
    }

    #[test]
    fn a_button_turns_slowly_at_first() {
        let turned = |seconds: f64| {
            let mut session = session(PLAYER_START);
            let rate = [100.0, 0.0];
            let look = Action::Look {
                rate,
                is_button: true,
            };
            play(&mut session, &vec![(0.0, look)], 100.0, seconds);
            (90.0 - session.look()[1]).rem_euclid(360.0)
        };
        // A tap aims, and somebody who holds it turns around.
        assert!((1.0..4.0).contains(&turned(0.1)), "{}", turned(0.1));
        let last = turned(1.5) - turned(1.0);
        assert!((last - 50.0).abs() < 1.5, "{last}");
    }

    /// Mouse steps to the right for an angle in degrees to the left.
    fn turn(degrees: f32) -> Action {
        Action::Turn([-degrees / MOUSE, 0.0])
    }

    use Action::{Press, Release, ReleaseAll};

    #[test]
    fn the_path_does_not_depend_on_the_rate_of_pictures() {
        let mut record = vec![
            (0.311, Press(Key::Fast)),
            (0.317, Press(Key::Forward)),
            // Over the hill, into the wall and along it.
            (0.352, turn(95.0)),
            (1.483, turn(47.0)),
            (1.9, Press(Key::Left)),
            // Shorter than a picture at 30 per second.
            (2.013, Press(Key::Up)),
            (2.021, Release(Key::Up)),
            (2.6, turn(100.0)),
            (3.107, Press(Key::Down)),
            (3.5, Release(Key::Fast)),
            (3.909, Release(Key::Down)),
            (4.21, Release(Key::Left)),
            (4.7, Press(Key::Fast)),
            (5.45, Release(Key::Forward)),
        ];
        // A hand never holds the mouse still.
        let shaking = (0..500).map(|n| (f64::from(n) * 0.0107, turn((n as f32).sin() * 3.0)));
        record.extend(shaking);
        record.sort_by(|a, b| a.0.total_cmp(&b.0));

        // The place after each second: at the end walls could hide a difference.
        let mut paths = Vec::new();
        for rate in [30.0, 144.0, 1000.0, 7.0] {
            let mut session = session(PLAYER_START);
            let mut highest = 0.0_f32;
            let path = (0..6).map(|second| {
                let second = f64::from(second);
                let part = record
                    .iter()
                    .filter(|(time, _)| (second..second + 1.0).contains(time))
                    .map(|(time, action)| (time - second, *action));
                for view in play(&mut session, &part.collect(), rate, 1.0) {
                    highest = highest.max(view.position.z);
                }
                session.player.feet()
            });
            paths.push(path.collect::<Vec<_>>());
            assert!(highest > 80.0, "it jumps");
        }
        let length: f64 = paths[0].windows(2).map(|p| p[0].distance(p[1])).sum();
        assert!(length > 300.0, "{paths:?}");
        for path in &paths {
            let is_near = |(a, b): (&DVec3, &DVec3)| a.distance(*b) < 1.0;
            assert!(path.iter().zip(&paths[0]).all(is_near), "{paths:?}");
        }
    }

    #[test]
    fn pictures_between_ticks_are_smooth() {
        // West along the north wall, on level ground.
        let mut session = session([400.0, 320.0, 0.1]);
        let record = vec![(0.0, turn(90.0)), (0.0, Press(Key::Forward))];
        // Not a multiple of the ticks.
        let views = play(&mut session, &record, 340.0, 1.0);
        let steps = views.windows(2).map(|v| v[0].position.x - v[1].position.x);
        let steps: Vec<_> = steps.skip(200).collect();
        let expected = (PLACEHOLDERS.walk_speed / 340.0) as f32;
        for step in steps {
            assert!(
                (step - expected).abs() < expected * 0.02,
                "{step} {expected}"
            );
        }
        // Turning is shown at once, before the next tick.
        let yaw = session.view().angles[1];
        let now = session.time + Duration::from_millis(1);
        session.advance(now, vec![(now, turn(20.0))]);
        assert!((session.view().angles[1] - yaw - 20.0).abs() < 1e-3);
        assert!(session.look[1] != session.view().angles[1]);
    }

    #[test]
    fn a_long_break_does_not_carry_the_player_through_walls() {
        let mut session = session([400.0, 200.0, 0.1]);
        let mut now = START;
        let mut next = |session: &mut Session, pause: f64, actions: &[Action]| {
            now += Duration::from_secs_f64(pause);
            let actions = actions.iter().map(|action| (now, *action)).collect();
            session.advance(now, actions);
            session.player.feet()
        };
        next(&mut session, 0.02, &[]);
        let run = [turn(-90.0), Press(Key::Fast), Press(Key::Forward)];
        next(&mut session, 0.02, &run);
        // An hour. Only a moment of it is played.
        let before = session.player.feet();
        let after = next(&mut session, 3600.0, &[]);
        let farthest = LONGEST_FRAME.as_secs_f64() * PLACEHOLDERS.run_speed;
        assert!(after.x > before.x && after.x - before.x <= farthest);
        for _ in 0..20 {
            let feet = next(&mut session, 1.0, &[]);
            assert!(feet.x < 512.0);
        }
    }

    #[test]
    fn losing_the_focus_stops_the_player() {
        let mut session = session([380.0, 200.0, 0.1]);
        let record = vec![
            (0.0, turn(90.0)),
            (0.0, Press(Key::Forward)),
            (0.0, Press(Key::Fast)),
            (0.0, Press(Key::Left)),
            (0.0, Press(Key::Down)),
            (0.5, ReleaseAll),
        ];
        play(&mut session, &record, 60.0, 1.5);
        assert_eq!(session.player.velocity(), DVec3::ZERO);
        assert_eq!(session.player.body().height, PLACEHOLDERS.standing_height);
        assert!(session.player.feet().x < 370.0);
    }

    /// Scenario "Закрытая дверь": the closet in the corner has no other way in.
    #[test]
    fn flying_leads_behind_a_closed_door() {
        let mut session = session([380.0, 364.0, 0.1]);
        let half = PLACEHOLDERS.width / 2.0;
        let walk = vec![(0.0, turn(-90.0)), (0.0, Press(Key::Forward))];
        play(&mut session, &walk, 60.0, 1.0);
        assert!((session.player.feet().x + half - 432.0).abs() < 0.1);

        let through = vec![
            (0.0, Press(Key::FlyMode)),
            (0.16, Release(Key::Forward)),
            (0.2, Press(Key::FlyMode)),
        ];
        play(&mut session, &through, 60.0, 0.5);
        assert!(session.player.is_on_floor());
        let feet = session.player.feet();
        assert!(feet.x - half > 440.0, "{feet}");
        assert_eq!(
            session.take_messages(),
            ["the fly mode is on", "the fly mode is off"]
        );
        // And there he stays, on foot.
        let back = vec![(0.0, turn(180.0)), (0.0, Press(Key::Forward))];
        play(&mut session, &back, 60.0, 1.0);
        assert!((session.player.feet().x - half - 440.0).abs() < 0.1);
    }

    /// Scenario "Дверь перед игроком" with the keys of a real keyboard.
    #[test]
    fn the_use_key_opens_the_closet_at_every_rate_of_pictures() {
        let keys = "\"spawnflags\" \"256\"\n\"movedir\" \"-90 0 0\"\n\"wait\" \"-1\"\n";
        let record = vec![
            (0.0, turn(-90.0)),
            // Shorter than a tick.
            (0.503, Press(Key::Use)),
            (0.504, Release(Key::Use)),
            (1.0, Press(Key::Forward)),
        ];
        const CLOSET: usize = 4;
        let mut ends = Vec::new();
        for rate in [30.0, 144.0, 7.0] {
            let mut session = session_with([395.0, 364.0, 0.1], keys);
            let height = |session: &Session| {
                let mut placed = session.game.placed(session.share());
                let door = placed.find(|thing| thing.entity == CLOSET);
                door.expect("the door is seen").motion.translation.z
            };
            assert_eq!(height(&session), 0.0);
            play(&mut session, &record, rate, 2.8);
            // 112 high, and nothing keeps it from going up.
            assert!((height(&session) - 112.0).abs() < 1e-3);
            let feet = session.player.feet();
            assert!(feet.x > 450.0, "{feet}");
            ends.push(feet);
        }
        for end in &ends {
            assert!(end.distance(ends[0]) < 1.0, "{ends:?}");
        }
    }

    #[test]
    fn hands_lift_with_the_use_key_and_throw_with_the_mouse_button() {
        // The door of the closet becomes a box that lies loose in the room.
        let keys = "\"origin\" \"-30 -120 0\"\n\"overridescript\" \"mass,20\"\n";
        let mut session = session_as([346.0, 244.0, 0.1], "func_physbox", keys);
        let place = |session: &Session| {
            let mut placed = session.game.placed(1.0);
            let thing = placed.find(|thing| thing.entity == 4);
            thing.expect("it is seen").origin
        };
        let before = place(&session);
        // The box is 56 units away along x.
        let lift = vec![
            (0.0, turn(-90.0)),
            (0.1, Press(Key::Use)),
            (0.101, Release(Key::Use)),
        ];
        play(&mut session, &lift, 60.0, 0.9);
        assert!(session.game.is_holding());
        let throw = vec![
            (0.0, turn(180.0)),
            (0.5, Press(Key::Hit)),
            (0.6, Release(Key::Hit)),
        ];
        play(&mut session, &throw, 60.0, 1.5);
        assert!(!session.game.is_holding());
        assert!(place(&session).distance(before) > 60.0);
    }

    /// "`trigger_hurt` с 10 отнимает 10 в секунду при 30 и 144 кадрах", and the same shots hit the same
    /// places however often pictures are drawn.
    #[test]
    fn harm_and_shots_do_not_depend_on_the_rate_of_pictures() {
        let keys = "\"spawnflags\" \"1\"\n\"damage\" \"10\"\n";
        let record = vec![
            (0.0, turn(90.0)),
            // Shorter than a tick, then held.
            (1.303, Press(Key::Hit)),
            (1.304, Release(Key::Hit)),
            (1.9, Press(Key::Hit)),
            (2.9, Release(Key::Hit)),
            (3.0, Press(Key::Reload)),
        ];
        let run = |rate: f64| {
            // The door of the closet becomes the volume, and the player stands in it.
            let mut session = session_as([425.0, 364.0, 0.1], "trigger_hurt", keys);
            let mut weapon = Weapon::default();
            weapon.class = "weapon_pistol".to_owned();
            let script = b"WeaponData { clip_size 18 primary_ammo Pistol }";
            weapon.script = Script::read(script).unwrap();
            let arsenal = Arsenal {
                weapons: vec![weapon],
                ..Arsenal::default()
            };
            session.game.arms = arsenal.into();
            let kit = &mut session.game.kit;
            kit.weapons = [("weapon_pistol".to_owned(), 18)].into();
            kit.ammo = [("pistol".to_owned(), 100)].into();
            kit.in_hands = Some("weapon_pistol".to_owned());
            play(&mut session, &record, rate, 4.9);
            let places: Vec<_> = session.strikes.iter().map(|strike| strike.place).collect();
            (places, session.game.kit.clone())
        };
        let (places, kit) = run(30.0);
        // One, and one every 0.4 seconds.
        assert_eq!(places.len(), 4, "{places:?}");
        assert_eq!(kit.ammo("pistol"), 96);
        assert_eq!(kit.health, 50.0);
        for rate in [144.0, 7.0] {
            assert_eq!(run(rate), (places.clone(), kit.clone()), "{rate}");
        }
    }

    /// Through the sight of the crossbow the mouse turns the view by a third of what it does without.
    #[test]
    fn a_sight_makes_the_mouse_slower() {
        let mut session = session_as([425.0, 364.0, 0.1], "func_brush", "");
        let mut weapon = Weapon::default();
        weapon.class = "weapon_crossbow".to_owned();
        weapon.script = Script::read(b"WeaponData { clip_size 1 primary_ammo XBowBolt }").unwrap();
        let arsenal = Arsenal {
            weapons: vec![weapon],
            ..Arsenal::default()
        };
        session.game.arms = arsenal.into();
        session.game.kit.weapons = [("weapon_crossbow".to_owned(), 1)].into();
        session.game.kit.in_hands = Some("weapon_crossbow".to_owned());
        play(&mut session, &vec![], 60.0, 1.5);
        let turned = |session: &mut Session| {
            let before = session.look[1];
            play(session, &vec![(0.0, turn(30.0))], 60.0, 0.1);
            session.look[1] - before
        };
        assert!((turned(&mut session) - 30.0).abs() < 1e-3);
        play(&mut session, &vec![(0.0, Press(Key::Other))], 60.0, 0.3);
        assert_eq!(session.game.zoom(1.0).share, 1.0);
        assert!((turned(&mut session) - 10.0).abs() < 1e-3);
    }

    /// Somebody in the boat of the canals on a wide floor, whose nose points along y. Beyond x + y = 300
    /// the floor rises by 30 degrees.
    fn session_beside_a_boat() -> Session {
        let floor = [[-4000.0, -4000.0, -16.0], [4000.0, 4000.0, 0.0]];
        let text = format!(
            "{{\n\"classname\" \"worldspawn\"\n}}\n{{\n\"classname\" \"{AIRBOAT}\"\n\
             \"origin\" \"0 0 1\"\n}}\n"
        );
        let map = Map::read(&map_of_boxes(&[vec![floor]], &text).encode()).unwrap();
        let mut solids = Solids::new(&map, &Models::default());
        let corner = |n: usize| {
            let pick = |axis: usize, low, high| if n >> axis & 1 == 0 { low } else { high };
            DVec3::new(
                pick(0, -41.0, 41.0),
                pick(1, -70.0, 69.0),
                pick(2, 0.0, 40.0),
            )
        };
        let slope = [-3000.0, 3000.0].into_iter().flat_map(|side| {
            let low = DVec3::new(150.0 + side, 150.0 - side, 0.0);
            let far = low + DVec3::new(2000.0, 2000.0, 0.0);
            let height = 2000.0 * 2.0_f64.sqrt() * 30.0_f64.to_radians().tan();
            [low, far, far + DVec3::Z * height]
        });
        solids.pieces.push(slope.collect());
        solids.entities.push(EntityShape {
            entity: 1,
            pieces: vec![(0..8).map(corner).collect()],
            place: exact(&map.entities[1]),
            is_solid: true,
            stands: false,
        });
        let matter = Matter {
            mass: 500.0,
            inertia: 1.0,
            damping: 0.0,
            spin_damping: 0.0,
            friction: 0.1,
            elasticity: 0.15,
            density: 2000.0,
        };
        solids.matter.insert(1, matter);
        solids.vehicles.insert(1, Vehicle::default().into());
        let game = Game::new(map.into(), solids, true);
        let start = Start {
            view: View {
                position: Vec3::new(-90.0, 0.0, PLACEHOLDERS.standing_eyes as f32),
                angles: [30.0, 0.0, 0.0],
            },
            is_exact: false,
            is_flying: false,
        };
        let mut session = Session::new(game, PLACEHOLDERS, start, START);
        play(&mut session, &Vec::new(), 60.0, 0.5);
        session
    }

    fn session_in_a_boat() -> Session {
        let mut session = session_beside_a_boat();
        let gets_in = vec![(0.0, Press(Key::Use)), (0.1, Release(Key::Use))];
        play(&mut session, &gets_in, 60.0, 2.5);
        assert!(session.player.is_seated());
        session
    }

    /// Where the nose of the boat points and how far it is raised, in the same moment as the view.
    fn nose(session: &Session) -> [f64; 2] {
        let mut placed = session.game.placed(session.share());
        let boat = placed.find(|own| own.entity == 1).unwrap();
        let nose = boat.turn * DVec3::Y;
        [nose.z.asin(), nose.y.atan2(nose.x)].map(f64::to_degrees)
    }

    /// `docs/behaviour/vehicles.md`, 4.3: the look is kept seen from the nose, whatever the rate of the
    /// pictures, and the mouse turns it as always.
    #[test]
    fn the_view_turns_with_the_boat() {
        let aside = |session: &Session| {
            let [_, yaw, _] = session.view().angles;
            (f64::from(yaw) - nose(session)[1] + 180.0).rem_euclid(360.0) - 180.0
        };
        for rate in [30.0, 144.0, 1000.0] {
            let mut session = session_in_a_boat();
            let before = aside(&session);
            let from = nose(&session)[1];
            // To the left, away from the slope.
            let mut keys = vec![(START, Press(Key::Forward)), (START, Press(Key::Left))];
            let begin = session.time;
            let mut last = session.view();
            for frame in 1..=(2.0 * rate) as u32 {
                let now = begin + Duration::from_secs_f64(f64::from(frame) / rate);
                session.advance(now, std::mem::take(&mut keys));
                let view = session.view();
                let off = aside(&session) - before;
                assert!(off.abs() < 0.2, "{rate}: {off}");
                let way = (view.position - last.position).length();
                assert!(f64::from(way) < 620.0 / rate, "{way}");
                last = view;
            }
            let turned = (nose(&session)[1] - from).rem_euclid(360.0);
            assert!((60.0..180.0).contains(&turned), "{turned}");
            play(&mut session, &vec![(0.0, turn(30.0))], rate, 0.1);
            assert!(
                (aside(&session) - before - 30.0).abs() < 0.3,
                "{}",
                aside(&session)
            );
        }
    }

    /// `docs/behaviour/vehicles.md`, 4.1: whoever gets in looks along the nose in the end, and the mouse does
    /// not turn the view before.
    #[test]
    fn whoever_gets_in_looks_ahead() {
        let mut session = session_beside_a_boat();
        let mut keys = vec![(0.0, Press(Key::Use))];
        keys.extend((2..50).map(|n| (f64::from(n) * 0.01, turn(-20.0))));
        keys.push((0.5, Release(Key::Use)));
        let views = play(&mut session, &keys, 240.0, 0.6);
        for pair in views.windows(2) {
            let way = pair[1].angles[1] - pair[0].angles[1];
            assert!((-0.1..3.0).contains(&way), "{way}");
        }
        let last = session.view().angles;
        let off = f64::from(last[1]) - nose(&session)[1];
        assert!(off.abs() < 0.1 && last[0].abs() < 1.0, "{last:?}");
        // Then the mouse has it again.
        play(&mut session, &Vec::new(), 100.0, 2.0);
        play(&mut session, &vec![(0.0, turn(30.0))], 100.0, 0.1);
        assert!((session.view().angles[1] - last[1] - 30.0).abs() < 0.5);
    }

    /// "Горизонт всегда ровный": of a slope that lies across the way it rolls and raises its nose, and only
    /// a third of the second is seen.
    #[test]
    fn the_horizon_stays_level_in_a_boat() {
        let mut session = session_in_a_boat();
        let level = f64::from(session.view().angles[0]);
        let climbs = vec![(0.0, Press(Key::Forward))];
        let mut most = 0.0_f64;
        for (n, view) in play(&mut session, &climbs, 100.0, 2.0).iter().enumerate() {
            assert_eq!(view.angles[2], 0.0);
            let tilt = f64::from(view.angles[0]) - level;
            assert!((-9.0..1.0).contains(&tilt), "{n}: {tilt}");
            most = most.min(tilt);
        }
        let mut placed = session.game.placed(session.share());
        let boat = placed.find(|own| own.entity == 1).unwrap();
        let rolls = (boat.turn * DVec3::X).z.asin().to_degrees();
        drop(placed);
        assert!(rolls > 15.0, "{rolls}");
        let climbs = nose(&session)[0];
        assert!(climbs > 15.0, "{climbs}");
        let tilt = f64::from(session.view().angles[0]) - level;
        assert!((tilt + climbs / 3.0).abs() < 1.0, "{tilt} {climbs}");
        assert!(most < -4.0, "{most}");
    }

    /// Scenario "Выключение внутри стены".
    #[test]
    fn flying_does_not_end_inside_of_something() {
        let mut session = session([380.0, 364.0, 0.1]);
        let record = vec![
            (0.0, turn(-90.0)),
            (0.0, Press(Key::FlyMode)),
            (0.0, Press(Key::Forward)),
            (0.14, Release(Key::Forward)),
        ];
        play(&mut session, &record, 60.0, 0.2);
        let inside = session.player.feet();
        assert!((425.0..447.0).contains(&inside.x), "{inside}");
        play(&mut session, &vec![(0.0, Press(Key::FlyMode))], 60.0, 0.2);
        let messages = session.take_messages();
        assert!(messages[1].contains("no room"), "{messages:?}");
        assert!(!session.player.is_flying());
        let feet = session.player.feet();
        assert!(session.game.world.is_free(session.player.body(), feet));
        assert!(feet.distance(inside) < 60.0);
    }

    #[test]
    fn unusable_places_for_the_start_are_handled() {
        // Inside of the wall.
        let mut inside = session([256.0, 380.0, 16.0]);
        assert!(inside.take_messages()[0].contains("no room"));
        assert!(
            inside
                .game
                .world
                .is_free(inside.player.body(), inside.player.feet())
        );
        assert_eq!(inside.view().position.as_dvec3(), inside.player.eyes());
        play(&mut inside, &Vec::new(), 60.0, 1.0);
        assert!(inside.player.is_on_floor());

        // Far away from everything.
        let mut lost = session([9000.0, 0.0, 0.0]);
        assert!(lost.player.is_flying());
        assert!(lost.take_messages()[0].contains("stays on"));

        // Chosen by the user: exactly there, whatever is there.
        for (position, is_flying) in [([256.0, 390.0, 76.0], true), ([256.0, 340.0, 150.0], false)]
        {
            let game = session(PLAYER_START).game;
            let start = Start {
                view: View {
                    position: position.into(),
                    angles: [10.0, 20.0, 0.0],
                },
                is_exact: true,
                is_flying: false,
            };
            let chosen = Session::new(game, PLACEHOLDERS, start, START);
            assert_eq!(chosen.view(), start.view);
            assert_eq!(chosen.player.is_flying(), is_flying);
        }
    }

    /// Two maps that are alike except for the place of the landmark: the way through both does not
    /// depend on the pictures and not on how long loading takes.
    #[test]
    fn going_on_in_the_next_map_does_not_depend_on_time() {
        let map_with = |name: &str, landmark: &str| {
            let mut file = map();
            file.lumps[0].pop();
            // The volume of the test map from (400, 240) to (480, 340).
            let entities = format!(
                "{{\n\"classname\" \"info_landmark\"\n\"targetname\" \"mark\"\n\
                 \"origin\" \"{landmark}\"\n}}\n{{\n\"classname\" \"trigger_changelevel\"\n\
                 \"model\" \"*2\"\n\"map\" \"next\"\n\"landmark\" \"mark\"\n}}\n\0"
            );
            file.lumps[0].extend(entities.into_bytes());
            let mut map = Map::read(&file.encode()).unwrap();
            map.static_props = StaticProps::default();
            map.name = name.to_owned();
            let solids = Solids::new(&map, &Models::default());
            (map, solids)
        };
        // The way is left right after the exit: at a low rate both fall into the same picture.
        let run = |rate: f64, loading: f64, late: f64| {
            let mut session = session(PLAYER_START);
            let (map, solids) = map_with("first", "0 0 0");
            session.game = Game::new(map.into(), solids, true);
            let mut record = VecDeque::from([
                (0.1, turn(-90.0)),
                (0.2, Press(Key::Forward)),
                (0.9, Press(Key::Fast)),
                (late, turn(-60.0)),
                // Before any wall, which could hide a difference.
                (late + 0.2, Release(Key::Forward)),
            ]);
            let mut pause = 0.0;
            let mut crossed = None;
            for frame in 1..=(3.0 * rate) as usize {
                let now = frame as f64 / rate;
                let at = |time: f64| START + Duration::from_secs_f64(time + pause);
                let mut actions = Vec::new();
                while let Some((time, action)) = record.pop_front_if(|(time, _)| *time <= now) {
                    actions.push((at(time), action));
                }
                session.advance(at(now), actions);
                assert!((0.0..=1.0).contains(&session.share()));
                if let Some(exit) = session.game.exit.take() {
                    let before = session.view();
                    let (mut map, solids) = map_with("next", "-200 0 0");
                    let luggage = session.game.pack(&exit, &mut map).unwrap();
                    let player = &mut session.player;
                    let game = Game::arrive(map.into(), solids, &luggage, player);
                    session.enter(game, None);
                    session.pause(Duration::from_secs_f64(loading));
                    pause += loading;
                    let after = session.view();
                    assert_eq!(after.angles, before.angles);
                    let way = after.position - before.position;
                    assert!(way.distance(Vec3::new(-200.0, 0.0, 0.0)) < 4.0, "{way}");
                    assert!(session.held[Key::Forward as usize]);
                    let time = (session.time - START).as_secs_f64() - pause;
                    crossed = Some((session.player.feet(), time));
                }
            }
            (
                crossed.expect("the exit is on the way"),
                session.player.feet(),
            )
        };
        let ((_, time), _) = run(100.0, 0.0, 2.0);
        let late = time + 0.033;
        let ((place, _), end) = run(100.0, 0.0, late);
        assert!(place.distance(end) > 30.0, "{place} {end}");
        // One of the pictures comes 0.06 seconds after the exit, the one before it before the exit.
        let slow = ((time + 0.06) / 0.1).ceil() / (time + 0.06);
        for (rate, loading) in [(30.0, 0.0), (144.0, 7.3), (slow, 0.4)] {
            let ((other_place, _), other_end) = run(rate, loading, late);
            assert!(place.distance(other_place) < 1e-9, "{rate}");
            assert!(end.distance(other_end) < 0.1, "{rate}: {end} {other_end}");
        }
    }

    #[test]
    fn falling_out_of_the_map_ends_in_the_fly_mode() {
        let start = Start {
            view: View {
                position: Vec3::new(5000.0, 0.0, 0.0),
                angles: [0.0; 3],
            },
            is_exact: true,
            is_flying: false,
        };
        let game = session(PLAYER_START).game;
        let mut session = Session::new(game, PLACEHOLDERS, start, START);
        play(&mut session, &Vec::new(), 60.0, 4.0);
        assert!(session.player.is_flying());
        assert_eq!(session.take_messages().len(), 1);
    }
}
