//! What you fight on: the floating stage that is built in, and stages out of levels. Where the
//! floating one is in the story is undecided.

use crate::camera::Eye;
use bevy::camera::primitives::Aabb;
use bevy::light::{CascadeShadowConfigBuilder, NotShadowCaster};
use bevy::prelude::*;
use bevy::world_serialization::WorldInstanceReady;
use dreamland_engine::level::part::{Air, Platform, Sky};
use dreamland_engine::level::{Level, load};
use dreamland_engine::place::{Place, Places};
use dreamland_engine::retro::model;
use dreamland_engine::toon::{Lamps, Toon, ToonExt, ToonParams};
use dreamland_engine::view::Retro;
use dreamland_fight::Arena;
use dreamland_fight::stage::{Disc, Stage};

pub fn plugin(app: &mut App) {
    app.insert_resource(ClearColor(Color::BLACK))
        .insert_resource(GlobalAmbientLight::default())
        .add_observer(ready)
        .insert_resource(Stages::find())
        .add_systems(Startup, (build, furnish))
        .add_systems(Update, (stand, adopt, part));
}

/// The stages to choose from. The first is the one built in, the rest are levels.
#[derive(Resource)]
pub struct Stages(pub Vec<String>);

impl Stages {
    fn find() -> Self {
        // A page cannot look through its files. These have to be in `web/build.sh`.
        #[cfg(target_arch = "wasm32")]
        let levels = ["practice".to_string()];
        #[cfg(not(target_arch = "wasm32"))]
        let levels = load::all().into_iter().filter(|n| load::mentions(n, "::part::Stage\""));
        Self(std::iter::once("floating".to_string()).chain(levels).collect())
    }
}

/// The rules of a level's stage.
pub fn of(level: &Level) -> Result<Arena, String> {
    let (_, s) = level.stage().ok_or("it has no Stage")?;
    let platforms = level.things.iter().filter_map(|t| {
        Some(Disc {
            at: t.pos,
            radius: t.part::<Platform>()?.radius,
            ledge: t.part::<Platform>()?.ledge,
        })
    });
    let stage = Stage {
        radius: s.radius,
        walled: false,
        ledge: s.ledge,
        platforms: platforms.collect(),
        side: s.side,
        top: s.top,
        bottom: s.bottom,
    };
    match stage.problem() {
        Some(p) => Err(p),
        None => Ok(stage.into()),
    }
}

/// Whether a stage is there to go to. Ask until it is.
pub fn fetch(name: &str, assets: &AssetServer) -> Result<bool, String> {
    if name == "floating" { Ok(true) } else { load::fetch(name, assets) }
}

/// Go to a stage by its name and find out its rules.
pub fn enter(places: &mut Places, name: &str) -> Result<Arena, String> {
    if name == "floating" {
        places.go(Place::HOME);
        return Ok(Arena::floating());
    }
    let p = places.open(name)?;
    let was = places.here();
    places.go(p);
    of(places.level()).inspect_err(|_| places.go(was))
}

/// The light of the floating stage. In retro mode it was placed by eye.
fn furnish(mut places: ResMut<Places>) {
    let mut lamps = Lamps {
        ambient: Vec4::new(0.40, 0.39, 0.50, 0.0),
        ..default()
    };
    lamps.add_sun(Vec3::new(6.0, 11.0, -4.5), Vec3::new(0.86, 0.66, 0.42));
    lamps.add_sun(Vec3::new(-7.0, 6.0, 9.0), Vec3::new(0.34, 0.38, 0.50));
    lamps.add_sun(Vec3::new(-9.0, 3.0, -7.0), Vec3::new(0.14, 0.24, 0.44));
    let air = Air {
        sky: Sky::Storm,
        backdrop: Vec3::new(0.012, 0.016, 0.03),
        ambient: Vec3::new(0.62, 0.72, 1.0),
        ambient_brightness: 120.0,
        reflections: 1000.0,
        fog: 0.0,
        music: String::new(),
        ..default()
    };
    places.furnish(air, lamps);
}

/// The main slab, or one of the platforms over it.
#[derive(Component, Clone, Copy)]
pub struct Slab(pub Option<Disc>);

/// What a platform is drawn with, so it can fade when it comes between you and the fight.
#[derive(Component)]
pub struct Deck {
    disc: Disc,
    fade: f32,
    material: Handle<Toon>,
    /// The same with nothing in the way.
    clear: ToonParams,
}

/// Put the stage out, and again when the look changes.
fn stand(
    mut commands: Commands,
    assets: Res<AssetServer>,
    retro: Res<Retro>,
    old: Query<Entity, With<Slab>>,
    mut look: Local<Option<bool>>,
) {
    if *look == Some(retro.0) {
        return;
    }
    *look = Some(retro.0);
    old.iter().for_each(|e| commands.entity(e).despawn());
    let mut put = |file: &str, at: Vec3, slab: Slab| {
        let scene = assets.load(GltfAssetLabel::Scene(0).from_asset(model(file, retro.0)));
        commands.spawn((
            Place::HOME,
            slab,
            WorldAssetRoot(scene),
            Transform::from_translation(at),
            Visibility::Inherited,
        ));
    };
    put("stage", Vec3::ZERO, Slab(None));
    for d in &Arena::floating().platforms {
        put("stage_platform", d.at, Slab(Some(*d)));
    }
}

