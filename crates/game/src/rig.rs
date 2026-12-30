//! Puts the models on the fighters and bends their skeletons the way the fight's bodies are bent.

use crate::soft::Soft;
use crate::{Match, Screen, Setup};
use bevy::camera::visibility::NoFrustumCulling;
use bevy::gltf::GltfMaterialName;
use bevy::prelude::*;
use bevy::world_serialization::WorldInstanceReady;
use dreamland_engine::toon::{Close, Stuff, Toon, ToonExt, ToonParams};
use dreamland_fight::body::{Body as Flesh, yaw_of};
use dreamland_fight::fighter::flat;
use dreamland_fight::pose::Manner;
use dreamland_fight::skeleton::{Bone as Named, Posed, Rest, Role, link, solve};
use dreamland_fight::{Action, Fighter, Kind};

pub fn plugin(app: &mut App) {
    app.init_resource::<Cast>()
        .add_observer(ready)
        .add_systems(FixedUpdate, (fill, animate).chain().after(crate::tick))
        .add_systems(Update, (spawn, bend, tint));
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Look {
    Third { gloves: bool },
    Second,
    Robot,
    Flyer,
    Ball,
}

impl Look {
    fn file(self) -> &'static str {
        match self {
            Look::Third { .. } => "third",
            Look::Second => "second",
            Look::Robot => "robot",
            Look::Flyer => "flyer",
            Look::Ball => "ball",
        }
    }
}

#[derive(Clone)]
pub struct Actor {
    pub look: Look,
    pub f: Fighter,
    pub manner: Manner,
    /// How the ground climbs along x and z where they stand.
    pub slope: Vec2,
    /// In a fight, where the fight crate moves the body too.
    pub live: bool,
}

impl Actor {
    /// Someone who is not in a fight.
    pub fn calm(look: Look, f: Fighter) -> Self {
        Self {
            look,
            f,
            manner: Manner::Calm,
            slope: Vec2::ZERO,
            live: false,
        }
    }
}

/// Everyone on show, whether they come from a fight, the story or the menu.
#[derive(Resource, Default)]
pub struct Cast {
    pub actors: Vec<Actor>,
    pub time: u32,
    /// Paused: hold everyone still.
    pub still: bool,
    /// Frames of a fight online that were just played again.
    pub back: u32,
}

fn look_of(kind: Kind, gloves: bool) -> Look {
    match kind {
        Kind::Third => Look::Third { gloves },
        Kind::Robot => Look::Robot,
        Kind::Flyer => Look::Flyer,
        Kind::Ball => Look::Ball,
    }
}

pub fn fill(
    mut cast: ResMut<Cast>,
    handlers: Res<crate::handler::Handlers>,
    m: Option<Res<Match>>,
    screen: Res<State<Screen>>,
    shoot: Option<Res<crate::shoot::Plan>>,
    setup: Res<Setup>,
) {
    if let Some(m) = m {
        cast.actors = m
            .fight
            .fighters
            .iter()
            .enumerate()
            .map(|(i, f)| Actor {
                look: look_of(f.kind, !m.bare),
                f: f.clone(),
                manner: if i == 0 { m.manner } else { Manner::Ready },
                slope: Vec2::ZERO,
                // The fight poses its fighters itself, and knows nothing of standing about.
                live: i != 0 || m.manner == Manner::Ready,
            })
            .chain(m.extra.iter().cloned())
            .chain(handlers.actors())
            .collect();
        cast.time = m.fight.time;
        cast.still = m.still() && shoot.is_none();
        cast.back = m.back();
    } else if !matches!(screen.get(), Screen::Story | Screen::Roam) {
        // In the menu: you, and whoever is picked as the opponent.
        cast.time += 1;
        cast.still = false;
        if cast.actors.len() == 2
            && cast
                .actors
                .iter()
                .zip(setup.kinds)
                .all(|(a, k)| !a.live && a.manner == Manner::Ready && a.f.kind == k)
        {
            return;
        }
        let (you, foe) = (Vec3::new(-0.75, 0.0, 0.0), Vec3::new(0.95, 0.0, -0.9));
        let stand = |kind: Kind, look, at: Vec3, to: Vec3| {
            let mut f = Fighter::new(kind, at, flat(to - at).normalize_or(Vec2::Y));
            if kind == Kind::Flyer {
                f.pos.y = 0.45;
                f.grounded = false;
                f.action = Action::Fly;
            }
            Actor {
                look,
                f,
                manner: Manner::Ready,
                slope: Vec2::ZERO,
                live: false,
            }
        };
        let front = Vec3::new(0.4, 0.0, 5.0);
        let look = |i: usize| look_of(setup.kinds[i], true);
        cast.actors = vec![
            stand(setup.kinds[0], look(0), you, front),
            stand(setup.kinds[1], look(1), foe, front),
        ];
    }
}

