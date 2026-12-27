//! Whoever steers the round one. They stand on a rock of their own behind the fight, with the remote, and are
//! only for show: nothing can reach them, and how far the remote gets is the fight's business
//! (`dreamland_fight::ball::signal`). The third does it, unless somebody plays as him. Then the second does.

use crate::arena::Slab;
use crate::rig::{Actor, Body, Look, Rig};
use crate::{Match, Tick};
use bevy::prelude::*;
use dreamland_engine::retro::model;
use dreamland_engine::view::Retro;
use dreamland_fight::fighter::flat;
use dreamland_fight::pose::Manner;
use dreamland_fight::world::up;
use dreamland_fight::{Action, Fighter, Kind};

pub fn plugin(app: &mut App) {
    app.init_resource::<Handlers>()
        .add_systems(FixedUpdate, stand.in_set(Tick).after(crate::tick).before(crate::rig::fill))
        .add_systems(Update, (furnish, carry.after(crate::rig::bend)));
}

/// How far behind the edge of the stage, how far apart, and how high.
const BEHIND: f32 = 3.4;
const ASIDE: f32 = 0.24;
const HIGH: f32 = 0.35;

#[derive(Clone)]
pub struct Seat {
    look: Look,
    f: Fighter,
    /// Where on the way round the stage.
    angle: f32,
    startled: bool,
}

/// One for each fighter that needs one.
#[derive(Resource, Default)]
pub struct Handlers([Option<Seat>; 2]);

impl Handlers {
    pub fn actors(&self) -> impl Iterator<Item = Actor> + '_ {
        self.0.iter().flatten().map(|s| Actor {
            manner: Manner::Steer { startled: s.startled },
            ..Actor::calm(s.look, s.f.clone())
        })
    }
}

/// Who steers whom.
fn looks(kinds: [Kind; 2]) -> [Option<Look>; 2] {
    let mut third = kinds.contains(&Kind::Third);
    kinds.map(|k| {
        (k == Kind::Ball).then(|| {
            if std::mem::replace(&mut third, true) {
                Look::Second
            } else {
                Look::Third { gloves: true }
            }
        })
    })
}

fn stand(m: Res<Match>, mut h: ResMut<Handlers>) {
    let w = &m.fight;
    let back = up(w.line);
    for (i, look) in looks([0, 1].map(|i| w.fighters[i].kind)).into_iter().enumerate() {
        let Some(look) = look else {
            h.0[i] = None;
            continue;
        };
        let ball = &w.fighters[i];
        // Behind the fight as the camera sees it, on the side its fighter began on.
        let want = back.to_angle() + if i == 0 { -ASIDE } else { ASIDE };
        let new = h.0[i].is_none() || w.time < 2;
        let s = h.0[i].get_or_insert_with(|| Seat {
            look,
            f: Fighter::new(Kind::Third, Vec3::ZERO, Vec2::Y),
            angle: want,
            startled: false,
        });
        s.look = look;
        let off = Vec2::from_angle(s.angle).angle_to(Vec2::from_angle(want));
        s.angle += if new { off } else { (off * 0.06).clamp(-0.03, 0.03) };
        let out = Vec2::from_angle(s.angle) * (ball.arena.radius + BEHIND);
        let bob = (w.time as f32 * 0.021 + i as f32 * 2.0).sin() * 0.07;
        let at = Vec3::new(out.x, HIGH + bob, out.y);
        s.f.prev = if new { at } else { s.f.pos };
        s.f.pos = at;
        let gone = matches!(ball.action, Action::Out);
        let to = if gone { -out } else { flat(ball.pos) - out };
        s.f.facing =
            s.f.facing
                .lerp(to.normalize_or(-out), if new { 1.0 } else { 0.12 })
                .normalize_or(Vec2::Y);
        // What is pressed is what the hands do.
        (s.f.input, s.f.up, s.f.right) = (ball.input, ball.up, w.line);
        s.startled = gone || matches!(ball.action, Action::Hurt { .. } | Action::Dizzy | Action::Blackout { .. });
    }
}

