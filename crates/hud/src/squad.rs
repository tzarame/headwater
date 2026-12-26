//! Who goes with the player: `docs/behaviour/enemies.md`, 21.1 and 21.2.

use headwater_game::{Id, SquadStatus};
use headwater_movement::TICK;

use crate::scheme::{Color, Font, HEIGHT};
use crate::script::Animator;
use crate::{Canvas, Hud};

pub const PANEL: &str = "HudSquadStatus";
/// The key of the words when they come along and when they stand, and those that they usually are.
const WORDS: [(&str, &str); 2] = [
    ("Valve_Hud_SQUAD_FOLLOWING", "SQUAD FOLLOWING"),
    ("Valve_Hud_SQUAD_STATIONED", "SQUAD STATIONED"),
];
/// Our own: the files do not tell which sign stands for somebody, so this one is painted. Its bars in units from the
/// corner of its cell, 20 wide: head, body and legs, and the cross of a medic beside the head.
const FIGURE: [[f32; 4]; 4] = [
    [7.0, 4.0, 6.0, 6.0],
    [5.0, 11.0, 10.0, 10.0],
    [5.0, 21.0, 4.0, 10.0],
    [11.0, 21.0, 4.0, 10.0],
];
const CROSS: [[f32; 4]; 2] = [[16.0, 4.0, 2.0, 6.0], [14.0, 6.0, 6.0, 2.0]];
/// So many figures lie on the panel at most, and so wide is a cell if there are that many.
const MOST: usize = 5;
const NARROW: f32 = 20.0;
/// How long the others take to close a gap.
const CLOSES_IN: f64 = 0.2;
/// The property that the script changes for whoever has come or gone. Here everybody has one of his own.
const COLOR: &str = "LastMemberColor";
const TEXT_COLOR: &str = "SquadTextColor";

/// The figure of somebody, also while it fades after he has gone.
pub(crate) struct Icon {
    id: Id,
    heals: bool,
    animator: Animator,
    /// When he went, and how strong the figure was since then at most.
    gone: Option<(f64, f32)>,
    /// Where it was when it began to move, where it shall be, and when that was, in units from the first one.
    from: f32,
    to: f32,
    since: f64,
}

impl Icon {
    fn color(&self) -> Color {
        self.animator.state(PANEL, COLOR).unwrap_or_default()
    }

    fn left(&self, now: f64) -> f32 {
        let share = ((now - self.since) / CLOSES_IN).min(1.0) as f32;
        self.from + (self.to - self.from) * share
    }
}

impl Hud {
    fn squad_color(&self) -> Color {
        let usual = self.scheme.text(PANEL, "SquadIconColor");
        let usual = usual.and_then(|color| self.scheme.color(color));
        usual.unwrap_or([255.0, 220.0, 0.0, 160.0])
    }

    /// Whoever comes or goes gets the animation for that. If the player has just come into the map nobody does.
    pub(crate) fn follow_squad(&mut self, before: &SquadStatus, now: &SquadStatus, is_calm: bool) {
        let usual = self.squad_color();
        for icon in self.mates.iter_mut().filter(|icon| icon.gone.is_none()) {
            if now.mates.iter().any(|(id, _)| *id == icon.id) {
                continue;
            }
            icon.gone = Some((self.now, 0.0));
            icon.animator.run(if now.dead.contains(&icon.id) {
                "SquadMemberDied"
            } else {
                "SquadMemberLeft"
            });
        }
        for (id, heals) in &now.mates {
            let is_shown = |icon: &Icon| icon.id == *id && icon.gone.is_none();
            if self.mates.iter().any(is_shown) {
                continue;
            }
            let mut animator = Animator::new(self.animator.script.clone());
            if !is_calm {
                animator.set(PANEL, COLOR, [usual[0], usual[1], usual[2], 0.0]);
                animator.run("SquadMemberAdded");
            }
            // A script without that event hides nobody.
            if animator.is_idle() {
                animator.set(PANEL, COLOR, usual);
            }
            self.mates.push(Icon {
                id: *id,
                heals: *heals,
                animator,
                gone: None,
                from: f32::NAN,
                to: f32::NAN,
                since: self.now,
            });
        }
        if is_calm {
            self.animator.set(PANEL, TEXT_COLOR, usual);
        } else if before.mates.is_empty() && !now.mates.is_empty()
            || now.orders != before.orders
            || now.stands != before.stands
        {
            self.animator.run(if now.stands {
                "SquadMembersStationed"
            } else {
                "SquadMembersFollowing"
            });
        }
    }

