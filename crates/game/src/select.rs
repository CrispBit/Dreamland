//! Who fights, as whom, and where: the page that opens from Fight and Watch. Whoever opened it is the
//! first player. A press on anything else that can play joins as the second. Each picks a fighter, then
//! anybody picks the stage. Whoever is alone also picks for the computer.

use crate::arena::{Stages, enter, fetch};
use crate::hud::{Art, name, side, slab, text};
use crate::menu::{ButtonFace, Mouse, Target, button};
use crate::sound::Play;
use crate::{Screen, Setup};
use bevy::prelude::*;
use dreamland_engine::place::Places;
use dreamland_fight::Kind;
use dreamland_fight::bot::Level;
use std::collections::HashSet;

/// Something to play with.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Device {
    /// Whatever there is, for somebody alone.
    Any,
    /// The keyboard. Only one can play on it.
    Desk,
    Pad(Entity),
}

pub const KINDS: [Kind; 4] = Kind::ALL;
const LEVELS: [Level; 4] = [Level::Dummy, Level::Easy, Level::Normal, Level::Hard];

/// The page is open while this is around.
#[derive(Resource, Default)]
pub struct Select {
    /// Whose fighter is settled.
    picked: [bool; 2],
    /// Started, but the stage is still on its way.
    pub(crate) coming: bool,
    error: Option<String>,
}

#[derive(Component)]
struct Page;

#[derive(Component, Clone, Copy, Debug, PartialEq)]
enum Click {
    Fighter(Kind),
    Level,
    Stage(usize),
    Start,
    Back,
}

/// What somebody pressed just now.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
struct Ask {
    x: i32,
    y: i32,
    go: bool,
    back: bool,
}

/// What came of it.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Then {
    Nothing,
    Moved,
    Chose,
    Back,
    Start,
    Leave,
}

pub fn round<T: Copy + PartialEq>(all: &[T], now: T, step: i32) -> T {
    let i = all.iter().position(|a| *a == now).unwrap_or(0) as i32;
    all[(i + step).rem_euclid(all.len() as i32) as usize]
}

impl Select {
    fn stage(&self) -> bool {
        self.picked == [true; 2]
    }

    /// Who chooses for a side. The computer cannot.
    fn owner(setup: &Setup, who: usize) -> Device {
        setup.guest.filter(|_| who == 1).unwrap_or(setup.host)
    }

    /// The side `d` is choosing for, if it still has something to choose.
    fn turn(&self, setup: &Setup, d: Device) -> Option<usize> {
        (0..2).find(|i| !self.picked[*i] && Self::owner(setup, *i) == d)
    }

    fn click(&mut self, setup: &mut Setup, stages: usize, click: Click) -> Then {
        let d = setup.guest.filter(|g| *g == Device::Desk).unwrap_or(setup.host);
        let mut ask = Ask::default();
        match click {
            Click::Fighter(k) => {
                let Some(i) = self.turn(setup, d) else { return Then::Nothing };
                setup.kinds[i] = k;
                ask.go = true;
            }
            Click::Level => ask.y = -1,
            Click::Stage(i) if self.stage() => {
                setup.stage = i;
                return Then::Moved;
            }
            Click::Start if self.stage() => ask.go = true,
            Click::Back => ask.back = true,
            _ => return Then::Nothing,
        }
        self.act(setup, stages, d, ask)
    }

