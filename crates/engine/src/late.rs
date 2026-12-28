//! Draws sparks and lightning after the edges have been smoothed. TAA and DLSS make a picture out of the last few,
//! by how everything in it moves. A spark is there for two or three and nobody can say how it moved, so they
//! take it for a mistake and wipe it out.
//!
//! Bevy draws all that is transparent in one go. What has [`Late`] is taken out of that before, drawn here, and
//! put back, since Bevy keeps its list from one picture to the next.

use bevy::camera::MainPassResolutionOverride;
use bevy::core_pipeline::core_3d::{CORE_3D_DEPTH_FORMAT, Transparent3d};
use bevy::core_pipeline::prepass::ViewPrepassTextures;
use bevy::core_pipeline::{Core3d, Core3dSystems, FullscreenShader};
use bevy::platform::collections::{HashMap, HashSet};
use bevy::prelude::*;
use bevy::render::camera::{ExtractedCamera, TemporalJitter};
use bevy::render::render_phase::{SortedRenderPhase, ViewSortedRenderPhases};
use bevy::render::render_resource::binding_types::{texture_depth_2d, uniform_buffer};
use bevy::render::render_resource::*;
use bevy::render::renderer::{RenderContext, RenderDevice, ViewQuery};
use bevy::render::sync_world::MainEntity;
use bevy::render::view::{ExtractedView, RetainedViewEntity, ViewDepthStencilTexture, ViewTarget};
use bevy::render::{Extract, ExtractSchedule, Render, RenderApp, RenderStartup, RenderSystems};

/// Transparent, and gone in a moment.
#[derive(Component)]
pub struct Late;

#[derive(Resource, Default)]
struct Which(HashSet<MainEntity>);

#[derive(Resource, Default)]
struct Taken(HashMap<RetainedViewEntity, SortedRenderPhase<Transparent3d>>);

#[derive(Resource)]
struct Larger {
    layout: BindGroupLayoutDescriptor,
    pipeline: CachedRenderPipelineId,
}

pub fn plugin(app: &mut App) {
    if crate::WEBGL {
        return;
    }
    let Some(render) = app.get_sub_app_mut(RenderApp) else { return };
    render
        .init_resource::<Which>()
        .init_resource::<Taken>()
        .add_systems(RenderStartup, setup)
        .add_systems(ExtractSchedule, which)
        .add_systems(
            Render,
            (
                take.in_set(RenderSystems::PrepareBindGroups),
                give_back.in_set(RenderSystems::Cleanup),
            ),
        )
        .add_systems(
            Core3d,
            (enlarge, draw)
                .chain()
                .in_set(Core3dSystems::PostProcess)
                .before(bevy::post_process::bloom::bloom),
        );
}

fn setup(mut commands: Commands, full: Res<FullscreenShader>, assets: Res<AssetServer>, cache: Res<PipelineCache>) {
    let layout = BindGroupLayoutDescriptor::new(
        "larger_depth",
        &BindGroupLayoutEntries::sequential(ShaderStages::FRAGMENT, (texture_depth_2d(), uniform_buffer::<Vec4>(false))),
    );
    let pipeline = cache.queue_render_pipeline(RenderPipelineDescriptor {
        label: Some("larger_depth".into()),
        layout: vec![layout.clone()],
        vertex: full.to_vertex_state(),
        fragment: Some(FragmentState {
            shader: assets.load("shaders/late.wesl"),
            ..default()
        }),
        depth_stencil: Some(DepthStencilState {
            format: CORE_3D_DEPTH_FORMAT,
            depth_write_enabled: Some(true),
            depth_compare: Some(CompareFunction::Always),
            stencil: default(),
            bias: default(),
        }),
        ..default()
    });
    commands.insert_resource(Larger { layout, pipeline });
}

fn which(mut which: ResMut<Which>, late: Extract<Query<Entity, With<Late>>>) {
    which.0.clear();
    which.0.extend(late.iter().map(MainEntity::from));
}

fn take(
    mut phases: ResMut<ViewSortedRenderPhases<Transparent3d>>,
    mut taken: ResMut<Taken>,
    which: Res<Which>,
    views: Query<&ExtractedView, With<TemporalJitter>>,
) {
    for view in &views {
        let Some(phase) = phases.get_mut(&view.retained_view_entity) else {
            continue;
        };
        let keys: Vec<_> = phase.items.keys().filter(|k| which.0.contains(&k.1)).copied().collect();
        let mut late = SortedRenderPhase::default();
        for k in keys {
            if let Some(item) = phase.items.shift_remove(&k) {
                late.items.insert(k, item);
            }
        }
        taken.0.insert(view.retained_view_entity, late);
    }
}

fn give_back(mut phases: ResMut<ViewSortedRenderPhases<Transparent3d>>, mut taken: ResMut<Taken>) {
    for (view, late) in taken.0.drain() {
        if let Some(phase) = phases.get_mut(&view) {
            phase.items.extend(late.items);
        }
    }
}

/// With DLSS the world was drawn into a corner of the picture, and is now all over it. How far away everything is
/// has to follow, for the sparks and for what is out of focus.
fn enlarge(
    view: ViewQuery<(&ViewDepthStencilTexture, &ViewPrepassTextures, &MainPassResolutionOverride)>,
    larger: Res<Larger>,
    cache: Res<PipelineCache>,
    device: Res<RenderDevice>,
    mut ctx: RenderContext,
) {
    let (depth, prepass, smaller) = view.into_inner();
    let (Some(from), Some(pipeline)) = (prepass.depth_only_view(), cache.get_render_pipeline(larger.pipeline)) else {
        return;
    };
    let size = depth.texture().size();
    let scale = smaller.0.as_vec2() / Vec2::new(size.width as f32, size.height as f32);
    let scale = device.create_buffer_with_data(&BufferInitDescriptor {
        label: Some("larger_depth"),
        contents: &[scale.x, scale.y, 0.0, 0.0].map(f32::to_ne_bytes).concat(),
        usage: BufferUsages::UNIFORM,
    });
    let group = device.create_bind_group(
        "larger_depth",
        &cache.get_bind_group_layout(&larger.layout),
        &BindGroupEntries::sequential((from, scale.as_entire_binding())),
    );
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("larger_depth"),
        color_attachments: &[],
        depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
        ..default()
    });
    pass.set_render_pipeline(pipeline);
    pass.set_bind_group(0, &group, &[]);
    pass.draw(0..3, 0..1);
}

fn draw(
    world: &World,
    view: ViewQuery<(&ExtractedCamera, &ExtractedView, &ViewTarget, &ViewDepthStencilTexture)>,
    taken: Res<Taken>,
    mut ctx: RenderContext,
) {
    let entity = view.entity();
    let (camera, extracted, target, depth) = view.into_inner();
    let Some(late) = taken.0.get(&extracted.retained_view_entity).filter(|l| !l.items.is_empty()) else {
        return;
    };
    let mut pass = ctx.begin_tracked_render_pass(RenderPassDescriptor {
        label: Some("late"),
        color_attachments: &[Some(target.get_color_attachment())],
        depth_stencil_attachment: Some(depth.get_attachment(StoreOp::Store)),
        ..default()
    });
    if let Some(viewport) = &camera.viewport {
        pass.set_camera_viewport(viewport);
    }
    if let Err(e) = late.render(&mut pass, world, entity) {
        error!("sparks: {e:?}");
    }
}
