//! Puts levels on screen: their light and air, their doors and items, and which one is showing.
//! Several can be open at once, so going from one to the next is instant.

use crate::level::live::Live;
use crate::level::part::{Door, Hidden, Item, Sky};
use crate::level::{Level, Light, LightKind, load, part::Air};
use crate::mips::Work;
use crate::toon::{LAMPS, Lamps, Soil, SoilExt, Toon, ToonExt, ToonParams};
use crate::view::Retro;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::gltf::{GltfExtras, GltfLoaderSettings, GltfMaterialName, GltfMeshName};
use bevy::light::{CascadeShadowConfigBuilder, EnvironmentMapLight, NotShadowCaster};
use bevy::pbr::{DistanceFog, FogFalloff};
use bevy::platform::collections::HashMap;
use bevy::prelude::*;
use bevy::reflect::TypePath;
use bevy::render::render_resource::PipelineCache;
use bevy::render::{Render, RenderApp, RenderSystems};
use bevy::world_serialization::{WorldAsset, WorldInstanceReady};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Set while the graphics card is still being taught how to draw something.
#[derive(Resource, Clone, Default)]
struct Busy(Arc<AtomicBool>);

pub fn plugin(app: &mut App) {
    let busy = Busy::default();
    app.insert_resource(busy.clone());
    if let Some(render) = app.get_sub_app_mut(RenderApp) {
        render.insert_resource(busy).add_systems(
            Render,
            (|cache: Res<PipelineCache>, busy: Res<Busy>| {
                busy.0.store(cache.waiting_pipelines().next().is_some(), Ordering::Relaxed);
            })
            .in_set(RenderSystems::Cleanup),
        );
    }
    app.init_resource::<Places>()
        .init_resource::<Feet>()
        .init_resource::<Made>()
        .add_message::<Reloaded>()
        .add_observer(ready)
        .add_systems(Update, ((watch, raise, show, relight, settle, seen).chain(), swing, rustle));
}

/// One of the open levels. Goes on everything that belongs to it, so it is only seen there.
#[derive(Component, Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct Place(usize);

impl Place {
    /// Where the game is when no level is open: whatever it builds by itself.
    pub const HOME: Place = Place(0);
}

/// A level was changed while it was open, and has been read again.
#[derive(Message, Clone, Copy)]
pub struct Reloaded(pub Place);

/// Who is walking about, for the grass.
#[derive(Resource, Default)]
pub struct Feet(pub Vec<Vec3>);

struct Entry {
    name: String,
    live: Live,
    lamps: Lamps,
    /// What holds it on screen, and in which look.
    root: Option<(Entity, bool)>,
    scene: Handle<WorldAsset>,
    /// Everything in it is there.
    built: bool,
    open: bool,
}

#[derive(Resource)]
pub struct Places {
    all: Vec<Entry>,
    here: Place,
    loaded: bool,
    drawn: bool,
    /// The lamps have moved since the materials were made.
    relight: bool,
}

impl Default for Places {
    fn default() -> Self {
        let home = Entry {
            name: String::new(),
            live: Live::default(),
            lamps: Lamps::default(),
            root: None,
            scene: default(),
            built: true,
            open: true,
        };
        Self {
            all: vec![home],
            here: Place::HOME,
            loaded: false,
            drawn: false,
            relight: false,
        }
    }
}

impl Places {
    /// The light and air of the place the game builds by itself.
    pub fn furnish(&mut self, air: Air, lamps: Lamps) {
        self.all[0].live.level.air = air;
        self.all[0].lamps = lamps;
    }

    /// Read a level and start loading it. Nothing shows until you [`go`](Self::go) there.
    pub fn open(&mut self, name: &str) -> Result<Place, String> {
        if let Some(i) = self.all.iter().position(|e| e.open && e.name == name) {
            return Ok(Place(i));
        }
        let level = Level::read(name)?;
        for p in &level.problems {
            warn!("{name}: {p}");
        }
        let entry = Entry {
            name: name.into(),
            lamps: lamps(&level.air, &level.lights),
            live: Live::new(level),
            root: None,
            scene: default(),
            built: false,
            open: true,
        };
        self.loaded = false;
        let old = self.all.iter().position(|e| !e.open && e.root.is_none());
        let i = old.unwrap_or(self.all.len());
        if old.is_some() {
            self.all[i] = entry
        } else {
            self.all.push(entry)
        }
        Ok(Place(i))
    }

