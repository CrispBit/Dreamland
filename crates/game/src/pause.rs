//! What can be done while a fight or the story is paused. Training has its list of lessons for that.
//! Online, `online::keys` stops the fight for the other player while this is open.

use crate::controls::{Controls, Second};
use crate::graphics::Graphics;
use crate::hud::{self, Art, text};
use crate::menu::{Mouse, pressed, setting, turn};
use crate::pads::Pads;
use crate::save::Saves;
use crate::sound::Play;
use crate::story::Story;
use crate::training::Training;
use crate::{Match, Screen, Setup};
use bevy::picking::events::{PointerMove, PointerPress};
use bevy::prelude::*;

pub fn plugin(app: &mut App) {
    app.add_systems(
        Update,
        (
            stop.run_if(not(resource_exists::<Pause>).and_then(not(resource_exists::<Training>))),
            work.run_if(resource_exists::<Pause>),
            draw.run_if(resource_exists::<Pause>),
        )
            .chain(),
    )
    .add_systems(OnExit(Screen::Fight), leave)
    .add_systems(OnExit(Screen::Story), leave);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Line {
    Resume,
    Restart,
    Back,
    Music,
    Graphics,
    Controls,
    Menu,
}

impl Line {
    fn name(self) -> &'static str {
        match self {
            Self::Resume => "Resume",
            Self::Restart => "Restart",
            Self::Back => "Back to last save",
            Self::Music => "Music",
            Self::Graphics => "Graphics",
            Self::Controls => "Controls",
            Self::Menu => "Main menu",
        }
    }
}

/// The menu is open while this is around, and everything else stands still.
#[derive(Resource)]
pub struct Pause {
    lines: Vec<Line>,
    row: usize,
    /// A line the mouse was pressed on.
    clicked: Option<usize>,
    /// The page of controls or of graphics was open just now, so the press that closed it is not for here.
    away: bool,
}

#[derive(Component)]
struct Page;
#[derive(Component)]
struct Bar(usize);
#[derive(Component)]
struct Value(usize);

#[derive(Component, Clone, Copy)]
pub(crate) struct Open;

/// Close it from outside.
pub fn close(commands: &mut Commands) {
    commands.run_system_cached(leave);
}

fn leave(mut commands: Commands, page: Query<Entity, With<Page>>) {
    commands.remove_resource::<Pause>();
    page.iter().for_each(|e| commands.entity(e).despawn());
}

/// Start, Esc, or the browser letting go of the mouse, which is Esc too.
#[allow(clippy::too_many_arguments)]
fn stop(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    screen: Res<State<Screen>>,
    mouse: Mouse<Open>,
    mut pad: ResMut<Controls>,
    m: Option<ResMut<Match>>,
    s: Option<ResMut<Story>>,
    saves: Res<Saves>,
    mut commands: Commands,
    mut sounds: MessageWriter<Play>,
) {
    let freed = pad.freed && std::mem::take(&mut pad.freed);
    let start = crate::menu::start_pressed(&keys, &pads);
    let remote = mouse.click().is_some() && m.as_ref().is_some_and(|m| m.paused && m.net.is_some());
    if !start && !freed && !remote {
        return;
    }
    let mut lines = vec![Line::Resume];
    match (screen.get(), m, s) {
        // Once it is over there are other things to press.
        (Screen::Fight, Some(mut m), _) if m.over == 0 && m.net.as_ref().is_none_or(|n| !n.ended) => {
            m.paused = true;
            if m.net.is_none() {
                lines.push(Line::Restart);
            }
        }
        (Screen::Story, m, Some(mut s)) => {
            s.paused = true;
            if let Some(mut m) = m {
                m.paused = true;
            }
            if saves.current().is_some() {
                lines.push(Line::Back);
            }
        }
        _ => return,
    }
    lines.extend([Line::Music, Line::Graphics, Line::Controls, Line::Menu]);
    sounds.write(Play::new("menu_ok"));
    commands.insert_resource(Pause {
        lines,
        row: 0,
        clicked: None,
        away: true,
    });
}