    fn act(&mut self, setup: &mut Setup, stages: usize, d: Device, a: Ask) -> Then {
        if a == Ask::default() {
            return Then::Nothing;
        }
        if d != setup.host && Some(d) != setup.guest {
            // Somebody new takes the computer's place.
            if !a.go || setup.guest.is_some() || setup.watch {
                return Then::Nothing;
            }
            setup.guest = Some(d);
            (self.picked[1], self.coming) = (false, false);
            return Then::Chose;
        }
        if a.back {
            self.coming = false;
            let mine = |i: &usize| self.picked[*i] && Self::owner(setup, *i) == d;
            if let Some(i) = [1, 0].into_iter().find(mine) {
                self.picked[i] = false;
            } else if d == setup.host {
                return Then::Leave;
            } else {
                self.part(setup);
            }
            return Then::Back;
        }
        if self.stage() {
            if a.go {
                self.coming = true;
                return Then::Start;
            }
            if a.x != 0 {
                setup.stage = (setup.stage as i32 + a.x).rem_euclid(stages as i32) as usize;
                self.coming = false;
                return Then::Moved;
            }
            return Then::Nothing;
        }
        let Some(i) = self.turn(setup, d) else { return Then::Nothing };
        if a.go {
            self.picked[i] = true;
            return Then::Chose;
        }
        let bot = setup.watch || i == 1 && setup.guest.is_none();
        if a.x != 0 {
            setup.kinds[i] = round(&KINDS, setup.kinds[i], a.x);
        } else if bot {
            setup.level = round(&LEVELS, setup.level, -a.y);
        } else {
            return Then::Nothing;
        }
        Then::Moved
    }

    /// The second player is gone.
    fn part(&mut self, setup: &mut Setup) {
        setup.guest = None;
        (self.picked[1], self.coming) = (false, false);
    }
}

/// What the keyboard asks for.
fn typed(keys: &ButtonInput<KeyCode>, binds: &crate::binds::Binds) -> Ask {
    use crate::binds::Act;
    let held = crate::menu::typed(keys, binds);
    Ask {
        x: held.has(Act::Right) as i32 - held.has(Act::Left) as i32,
        y: held.has(Act::Down) as i32 - held.has(Act::Up) as i32,
        go: held.has(Act::Attack),
        back: keys.any_just_pressed([KeyCode::Escape, KeyCode::KeyQ, KeyCode::Backspace]),
    }
}

/// The same from a controller. The stick moves one place for each push.
fn pushed(e: Entity, pad: &Gamepad, held: &mut HashSet<Entity>) -> Ask {
    use GamepadButton as G;
    let on = |b| pad.just_pressed(b) as i32;
    let (mut x, mut y) = (on(G::DPadRight) - on(G::DPadLeft), on(G::DPadDown) - on(G::DPadUp));
    let s = pad.left_stick();
    if s.length() < 0.4 {
        held.remove(&e);
    } else if s.length() > 0.6 && held.insert(e) {
        if s.x.abs() > s.y.abs() {
            x = s.x.signum() as i32;
        } else {
            y = -s.y.signum() as i32;
        }
    }
    Ask {
        x,
        y,
        go: pad.any_just_pressed([G::South, G::Start]),
        back: pad.any_just_pressed([G::East, G::Select]),
    }
}

pub fn plugin(app: &mut App) {
    app.add_systems(OnExit(Screen::Menu), |mut c: Commands| c.remove_resource::<Select>())
        .add_systems(
            Update,
            (
                (work, draw)
                    .chain()
                    .distributive_run_if(resource_exists::<Select>.and_then(in_state(Screen::Menu))),
                close.run_if(not(resource_exists::<Select>)),
            ),
        );
}

fn close(q: Query<Entity, With<Page>>, mut commands: Commands) {
    q.iter().for_each(|e| commands.entity(e).despawn());
}