    /// Close every level but these, and let go of what they were drawn with.
    pub fn keep(&mut self, these: &[Place]) {
        for (i, e) in self.all.iter_mut().enumerate().skip(1) {
            e.open &= these.contains(&Place(i));
        }
        if !self.all[self.here.0].open {
            self.go(Place::HOME);
        }
    }

    pub fn go(&mut self, to: Place) {
        (self.here, self.drawn) = (to, false);
    }

    /// Move the level that is showing so that a point of it is in the middle of the world. Returns how
    /// far everything went.
    pub fn centre(&mut self, on: Vec3) -> Vec3 {
        let e = &mut self.all[self.here.0];
        let by = e.live.centre(on);
        e.lamps = lamps(&e.live.level.air, &e.live.level.lights);
        self.relight = true;
        by
    }

    pub fn here(&self) -> Place {
        self.here
    }

    pub fn name(&self) -> &str {
        &self.all[self.here.0].name
    }

    pub fn live(&self) -> &Live {
        &self.all[self.here.0].live
    }

    pub fn live_mut(&mut self) -> &mut Live {
        &mut self.all[self.here.0].live
    }

    pub fn level(&self) -> &Level {
        &self.live().level
    }

    /// The level of a place that is not showing yet.
    pub fn level_of(&self, p: Place) -> &Level {
        &self.all[p.0].live.level
    }

    pub fn air(&self) -> &Air {
        &self.level().air
    }

    /// The lamps retro mode lights this place with.
    pub fn lamps(&self) -> &Lamps {
        &self.all[self.here.0].lamps
    }

    /// Everything that is open has loaded.
    pub fn loaded(&self) -> bool {
        self.loaded
    }

    /// The graphics card is ready to draw it, so nothing will pop in.
    pub fn drawn(&self) -> bool {
        self.drawn
    }

    /// The brightest sun, as the way toward it.
    pub fn sun(&self) -> Option<Vec3> {
        let suns = self.level().lights.iter().filter(|l| l.kind == LightKind::Sun);
        suns.max_by(|a, b| a.power.total_cmp(&b.power)).map(|l| -l.dir)
    }
}

/// Retro mode works out light by corners, from a few lamps. These come close to the modern look.
fn lamps(air: &Air, lights: &[Light]) -> Lamps {
    let ambient = air.ambient * (0.3 + air.reflections / 1500.0 * 0.25);
    let mut all: Vec<_> = lights.to_vec();
    all.sort_by(|a, b| {
        (a.kind == LightKind::Lamp, -a.power)
            .partial_cmp(&(b.kind == LightKind::Lamp, -b.power))
            .unwrap()
    });
    let mut out = Lamps {
        ambient: ambient.extend(0.0),
        fog: air.backdrop.powf(2.2).extend(air.fog),
        ..default()
    };
    if let Some(sun) = all.first().filter(|l| l.kind == LightKind::Sun) {
        // The sky opposite the sun is not black.
        let far = (sun.dir * Vec3::new(1.0, -0.3, 1.0)).normalize_or(Vec3::Y);
        out.add_sun(far, air.ambient * 0.2);
    }
    for l in all {
        match l.kind {
            LightKind::Sun => out.add_sun(-l.dir, l.color * (l.power / 19_000.0 * 0.72).min(1.2)),
            LightKind::Lamp => out.add_lamp(l.pos, l.range * 0.64, l.color * ((l.power / 60_000.0).sqrt() * 0.68).min(1.2)),
        }
    }
    out
}

/// Read levels again that were exported while they are open.
fn watch(
    mut events: MessageReader<AssetEvent<WorldAsset>>,
    mut places: ResMut<Places>,
    mut news: MessageWriter<Reloaded>,
    mut commands: Commands,
) {
    let changed: Vec<_> = events
        .read()
        .filter_map(|e| if let AssetEvent::Modified { id } = e { Some(*id) } else { None })
        .collect();
    if changed.is_empty() {
        return;
    }
    for (i, e) in places.all.iter_mut().enumerate().skip(1) {
        if !e.open || !changed.contains(&e.scene.id()) {
            continue;
        }
        match Level::read(&e.name) {
            Ok(level) => {
                info!("{} has changed", e.name);
                e.lamps = lamps(&level.air, &level.lights);
                let offset = e.live.offset;
                e.live = Live::new(level);
                e.live.centre(-offset);
                if let Some((root, _)) = e.root.take() {
                    commands.entity(root).despawn();
                }
                e.built = false;
                news.write(Reloaded(Place(i)));
            }
            Err(why) => warn!("{why}"),
        }
    }
}