#[derive(Component)]
struct Rock(usize);
#[derive(Component)]
struct Remote(usize);

/// Their rocks and remotes, while there is a fight.
#[allow(clippy::too_many_arguments)]
fn furnish(
    mut commands: Commands,
    m: Option<Res<Match>>,
    mut h: ResMut<Handlers>,
    assets: Res<AssetServer>,
    retro: Res<Retro>,
    between: Res<crate::pace::Between>,
    mut look: Local<bool>,
    mut rocks: Query<(Entity, &Rock, &mut Transform)>,
    remotes: Query<(Entity, &Remote)>,
) {
    if m.is_none() && h.0.iter().any(Option::is_some) {
        *h = default();
    }
    let turned = std::mem::replace(&mut *look, retro.0) != retro.0;
    let (mut rock, mut remote) = ([false; 2], [false; 2]);
    for (e, r, mut t) in &mut rocks {
        match &h.0[r.0] {
            Some(s) if !turned => {
                rock[r.0] = true;
                t.translation = s.f.prev.lerp(s.f.pos, between.0);
            }
            _ => commands.entity(e).despawn(),
        }
    }
    for (e, r) in &remotes {
        match &h.0[r.0] {
            Some(_) if !turned => remote[r.0] = true,
            _ => commands.entity(e).despawn(),
        }
    }
    let scene = |file| WorldAssetRoot(assets.load(GltfAssetLabel::Scene(0).from_asset(model(file, retro.0))));
    for i in 0..2 {
        let Some(s) = &h.0[i] else { continue };
        if !rock[i] {
            let at = Transform::from_translation(s.f.pos).with_scale(Vec3::splat(0.55));
            commands.spawn((Rock(i), Slab(None), scene("stage_platform"), at, Visibility::Inherited));
        }
        if !remote[i] {
            commands.spawn((Remote(i), Slab(None), scene("remote"), Transform::default(), Visibility::Hidden));
        }
    }
}

/// The remote goes where the hands are.
fn carry(
    cast: Res<crate::rig::Cast>,
    h: Res<Handlers>,
    rigs: Query<(&Body, &Rig)>,
    mut remotes: Query<(&Remote, &mut Transform, &mut Visibility)>,
) {
    let first = cast.actors.len() - h.0.iter().flatten().count().min(cast.actors.len());
    for (r, mut t, mut v) in &mut remotes {
        let who = first + h.0[..r.0].iter().flatten().count();
        let hands = rigs
            .iter()
            .find(|(b, _)| b.who == who)
            .and_then(|(_, rig)| Some([rig.tips[0]?.0, rig.tips[1]?.0]));
        let (Some([a, b]), Some(s)) = (hands, &h.0[r.0]) else {
            v.set_if_neq(Visibility::Hidden);
            continue;
        };
        v.set_if_neq(Visibility::Inherited);
        let ahead = Vec3::new(s.f.facing.x, 0.0, s.f.facing.y);
        let across = (b - a).normalize_or(Vec3::X);
        let up = (across.cross(ahead) + ahead * -0.45).normalize_or(Vec3::Y);
        let back = across.cross(up).normalize_or(-ahead);
        t.translation = (a + b) * 0.5 + up * 0.02;
        t.rotation = Quat::from_mat3(&Mat3::from_cols(across, back.cross(across), back));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_third_steers_unless_he_plays() {
        let third = Look::Third { gloves: true };
        assert_eq!(looks([Kind::Ball, Kind::Robot]), [Some(third), None]);
        assert_eq!(looks([Kind::Third, Kind::Ball]), [None, Some(Look::Second)]);
        assert_eq!(looks([Kind::Ball, Kind::Third]), [Some(Look::Second), None]);
        assert_eq!(looks([Kind::Ball, Kind::Ball]), [Some(third), Some(Look::Second)]);
        assert_eq!(looks([Kind::Third, Kind::Robot]), [None, None]);
    }
}