#[allow(clippy::too_many_arguments)]
fn work(
    keys: Res<ButtonInput<KeyCode>>,
    binds: Res<crate::binds::Binds>,
    pads: Query<(Entity, &Gamepad)>,
    mut page: ResMut<Select>,
    mut setup: ResMut<Setup>,
    mut places: ResMut<Places>,
    (stages, assets): (Res<Stages>, Res<AssetServer>),
    mut commands: Commands,
    mut next: ResMut<NextState<Screen>>,
    mut sounds: MessageWriter<Play>,
    mut held: Local<HashSet<Entity>>,
    mouse: Mouse<Click>,
) {
    let mut asks = pads
        .iter()
        .map(|(e, p)| (Device::Pad(e), pushed(e, p, &mut held)))
        .chain([(Device::Desk, typed(&keys, &binds))]);
    // The press that opened the page is still down.
    if page.is_added() {
        asks.for_each(drop);
        return;
    }
    // Whoever has pulled the plug.
    let gone = |d: Device| matches!(d, Device::Pad(e) if !pads.contains(e));
    if setup.guest.is_some_and(gone) {
        page.part(&mut setup);
    }
    if gone(setup.host) {
        // The other one goes on alone, or the keyboard does.
        setup.host = setup.guest.take().unwrap_or(Device::Desk);
        (page.picked, page.coming) = ([false; 2], false);
    }
    let click = mouse.click();
    if page.coming {
        if click == Some(Click::Back) || asks.any(|(_, a)| a.back) {
            page.coming = false;
            sounds.write(Play::new("menu_back"));
            return;
        }
        let stage = &stages.0[setup.stage];
        match fetch(stage, &assets).and_then(|ready| ready.then(|| enter(&mut places, stage)).transpose()) {
            Ok(Some(arena)) => {
                sounds.write(Play::new("menu_ok"));
                commands.insert_resource(setup.build(arena));
                next.set(Screen::Fight);
            }
            Ok(None) => {}
            Err(e) => {
                error!("{stage}: {e}");
                page.coming = false;
                page.error = Some(format!("Cannot load {}: {e}", title(stage)));
            }
        }
        return;
    }
    let count = stages.0.len();
    let mut click = click;
    loop {
        let then = if let Some(c) = click.take() {
            page.click(&mut setup, count, c)
        } else if let Some((d, a)) = asks.find(|(_, a)| *a != Ask::default()) {
            page.act(&mut setup, count, d, a)
        } else {
            break;
        };
        if then != Then::Nothing {
            page.error = None;
        }
        match then {
            Then::Nothing => continue,
            Then::Leave => {
                sounds.write(Play::new("menu_back"));
                commands.remove_resource::<Select>();
                return;
            }
            Then::Start => return,
            Then::Moved => drop(sounds.write(Play::new("menu_move"))),
            Then::Chose => drop(sounds.write(Play::new("menu_ok"))),
            Then::Back => drop(sounds.write(Play::new("menu_back"))),
        }
    }
}

/// A file name as a heading.
pub fn title(name: &str) -> String {
    let mut c = name.chars();
    c.next()
        .map_or(String::new(), |a| a.to_uppercase().chain(c).collect())
        .replace('_', " ")
}

fn called(d: Device, binds: &crate::binds::Binds) -> &'static str {
    match d {
        Device::Pad(e) if binds.is_box(e) => binds.connected[&e].detected.unwrap_or("Box"),
        Device::Pad(_) => "Controller",
        _ => "Keyboard",
    }
}

const SOFT: Color = Color::srgba(0.75, 0.82, 0.92, 0.85);
const EDGE: Color = Color::srgb(0.45, 0.78, 1.0);

/// A small round mark with a player's number.
fn chip(p: &mut ChildSpawnerCommands, who: usize, bot: bool, sure: bool) {
    let c = side(who);
    p.spawn((
        Node {
            height: vh(4.6),
            min_width: vh(4.6),
            padding: UiRect::horizontal(vh(1.1)),
            align_items: AlignItems::Center,
            justify_content: JustifyContent::Center,
            border: UiRect::all(vh(0.4)),
            border_radius: BorderRadius::MAX,
            ..default()
        },
        BorderColor::all(c),
        BackgroundColor(if sure { c } else { Color::srgba(0.0, 0.0, 0.0, 0.55) }),
    ))
    .with_child(text(if bot { "CPU".into() } else { (who + 1).to_string() }, 2.4, Color::WHITE));
}