/// Which file is on its way in under this.
#[derive(Component)]
struct Arriving(Place, bool);

/// Put open levels out, in the look that is on, and take closed ones away.
fn raise(mut places: ResMut<Places>, retro: Res<Retro>, assets: Res<AssetServer>, mut made: ResMut<Made>, mut commands: Commands) {
    let places = places.bypass_change_detection();
    let mut left = false;
    for (i, e) in places.all.iter_mut().enumerate().skip(1) {
        if e.root.is_some_and(|(_, look)| !e.open || look != retro.0)
            && let Some((root, _)) = e.root.take()
        {
            commands.entity(root).despawn();
            e.built = false;
            left = true;
        }
        if !e.open || e.root.is_some() {
            continue;
        }
        let place = Place(i);
        let old = retro.0 && load::plain(&e.name);
        let path = GltfAssetLabel::Scene(0).from_asset(load::file(&e.name, old));
        // The lights are made below, with ranges and shadows.
        e.scene = assets
            .load_builder()
            .with_settings(|s: &mut GltfLoaderSettings| {
                s.load_lights = false;
                s.load_cameras = false;
            })
            .load(path);
        let root = commands
            .spawn((place, Transform::from_translation(e.live.offset), Visibility::Hidden))
            .with_child((
                Arriving(place, retro.0),
                WorldAssetRoot(e.scene.clone()),
                Transform::default(),
                Visibility::Inherited,
            ))
            .id();
        for l in &e.live.level.lights {
            // They are inside the root, which has already been moved.
            let at = Transform::from_translation(l.pos - e.live.offset);
            let color = Color::linear_rgb(l.color.x, l.color.y, l.color.z);
            match l.kind {
                LightKind::Sun => commands.spawn((
                    ChildOf(root),
                    DirectionalLight {
                        illuminance: l.power,
                        color,
                        shadow_maps_enabled: l.shadow,
                        ..default()
                    },
                    CascadeShadowConfigBuilder {
                        // WebGL has one, so there it covers what is near.
                        num_cascades: if crate::WEBGL { 1 } else { 4 },
                        first_cascade_far_bound: 8.0,
                        maximum_distance: if crate::WEBGL { 40.0 } else { 80.0 },
                        ..default()
                    }
                    .build(),
                    at.looking_to(l.dir, if l.dir.y.abs() > 0.99 { Vec3::X } else { Vec3::Y }),
                )),
                LightKind::Lamp => commands.spawn((
                    ChildOf(root),
                    PointLight {
                        color,
                        intensity: l.power,
                        range: l.range,
                        shadow_maps_enabled: l.shadow,
                        radius: 0.12,
                        ..default()
                    },
                    at,
                )),
            };
        }
        e.root = Some((root, retro.0));
    }
    if left {
        // Let go of its materials, so its pictures can go too.
        made.0.retain(|(_, p), _| places.all[p.0].root.is_some());
    }
}

/// The materials made for each place so far.
#[derive(Resource, Default)]
struct Made(HashMap<(AssetId<StandardMaterial>, Place), Handle<Toon>>);

/// Scenery is only a little stylised, and has no rim light.
fn look(lamps: &Lamps) -> ToonParams {
    ToonParams {
        rim: Vec4::ZERO,
        style: Vec4::new(0.25, 4.0, 0.0, 0.0),
        lamps: *lamps,
        ..default()
    }
}

