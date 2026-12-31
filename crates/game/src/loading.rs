use crate::arena::{Deck, Stages};
use crate::rig::{Body, Cast, Rig};
use crate::select::{Select, title};
use crate::{Screen, Setup, hud, menu, story::Story};
use bevy::camera::visibility::VisibilitySystems;
use bevy::picking::events::PointerPress;
use bevy::prelude::*;
use bevy::ui::UiSystems;
use dreamland_engine::place::{Place, Places};

#[derive(Resource)]
pub(crate) struct Starting;

#[derive(Resource)]
pub(crate) struct Entering;

#[derive(Component, PartialEq)]
struct Curtain {
    status: &'static str,
    cancel: bool,
}

#[derive(Component)]
struct Pulse;

pub fn plugin(app: &mut App) {
    app.insert_resource(Starting)
        .add_systems(OnEnter(Screen::Fight), |mut c: Commands| c.insert_resource(Entering))
        .add_systems(OnExit(Screen::Fight), |mut c: Commands| c.remove_resource::<Entering>())
        .add_systems(
            PostUpdate,
            curtain
                .before(UiSystems::Prepare)
                .before(UiSystems::Stack)
                .before(VisibilitySystems::VisibilityPropagate),
        );
    #[cfg(not(target_arch = "wasm32"))]
    if !app.world().contains_resource::<crate::shoot::Plan>() {
        app.add_systems(PreStartup, splash)
            .add_systems(First, show_window.run_if(resource_added::<FirstPicture>))
            .add_systems(Update, reveal);
        app.sub_app_mut(bevy::render::RenderApp).add_systems(
            bevy::render::ExtractSchedule,
            first_picture.before(bevy::ui_render::RenderUiSystems::ExtractCameraViews),
        );
    }
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Resource)]
struct FirstPicture;

// Winit applies visibility in Last. Changing it during extraction instead leaves Windows waiting
// for a redraw from a window that is still hidden.
#[cfg(not(target_arch = "wasm32"))]
fn show_window(mut window: Single<&mut Window, With<bevy::window::PrimaryWindow>>) {
    window.visible = true;
}

#[cfg(not(target_arch = "wasm32"))]
fn first_picture(
    mut world: ResMut<bevy::render::MainWorld>,
    phases: Res<bevy::render::render_phase::ViewSortedRenderPhases<bevy::ui_render::TransparentUi>>,
    cache: Res<bevy::render::render_resource::PipelineCache>,
) {
    if world.contains_resource::<FirstPicture>() {
        return;
    }
    // Look at the last picture before Bevy clears the draw list. On a cold start the UI shader can take several frames.
    if world.contains_resource::<Starting>()
        && !phases
            .values()
            .flat_map(|phase| &phase.items)
            .any(|((_, entity), item)| world.get::<Splash>(entity.entity()).is_some() && cache.get_render_pipeline(item.pipeline).is_some())
    {
        return;
    }
    world.insert_resource(FirstPicture);
}

#[cfg(not(target_arch = "wasm32"))]
#[derive(Component)]
struct Splash;

#[cfg(not(target_arch = "wasm32"))]
fn splash(mut commands: Commands, assets: Res<AssetServer>) {
    commands
        .spawn((
            Splash,
            Pickable::IGNORE,
            GlobalZIndex(10),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                padding: UiRect::bottom(vmin(8)),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                ..default()
            },
            BackgroundColor(Color::srgb(0.045, 0.058, 0.115)),
        ))
        .with_child((
            Splash,
            Pickable::IGNORE,
            ImageNode::new(assets.load("crispbit.png")),
            Node {
                width: vmin(60),
                height: vmin(60),
                ..default()
            },
        ));
}

