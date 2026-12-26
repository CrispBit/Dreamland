//! Level parts that only this game knows. The rest are in the engine, in `level::part`.

use bevy::prelude::*;
use dreamland_fight::{Kind, bot};
use serde::{Deserialize, Serialize};

#[derive(Reflect, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[reflect(Default)]
pub enum Who {
    #[default]
    Robot,
    Flyer,
    Third,
}

#[derive(Reflect, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[reflect(Default)]
pub enum Skill {
    Dummy,
    Easy,
    #[default]
    Normal,
    Hard,
}

/// Who waits in a ring. Goes on the same object as its `Ring`.
#[derive(Component, Reflect, Serialize, Deserialize, Clone, Copy, Debug, Default, PartialEq)]
#[reflect(Component, Default)]
#[serde(default)]
pub struct Foe {
    pub who: Who,
    pub skill: Skill,
}

impl Foe {
    pub fn kind(self) -> Kind {
        match self.who {
            Who::Robot => Kind::Robot,
            Who::Flyer => Kind::Flyer,
            Who::Third => Kind::Third,
        }
    }
    pub fn skill(self) -> bot::Level {
        match self.skill {
            Skill::Dummy => bot::Level::Dummy,
            Skill::Easy => bot::Level::Easy,
            Skill::Normal => bot::Level::Normal,
            Skill::Hard => bot::Level::Hard,
        }
    }
}

pub fn plugin(app: &mut App) {
    app.register_type::<Foe>();
}
