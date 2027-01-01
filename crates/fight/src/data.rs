//! Character numbers, and what the fields in the frame data mean. The frame data itself, with every
//! hitbox and hurtbox, is in `data/*.ron`. Tune the feel of the game here and there.
//!
//! Speeds are written in Melee's own units per frame, times [`U`] to get metres, so they can be
//! compared directly with published Melee data.

use crate::skeleton::{BONES, Bone, Rest, link, model};
use glam::Vec3;
use serde::de::{Error as _, MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize};
use std::sync::LazyLock;

/// Metres per Melee unit.
pub const U: f32 = 0.12;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Kind {
    /// The main character. Flies, and lives or dies by the energy meter.
    Third,
    /// Stabs with its feet and cannot grab.
    Robot,
    /// The same robot on bigger leaves. It only lands when they need a rest.
    Flyer,
    /// Round, and steered by somebody in the background. It rolls.
    Ball,
}

#[derive(Clone, Copy, Debug)]
pub struct Stats {
    pub weight: f32,
    /// How soon a jump slows down.
    pub gravity: f32,
    /// The same for somebody thrown about by a hit: heavier, or they would hang there.
    pub heft: f32,
    pub fall: f32,
    pub fast_fall: f32,
    pub walk: f32,
    pub dash: f32,
    pub run: f32,
    pub traction: f32,
    pub jump_squat: u16,
    pub short_hop: f32,
    pub full_hop: f32,
    pub air_jump: f32,
    pub air_jumps: u8,
    pub air_speed: f32,
    pub air_accel: f32,
    /// How much room it takes up on the ground. What can be hit is in its data file.
    pub radius: f32,
    pub height: f32,
    pub flight: Option<Flight>,
    pub can_grab: bool,
    /// Damage at which it breaks down in the yard, where nobody can be knocked off.
    pub breaks_at: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Flight {
    pub speed: f32,
    pub rise: f32,
    pub sink: f32,
    pub accel: f32,
    /// Energy per frame.
    pub cost: f32,
    /// Frames jump must be held in the air before flight takes over.
    pub hold: u16,
    /// Frames it can stay up, and frames on the ground to be ready again. Zero for no limit.
    pub time: u16,
    pub rest: u16,
    /// It climbs no higher than this, so that a double jump always reaches it.
    pub ceiling: f32,
}

// Everyone falls fast. That is what makes jumps quick and lets hits link: a fighter that floats away
// after a hit cannot be followed. `examples/combos.rs` measures it. A jump still takes its time on the way
// up, as Falcon's does in Melee: it leaves the ground at no great speed and slows down over some 20 frames.
const THIRD: Stats = Stats {
    weight: 82.0,
    gravity: 0.15 * U,
    heft: 0.2 * U,
    fall: 2.8 * U,
    fast_fall: 3.5 * U,
    walk: 0.55 * U,
    dash: 1.3 * U,
    run: 1.4 * U,
    traction: 0.08 * U,
    jump_squat: 4,
    short_hop: 1.86 * U,
    full_hop: 3.2 * U,
    air_jump: 3.03 * U,
    air_jumps: 1,
    air_speed: 1.0 * U,
    air_accel: 0.08 * U,
    radius: 0.34,
    height: 1.85,
    flight: Some(Flight {
        speed: 1.95 * U,
        rise: 1.3 * U,
        sink: -2.3 * U,
        accel: 0.2 * U,
        cost: 0.14,
        hold: 16,
        time: 0,
        rest: 0,
        ceiling: f32::INFINITY,
    }),
    can_grab: true,
    breaks_at: 150.0,
};

const ROBOT: Stats = Stats {
    weight: 120.0,
    gravity: 0.145 * U,
    heft: 0.17 * U,
    fall: 2.7 * U,
    fast_fall: 3.4 * U,
    walk: 0.45 * U,
    dash: 1.17 * U,
    run: 1.26 * U,
    traction: 0.07 * U,
    jump_squat: 4,
    short_hop: 1.8 * U,
    full_hop: 3.09 * U,
    air_jump: 2.77 * U,
    air_jumps: 1,
    air_speed: 1.1 * U,
    air_accel: 0.08 * U,
    radius: 0.46,
    height: 1.75,
    flight: None,
    can_grab: false,
    breaks_at: 100.0,
};

const FLYER: Stats = Stats {
    weight: 132.0,
    air_speed: 1.4 * U,
    air_accel: 0.07 * U,
    radius: 0.46,
    flight: Some(Flight {
        speed: 1.6 * U,
        rise: 1.2 * U,
        sink: -2.0 * U,
        accel: 0.1 * U,
        cost: 0.0,
        hold: 0,
        time: 540,
        rest: 90,
        ceiling: 4.6,
    }),
    breaks_at: 80.0,
    ..ROBOT
};

/// Broad and low, and nobody rolls faster.
const BALL: Stats = Stats {
    weight: 100.0,
    gravity: 0.145 * U,
    heft: 0.19 * U,
    fall: 2.75 * U,
    fast_fall: 3.45 * U,
    walk: 0.45 * U,
    dash: 1.35 * U,
    run: 1.53 * U,
    traction: 0.07 * U,
    jump_squat: 4,
    short_hop: 1.75 * U,
    full_hop: 3.06 * U,
    air_jump: 2.8 * U, // each a little lower than the last, see `ball::JUMPS`
    air_jumps: crate::ball::JUMPS.len() as u8,
    air_speed: 1.15 * U,
    air_accel: 0.085 * U,
    radius: 0.46,
    height: 1.42,
    flight: None,
    can_grab: true,
    breaks_at: 130.0,
};

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Third, Kind::Robot, Kind::Flyer, Kind::Ball];

    pub fn stats(self) -> &'static Stats {
        match self {
            Kind::Third => &THIRD,
            Kind::Robot => &ROBOT,
            Kind::Flyer => &FLYER,
            Kind::Ball => &BALL,
        }
    }

    pub fn id(self) -> u8 {
        self as u8
    }

    pub fn from_id(id: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|k| k.id() == id)
    }
}