#[allow(clippy::too_many_arguments)]
fn work(
    keys: Res<ButtonInput<KeyCode>>,
    binds: Res<crate::binds::Binds>,
    pads: Query<&Gamepad>,
    mut page: ResMut<Pause>,
    (controls, graphics): (Option<Res<Pads>>, Option<Res<Graphics>>),
    (mut pad, mut second): (ResMut<Controls>, ResMut<Second>),
    mut setup: ResMut<Setup>,
    mut m: Option<ResMut<Match>>,
    mut s: Option<ResMut<Story>>,
    shown: Query<Entity, With<Page>>,
    mut commands: Commands,
    mut next: ResMut<NextState<Screen>>,
    mut sounds: MessageWriter<Play>,
    mut pushed: Local<bool>,
) {
    let clicked = page.clicked.take();
    if controls.is_some() || graphics.is_some() {
        page.away = true;
        return;
    }
    // Neither the press that opened this nor the one that closed the controls.
    if std::mem::take(&mut page.away) {
        return;
    }
    let (mut x, mut y, go, back, start) = pressed(&keys, &pads, &binds);
    let push = pads.iter().map(|p| p.left_stick()).find(|s| s.length() > 0.6);
    if let (Some(s), false) = (push, *pushed) {
        if s.x.abs() > s.y.abs() {
            x = s.x.signum() as i32;
        } else {
            y = -s.y.signum() as i32;
        }
    }
    *pushed = push.is_some();
    if y != 0 {
        page.row = (page.row as i32 + y).rem_euclid(page.lines.len() as i32) as usize;
        sounds.write(Play::new("menu_move"));
    }
    if let Some(i) = clicked {
        page.row = i;
    }
    let go = go || clicked.is_some();
    let line = page.lines[page.row];
    let out = back || start || pads.iter().any(|p| p.just_pressed(GamepadButton::East));
    let step = if x != 0 { x } else { go as i32 };
    let set = line == Line::Music;
    if out {
        sounds.write(Play::new("menu_back"));
    } else if go || set && step != 0 {
        sounds.write(Play::new(if go { "menu_ok" } else { "menu_move" }));
    }
    match line {
        _ if out => {}
        Line::Music if step != 0 => return turn(line.name(), step, &mut setup),
        Line::Graphics if go => return commands.insert_resource(Graphics::default()),
        Line::Controls if go => return commands.insert_resource(Pads::default()),
        Line::Resume if go => {}
        Line::Restart if go => {
            if let Some(m) = &m {
                commands.insert_resource(setup.build(m.fight.fighters[0].arena.clone()));
            }
        }
        // The story begins again wherever its slot is.
        Line::Back if go => next.set(Screen::Story),
        Line::Menu if go => next.set(Screen::Menu),
        _ => return,
    }
    // On with it, or away. Whatever is still held was meant for the menu.
    pad.let_go();
    second.0.let_go();
    if let Some(m) = &mut m {
        m.paused = false;
    }
    if let Some(s) = &mut s {
        s.paused = false;
    }
    shown.iter().for_each(|e| commands.entity(e).despawn());
    commands.remove_resource::<Pause>();
}