#[allow(clippy::too_many_arguments)]
fn draw(
    page: Res<Select>,
    setup: Res<Setup>,
    binds: Res<crate::binds::Binds>,
    stages: Res<Stages>,
    art: Res<Art>,
    assets: Res<AssetServer>,
    old: Query<Entity, With<Page>>,
    mut commands: Commands,
) {
    if page.coming || !page.is_changed() && !setup.is_changed() {
        return;
    }
    old.iter().for_each(|e| commands.entity(e).despawn());
    let bot = [setup.watch, setup.guest.is_none()];
    let card = |on: bool, wide: f32| {
        let fill = Color::srgba(0.09, 0.13, 0.22, if on { 0.95 } else { 0.5 });
        (
            ButtonFace(fill),
            Node {
                width: vh(wide),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                row_gap: vh(1),
                padding: UiRect::all(vh(1.4)),
                border: UiRect::all(vh(0.35)),
                border_radius: BorderRadius::all(vh(1.2)),
                ..default()
            },
            BackgroundColor(fill),
            BorderColor::all(if on { EDGE } else { Color::NONE }),
        )
    };
    commands
        .spawn((
            Page,
            dreamland_engine::quality::Opaque,
            DespawnOnExit(Screen::Menu),
            GlobalZIndex(20),
            BackgroundColor(Color::srgb(0.012, 0.018, 0.04)),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                flex_direction: FlexDirection::Column,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                row_gap: vh(2.6),
                ..default()
            },
        ))
        .with_children(|p| {
            let head = if page.stage() { "Choose the stage" } else { "Choose your fighters" };
            p.spawn(art.loud(head, 7.0, Color::WHITE));
            p.spawn(Node {
                height: vh(44),
                column_gap: vh(2.5),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|p| {
                if page.stage() {
                    for (i, s) in stages.0.iter().enumerate() {
                        let on = i == setup.stage;
                        p.spawn((card(on, 48.0), Target, Click::Stage(i))).with_children(|p| {
                            p.spawn((
                                Node {
                                    width: vh(44),
                                    height: vh(24.75),
                                    border_radius: BorderRadius::all(vh(0.8)),
                                    ..default()
                                },
                                ImageNode::new(assets.load(format!("stages/{s}.jpg"))),
                            ));
                            let s = title(s);
                            p.spawn(art.loud(&s, 4.0, if on { Color::WHITE } else { SOFT }));
                        });
                    }
                    return;
                }
                for k in KINDS {
                    // Whoever has yet to choose is on it, or has settled on it.
                    let here = [0, 1].map(|i| {
                        let now = page.picked[i] || page.turn(&setup, Select::owner(&setup, i)) == Some(i);
                        setup.kinds[i] == k && now
                    });
                    p.spawn((card(here[0] || here[1], 40.0), Target, Click::Fighter(k)))
                        .with_children(|p| {
                            p.spawn((
                                Node {
                                    width: vh(27),
                                    height: vh(27),
                                    border_radius: BorderRadius::MAX,
                                    ..default()
                                },
                                BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.35)),
                                ImageNode::new(art.face(k)),
                            ));
                            p.spawn(art.loud(name(k), 4.0, Color::WHITE));
                            p.spawn(Node {
                                height: vh(4.6),
                                column_gap: vh(1),
                                ..default()
                            })
                            .with_children(|p| {
                                for i in (0..2).filter(|i| here[*i]) {
                                    chip(p, i, bot[i], page.picked[i]);
                                }
                            });
                        });
                }
            });
            p.spawn(Node {
                column_gap: vh(2.5),
                ..default()
            })
            .with_children(|p| {
                for (i, cpu) in bot.into_iter().enumerate() {
                    p.spawn((
                        Node {
                            width: vh(62),
                            height: vh(17),
                            flex_direction: FlexDirection::Column,
                            justify_content: JustifyContent::Center,
                            row_gap: vh(0.7),
                            padding: UiRect::horizontal(vh(2.4)),
                            border: UiRect::left(vh(0.9)),
                            ..default()
                        },
                        BorderColor::all(side(i)),
                        slab(side(i), 0.95),
                    ))
                    .with_children(|p| {
                        let turn = page.turn(&setup, Select::owner(&setup, i)) == Some(i);
                        let head = if cpu { "Computer".into() } else { format!("Player {}", i + 1) };
                        p.spawn(art.loud(&head, 4.2, Color::WHITE));
                        let level = if setup.level == Level::Dummy {
                            "Stands still".into()
                        } else {
                            format!("{:?}", setup.level)
                        };
                        if cpu && turn {
                            p.spawn((Click::Level, button(format!("Difficulty: {level}    (up / down)"))));
                        } else {
                            let what = if cpu {
                                level
                            } else {
                                called(Select::owner(&setup, i), &binds).into()
                            };
                            p.spawn(text(what, 2.3, SOFT));
                        }
                        if cpu && !setup.watch {
                            let how = match setup.host {
                                Device::Desk => "To play here: A on a controller",
                                _ => "To play here: Enter, or A on another controller",
                            };
                            p.spawn(text(how, 1.75, Color::srgb(0.6, 0.82, 1.0)));
                        }
                    });
                }
            });
            p.spawn(Node {
                align_items: AlignItems::Center,
                column_gap: vh(3),
                ..default()
            })
            .with_children(|p| {
                p.spawn((Click::Back, button("Back   Esc / B")));
                if page.stage() {
                    p.spawn((Click::Start, button("Start   Enter / A")));
                } else {
                    p.spawn(text("Click a fighter or choose with Enter / A", 2.0, SOFT));
                }
            });
            if let Some(error) = &page.error {
                p.spawn((
                    text(error, 2.2, Color::srgb(1.0, 0.72, 0.5)),
                    Node {
                        max_width: vw(90),
                        ..default()
                    },
                ));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    const GO: Ask = Ask {
        x: 0,
        y: 0,
        go: true,
        back: false,
    };
    const BACK: Ask = Ask {
        go: false,
        back: true,
        ..GO
    };
    const RIGHT: Ask = Ask { x: 1, go: false, ..GO };
    const UP: Ask = Ask { y: -1, go: false, ..GO };

    fn new() -> (Select, Setup) {
        (Select::default(), Setup::default())
    }

    #[test]
    fn alone_you_choose_for_the_computer_too() {
        let (mut p, mut s) = new();
        let mut act = |a| p.act(&mut s, 3, Device::Desk, a);
        assert_eq!(act(GO), Then::Chose);
        assert_eq!([act(RIGHT), act(UP), act(GO)], [Then::Moved, Then::Moved, Then::Chose]);
        assert_eq!([act(RIGHT), act(GO)], [Then::Moved, Then::Start]);
        assert_eq!((s.kinds, s.level, s.stage), ([Kind::Third, Kind::Flyer], Level::Hard, 1));
        let m = s.build(dreamland_fight::Arena::floating());
        assert!(m.bots[0].is_none() && m.bots[1].is_some() && m.seats.is_none());
    }

    #[test]
    fn local_start_waits_a_frame_and_back_cancels_without_retrying() {
        use bevy::camera::NormalizedRenderTarget;
        use bevy::picking::backend::HitData;
        use bevy::picking::pointer::{Location, PointerId};

        let mut app = App::new();
        app.add_plugins((MinimalPlugins, AssetPlugin::default(), crate::menu::pointer))
            .init_resource::<ButtonInput<KeyCode>>()
            .init_resource::<crate::binds::Binds>()
            .init_resource::<NextState<Screen>>()
            .init_resource::<Setup>()
            .init_resource::<Places>()
            .insert_resource(Stages(vec!["floating".into()]))
            .insert_resource(Select {
                picked: [true; 2],
                ..default()
            })
            .add_message::<Play>()
            .add_systems(Update, work);
        app.world_mut().register_component::<Window>();
        app.update();
        let card = app.world_mut().spawn((Target, Click::Stage(0))).id();
        let start = app.world_mut().spawn((ChildOf(card), Target, Click::Start)).id();
        let label = app.world_mut().spawn(ChildOf(start)).id();
        let press = |button| PointerPress {
            entity: label,
            pointer: Pointer::new(
                PointerId::Mouse,
                Location {
                    target: NormalizedRenderTarget::None { width: 100, height: 100 },
                    position: Vec2::ZERO,
                },
            ),
            button,
            hit: HitData::new(Entity::PLACEHOLDER, 0.0, None, None),
            count: 1,
        };
        app.world_mut().trigger(press(PointerButton::Secondary));
        app.update();
        assert!(!app.world().resource::<Select>().coming);
        app.world_mut().trigger(press(PointerButton::Primary));
        app.update();
        assert!(app.world().resource::<Select>().coming);
        assert!(!app.world().contains_resource::<crate::Match>());
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().press(KeyCode::Escape);
        app.update();
        app.world_mut().resource_mut::<ButtonInput<KeyCode>>().reset_all();
        app.update();
        let page = app.world().resource::<Select>();
        assert!(!page.coming && page.stage());
        assert!(!app.world().contains_resource::<crate::Match>());
        app.world_mut().trigger(press(PointerButton::Primary));
        app.update();
        app.update();
        assert!(app.world().contains_resource::<crate::Match>());
    }

    #[test]
    fn mouse_picks_both_without_joining_or_starting_on_stage_selection() {
        for watch in [false, true] {
            let (mut p, mut s) = new();
            s.watch = watch;
            s.host = Device::Pad(Entity::from_raw_u32(7).unwrap());
            let mut click = |c| p.click(&mut s, 3, c);
            assert_eq!(click(Click::Fighter(Kind::Robot)), Then::Chose);
            assert_eq!(click(Click::Level), Then::Moved);
            assert_eq!(click(Click::Fighter(Kind::Third)), Then::Chose);
            assert_eq!(click(Click::Stage(2)), Then::Moved);
            assert_eq!(
                (s.guest, s.kinds, s.level, s.stage),
                (None, [Kind::Robot, Kind::Third], Level::Hard, 2)
            );
            assert!(!p.coming);
            assert_eq!(p.click(&mut s, 3, Click::Start), Then::Start);
            assert!(p.coming);
        }
    }

    #[test]
    fn a_second_player_joins_and_leaves() {
        let (a, b) = (Device::Desk, Device::Pad(Entity::from_raw_u32(7).unwrap()));
        let (mut p, mut s) = new();
        assert_eq!(p.act(&mut s, 1, b, RIGHT), Then::Nothing);
        assert_eq!(p.act(&mut s, 1, b, GO), Then::Chose);
        // Each has their own to choose, in any order.
        p.act(&mut s, 1, b, RIGHT);
        p.act(&mut s, 1, b, GO);
        assert!(!p.stage());
        assert_eq!(p.act(&mut s, 1, b, RIGHT), Then::Nothing);
        p.act(&mut s, 1, a, GO);
        assert!(p.stage());
        assert_eq!(s.kinds, [Kind::Third, Kind::Flyer]);
        let m = s.build(dreamland_fight::Arena::floating());
        assert!(m.bots.iter().all(Option::is_none));
        assert_eq!(m.seats, Some([a, b]));
        // Back, once to choose again and once more to leave.
        assert_eq!(p.act(&mut s, 1, b, BACK), Then::Back);
        assert!(p.picked[0] && s.guest == Some(b));
        assert_eq!(p.act(&mut s, 1, b, BACK), Then::Back);
        assert_eq!(s.guest, None);
        assert_eq!(p.act(&mut s, 1, a, BACK), Then::Back);
        assert_eq!(p.act(&mut s, 1, a, BACK), Then::Leave);
    }
}