// The mark breathes over four beats of the menu song. The last beat overlaps the live menu.
#[cfg(not(target_arch = "wasm32"))]
fn reveal(
    mut commands: Commands,
    time: Res<Time<Real>>,
    starting: Option<Res<Starting>>,
    shade: Single<(Entity, &mut BackgroundColor), (With<Splash>, Without<ImageNode>)>,
    mark: Single<(&mut ImageNode, &mut UiTransform), With<Splash>>,
    mut fade: Local<f32>,
) {
    const BEAT: f32 = 60.0 / 170.0;
    let (mut logo, mut pose) = mark.into_inner();
    let wave = (time.elapsed_secs() * std::f32::consts::TAU / (4.0 * BEAT)).cos();
    pose.scale = Vec2::splat(1.0 - 0.012 * wave);
    if starting.is_none() {
        let (entity, mut background) = shade.into_inner();
        *fade += time.delta_secs() / BEAT;
        if *fade >= 1.0 {
            commands.entity(entity).despawn();
            return;
        }
        let t = *fade;
        let alpha = 1.0 - t * t * (3.0 - 2.0 * t);
        logo.color.set_alpha(alpha);
        background.0.set_alpha(alpha);
    }
}

const FAILED: &str = "Some game files could not be loaded. Restart to try again.";

#[allow(clippy::too_many_arguments)]
fn curtain(
    mut commands: Commands,
    screen: Res<State<Screen>>,
    starting: Option<Res<Starting>>,
    entering: Option<Res<Entering>>,
    select: Option<Res<Select>>,
    story: Option<Res<Story>>,
    places: Res<Places>,
    cast: Res<Cast>,
    decks: Query<(), With<Deck>>,
    scenes: Query<(&WorldAssetRoot, Has<Body>, Has<Rig>)>,
    assets: Res<AssetServer>,
    (setup, stages, art): (Res<Setup>, Res<Stages>, Res<hud::Art>),
    (mut pad, mut second): (ResMut<crate::controls::Controls>, ResMut<crate::controls::Second>),
    time: Res<Time<Real>>,
    shown: Option<Single<(Entity, &Curtain)>>,
    pulse: Option<Single<&mut Node, With<Pulse>>>,
) {
    let picking = select.is_some_and(|p| p.coming);
    let first = starting.is_some();
    let waiting = match screen.get() {
        Screen::Menu => first || picking,
        Screen::Fight => entering.is_some(),
        Screen::Story => story.as_ref().is_none_or(|s| s.loading()),
        Screen::Roam => !places.drawn(),
    };
    let status = || {
        if !waiting {
            return None;
        }
        let mut stage = places.here() == Place::HOME && decks.is_empty();
        let mut fighters = cast.actors.is_empty();
        for (root, body, rig) in &scenes {
            if let Some((scene, _, deps)) = assets.get_load_states(&root.0) {
                if scene.is_failed() || deps.is_failed() {
                    return Some(FAILED);
                }
                stage |= !body && (!scene.is_loaded() || !deps.is_loaded());
            }
            fighters |= body && !rig;
        }
        match screen.get() {
            Screen::Story => Some("Loading story"),
            _ if picking || stage => Some("Loading stage"),
            _ if fighters || entering.is_some() && !cast.actors.iter().any(|a| a.live) => Some("Preparing fighters"),
            _ if !places.drawn() => Some("Preparing scene"),
            _ => None,
        }
    };
    if waiting {
        pad.let_go();
        second.0.let_go();
    }
    let Some(status) = status() else {
        if entering.is_some() {
            commands.remove_resource::<Entering>();
        }
        if first {
            commands.remove_resource::<Starting>();
            page("ready");
        }
        if let Some(shown) = shown {
            commands.entity(shown.0).despawn();
        }
        return;
    };
    let failed = status == FAILED;
    let cancel = picking || *screen.get() == Screen::Story && story.is_none() || failed && !first;
    let card = Curtain { status, cancel };
    if let Some(shown) = shown {
        if *shown.1 == card {
            if let Some(mut pulse) = pulse {
                pulse.left = percent(36.0 * (1.0 - (time.elapsed_secs() * 2.7).cos()));
            }
            return;
        }
        commands.entity(shown.0).despawn();
    }
    if first {
        page(if failed { "failed" } else { status });
        if cfg!(target_arch = "wasm32") {
            // The page covers the canvas until its first complete picture.
            commands.spawn(card);
            return;
        }
    }
    let opening = first && *screen.get() == Screen::Menu && !failed;
    let mut panel = commands.spawn((
        card,
        GlobalZIndex(if picking { 25 } else { 11 }),
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            padding: UiRect::top(if opening { vmin(57) } else { px(0) }),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            flex_direction: FlexDirection::Column,
            row_gap: vh(2.2),
            ..default()
        },
    ));
    if !opening {
        let name = match screen.get() {
            Screen::Menu if picking => title(&stages.0[setup.stage]),
            Screen::Fight if places.here() == Place::HOME => title("floating"),
            Screen::Fight | Screen::Roam => title(places.name()),
            _ => "DREAMLAND".into(),
        };
        panel
            .insert(BackgroundGradient::from(LinearGradient::to_bottom(vec![
                ColorStop::percent(Color::srgb(0.016, 0.024, 0.05), 20.0),
                ColorStop::percent(Color::srgb(0.16, 0.14, 0.25), 78.0),
                ColorStop::percent(Color::srgb(0.34, 0.20, 0.19), 100.0),
            ])))
            .with_child(art.loud(&name, 11.0, Color::WHITE));
    }
    panel.with_children(|p| {
        p.spawn(hud::text(status, 2.6, Color::srgb(0.76, 0.83, 0.95)));
        if !failed {
            p.spawn((
                Node {
                    width: if opening { vmin(32) } else { vh(48) },
                    height: if opening { vmin(0.48) } else { vh(0.72) },
                    ..default()
                },
                BackgroundColor(Color::srgb(0.17, 0.22, 0.35)),
            ))
            .with_child((
                Pulse,
                Node {
                    width: percent(28),
                    height: percent(100),
                    ..default()
                },
                BackgroundColor(if opening {
                    Color::srgb(0.28, 0.95, 0.75)
                } else {
                    Color::srgb(0.45, 0.77, 1.0)
                }),
            ));
        }
        if cancel {
            p.spawn(menu::button(if failed { "Back" } else { "Cancel" })).observe(
                |on: On<PointerPress>, select: Option<ResMut<Select>>, mut next: ResMut<NextState<Screen>>| {
                    if on.button == PointerButton::Primary {
                        if let Some(mut p) = select {
                            p.coming = false;
                        } else {
                            next.set(Screen::Menu);
                        }
                    }
                },
            );
        }
    });
}