#[derive(Component)]
pub struct Body {
    pub who: usize,
    file: &'static str,
    kind: Kind,
}

struct Bone {
    entity: Entity,
    rest: Transform,
    rot: Quat,
}

#[derive(Component)]
pub struct Rig {
    bones: Vec<Bone>,
    /// The same bones, as the solver wants them.
    plan: Vec<Rest>,
    posed: Vec<Posed>,
    hips: Vec3,
    pub body: Flesh,
    pos: (Vec3, Vec3),
    /// Not put anywhere yet.
    fresh: bool,
    /// How far off from where they really are we show them, after a rollback has moved them.
    slip: Vec3,
    slope: Vec2,
    soft: Soft,
    materials: Vec<Handle<Toon>>,
    /// Bare hands and gloves: only one pair shows.
    hands: Option<Entity>,
    gloves: Option<Entity>,
    /// Joints in model space after the last solve, for lightning to jump between.
    pub joints: Vec<Vec3>,
    /// World places of (end, middle) for the left and right hand, then the feet.
    pub tips: [Option<(Vec3, Vec3)>; 4],
}

/// Keep one model per actor.
fn spawn(mut commands: Commands, cast: Res<Cast>, bodies: Query<(Entity, &Body)>, assets: Res<AssetServer>) {
    let mut have = vec![false; cast.actors.len()];
    for (e, b) in &bodies {
        if cast.actors.get(b.who).is_some_and(|a| a.look.file() == b.file) && !have[b.who] {
            have[b.who] = true;
        } else {
            commands.entity(e).despawn();
        }
    }
    for (who, a) in cast.actors.iter().enumerate().filter(|(i, _)| !have[*i]) {
        let file = a.look.file();
        let scene = assets.load(GltfAssetLabel::Scene(0).from_asset(format!("models/{file}.glb")));
        commands.spawn((
            Body { who, file, kind: a.f.kind },
            WorldAssetRoot(scene),
            Transform::default(),
            Visibility::Hidden,
        ));
    }
}

/// The part a bone plays, from its name in the model.
pub(crate) fn role(name: &str) -> Role {
    if name == "Root" {
        return Role::Root;
    }
    ron::from_str::<Named>(name).map_or(Role::Follow, Named::role)
}

/// The same for a second robot.
const RUST: Color = Color::linear_rgb(1.9, 0.55, 0.38);
/// What the dye of the second third's clothes does to the first's.
const OTHER: Color = Color::linear_rgb(3.6, 0.42, 0.20);

/// What somebody's materials are made of, and how many metres the pictures of each cover: measured from the models.
fn made_of(material: &str) -> Vec4 {
    let (stuff, metres) = match material {
        // Wool, denim, linen and leather in one: painted on the mesh by `characters.py`.
        "clothes_baked" => (Stuff::Painted, 2.5),
        "gloves_baked" => (Stuff::Leather, 0.62),
        "second_skin" => (Stuff::Skin, 1.4),
        "robot_mesh_baked" | "flyer_mesh_baked" => (Stuff::Paint, 6.1),
        "ball_mesh_baked" => (Stuff::Paint, 6.8),
        _ => (Stuff::Nothing, 0.0),
    };
    stuff.close(metres)
}