// The order is part of replays. Blender actions use the same names.
macro_rules! moves {
    ($($(#[$doc:meta])* $name:ident),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
        pub enum Move { $($(#[$doc])* $name),+ }

        impl Move {
            pub const ALL: &'static [Move] = &[$(Self::$name),+];

            pub fn name(self) -> &'static str {
                match self { $(Self::$name => stringify!($name)),+ }
            }
        }
    };
}

moves! {
    Jab1,
    Jab2,
    Jab3,
    DashAttack,
    ForwardTilt,
    UpTilt,
    DownTilt,
    ForwardSmash,
    UpSmash,
    DownSmash,
    Nair,
    Fair,
    Bair,
    Uair,
    Dair,
    /// Specials. The robot has its own versions of some of these.
    Bolt,
    Rush,
    Rise,
    Discharge,
    /// Attacks out of flight, all of them electric: spinning, fist first, heels over head, and down
    /// like lightning.
    SkySpin,
    SkyLance,
    SkyArc,
    SkyDrop,
}

impl Move {
    /// What wears out when it is used too often, never 0.
    pub fn id(self) -> u8 {
        1 + self as u8
    }

    /// Only while flying, and flight goes on after it.
    pub fn sky(self) -> bool {
        matches!(self, Move::SkySpin | Move::SkyLance | Move::SkyArc | Move::SkyDrop)
    }
}

/// A place on a fighter's skeleton.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
pub enum Spot {
    /// The joint a bone starts from: `hand_r` is the right wrist.
    On(Bone),
    /// Off that joint by (right, up, forward) metres, as if the fighter stood the way the model was
    /// made. It turns and stretches with the bone.
    Near(Bone, Vec3),
}

impl Spot {
    pub fn bone(self) -> Bone {
        match self {
            Spot::On(b) | Spot::Near(b, _) => b,
        }
    }

    pub fn offset(self) -> Vec3 {
        match self {
            Spot::On(_) => Vec3::ZERO,
            Spot::Near(_, p) => p,
        }
    }
}

/// Where a fighter can be hit: a spherocylinder from `a` to `b`. When the bone at `b` is stretched,
/// so is this.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hurt {
    pub a: Spot,
    pub b: Spot,
    pub radius: f32,
    /// For a part that is not round to begin with, such as a chest that is wider than it is deep.
    #[serde(default = "one")]
    pub scale: Vec3,
}

fn one() -> Vec3 {
    Vec3::ONE
}

/// One hitbox, live from the first to the last of `frames`: a spherocylinder from `a` to `b`. It is
/// swept from where it was on the last frame. As in Melee its bones carry it but do not stretch it:
/// its size is the move's own.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hit {
    pub frames: (u16, u16),
    pub a: Spot,
    /// The far end: the fist or the foot.
    pub b: Spot,
    /// How far past `b` it goes, on the line from `a`.
    #[serde(default)]
    pub reach: f32,
    pub radius: f32,
    pub damage: f32,
    /// Degrees above horizontal. Over 90 sends the target behind the attacker, below 0 spikes.
    pub angle: f32,
    pub base: f32,
    pub growth: f32,
    /// Hits in one group strike a target once between them.
    #[serde(default)]
    pub group: u8,
    #[serde(default)]
    pub electric: bool,
    /// Frames its target cannot act for on top of what the launch gives.
    #[serde(default)]
    pub stun: u16,
    /// Frames both freeze for on top of what the damage gives, for blows that should feel heavy. Not on a shield.
    #[serde(default)]
    pub freeze: u16,
    /// Not a launch: holds the target near for the move's next hit, for this many frames. `World::pull`
    /// says how to get out.
    #[serde(default)]
    pub drag: u16,
}

impl Hit {
    pub fn live(&self, frame: u16) -> bool {
        (self.frames.0..=self.frames.1).contains(&frame)
    }
}

#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MoveData {
    pub total: u16,
    /// First frame another action may interrupt.
    pub iasa: u16,
    /// The same once it has hit something, for moves that are only safe when they land.
    #[serde(default = "never")]
    pub after_hit: u16,
    #[serde(default)]
    pub landing_lag: u16,
    /// Landing outside this inclusive interval gives only normal landing lag.
    #[serde(default = "whenever")]
    pub auto_cancel: (u16, u16),
    /// Frame at which a smash waits while the button is held.
    #[serde(default)]
    pub charge_at: u16,
    /// (frame, forward speed, upward speed) in Melee units.
    #[serde(default)]
    pub push: Option<(u16, f32, f32)>,
    /// (frame, grip): a foot comes down and stops the push from here on, at so many times the usual grip.
    #[serde(default)]
    pub plant: Option<(u16, f32)>,
    #[serde(default)]
    pub energy: f32,
    #[serde(default, deserialize_with = "forever")]
    pub hits: &'static [Hit],
}

impl MoveData {
    /// First frame open to another action, given the groups that have connected.
    pub fn interrupt_at(&self, hit_groups: u8) -> u16 {
        if hit_groups == 0 {
            self.iasa
        } else {
            self.iasa.min(self.after_hit)
        }
    }
}

fn never() -> u16 {
    999
}

fn whenever() -> (u16, u16) {
    (0, 999)
}

/// The tables are read once and kept for good.
fn forever<'de, D: Deserializer<'de>>(d: D) -> Result<&'static [Hit], D::Error> {
    Ok(Vec::leak(Vec::deserialize(d)?))
}

