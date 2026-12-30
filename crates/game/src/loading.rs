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
    app.add_systems(
        Update,
        |frame: Res<bevy::diagnostic::FrameCount>, mut windows: Query<&mut Window>| {
            if frame.0 == 2 {
                for mut w in &mut windows {
                    w.visible = true;
                }
            }
        },
    );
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
    }
    let name = match screen.get() {
        Screen::Menu if picking => title(&stages.0[setup.stage]),
        Screen::Fight if places.here() == Place::HOME => title("floating"),
        Screen::Fight | Screen::Roam => title(places.name()),
        _ => "DREAMLAND".into(),
    };
    commands
        .spawn((
            card,
            GlobalZIndex(if picking { 25 } else { 11 }),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                flex_direction: FlexDirection::Column,
                row_gap: vh(2.2),
                ..default()
            },
            BackgroundGradient::from(LinearGradient::to_bottom(vec![
                ColorStop::percent(Color::srgb(0.016, 0.024, 0.05), 20.0),
                ColorStop::percent(Color::srgb(0.16, 0.14, 0.25), 78.0),
                ColorStop::percent(Color::srgb(0.34, 0.20, 0.19), 100.0),
            ])),
        ))
        .with_children(|p| {
            p.spawn(art.loud(&name, 11.0, Color::WHITE));
            p.spawn(hud::text(status, 2.6, Color::srgb(0.76, 0.83, 0.95)));
            if !failed {
                p.spawn((
                    Node {
                        width: vh(48),
                        height: vh(0.72),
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
                    BackgroundColor(Color::srgb(0.45, 0.77, 1.0)),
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