const FINGERS: [&str; 5] = ["thumb", "index", "middle", "ring", "pinky"];

#[allow(clippy::too_many_arguments)]
fn ready(
    on: On<WorldInstanceReady>,
    mut commands: Commands,
    cast: Res<Cast>,
    bodies: Query<&Body>,
    children: Query<&Children>,
    nodes: Query<(&Name, &Transform)>,
    meshes: Query<(&MeshMaterial3d<StandardMaterial>, Option<&GltfMaterialName>)>,
    standard: Res<Assets<StandardMaterial>>,
    close: Res<Close>,
    mut toons: ResMut<Assets<Toon>>,
) {
    let Ok(body) = bodies.get(on.entity) else { return };
    // Two of the same in one fight: the other one is red. Outside of one everybody is who they are.
    let kind = |i: usize| cast.actors.get(i).filter(|a| a.live).map(|a| a.f.kind);
    let other = body.who == 1 && kind(1).is_some() && kind(0) == kind(1);
    let dye = if body.kind == Kind::Third { OTHER } else { RUST };
    let mut materials = vec![];
    let (mut hands, mut gloves) = (None, None);
    for e in children.iter_descendants(on.entity) {
        match nodes.get(e).map(|(n, _)| n.as_str()) {
            Ok("hands") => hands = Some(e),
            Ok("gloves") => gloves = Some(e),
            _ => {}
        }
        let Ok((base, name)) = meshes.get(e) else { continue };
        let Some(base) = standard.get(&base.0) else { continue };
        let mut base = base.clone();
        if body.kind == Kind::Third {
            // Cloth has an inside: a high kick shows it.
            base.cull_mode = None;
            base.double_sided = true;
        }
        if other && base.base_color_texture.is_some() {
            base.base_color = dye;
        }
        let h = toons.add(Toon {
            base,
            extension: ToonExt {
                params: ToonParams {
                    rim: Vec4::new(0.46, 0.62, 0.94, 0.44),
                    style: Vec4::new(0.36, 4.0, 0.0, 0.0),
                    close: name.map_or(Vec4::ZERO, |n| made_of(&n.0)),
                    ..default()
                },
                close: Some(close.0.clone()),
                ..default()
            },
        });
        materials.push(h.clone());
        commands
            .entity(e)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert((MeshMaterial3d(h), NoFrustumCulling));
    }

    let mut bones: Vec<Bone> = vec![];
    let mut plan: Vec<Rest> = vec![];
    let mut names: Vec<String> = vec![];
    let mut stack: Vec<(Entity, Option<usize>)> = children
        .iter_descendants(on.entity)
        .filter(|e| nodes.get(*e).is_ok_and(|(n, _)| role(n) == Role::Root))
        .map(|e| (e, None))
        .collect();
    while let Some((e, parent)) = stack.pop() {
        let Ok((name, t)) = nodes.get(e) else { continue };
        let (pp, pr) = parent.map_or((Vec3::ZERO, Quat::IDENTITY), |i: usize| (plan[i].pos, bones[i].rot));
        let i = bones.len();
        bones.push(Bone {
            entity: e,
            rest: *t,
            rot: (pr * t.rotation).normalize(),
        });
        plan.push(Rest::new(parent, role(name), pp + pr * t.translation));
        names.push(name.to_string());
        if let Ok(c) = children.get(e) {
            stack.extend(c.iter().map(|c| (c, Some(i))));
        }
    }
    let hips = link(&mut plan);
    let at = |n: &str| names.iter().position(|x| x == n).map(|i| plan[i].pos);
    let mut fingers: Vec<(usize, Vec3, f32)> = vec![];
    for (i, n) in names.iter().enumerate() {
        // Fingers curl around the line of the knuckles, toward the body.
        let Some(f) = FINGERS.iter().position(|f| n.starts_with(f)) else {
            continue;
        };
        let s = if n.ends_with("_r") { "_r" } else { "_l" };
        let (Some(a), Some(b)) = (at(&format!("index_01{s}")), at(&format!("pinky_01{s}"))) else {
            continue;
        };
        let mut axis = (a - b).normalize_or(Vec3::Z);
        let child = plan.iter().find(|b| b.parent == Some(i)).map(|b| b.pos - plan[i].pos);
        let amount = match child {
            None => 0.7,
            Some(_) if f == 0 => 0.45,
            Some(_) => 1.35,
        };
        let inward = if s == "_l" { Vec3::X } else { Vec3::NEG_X };
        match child {
            Some(c) if (Quat::from_axis_angle(axis, 1.0) * c).dot(inward) < c.dot(inward) => axis = -axis,
            // Finger tips have no child to tell the direction by: copy the joint before them.
            None => {
                let before = fingers.iter().find(|f| Some(f.0) == plan[i].parent);
                axis = before.map_or(axis, |f| f.1);
            }
            _ => {}
        }
        fingers.push((i, axis, amount));
    }
    // A thumb does not curl like the others: it folds over them.
    for s in ["_l", "_r"] {
        let get = |n: &str| names.iter().position(|x| *x == format!("{n}{s}"));
        let (Some(hand), Some(a), Some(b), Some(one), Some(two)) = (
            get("hand"),
            at(&format!("index_01{s}")),
            at(&format!("pinky_01{s}")),
            get("thumb_01"),
            get("thumb_02"),
        ) else {
            continue;
        };
        let ahead = ((a + b) / 2.0 - plan[hand].pos).normalize_or(Vec3::NEG_Y);
        let across = (b - a).normalize_or(Vec3::Z);
        let mut palm = ahead.cross(across).normalize_or(Vec3::NEG_Y);
        let inward = if s == "_l" { Vec3::X } else { Vec3::NEG_X };
        if palm.dot(inward + Vec3::NEG_Y) < 0.0 {
            palm = -palm;
        }
        let Some(three) = plan.iter().position(|p| p.parent == Some(two)) else {
            continue;
        };
        let lies = [plan[two].pos - plan[one].pos, plan[three].pos - plan[two].pos].map(|d| d.normalize_or(ahead));
        let first = Quat::from_rotation_arc(lies[0], (ahead * 0.75 + palm * 0.60 + across * 0.15).normalize());
        let second = Quat::from_rotation_arc(lies[1], first.inverse() * (across * 0.85 + ahead * 0.35 + palm * 0.25).normalize());
        for f in &mut fingers {
            let turn = match f.0 {
                i if i == one => first,
                i if i == two => second,
                i if i == three => Quat::from_axis_angle(second.to_axis_angle().0, 0.35),
                _ => continue,
            };
            (f.1, f.2) = turn.to_axis_angle();
        }
    }
    for (i, axis, amount) in fingers {
        plan[i].role = Role::Finger(axis, amount);
    }
    commands.entity(on.entity).insert(Rig {
        soft: Soft::new(&names, &plan),
        posed: vec![Posed::REST; bones.len()],
        bones,
        plan,
        hips,
        body: Flesh::new(body.kind, Vec2::NEG_Y),
        pos: default(),
        fresh: true,
        slip: Vec3::ZERO,
        slope: Vec2::ZERO,
        materials,
        joints: vec![],
        tips: default(),
        hands,
        gloves,
    });
}