/// A part of a level that moves, by its place in the level's `things`.
#[derive(Component)]
enum Moves {
    Door { place: Place, thing: usize, shut: Quat, turn: f32 },
    Item { place: Place, thing: usize },
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn ready(
    on: On<WorldInstanceReady>,
    arriving: Query<&Arriving>,
    children: Query<&Children>,
    extras: Query<(&GltfExtras, &Transform)>,
    meshes: Query<(&MeshMaterial3d<StandardMaterial>, Option<&GltfMaterialName>, Option<&GltfMeshName>)>,
    standard: Res<Assets<StandardMaterial>>,
    mut toons: ResMut<Assets<Toon>>,
    mut soils: ResMut<Assets<Soil>>,
    assets: Res<AssetServer>,
    mut places: ResMut<Places>,
    mut made: ResMut<Made>,
    mut commands: Commands,
) {
    let Ok(&Arriving(place, retro)) = arriving.get(on.entity) else {
        return;
    };
    let e = &mut places.bypass_change_detection().all[place.0];
    e.built = true;
    let params = look(&e.lamps);
    let mut soil: Option<Handle<Soil>> = None;
    for c in children.iter_descendants(on.entity) {
        if let Ok((x, at)) = extras.get(c) {
            let x: serde_json::Value = serde_json::from_str(&x.value).unwrap_or_default();
            if x["skein"]
                .as_array()
                .is_some_and(|p| p.iter().any(|p| !p[Hidden::type_path()].is_null()))
            {
                commands.entity(c).insert(Visibility::Hidden);
            }
            let node = x["id"].as_u64().map(|i| i as usize);
            if let Some(thing) = e.live.level.things.iter().position(|t| Some(t.node) == node) {
                let t = &e.live.level.things[thing];
                if let Some(d) = t.part::<Door>() {
                    commands.entity(c).insert(Moves::Door {
                        place,
                        thing,
                        shut: at.rotation,
                        turn: d.turn.to_radians(),
                    });
                } else if t.part::<Item>().is_some() {
                    commands.entity(c).insert(Moves::Item { place, thing });
                }
            }
        }
        let Ok((m, material, mesh)) = meshes.get(c) else { continue };
        commands.entity(c).insert((Unseen(place), NoFrustumCulling));
        if mesh.is_some_and(|n| n.0.starts_with("turf")) {
            // Too fine for the shadow map: it would only flicker.
            commands.entity(c).insert(NotShadowCaster);
        }
        if material.is_some_and(|n| n.0 == "ground") && !retro {
            let h = soil.get_or_insert_with(|| {
                soils.add(Soil {
                    base: StandardMaterial {
                        reflectance: 0.25,
                        ..default()
                    },
                    extension: SoilExt::load(&assets, params),
                })
            });
            commands
                .entity(c)
                .remove::<MeshMaterial3d<StandardMaterial>>()
                .insert(MeshMaterial3d(h.clone()));
            continue;
        }
        let Some(base) = standard.get(&m.0) else { continue };
        if base.alpha_mode != AlphaMode::Opaque || base.emissive != LinearRgba::BLACK {
            continue; // glass and lamps stay as they are
        }
        // Materials are shared by hundreds of plants, so make one copy each, for each place: the same
        // door stands under different light in different levels.
        let h = made.0.entry((m.0.id(), place)).or_insert_with(|| {
            let mut base = base.clone();
            base.reflectance = 0.25;
            let leaf = material.is_some_and(|n| n.0.starts_with("leaf"));
            if retro && material.is_some_and(|n| n.0.starts_with("ground_tile")) {
                // The tint of the ground is stored at a third, to make room for brighter ones.
                base.base_color = Color::linear_rgb(3.0, 3.0, 3.0);
            }
            if leaf && !retro {
                // Sunlight comes through.
                base.diffuse_transmission = 0.4;
            }
            toons.add(Toon {
                base,
                extension: ToonExt { params, retro, sway: leaf },
            })
        });
        commands
            .entity(c)
            .remove::<MeshMaterial3d<StandardMaterial>>()
            .insert(MeshMaterial3d(h.clone()));
    }
}

/// Grass gives way to whoever walks through it, and takes a moment to stand up again.
fn rustle(feet: Res<Feet>, time: Res<Time>, mut toons: ResMut<Assets<Toon>>, mut trail: Local<[Vec3; 3]>) {
    if feet.0.is_empty() {
        return;
    }
    let mut push = [Vec4::ZERO; 6];
    for (i, at) in feet.0.iter().take(3).enumerate() {
        let k = 1.0 - (-3.5 * time.delta_secs()).exp();
        let behind = trail[i].lerp(*at, k);
        trail[i] = if behind.distance(*at) > 4.0 { *at } else { behind };
        push[i * 2] = at.extend(1.0);
        push[i * 2 + 1] = trail[i].extend(0.6);
    }
    let leaves: Vec<_> = toons.iter().filter(|(_, t)| t.extension.sway).map(|(id, _)| id).collect();
    for id in leaves {
        if let Some(mut t) = toons.get_mut(id) {
            t.extension.params.push = push;
        }
    }
}

#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn show(
    mut places: ResMut<Places>,
    mut all: Query<(&Place, &mut Visibility, Option<&mut Transform>), Without<Camera3d>>,
    mut ambient: ResMut<GlobalAmbientLight>,
    mut clear: ResMut<ClearColor>,
    cam: Single<(Entity, Option<&mut EnvironmentMapLight>), With<Camera3d>>,
    soils: Res<Assets<Soil>>,
    assets: Res<AssetServer>,
    work: Res<Work>,
    mut last: Local<Option<Air>>,
    mut commands: Commands,
) {
    let places = places.bypass_change_detection();
    for (p, mut v, t) in &mut all {
        v.set_if_neq(if *p == places.here {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
        let offset = places.all[p.0].live.offset;
        if p.0 > 0
            && let Some(mut t) = t
            && t.translation != offset
        {
            t.translation = offset;
        }
    }
    let pictures = soils
        .iter()
        .all(|(_, s)| assets.is_loaded(&s.extension.color) && assets.is_loaded(&s.extension.shape));
    places.loaded = pictures && work.done() && places.all.iter().all(|e| !e.open || e.built);
    let air = places.air().clone();
    let (cam, sky) = cam.into_inner();
    // Bevy makes this light some frames after the start, so it is not enough to set it on a change.
    if let Some(mut sky) = sky
        && sky.intensity != air.reflections
    {
        sky.intensity = air.reflections;
    }
    if last.as_ref() == Some(&air) {
        return;
    }
    let color = |c: Vec3| Color::srgb(c.x, c.y, c.z);
    clear.0 = color(air.backdrop);
    (ambient.color, ambient.brightness) = (color(air.ambient), air.ambient_brightness);
    if air.fog > 0.0 {
        commands.entity(cam).insert(DistanceFog {
            color: color(air.backdrop),
            directional_light_color: Color::srgba(1.0, 0.86, 0.66, if air.sky == Sky::Day { 0.2 } else { 0.0 }),
            directional_light_exponent: 14.0,
            falloff: FogFalloff::from_visibility_squared(air.fog),
        });
    } else {
        commands.entity(cam).remove::<DistanceFog>();
    }
    *last = Some(air);
}

fn relight(mut places: ResMut<Places>, made: Res<Made>, mut toons: ResMut<Assets<Toon>>) {
    let places = places.bypass_change_detection();
    if !std::mem::take(&mut places.relight) {
        return;
    }
    for (_, h) in made.0.iter().filter(|((_, p), _)| *p == places.here) {
        if let Some(mut t) = toons.get_mut(h) {
            t.extension.params.lamps = places.all[places.here.0].lamps;
        }
    }
}

/// A place counts as drawn once nothing new has been needed for a few frames. If something never
/// comes, carry on without it.
fn settle(busy: Res<Busy>, mut places: ResMut<Places>, mut quiet: Local<u32>, mut all: Local<u32>, mut last: Local<Option<Place>>) {
    let places = places.bypass_change_detection();
    if *last != Some(places.here) {
        *last = Some(places.here);
        (*quiet, *all) = (0, 0);
        places.drawn = false;
    }
    *all += 1;
    *quiet = if busy.0.load(Ordering::Relaxed) || !places.loaded {
        0
    } else {
        *quiet + 1
    };
    // Once it is, it stays so: somebody new walking in is no reason to go dark again.
    places.drawn = *quiet > 8 || *all > 1200 || (places.drawn && places.loaded);
}

/// Never drawn yet. The first time, a place is drawn whole, also what is behind the camera: the
/// graphics card needs a moment for each new kind of thing, which would then show up late.
#[derive(Component)]
struct Unseen(Place);

fn seen(places: Res<Places>, new: Query<(Entity, &Unseen)>, mut commands: Commands) {
    if places.drawn {
        for (e, _) in new.iter().filter(|(_, u)| u.0 == places.here) {
            commands.entity(e).remove::<(Unseen, NoFrustumCulling)>();
        }
    }
}

fn swing(places: Res<Places>, time: Res<Time>, mut parts: Query<(&Moves, &mut Transform, &mut Visibility)>) {
    for (m, mut t, mut v) in &mut parts {
        match m {
            Moves::Door { place, thing, shut, turn } => {
                let x = places.all[place.0].live.open(*thing);
                let turned = *shut * Quat::from_rotation_y(turn * x * x * (3.0 - 2.0 * x));
                if t.rotation != turned {
                    t.rotation = turned;
                }
            }
            Moves::Item { place, thing } => {
                t.rotation = Quat::from_rotation_y(time.elapsed_secs() * 1.6);
                let there = !places.all[place.0].live.taken(*thing);
                v.set_if_neq(if there { Visibility::Inherited } else { Visibility::Hidden });
            }
        }
    }
}

const _: () = assert!(LAMPS >= 8);