fn build(page: &Pause, art: &Art, saved: &str, commands: &mut Commands) {
    let shade = |a| Color::srgba(0.004, 0.008, 0.025, a);
    commands
        .spawn((
            Page,
            GlobalZIndex(12),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                row_gap: vh(0.8),
                ..default()
            },
            BackgroundGradient::from(LinearGradient::to_right(vec![
                ColorStop::percent(shade(0.94), 0.0),
                ColorStop::percent(shade(0.80), 45.0),
                ColorStop::percent(shade(0.45), 100.0),
            ])),
        ))
        .with_children(|p| {
            p.spawn((
                art.loud("Paused", 9.0, Color::WHITE),
                Node {
                    margin: UiRect::new(vw(6.6), vw(0), vh(0), vh(2)),
                    ..default()
                },
            ));
            for (i, line) in page.lines.iter().enumerate() {
                p.spawn((
                    Bar(i),
                    Node {
                        width: vw(54),
                        height: vh(6.4),
                        align_items: AlignItems::Center,
                        padding: UiRect::left(vw(7)),
                        border: UiRect::left(vh(0.9)),
                        ..default()
                    },
                    BorderColor::all(Color::NONE),
                    BackgroundGradient::default(),
                ))
                .observe(move |on: On<PointerMove>, page: Option<ResMut<Pause>>| {
                    if let Some(mut p) = page.filter(|p| !p.away && on.delta != Vec2::ZERO) {
                        p.row = i;
                    }
                })
                .observe(move |on: On<PointerPress>, page: Option<ResMut<Pause>>| {
                    if let Some(mut p) = page.filter(|_| on.button == PointerButton::Primary) {
                        p.clicked = Some(i);
                    }
                })
                .with_children(|p| {
                    p.spawn((art.loud(line.name(), 5.0, Color::WHITE), Pickable::IGNORE));
                    p.spawn((
                        Value(i),
                        text(if *line == Line::Back { saved } else { "" }, 3.0, Color::srgb(0.7, 0.86, 1.0)),
                        Pickable::IGNORE,
                        Node {
                            position_type: PositionType::Absolute,
                            left: vw(32),
                            ..default()
                        },
                    ));
                });
            }
        });
}