type Table<T> = [Option<T>; Move::ALL.len()];

fn table<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<Table<T>, D::Error> {
    struct Moves<T>(std::marker::PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for Moves<T> {
        type Value = Table<T>;

        fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
            f.write_str("a map keyed by move")
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            let mut entries = [const { None }; Move::ALL.len()];
            while let Some(m) = map.next_key::<Move>()? {
                if entries[m as usize].is_some() {
                    return Err(A::Error::custom(format_args!("{m:?} is defined twice")));
                }
                entries[m as usize] = Some(map.next_value()?);
            }
            Ok(entries)
        }
    }
    d.deserialize_map(Moves(std::marker::PhantomData))
}

/// One fighter's file in `crates/fight/data`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sheet {
    /// Name, parent, and where it starts in the model as made. Parents come first.
    bones: Vec<(Bone, Option<Bone>, Vec3)>,
    hurt: Vec<Hurt>,
    /// The middle of its shield, from where it stands, and how far that reaches while it is whole.
    shield: (Vec3, f32),
    #[serde(deserialize_with = "table")]
    moves: Table<MoveData>,
    #[serde(default, deserialize_with = "table")]
    same: Table<(Kind, Move)>,
}

/// Built into the program, so a replay or a trained agent cannot meet other numbers by accident.
static SHEETS: LazyLock<[Sheet; Kind::ALL.len()]> = LazyLock::new(|| {
    let mut sheets = [
        ("third", include_str!("../data/third.ron")),
        ("robot", include_str!("../data/robot.ron")),
        ("flyer", include_str!("../data/flyer.ron")),
        ("ball", include_str!("../data/ball.ron")),
    ]
    .map(|(name, text)| ron::from_str(text).unwrap_or_else(|e| panic!("data/{name}.ron:{e}")));
    prepare(&mut sheets).unwrap_or_else(|e| panic!("{e}"));
    sheets
});

mod check;
use check::prepare;

pub fn move_data(kind: Kind, m: Move) -> Option<MoveData> {
    SHEETS[kind as usize].moves[m as usize]
}

