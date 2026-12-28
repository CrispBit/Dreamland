//! The shield: a shell of light that ripples where it is struck and dims as it wears down.

use crate::{Happened, Match, Tick, Undone};
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::pbr::{Material, MaterialPlugin};
use bevy::prelude::*;
use bevy::render::render_resource::{AsBindGroup, ShaderType};
use bevy::shader::ShaderRef;
use dreamland_fight::Event;
use dreamland_fight::fighter::SHIELD_MAX;

pub fn plugin(app: &mut App) {
    app.add_plugins(MaterialPlugin::<Bubble>::default())
        .add_systems(Startup, setup)
        .add_systems(FixedUpdate, struck.in_set(Tick).after(crate::tick))
        .add_systems(Update, show);
}

#[derive(ShaderType, Clone, Copy, Debug, Reflect, Default)]
struct Shell {
    color: Vec4,
    /// Where it was last hit, in the shell's own space, and how long ago in ticks.
    hit: Vec4,
    /// Strength left 0 to 1, time.
    state: Vec4,
}

#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
struct Bubble {
    #[uniform(0)]
    shell: Shell,
}

impl Material for Bubble {
    fn fragment_shader() -> ShaderRef {
        "shaders/bubble.wesl".into()
    }
    fn alpha_mode(&self) -> AlphaMode {
        AlphaMode::Add
    }
}

#[derive(Component)]
struct ShieldOf(usize);
#[derive(Resource, Default)]
struct Hits([(Vec3, f32); 2]);

fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut materials: ResMut<Assets<Bubble>>) {
    commands.insert_resource(Hits([(Vec3::Y, 99.0); 2]));
    let ball = meshes.add(Sphere::new(1.0).mesh().uv(64, 32));
    for who in 0..2 {
        let color = if who == 0 {
            Vec4::new(0.25, 0.95, 3.2, 1.0)
        } else {
            Vec4::new(3.2, 0.75, 0.25, 1.0)
        };
        commands.spawn((
            ShieldOf(who),
            Mesh3d(ball.clone()),
            MeshMaterial3d(materials.add(Bubble {
                shell: Shell { color, ..default() },
            })),
            NotShadowCaster,
            NotShadowReceiver,
            Visibility::Hidden,
        ));
    }
}

fn struck(m: Res<Match>, mut hits: ResMut<Hits>, mut happened: MessageReader<Happened>, mut undone: MessageReader<Undone>) {
    for h in &mut hits.0 {
        h.1 += 1.0;
    }
    for Undone(e) in undone.read() {
        if let Event::Block { who, .. } = e {
            hits.0[*who].1 = 99.0;
        }
    }
    for Happened(e) in happened.read() {
        if let Event::Block { who, at, .. } = e {
            hits.0[*who] = (
                (*at - m.fight.fighters[*who].bubble().map_or(m.fight.fighters[*who].centre(), |b| b.0)).normalize_or(Vec3::Y),
                0.0,
            );
        }
    }
}

fn show(
    m: Option<Res<Match>>,
    hits: Res<Hits>,
    time: Res<Time>,
    between: Res<crate::pace::Between>,
    mut q: Query<(&ShieldOf, &MeshMaterial3d<Bubble>, &mut Transform, &mut Visibility)>,
    mut materials: ResMut<Assets<Bubble>>,
) {
    for (s, h, mut t, mut v) in &mut q {
        let f = m.as_ref().map(|m| &m.fight.fighters[s.0]).filter(|f| f.shielding());
        let f = f.and_then(|f| f.bubble().map(|b| (f, b)));
        v.set_if_neq(if f.is_some() { Visibility::Visible } else { Visibility::Hidden });
        let Some((f, (at, radius))) = f else { continue };
        let left = f.shield / SHIELD_MAX;
        // Snaps open, shrinks as it weakens.
        let open = ((f.frame as f32 + 1.0) / 3.0).min(1.0);
        let open = if matches!(f.action, dreamland_fight::Action::Shield) {
            0.6 + 0.4 * open
        } else {
            1.0
        };
        // Where it is between the last two ticks, as he is.
        let at = at + (f.prev - f.pos) * (1.0 - between.0);
        *t = Transform::from_translation(at).with_scale(Vec3::splat(radius * open));
        if let Some(mut b) = materials.get_mut(&h.0) {
            let (at, age) = hits.0[s.0];
            b.shell.hit = at.extend(age);
            b.shell.state = Vec4::new(left, time.elapsed_secs(), 0.0, 0.0);
        }
    }
}