fn animate(cast: Res<Cast>, mut rigs: Query<(&Body, &mut Rig)>) {
    for (b, mut r) in &mut rigs {
        let Some(a) = cast.actors.get(b.who) else { continue };
        let f = &a.f;
        r.pos.0 = r.pos.1;
        // Another model may come in while everybody is held still, and has to stand somewhere.
        let fresh = std::mem::take(&mut r.fresh);
        if cast.still && !fresh {
            continue;
        }
        if a.live {
            r.body = f.body.clone();
        } else {
            if fresh {
                r.body = Flesh::new(b.kind, f.facing);
                r.body.waiting = b.who as u32 * 103;
            }
            r.body.tick(f, a.manner);
        }
        // If the past has changed, glide over to where they are instead of jumping there.
        r.slip = 0.75 * if cast.back > 0 { r.pos.0 - f.prev } else { r.slip };
        if fresh || r.slip.length() > 3.0 {
            r.slip = Vec3::ZERO;
        }
        r.pos.1 = f.pos + r.slip;
        if fresh || (r.pos.1 - r.pos.0).length() > 3.0 {
            r.pos.0 = r.pos.1; // respawned
            let y = &mut r.body;
            (y.last, y.spin.0, y.yaw.0) = (y.now, y.spin.1, y.yaw.1);
            (y.rotor.0, y.stretch.0) = (y.rotor.1, y.stretch.1);
            y.clip.0 = y.clip.1;
        }
        if cast.time < 2 {
            r.body.yaw = (yaw_of(f.facing), yaw_of(f.facing));
        }
        // Whoever was struck shakes, less and less until it is let go.
        if f.hitlag > 0 && matches!(f.action, Action::Hurt { .. } | Action::ShieldStun { .. }) {
            let size = 0.02 + (f.hitlag as f32 * 0.009).min(0.11);
            let s = if f.hitlag % 2 == 0 { size } else { -size };
            r.pos.1 += Vec3::new(f.right().x, 0.0, f.right().y) * s + Vec3::Y * (s * 0.3).max(0.0);
            r.pos.0 = r.pos.1;
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn bend(
    cast: Res<Cast>,
    between: Res<crate::pace::Between>,
    time: Res<Time>,
    mut rigs: Query<(Entity, &Body, &mut Rig, &mut Visibility)>,
    mut parts: Query<&mut Visibility, Without<Rig>>,
    mut transforms: Query<&mut Transform, Without<Camera3d>>,
    eye: Single<&Transform, With<Camera3d>>,
) {
    let k = if cast.still { 1.0 } else { between.0 };
    // As much in a second at any frame rate.
    let settle = 1.0 - (-13.4 * time.delta_secs()).exp();
    let eye = eye.translation;
    for (e, b, mut rig, mut vis) in &mut rigs {
        let r = &mut *rig;
        if r.fresh {
            continue;
        }
        let Some(a) = cast.actors.get(b.who) else {
            *vis = Visibility::Hidden;
            continue;
        };
        // Blink while untouchable after a respawn.
        let gone = a.f.there.1 < 0.03 && a.f.there.0 < 0.2;
        let shown = a.f.action != Action::Out && !gone && (a.f.invuln == 0 || !a.f.grounded || cast.time % 8 < 5);
        // In a corner the camera has nowhere to go but into him.
        let shown = shown && (a.live || eye.distance(a.f.pos + Vec3::Y * 1.4) > 0.75);
        *vis = if shown { Visibility::Inherited } else { Visibility::Hidden };
        let gloves = a.look == Look::Third { gloves: true };
        for (e, on) in [(r.gloves, gloves), (r.hands, !gloves)] {
            if let Some(mut v) = e.and_then(|e| parts.get_mut(e).ok()) {
                v.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
            }
        }
        let y = &r.body;
        r.slope += (Vec2::new(a.slope.dot(a.f.right()), a.slope.dot(a.f.facing)) - r.slope) * settle;
        if r.slope.length_squared() < 1e-8 {
            r.slope = Vec2::ZERO;
        }
        let (p, extra) = y.between(&a.f, k, r.slope);
        solve(&r.plan, r.hips, &p, &extra, &mut r.posed);

        // Through a wormhole they get smaller and smaller, about their middle, and bigger again.
        let there = (a.f.there.0 + (a.f.there.1 - a.f.there.0) * k).max(0.02);
        let mut whole = Transform {
            translation: r.pos.0.lerp(r.pos.1, k),
            rotation: Quat::from_rotation_y(y.yaw.0 + (y.yaw.1 - y.yaw.0) * k),
            scale: y.stretch.0.lerp(y.stretch.1, k),
        };
        // Cloth and hair hang still while a hit freezes the picture.
        let dt = if cast.still || a.f.hitlag > 0 { 0.0 } else { time.delta_secs() };
        r.soft.step(&r.plan, &mut r.posed, &whole, dt);
        whole.translation.y += (a.f.centre().y - a.f.pos.y) * (1.0 - there);
        whole.scale *= there;

        for (i, b) in r.bones.iter().enumerate() {
            let up = r.plan[i].parent;
            let (pr, ps) = up.map_or((Quat::IDENTITY, 1.0), |q| (r.posed[q].turn * r.bones[q].rot, r.posed[q].size));
            let Ok(mut t) = transforms.get_mut(b.entity) else { continue };
            t.rotation = (pr.inverse() * r.posed[i].turn * b.rot).normalize();
            t.scale = b.rest.scale * (r.posed[i].size / ps);
            match up {
                None => t.translation = r.posed[i].pos,
                // Cloth stretches, so its joints are not always as far apart as in the model.
                Some(q) if r.soft.owns(i) => t.translation = pr.inverse() * (r.posed[i].pos - r.posed[q].pos) / ps,
                _ => (),
            }
        }
        if let Ok(mut t) = transforms.get_mut(e) {
            *t = whole;
        }
        r.tips = [Role::Hand(0), Role::Hand(1), Role::Foot(0), Role::Foot(1)].map(|role| {
            let i = r.plan.iter().position(|b| b.role == role)?;
            let mid = r.plan[i].parent?;
            let at = r.posed[i];
            let offset = match role {
                Role::Hand(_) => r.plan[mid].dir * r.plan[mid].len * 0.25,
                _ => {
                    let leg = dreamland_fight::pose::legs(b.kind);
                    Vec3::new(0.0, -leg.sole, -leg.ball)
                }
            };
            let end = at.pos + at.turn * offset * at.size;
            Some((whole * end, whole * r.posed[mid].pos))
        });
        r.joints.clear();
        r.joints.extend(
            r.plan
                .iter()
                .zip(&r.posed)
                .enumerate()
                .filter(|(i, (b, _))| !matches!(b.role, Role::Finger(..) | Role::Root) && !r.soft.owns(*i))
                .map(|(_, (_, p))| whole * p.pos),
        );
    }
}

/// Flash on hit, glow with charge, go dark in a blackout.
fn tint(cast: Res<Cast>, rigs: Query<(&Body, &Rig)>, mut toons: ResMut<Assets<Toon>>) {
    for (b, r) in &rigs {
        let Some(f) = cast.actors.get(b.who).map(|a| &a.f) else { continue };
        let pulse = 0.5 + 0.5 * (cast.time as f32 * 0.9).sin();
        let flash = match f.action {
            // Fades within the freeze, and only the outline is bright.
            Action::Hurt { .. } if f.hitlag > 2 => Vec4::new(1.6, 1.6, 1.8, (f.hitlag as f32 * 0.05).min(0.5)),
            Action::Attack { .. } if f.charge > 0 && f.hit_groups == 0 => Vec4::new(0.5, 1.6, 4.0, 0.25 + 0.3 * pulse),
            Action::Fly if f.uses_energy() => Vec4::new(0.3, 1.1, 3.2, 0.3 + 0.12 * pulse),
            Action::Blackout { over: false } => Vec4::new(0.0, 0.0, 0.02, 0.45),
            Action::Blackout { over: true } => Vec4::new(0.8, 1.4, 3.0, 0.4 * pulse),
            // About to overload.
            _ if f.uses_energy() && f.energy > 85.0 => Vec4::new(0.3, 1.1, 3.0, 0.4 * pulse),
            _ => Vec4::ZERO,
        };
        for h in &r.materials {
            let changed = toons.get(h).is_some_and(|t| t.extension.params.flash != flash);
            if let Some(mut t) = changed.then(|| toons.get_mut(h)).flatten() {
                t.extension.params.flash = flash;
            }
        }
    }
}