pub fn shield(kind: Kind) -> (Vec3, f32) {
    SHEETS[kind as usize].shield
}

pub fn hurtboxes(kind: Kind) -> &'static [Hurt] {
    &SHEETS[kind as usize].hurt
}

/// Every bone in its own numbered place, and the middle of the hips.
static SKELETONS: LazyLock<[([Rest; BONES], Vec3); Kind::ALL.len()]> = LazyLock::new(|| {
    Kind::ALL.map(|k| {
        // Bones it does not have stay at the root and do nothing.
        let mut all = [Rest::new(None, crate::skeleton::Role::Follow, Vec3::ZERO); BONES];
        for (b, parent, at) in &SHEETS[k as usize].bones {
            all[*b as usize] = Rest::new(parent.map(|p| p as usize), b.role(), model(*at));
        }
        let hips = link(&mut all);
        (all, hips)
    })
});

pub fn skeleton(kind: Kind) -> (&'static [Rest; BONES], Vec3) {
    let (bones, hips) = &SKELETONS[kind as usize];
    (bones, *hips)
}

/// Grab: live on frames 7 to 8.
pub const GRAB_LIVE: (u16, u16) = (7, 8);
pub const GRAB_TOTAL: u16 = 32;
/// The grab runs from the chest to between the hands and past them.
pub const GRAB: [Spot; 2] = [Spot::On(Bone::Spine3), Spot::On(Bone::HandR)];
pub const GRAB_REACH: f32 = 0.1;
pub const GRAB_RADIUS: f32 = 0.35;
/// A blow to somebody held: when it lands, how long it takes, what it does, and how long both freeze for it.
pub const PUMMEL_HIT: u16 = 4;
pub const PUMMEL_TOTAL: u16 = 14;
pub const PUMMEL_DAMAGE: f32 = 1.5;
pub const PUMMEL_LAG: u16 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub enum Throw {
    Forward,
    Back,
    Up,
    Down,
    /// Out of a grab in the air: whichever way the stick points, up, or flat onto the floor.
    AirSide,
    AirUp,
    AirDown,
    /// Out of the round one's wormhole, which it opens again in front of it, behind it or overhead.
    WarpAhead,
    WarpBack,
    WarpUp,
}

/// Frames on which somebody in the wormhole is gone, on which the way out is chosen, and on which it opens.
pub const WARP: (u16, u16, u16) = (7, 9, 13);

pub const THROW_RELEASE: u16 = 12;
/// How long two in the air hang there while the grabber picks a way to throw. Then it is down.
pub const HANG: u16 = 22;
/// Waiting on the floor after a grab in the air that missed.
pub const GRAB_LAG: u16 = 12;

impl Throw {
    pub fn id(self) -> u8 {
        100 + self as u8
    }

    pub fn warps(self) -> bool {
        matches!(self, Throw::WarpAhead | Throw::WarpBack | Throw::WarpUp)
    }

    /// The frame it lets go on.
    pub fn release(self) -> u16 {
        if self.warps() { 20 } else { THROW_RELEASE }
    }

    /// Damage, angle, base, growth.
    pub fn hit(self) -> (f32, f32, f32, f32) {
        match self {
            Throw::Forward => (7.0, 42.0, 58.0, 62.0),
            Throw::Back => (9.0, 135.0, 60.0, 68.0),
            Throw::Up => (6.0, 90.0, 68.0, 66.0),
            Throw::Down => (5.0, 84.0, 74.0, 42.0),
            Throw::AirSide => (7.0, 40.0, 56.0, 60.0),
            Throw::AirUp => (5.0, 90.0, 58.0, 58.0),
            // Always hard enough to knock them flat, never much harder.
            Throw::AirDown => (6.0, -90.0, 80.0, 12.0),
            Throw::WarpAhead => (9.0, 42.0, 56.0, 62.0),
            Throw::WarpBack => (9.0, 138.0, 56.0, 62.0),
            Throw::WarpUp => (7.0, 88.0, 66.0, 48.0),
        }
    }

    /// Frames until the thrower can act. Down is the one to follow up, up the one for later.
    pub fn total(self) -> u16 {
        match self {
            Throw::Forward | Throw::Back => 30,
            Throw::Up => 28,
            Throw::Down | Throw::AirUp | Throw::AirDown => 24,
            Throw::AirSide => 28,
            Throw::WarpAhead | Throw::WarpBack => 40,
            Throw::WarpUp => 34,
        }
    }
}
