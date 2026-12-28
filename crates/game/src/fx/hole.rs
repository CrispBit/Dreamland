//! Orb's wormhole: black in the middle, with light wound round it. One where it draws them in, and one where they
//! come out.

use crate::Match;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::pbr::{Material, MaterialPipeline, MaterialPipelineKey, MaterialPlugin};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, RenderPipelineDescriptor, SpecializedMeshPipelineError};
use bevy::shader::ShaderRef;
use dreamland_fight::data::{Throw, WARP};
use dreamland_fight::{Action, Fighter, Move, ball};

pub fn plugin(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Hole>::default())
        .add_systems(Startup, setup)
        .add_systems(Update, show);
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
struct Hole {
    /// How far open, seconds, and which way it turns: in, or out again.
    #[uniform(0)]
    state: Vec4,
}

impl Material for Hole {
    fn fragment_shader() -> ShaderRef {
        "shaders/hole.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Premultiplied
    }
    fn enable_prepass() -> bool {
        false
    }
    fn specialize(
        _: &MaterialPipeline,
        d: &mut RenderPipelineDescriptor,
        _: &bevy::mesh::MeshVertexBufferLayoutRef,
        _: MaterialPipelineKey<Self>,
    ) -> Result<(), SpecializedMeshPipelineError> {
        d.primitive.cull_mode = None;
        Ok(())
    }
}

/// Whose, and whether it is the way out.
#[derive(Component)]
struct HoleOf(usize, bool);

/// Half the width of the picture it is drawn on, which has room for the light round it.
const SIZE: f32 = 1.25;

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<Hole>>) {
    let sheet = meshes.add(Rectangle::new(2.0, 2.0));
    for (who, out) in [(0, false), (0, true), (1, false), (1, true)] {
        commands.spawn((
            HoleOf(who, out),
            Mesh3d(sheet.clone()),
            MeshMaterial3d(materials.add(Hole { state: Vec4::ZERO })),
            NoFrustumCulling,
            NotShadowCaster,
            NotShadowReceiver,
            Visibility::Hidden,
        ));
    }
}

/// Where the way in is, how far it is open, and which way it looks.
pub fn inward(f: &Fighter, k: f32) -> Option<(Vec3, f32, Vec3)> {
    let frame = f.frame as f32 + k;
    let open = match f.action {
        Action::Attack { m: Move::Bolt, .. } if f.kind == dreamland_fight::Kind::Ball => {
            if ball::mouth(f).is_some() {
                ((f.charge as f32 + k) / 7.0).min(1.0)
            } else if f.charge > 0 {
                1.0 - (frame - ball::OPENS as f32 - 1.0) / 6.0
            } else {
                0.0
            }
        }
        // Shuts behind them.
        Action::Throwing { t } if t.warps() => 1.0 - (frame - WARP.0 as f32 + 2.0).max(0.0) / 5.0,
        _ => 0.0,
    };
    let ahead = Vec3::new(f.facing.x, 0.0, f.facing.y);
    (open > 0.0).then(|| (f.local(Vec3::new(0.0, 0.85, 1.0), f.pos), open.min(1.0), ahead))
}

fn outward(f: &Fighter, k: f32) -> Option<(Vec3, f32, Vec3)> {
    let Action::Throwing { t } = f.action else { return None };
    if !t.warps() || f.frame < WARP.1 {
        return None;
    }
    let frame = f.frame as f32 + k;
    let (opens, lets_go) = (WARP.1 as f32, t.release() as f32);
    let open = ((frame - opens) / 5.0).min(1.0 - (frame - lets_go - 4.0) / 8.0);
    let ahead = Vec3::new(f.facing.x, 0.0, f.facing.y);
    let way = match t {
        Throw::WarpUp => Vec3::Y,
        Throw::WarpBack => -ahead,
        _ => ahead,
    };
    (open > 0.0).then(|| (f.exit(t), open, way))
}

fn show(
    m: Option<Res<Match>>,
    time: Res<Time>,
    between: Res<crate::pace::Between>,
    cam: Single<&Transform, (With<Camera3d>, Without<HoleOf>)>,
    mut q: Query<(&HoleOf, &MeshMaterial3d<Hole>, &mut Transform, &mut Visibility)>,
    mut materials: ResMut<Assets<Hole>>,
) {
    for (h, material, mut t, mut v) in &mut q {
        let f = m.as_ref().map(|m| &m.fight.fighters[h.0]);
        let k = if m.as_ref().is_some_and(|m| m.paused) { 1.0 } else { between.0 } - 1.0;
        let hole = f.and_then(|f| if h.1 { outward(f, k) } else { inward(f, k) }.map(|x| (f, x)));
        v.set_if_neq(if hole.is_some() { Visibility::Visible } else { Visibility::Hidden });
        let Some((f, (at, open, way))) = hole else { continue };
        let at = at + (f.prev - f.pos) * -k;
        // It looks at whoever is in front of it, and enough at us to be seen.
        let to_us = (cam.translation - at).normalize_or(Vec3::Z);
        let face = (way * 0.55 + to_us).normalize_or(to_us);
        *t = Transform::from_translation(at + to_us * 0.1)
            .looking_to(-face, Vec3::Y)
            .with_scale(Vec3::splat(SIZE * (0.35 + 0.65 * open)));
        if let Some(mut hole) = materials.get_mut(&material.0) {
            hole.state = Vec4::new(open, time.elapsed_secs(), if h.1 { -1.0 } else { 1.0 }, 0.0);
        }
    }
}