    /// One step of all figures. Whoever cannot be seen any more leaves his place to the next one.
    pub(crate) fn fade_squad(&mut self) {
        for icon in &mut self.mates {
            icon.animator.tick(TICK.as_secs_f64());
            let strength = icon.color()[3];
            if let Some((_, most)) = &mut icon.gone {
                *most = most.max(strength);
            }
        }
        self.mates
            .retain(|icon| icon.gone.is_none() || !icon.animator.is_idle());
        while self.mates.len() > MOST {
            let gone = self.mates.iter().enumerate();
            let gone = gone.filter_map(|(number, icon)| Some((number, icon.gone?.0)));
            let Some((oldest, _)) = gone.min_by(|a, b| a.1.total_cmp(&b.1)) else {
                break;
            };
            self.mates.remove(oldest);
        }
        let gap = self.scheme.number(PANEL, "IconGap", 24.0);
        let gap = if self.mates.len() < MOST {
            gap
        } else {
            gap.min(NARROW)
        };
        for (number, icon) in self.mates.iter_mut().enumerate() {
            let to = gap * number as f32;
            if icon.to != to {
                let from = icon.left(self.now);
                icon.from = if from.is_nan() { to } else { from };
                (icon.to, icon.since) = (to, self.now);
            }
        }
    }

    /// Both, because the glyphs are drawn only once.
    pub(crate) fn squad_words(&self, size: [u32; 2]) -> [(Font, String); 2] {
        let [wide, left] = [("wide", 104.0), ("text_xpos", 8.0)]
            .map(|(key, usual)| self.scheme.number(PANEL, key, usual));
        let room = (wide - 2.0 * left) * size[1] as f32 / HEIGHT;
        WORDS.map(|(key, usual)| {
            let text = self.texts.get(key).unwrap_or(usual);
            (
                self.label_font("Default", text, room, size),
                text.to_owned(),
            )
        })
    }

    pub(crate) fn draw_squad(&self, canvas: &mut Canvas, size: [u32; 2]) {
        if !self.scheme.has(PANEL) || self.mates.is_empty() {
            return;
        }
        let [x, y, width, height] = self.frame(PANEL, canvas);
        canvas.panel([x, y, width, height], self.color(PANEL, "BgColor"));
        let at = |key: &str, usual: f32| self.scheme.number(PANEL, key, usual);
        for icon in &self.mates {
            let color = icon.color();
            let left = x + at("IconInsetX", 8.0) + icon.left(self.now);
            let top = y + at("IconInsetY", 0.0);
            let bars = FIGURE.iter().chain(CROSS.iter().filter(|_| icon.heals));
            for [right, down, width, height] in bars {
                canvas.bar([left + right, top + down, *width, *height], color);
            }
        }
        // The words fade with the last one.
        let left = self.mates.iter().map(|icon| match icon.gone {
            Some((_, most)) => icon.color()[3] / most.max(1.0),
            None => 1.0,
        });
        let left = left.fold(0.0, f32::max);
        let (font, text) = &self.squad_words(size)[usize::from(self.shown.squad.stands)];
        let place = [x + at("text_xpos", 8.0), y + at("text_ypos", 34.0)];
        let [red, green, blue, strength] = self.color(PANEL, TEXT_COLOR);
        canvas.text(font, text, place, [red, green, blue, strength * left]);
    }
}