#[allow(clippy::too_many_arguments)]
fn draw(
    page: Res<Pause>,
    art: Res<Art>,
    saves: Res<Saves>,
    setup: Res<Setup>,
    shown: Query<(), With<Page>>,
    mut bars: Query<(&Bar, &mut BackgroundGradient, &mut BorderColor)>,
    mut values: Query<(&Value, &mut Text)>,
    mut commands: Commands,
) {
    if shown.is_empty() {
        return build(&page, &art, saves.current().map_or("", |s| s.at.name()), &mut commands);
    }
    for (b, mut fill, mut edge) in &mut bars {
        let on = b.0 == page.row;
        fill.set_if_neq(if on {
            hud::slab(hud::side(0), 0.95)
        } else {
            BackgroundGradient::default()
        });
        edge.set_if_neq(BorderColor::all(if on { Color::srgb(0.45, 0.78, 1.0) } else { Color::NONE }));
    }
    for (v, mut t) in &mut values {
        if let Some(s) = setting(page.lines[v.0].name(), &setup) {
            t.set_if_neq(Text(if v.0 == page.row {
                format!("\u{2039}  {s}  \u{203a}")
            } else {
                s.into()
            }));
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::binds::Binds;
    use crate::camera::Eye;
    use bevy::input::keyboard::{Key, KeyboardInput, NativeKey};
    use bevy::input::{ButtonState, InputPlugin};
    use bevy::state::app::StatesPlugin;
    use dreamland_engine::quality::Quality;
    use dreamland_fight::button as b;

    pub fn app() -> App {
        let mut app = App::new();
        app.add_plugins((MinimalPlugins, StatesPlugin, InputPlugin, AssetPlugin::default()))
            .init_asset::<Font>()
            .init_asset::<Image>()
            .add_plugins((
                plugin,
                crate::menu::pointer,
                crate::controls::plugin,
                crate::pads::plugin,
                crate::graphics::plugin,
            ))
            .init_state::<Screen>()
            .init_resource::<Binds>()
            .init_resource::<Art>()
            .init_resource::<Eye>()
            .init_resource::<Setup>()
            .init_resource::<Quality>()
            .init_resource::<Saves>()
            .add_message::<Play>();
        app.world_mut().resource_mut::<NextState<Screen>>().set(Screen::Fight);
        app.update();
        app
    }

    fn paused() -> App {
        let mut app = app();
        let m = app.world().resource::<Setup>().build(dreamland_fight::Arena::floating());
        app.insert_resource(m);
        press(&mut app, KeyCode::Escape);
        assert!(app.world().resource::<Match>().paused);
        app
    }

    fn key(app: &mut App, k: KeyCode, down: bool) {
        app.world_mut().write_message(KeyboardInput {
            key_code: k,
            logical_key: Key::Unidentified(NativeKey::Unidentified),
            state: if down { ButtonState::Pressed } else { ButtonState::Released },
            text: None,
            repeat: false,
            window: Entity::PLACEHOLDER,
        });
        app.update();
    }

    pub fn press(app: &mut App, k: KeyCode) {
        key(app, k, true);
        key(app, k, false);
    }

    pub fn to(app: &mut App, name: &str) {
        while app.world().resource::<Pause>().lines[app.world().resource::<Pause>().row].name() != name {
            press(app, KeyCode::ArrowDown);
        }
    }

    fn open(app: &App) -> bool {
        let (page, m) = (app.world().contains_resource::<Pause>(), app.world().get_resource::<Match>());
        assert!(m.is_none_or(|m| m.paused == page));
        page
    }

    #[test]
    fn esc_opens_and_closes_it() {
        let mut app = paused();
        assert!(open(&app));
        press(&mut app, KeyCode::Escape);
        assert!(!open(&app));
        let left = app.world_mut().query::<&Page>().iter(app.world()).count();
        assert_eq!(left, 0);
    }

    #[test]
    fn settings_change_and_the_controls_come_back_here() {
        let mut app = paused();
        app.insert_resource(bevy::time::TimeUpdateStrategy::ManualDuration(std::time::Duration::ZERO));
        to(&mut app, Line::Graphics.name());
        press(&mut app, KeyCode::Enter);
        press(&mut app, KeyCode::ArrowRight);
        // From all of a 1920 by 1080 screen to the next that is smaller.
        press(&mut app, KeyCode::ArrowDown);
        press(&mut app, KeyCode::ArrowDown);
        press(&mut app, KeyCode::ArrowRight);
        assert_eq!(*app.world().resource::<Quality>(), Quality::HIGH);
        press(&mut app, KeyCode::Escape);
        assert_eq!(
            *app.world().resource::<Quality>(),
            Quality {
                lines: 900,
                ..Quality::MEDIUM
            }
        );
        assert!(!app.world().contains_resource::<Graphics>() && open(&app));
        to(&mut app, Line::Music.name());
        press(&mut app, KeyCode::ArrowRight);
        assert!(app.world().resource::<Setup>().music < 1.0);
        to(&mut app, Line::Controls.name());
        press(&mut app, KeyCode::Enter);
        assert!(app.world().contains_resource::<Pads>());
        press(&mut app, KeyCode::Escape);
        assert!(
            !app.world().contains_resource::<Pads>() && open(&app),
            "Esc closes one page, not both"
        );
    }

    #[test]
    fn a_key_used_in_the_menu_does_nothing_in_the_fight() {
        for attack in [KeyCode::AltRight, KeyCode::KeyN] {
            let mut app = paused();
            if attack == KeyCode::KeyN {
                app.world_mut()
                    .resource_mut::<Binds>()
                    .give(crate::binds::Act::Attack, crate::binds::Press::Key(attack));
            }
            press(&mut app, KeyCode::BracketRight);
            assert!(open(&app), "grab must not confirm");
            key(&mut app, attack, true);
            assert!(!open(&app));
            assert!(!app.world().resource::<Controls>().peek().held(b::ATTACK));
            app.update();
            assert!(!app.world().resource::<Controls>().peek().held(b::ATTACK));
            key(&mut app, attack, false);
            key(&mut app, attack, true);
            assert!(app.world().resource::<Controls>().peek().held(b::ATTACK));
        }
    }

    #[test]
    fn it_can_start_over_or_leave() {
        let mut app = paused();
        app.world_mut().resource_mut::<Match>().fight.time = 500;
        to(&mut app, Line::Restart.name());
        press(&mut app, KeyCode::Enter);
        assert!(!open(&app));
        assert_eq!(app.world().resource::<Match>().fight.time, 0);
        press(&mut app, KeyCode::Escape);
        to(&mut app, Line::Menu.name());
        press(&mut app, KeyCode::Enter);
        app.update();
        assert_eq!(*app.world().resource::<State<Screen>>().get(), Screen::Menu);
        assert!(!app.world().contains_resource::<Pause>());
    }
}