fn build(mut commands: Commands) {
    // The low sun, lifted so shadows fall under the fighters, and the cold sky opposite it.
    commands.spawn((
        Place::HOME,
        DirectionalLight {
            illuminance: 12_500.0,
            color: Color::srgb(1.0, 0.84, 0.68),
            shadow_maps_enabled: true,
            ..default()
        },
        CascadeShadowConfigBuilder {
            // WebGL has one, so there it covers the fight and no more.
            num_cascades: if dreamland_engine::WEBGL { 1 } else { 3 },
            first_cascade_far_bound: 14.0,
            maximum_distance: if dreamland_engine::WEBGL { 40.0 } else { 60.0 },
            ..default()
        }
        .build(),
        Transform::from_xyz(6.0, 11.0, -4.5).looking_at(Vec3::ZERO, Vec3::Y),
    ));
    for (at, lux, color) in [
        (Vec3::new(-7.0, 6.0, 9.0), 4200.0, Color::srgb(0.62, 0.74, 1.0)),
        (Vec3::new(-9.0, 3.0, -7.0), 2600.0, Color::srgb(0.45, 0.62, 1.0)),
    ] {
        commands.spawn((
            Place::HOME,
            DirectionalLight {
                illuminance: lux,
                color,
                ..default()
            },
            Transform::from_translation(at).looking_at(Vec3::ZERO, Vec3::Y),
        ));
    }
}

#[allow(clippy::too_many_arguments)]
fn ready(
    on: On<WorldInstanceReady>,
    slabs: Query<&Slab>,
    children: Query<&Children>,
    meshes: Query<&MeshMaterial3d<StandardMaterial>>,
    standard: Res<Assets<StandardMaterial>>,
    mut toons: ResMut<Assets<Toon>>,
    retro: Res<Retro>,
    places: Res<Places>,
    mut commands: Commands,
) {
    let Ok(slab) = slabs.get(on.entity) else { return };
    for e in children.iter_descendants(on.entity) {
        let Some(base) = meshes.get(e).ok().and_then(|m| standard.get(&m.0)) else {
            continue;
        };
        let h = toons.add(Toon {
            base: StandardMaterial {
                reflectance: 0.3,
                ..base.clone()
            },
            extension: ToonExt {
                params: params(places.lamps()),
                retro: retro.0,
                ..default()
            },
        });
        let mut e = commands.entity(e);
        e.remove::<MeshMaterial3d<StandardMaterial>>().insert(MeshMaterial3d(h.clone()));
        if let Some(disc) = slab.0 {
            // Its shadow would hide the fight below.
            e.insert((
                NotShadowCaster,
                Deck {
                    disc,
                    fade: 0.0,
                    material: h,
                    clear: params(places.lamps()),
                },
            ));
        }
    }
}

fn params(lamps: &Lamps) -> ToonParams {
    ToonParams {
        rim: Vec4::ZERO,
        style: Vec4::new(0.2, 4.0, 0.0, 0.0),
        lamps: *lamps,
        ..default()
    }
}

#[derive(Component)]
struct Adopted;

/// Platforms in levels fade too, each by itself, so each needs materials of its own. Whatever lies
/// inside the disc of a platform is part of it.
#[allow(clippy::type_complexity)]
fn adopt(
    places: Res<Places>,
    platforms: Query<(Entity, &Platform, &GlobalTransform), Without<Adopted>>,
    meshes: Query<(Entity, &MeshMaterial3d<Toon>, &GlobalTransform, &Aabb), Without<Deck>>,
    mut toons: ResMut<Assets<Toon>>,
    mut commands: Commands,
) {
    if platforms.is_empty() || !places.drawn() {
        return;
    }
    for (e, p, at) in &platforms {
        commands.entity(e).insert(Adopted);
        let disc = Disc {
            at: at.translation(),
            radius: p.radius,
            ledge: p.ledge,
        };
        for (c, m, g, b) in &meshes {
            let d = g.transform_point(b.center.into()) - disc.at;
            let half = g.affine().matrix3.abs() * Vec3::from(b.half_extents);
            let inside = d.xz().abs().max_element() + half.xz().max_element() < disc.radius + 0.5;
            if !inside || d.y + half.y > 0.4 || d.y - half.y < -2.5 {
                continue;
            }
            let Some(t) = toons.get(&m.0).cloned() else { continue };
            let clear = t.extension.params;
            let material = toons.add(t);
            commands.entity(c).insert((
                MeshMaterial3d(material.clone()),
                Deck {
                    disc,
                    fade: 0.0,
                    material,
                    clear,
                },
            ));
        }
    }
}

/// Fade whichever platform stands between the camera and a fighter.
fn part(m: Option<Res<crate::Match>>, eye: Res<Eye>, mut decks: Query<&mut Deck>, mut toons: ResMut<Assets<Toon>>) {
    for mut d in &mut decks {
        let (c, r) = (d.disc.at, d.disc.radius);
        let hidden = m.as_ref().is_some_and(|m| {
            m.fight.fighters.iter().any(|f| {
                [0.2, 1.0, 1.8].iter().any(|h| {
                    let p = f.pos + Vec3::Y * *h;
                    let t = (c.y - 0.2 - eye.pos.y) / (p.y - eye.pos.y);
                    let at = eye.pos.lerp(p, t);
                    (0.0..0.985).contains(&t) && Vec2::new(at.x - c.x, at.z - c.z).length() < r + 0.4
                })
            })
        });
        // The camera itself may be about to go through it.
        let close = eye.pos.distance(c) < r + 1.6;
        let want: f32 = if close {
            1.0
        } else if hidden {
            0.8
        } else {
            0.0
        };
        if (d.fade - want).abs() > 0.004 {
            d.fade += (want - d.fade) * 0.2;
            let fade = if (d.fade - want).abs() < 0.01 { want } else { d.fade };
            if let Some(mut t) = toons.get_mut(&d.material) {
                t.extension.params = d.clear;
                t.extension.params.style.z = fade;
            }
        }
    }
}