fn page(_status: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(html) = web_sys::window().and_then(|w| w.document()?.document_element()) {
        let _ = html.set_attribute("data-loading", _status);
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn even_after_a_long_load_the_menu_fades_in_over_one_beat() {
        let mut app = App::new();
        app.init_resource::<Time<Real>>()
            .insert_resource(Starting)
            .add_systems(Update, reveal);
        let world = app.world_mut();
        let mark = world.spawn((Splash, ImageNode::default())).id();
        let shade = world.spawn((Splash, BackgroundColor(Color::BLACK))).add_child(mark).id();
        let frame = |app: &mut App, ms| {
            app.world_mut().resource_mut::<Time<Real>>().advance_by(Duration::from_millis(ms));
            app.update();
        };
        frame(&mut app, 5000);
        assert_eq!(app.world().get::<ImageNode>(mark).unwrap().color.alpha(), 1.0);
        app.world_mut().remove_resource::<Starting>();
        frame(&mut app, 176);
        let alpha = app.world().get::<ImageNode>(mark).unwrap().color.alpha();
        assert!((0.49..0.51).contains(&alpha));
        assert_eq!(app.world().get::<BackgroundColor>(shade).unwrap().0.alpha(), alpha);
        frame(&mut app, 200);
        assert!(app.world().get_entity(shade).is_err() && app.world().get_entity(mark).is_err());
    }
}
