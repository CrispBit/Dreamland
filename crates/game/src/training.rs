//! Training: the lessons on screen. What they teach, and how they know it was done, is in `lessons.rs`.

use crate::binds::{Act, Binds, Press, key_name};
use crate::camera::Eye;
use crate::controls::{Controls, Held, Past, steers};
use crate::hud::Art;
use crate::lessons::{self, Course, Lesson, Look, Symbol, Way, Went, symbols};
use crate::menu::pressed;
use crate::pads::{DARK, EDGE, PALE, Pen, SHELL, SOFT, keyboard};
use crate::sound::Play;
use crate::{Match, Screen, Tick, tick};
use bevy::prelude::*;
use dreamland_fight::bot::{Bot, Level};
use dreamland_fight::{Action, Event, Input};
use std::collections::BTreeSet;

pub fn plugin(app: &mut App) {
    app.add_systems(FixedUpdate, (drive.before(tick), follow.after(tick)).in_set(Tick).run_if(on))
        .add_systems(Update, (choose, draw, light).chain().run_if(on))
        .add_systems(OnExit(Screen::Fight), |mut c: Commands| c.remove_resource::<Training>());
}

pub fn on(t: Option<Res<Training>>, m: Option<Res<Match>>) -> bool {
    t.is_some() && m.is_some()
}

/// A step being shown.
struct Demo {
    course: Course,
    /// It is over when this step is reached.
    until: usize,
    /// Ticks to look at how it ended.
    wait: u32,
    /// Ticks before the next step.
    gap: u32,
    /// The whole lesson, as it starts with. Otherwise only what comes next.
    whole: bool,
}

#[derive(Resource)]
pub struct Training {
    /// The last one is for doing as you like.
    all: Vec<Lesson>,
    at: usize,
    course: Course,
    demo: Option<Demo>,
    past: Past,
    done: BTreeSet<String>,
    /// The line picked while the list is open.
    list: Option<usize>,
    /// Ticks since the lesson was finished.
    rest: u32,
    /// Ticks left of telling you that it is your turn.
    turn: u32,
    /// Ticks until everybody is back, after somebody was sent off.
    back: u32,
    stick: Vec2,
    /// Where the mouse points, or would while it is being shown.
    aim: Option<Vec2>,
    acts: Held,
    by_pad: bool,
}

const FILE: &str = "training.ron";
/// The lines over the lessons.
const SHOW: usize = 0;
const AFRESH: usize = 1;
const FIRST: usize = 2;

impl Training {
    pub fn new(alone: bool) -> Self {
        let done: BTreeSet<String> = crate::store::read(FILE).and_then(|t| ron::from_str(&t).ok()).unwrap_or_default();
        let mut all = lessons::all(alone);
        let at = all.iter().position(|l| !done.contains(l.name)).unwrap_or(0);
        all.push(lessons::practice());
        Self {
            all,
            at,
            course: Course::default(),
            demo: None,
            past: Past::default(),
            done,
            list: Some(FIRST + at),
            rest: 0,
            turn: 0,
            back: 0,
            stick: Vec2::ZERO,
            aim: None,
            acts: Held::default(),
            by_pad: false,
        }
    }

    fn lesson(&self) -> &Lesson {
        &self.all[self.at]
    }

    fn quit(&self) -> usize {
        FIRST + self.all.len()
    }

    /// The fight for the lesson it is at.
    pub fn build(&self) -> Match {
        let l = self.lesson();
        let mut m = Match::new([dreamland_fight::Kind::Third, l.kind], [None, Some(Bot::new(Level::Dummy, 1))]);
        m.fight = l.world();
        m.record = false;
        m.paused = self.list.is_some();
        m
    }

    fn start(&mut self, at: usize) -> Match {
        self.at = at;
        self.course = Course::default();
        self.demo = None;
        self.list = None;
        self.rest = 0;
        self.back = 0;
        // First how it is done, all of it.
        self.show(true).unwrap_or_else(|| self.build())
    }

    /// Over to you, from the start of what was shown.
    fn hand_over(&mut self) -> Match {
        self.demo = None;
        self.list = None;
        self.back = 0;
        self.turn = 75;
        let at = if self.lesson().string { 0 } else { self.course.at };
        self.course = Course { at, ..default() };
        self.build()
    }

    /// Show the step that is next, or all of them.
    fn show(&mut self, whole: bool) -> Option<Match> {
        let l = self.lesson();
        if l.steps.is_empty() || self.rest > 0 {
            return None;
        }
        let whole = whole || l.string;
        let from = if whole { 0 } else { self.course.at };
        self.demo = Some(Demo {
            course: Course { at: from, ..default() },
            until: if whole { l.steps.len() } else { from + 1 },
            wait: 0,
            gap: 30,
            whole,
        });
        self.past = Past::default();
        self.list = None;
        self.back = 0;
        Some(self.build())
    }

    /// For pictures.
    pub fn pose(at: usize, step: usize, demo: bool, alone: bool) -> (Self, Match) {
        let mut t = Self::new(alone);
        t.done = t.all[..at].iter().map(|l| l.name.to_string()).collect();
        let mut m = t.start(at);
        t.course.at = step;
        if demo && step > 0 {
            m = t.show(false).unwrap_or(m);
        } else if !demo {
            m = t.hand_over();
        }
        (t, m)
    }

    pub fn open(&mut self, m: &mut Match) {
        self.list = Some(FIRST + self.at);
        m.paused = true;
    }
}

/// Before a tick: who does what.
fn drive(mut t: ResMut<Training>, mut m: ResMut<Match>, eye: Res<Eye>, c: Res<Controls>) {
    if m.paused {
        return;
    }
    let t = &mut *t;
    let l = &t.all[t.at];
    m.lead = None;
    (t.stick, t.acts, t.aim) = (c.screen, c.acts, c.aim);
    if let Some(d) = &t.demo {
        let look = Look {
            w: &m.fight,
            stick: t.stick,
            forward: eye.forward,
        };
        t.acts = if d.wait + d.gap > 0 {
            Held::default()
        } else {
            l.show(&d.course, &look)
        };
        t.aim = l.aim(&d.course, &look);
        let steer = steers(&m.fight.fighters[0]);
        let (input, stick) = t.acts.input(eye.forward, &mut t.past, t.aim, steer);
        t.stick = stick;
        m.lead = Some(input);
    }
    m.puppet = Some(if t.back > 0 { Input::default() } else { l.puppet(&m.fight) });
    // From when they start until he is out of it.
    let [you, foe] = &m.fight.fighters;
    let on = matches!(foe.action, Action::Attack { .. }) || matches!(you.action, Action::Hurt { .. });
    m.slow = l.slow && t.demo.is_some() && on;
}

/// After it: what came of it.
fn follow(
    mut t: ResMut<Training>,
    mut m: ResMut<Match>,
    eye: Res<Eye>,
    mut sounds: MessageWriter<Play>,
    shoot: Option<Res<crate::shoot::Plan>>,
) {
    if m.paused {
        return;
    }
    m.replay.frames.clear();
    let t = &mut *t;
    let l = &t.all[t.at];
    let look = Look {
        w: &m.fight,
        stick: t.stick,
        forward: eye.forward,
    };
    let mut afresh = false;
    let course = t.demo.as_mut().map_or(&mut t.course, |d| &mut d.course);
    match l.follow(course, &look) {
        Went::Done => {
            sounds.write(Play::new("menu_ok"));
            if let Some(d) = t.demo.as_mut().filter(|_| !l.string) {
                d.gap = 22;
            }
        }
        Went::Over => afresh = true,
        Went::On => {}
    }
    let mut shown = false;
    t.turn = t.turn.saturating_sub(1);
    if let Some(d) = &mut t.demo {
        d.gap = d.gap.saturating_sub(1);
        d.wait += u32::from(d.course.at >= d.until);
        shown = d.wait > 50;
    } else if t.rest > 0 {
        t.rest += 1;
    } else if !l.steps.is_empty() && t.course.at == l.steps.len() {
        t.rest = 1;
        if t.done.insert(l.name.into()) && shoot.is_none() {
            let text = ron::to_string(&t.done).unwrap_or_default();
            if let Err(e) = crate::store::write(FILE, &text) {
                warn!("could not keep the lessons done: {e}");
            }
        }
    }
    if shown {
        *m = t.hand_over();
        return;
    }
    if t.back == 0 && m.fight.events.iter().any(|e| matches!(e, Event::Ko { .. })) {
        t.back = 45;
    } else if t.back > 0 {
        t.back -= 1;
        afresh |= t.back == 0;
    }
    if t.rest > 100 {
        let next = t.start(t.at + 1);
        *m = next;
        return;
    }
    if afresh {
        t.back = 0;
        m.fight = l.world();
    }
    l.tend(&mut m.fight);
}

#[allow(clippy::too_many_arguments)]
fn choose(
    keys: Res<ButtonInput<KeyCode>>,
    pads: Query<&Gamepad>,
    mut t: ResMut<Training>,
    mut m: ResMut<Match>,
    mut next: ResMut<NextState<Screen>>,
    mut sounds: MessageWriter<Play>,
    mut pushed: Local<bool>,
    mut opened: Local<bool>,
) {
    if keys.get_just_pressed().next().is_some() {
        t.by_pad = false;
    } else if pads
        .iter()
        .any(|p| p.get_just_pressed().next().is_some() || p.left_stick().length() > 0.5)
    {
        t.by_pad = true;
    }
    let (_, mut y, go, back, start) = pressed(&keys, &pads);
    let s = pads.iter().map(|p| p.left_stick().y).find(|y| y.abs() > 0.6);
    if let (Some(s), false) = (s, *pushed) {
        y = -s.signum() as i32;
    }
    *pushed = s.is_some();
    let Some(row) = t.list else {
        *opened = true;
        if start {
            t.open(&mut m);
        } else if keys.just_pressed(KeyCode::F1) || pads.iter().any(|p| p.just_pressed(GamepadButton::Select)) {
            if t.demo.is_some() {
                *m = t.hand_over();
            } else if let Some(shown) = t.show(false) {
                *m = shown;
            }
        } else if go && t.demo.is_some() {
            // Seen enough.
            *m = t.hand_over();
        } else if keys.just_pressed(KeyCode::F2) {
            let at = t.at;
            *m = t.start(at);
        }
        return;
    };
    // The press that opened it from the menu is not for picking a line.
    if !std::mem::replace(&mut *opened, true) {
        return;
    }
    let quit = t.quit();
    if y != 0 {
        t.list = Some((row as i32 + y).rem_euclid(quit as i32 + 1) as usize);
        sounds.write(Play::new("menu_move"));
    }
    let leave = back || start || pads.iter().any(|p| p.just_pressed(GamepadButton::East));
    if go || leave {
        sounds.write(Play::new(if go { "menu_ok" } else { "menu_back" }));
    }
    match row {
        _ if leave && !go => {
            // Back to what was going on, if anything was.
            if m.fight.time > 0 {
                t.list = None;
                m.paused = false;
            } else {
                *opened = false;
                next.set(Screen::Menu);
            }
        }
        SHOW if go => {
            if let Some(shown) = t.show(false) {
                *m = shown;
            }
        }
        AFRESH if go => {
            let at = t.at;
            *m = t.start(at);
        }
        i if go && i == quit => {
            *opened = false;
            next.set(Screen::Menu);
        }
        i if go => *m = t.start(i - FIRST),
        _ => {}
    }
}

#[derive(Component)]
struct Board;
/// A key or button drawn on the board, what it does, and whether this step asks for it.
#[derive(Component)]
struct Cap(Option<Act>, bool);
/// A symbol of the step it is at: an action, or the stick.
#[derive(Component)]
struct Mark(Option<Act>);
#[derive(Component)]
struct Dot;
/// Where the mouse points, on the rim.
#[derive(Component)]
struct Mouse;
#[derive(Component)]
struct Angle;

const DIAL: f32 = 128.0;
const GREEN: Color = Color::srgb(0.36, 0.86, 0.50);
const GOLD: Color = Color::srgb(1.0, 0.84, 0.34);

/// The key for where the opponent is on the screen.
fn toward(m: &Match, eye: &Eye) -> Act {
    let [me, foe] = &m.fight.fighters;
    let d = foe.pos - me.pos;
    let (d, f) = (Vec2::new(d.x, d.z), eye.forward);
    let (x, y) = (d.dot(Vec2::new(-f.y, f.x)), d.dot(f));
    match () {
        _ if x.abs() >= y.abs() && x >= 0.0 => Act::Right,
        _ if x.abs() >= y.abs() => Act::Left,
        _ if y > 0.0 => Act::Up,
        _ => Act::Down,
    }
}

fn opposite(a: Act) -> Act {
    match a {
        Act::Right => Act::Left,
        Act::Left => Act::Right,
        Act::Up => Act::Down,
        _ => Act::Up,
    }
}

/// A smash to the side goes to the side the opponent is on.
fn sided(a: Act, to: Act) -> Act {
    if a == Act::SmashRight && to == Act::Left {
        Act::SmashLeft
    } else {
        a
    }
}

/// The keys a step takes.
fn wanted(keys: &'static str, to: Act) -> Held {
    symbols(keys).fold(Held::default(), |h, s| match s {
        Symbol::Press(a, _) => h.with(sided(a, to)),
        Symbol::Stick(Way::Any, _) => h.and(Held::of(&[Act::Up, Act::Down, Act::Left, Act::Right])),
        Symbol::Stick(Way::To, _) => h.with(to),
        Symbol::Stick(Way::Away, _) => h.with(opposite(to)),
        _ => h,
    })
}

#[allow(clippy::too_many_arguments)]
fn draw(
    t: Res<Training>,
    binds: Res<Binds>,
    art: Res<Art>,
    m: Res<Match>,
    eye: Res<Eye>,
    cams: Query<&Camera>,
    shown: Query<Entity, With<Board>>,
    mut commands: Commands,
    mut was: Local<String>,
) {
    let Some(room) = cams.iter().filter(|c| c.is_active).find_map(Camera::logical_viewport_size) else {
        return;
    };
    let at = t.demo.as_ref().map_or(t.course.at, |d| d.course.at);
    let to = toward(&m, &eye);
    let now = format!(
        "{:?}",
        (t.at, at, t.demo.is_some(), t.list, t.rest > 0, t.by_pad, room, to, t.turn > 0)
    );
    if !shown.is_empty() && *was == now && !binds.is_changed() {
        return;
    }
    *was = now;
    shown.iter().for_each(|e| commands.entity(e).despawn());
    let k = (room.x / 1600.0).min(room.y / 900.0);
    let pen = Pen { k, lit: None };
    let whole = |p: PositionType| Node {
        position_type: p,
        width: percent(100),
        height: percent(100),
        ..default()
    };
    let mut board = commands.spawn((
        Board,
        DespawnOnExit(Screen::Fight),
        GlobalZIndex(10),
        whole(PositionType::Absolute),
        Pickable::IGNORE,
    ));
    if let Some(row) = t.list {
        board.insert(BackgroundColor(Color::srgba(0.012, 0.018, 0.042, 0.94)));
        board.with_children(|p| list(p, pen, &art, &t, &binds, row));
        return;
    }
    board.with_children(|p| {
        plan(p, pen, &art, &t, &binds, at, to);
        let word = match () {
            _ if t.rest > 0 => ("CLEAR", GREEN),
            _ if t.turn > 0 => ("YOUR TURN", Color::WHITE),
            _ => ("", Color::NONE),
        };
        let mut node = pen.at(0.0, room.y / k * 0.30, room.x / k, 120.0);
        node.justify_content = JustifyContent::Center;
        p.spawn(node).with_child(loud(&art, pen, word.0, 92.0, word.1));
        let step = t.lesson().steps.get(at);
        let need = step.map_or(Held::default(), |s| wanted(s.keys, to));
        // Over on the right, where neither the fighters nor their numbers are.
        let right = room.x / k - 28.0;
        if t.by_pad {
            buttons(p, pen, &binds, need, right - 520.0, 28.0)
        } else {
            board_keys(p, pen, &binds, need, right - 512.0, 36.0);
            if !binds.alone {
                board_mouse(p, pen, &binds, need, right - DIAL - 112.0, 206.0);
            }
        }
        dial(p, pen, step.and_then(|s| s.aim), right - DIAL, 202.0);
    });
}

fn loud(art: &Art, pen: Pen, s: &str, size: f32, color: Color) -> impl Bundle + use<> {
    (
        Text::new(s),
        TextFont {
            font: art.heavy.clone().into(),
            font_size: FontSize::Px(size * pen.k),
            weight: FontWeight::BLACK,
            ..default()
        },
        TextColor(color),
    )
}

fn list(p: &mut ChildSpawnerCommands, pen: Pen, art: &Art, t: &Training, binds: &Binds, row: usize) {
    p.spawn(pen.at(60.0, 26.0, 700.0, 80.0))
        .with_child(loud(art, pen, "TRAINING", 60.0, Color::WHITE));
    for i in 0..=t.quit() {
        let on = i == row;
        let lesson = i.checked_sub(FIRST).and_then(|i| t.all.get(i));
        let gap = if i >= FIRST { 12.0 } else { 0.0 } + if i == t.quit() { 12.0 } else { 0.0 };
        let mut node = pen.block(60.0, 116.0 + i as f32 * 34.0 + gap, 470.0, 32.0, 6.0);
        node.align_items = AlignItems::Center;
        node.column_gap = px(12.0 * pen.k);
        node.padding = UiRect::horizontal(px(10.0 * pen.k));
        let name = match i {
            SHOW => "Show me how",
            AFRESH => "Start this one over",
            _ => lesson.map_or("Back to the menu", |l| l.name),
        };
        p.spawn((
            node,
            BackgroundColor(if on {
                Color::srgba(0.10, 0.26, 0.56, 0.85)
            } else {
                Color::srgba(0.08, 0.10, 0.16, 0.55)
            }),
            BorderColor::all(if on { Color::srgb(0.45, 0.78, 1.0) } else { Color::NONE }),
        ))
        .with_children(|p| {
            if let Some(l) = lesson {
                tick_box(p, pen, if t.done.contains(l.name) { GREEN } else { Color::NONE });
            }
            p.spawn(pen.text(name, 20.0, if on { Color::WHITE } else { PALE }));
        });
    }
    // What the picked one is about.
    let about = row.checked_sub(FIRST).and_then(|i| t.all.get(i)).unwrap_or(t.lesson());
    let mut node = pen.at(620.0, 190.0, 880.0, 500.0);
    node.flex_direction = FlexDirection::Column;
    node.row_gap = px(20.0 * pen.k);
    p.spawn(node).with_children(|p| {
        p.spawn(loud(art, pen, &about.name.to_uppercase(), 46.0, Color::WHITE));
        p.spawn(pen.text(about.about, 24.0, PALE));
        for s in &about.steps {
            step_row(p, pen, binds, t.by_pad, s, Act::Right, Stage::Now, None);
        }
    });
}

/// How far a step has come.
#[derive(Clone, Copy, PartialEq)]
enum Stage {
    Done,
    Now,
    Later,
}

/// A step: its name, and what to press as a row of symbols.
#[allow(clippy::too_many_arguments)]
fn step_row(
    p: &mut ChildSpawnerCommands,
    pen: Pen,
    binds: &Binds,
    pad: bool,
    s: &lessons::Step,
    to: Act,
    stage: Stage,
    done: Option<Color>,
) {
    let line = |gap: f32| Node {
        align_items: AlignItems::Center,
        column_gap: px(gap * pen.k),
        ..default()
    };
    p.spawn(line(11.0)).with_children(|p| {
        if let Some(c) = done {
            tick_box(p, pen, c);
        }
        let tint = match stage {
            Stage::Now => Color::WHITE,
            Stage::Done => GREEN.mix(&PALE, 0.4),
            Stage::Later => SOFT,
        };
        p.spawn(Node {
            width: px(172.0 * pen.k),
            flex_shrink: 0.0,
            ..default()
        })
        .with_child(pen.text(s.name, 19.0, tint));
        p.spawn(line(7.0)).with_children(|p| {
            for x in symbols(s.keys) {
                symbol(p, pen, binds, pad, x, to, stage);
            }
            if let Some(deg) = s.aim {
                p.spawn(pen.text(format!("{deg}\u{b0}"), 18.0, if stage == Stage::Now { GOLD } else { SOFT }));
            }
        });
    });
}

fn symbol(p: &mut ChildSpawnerCommands, pen: Pen, binds: &Binds, pad: bool, x: Symbol, to: Act, stage: Stage) {
    let dim = if stage == Stage::Now { 0.0 } else { 0.62 };
    let white = Color::WHITE.mix(&DARK, dim * 0.8);
    let cap = |round: f32, wide: f32| Node {
        min_width: px(32.0 * pen.k),
        height: px(32.0 * pen.k),
        padding: UiRect::horizontal(px(wide * pen.k)),
        align_items: AlignItems::Center,
        justify_content: JustifyContent::Center,
        flex_shrink: 0.0,
        border: UiRect::all(px(1.5 * pen.k)),
        border_radius: BorderRadius::all(px(round * pen.k)),
        ..default()
    };
    // Held keys stand on a bar.
    let bar = |p: &mut ChildSpawnerCommands| {
        p.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(2.0 * pen.k),
                right: px(2.0 * pen.k),
                bottom: px(-7.0 * pen.k),
                height: px(3.5 * pen.k),
                border_radius: BorderRadius::all(px(2.0 * pen.k)),
                ..default()
            },
            BackgroundColor(GOLD.mix(&DARK, dim)),
        ));
    };
    match x {
        Symbol::Press(a, held) => {
            let a = sided(a, to);
            let fill = a.color().mix(&DARK, dim);
            let round = if pad && !binds.pad(a).is_empty() { 16.0 } else { 6.0 };
            let mut e = p.spawn((
                cap(round, 9.0),
                BackgroundColor(fill),
                BorderColor::all(fill.mix(&Color::WHITE, 0.35 * (1.0 - dim))),
            ));
            if stage == Stage::Now {
                e.insert(Mark(Some(a)));
            }
            e.with_children(|p| {
                p.spawn(pen.text(binds.mark(a, pad), 18.0, white));
                if held {
                    bar(p);
                }
            });
        }
        Symbol::Stick(way, held) => {
            let fill = Act::Up.color().mix(&DARK, dim);
            let mut e = p.spawn((
                cap(16.0, 0.0),
                BackgroundColor(fill),
                BorderColor::all(fill.mix(&Color::WHITE, 0.35 * (1.0 - dim))),
            ));
            if stage == Stage::Now {
                e.insert(Mark(None));
            }
            e.with_children(|p| {
                let arrow = |a: Act| binds.mark(a, true);
                match way {
                    // All four at once: whichever you like.
                    Way::Any => {
                        for (a, x, y) in [
                            (Act::Up, 10.5, -2.0),
                            (Act::Down, 10.5, 14.0),
                            (Act::Left, 1.5, 6.0),
                            (Act::Right, 17.5, 6.0),
                        ] {
                            let mut node = pen.at(x, y, 12.0, 14.0);
                            (node.width, node.height) = (auto(), auto());
                            p.spawn(node).with_child(pen.text(arrow(a), 12.0, white));
                        }
                    }
                    Way::To => drop(p.spawn(pen.text(arrow(to), 21.0, white))),
                    Way::Away => drop(p.spawn(pen.text(arrow(opposite(to)), 21.0, white))),
                    Way::Up => drop(p.spawn(pen.text(arrow(Act::Up), 21.0, white))),
                    Way::Down => drop(p.spawn(pen.text(arrow(Act::Down), 21.0, white))),
                }
                if held {
                    bar(p);
                }
            });
        }
        Symbol::Point(way) => {
            let mut e = p.spawn((
                cap(16.0, 9.0),
                BackgroundColor(SHELL.mix(&DARK, dim)),
                BorderColor::all(white.with_alpha(0.55)),
            ));
            e.with_children(|p| {
                // A little mouse, and where to.
                p.spawn((
                    Node {
                        width: px(15.0 * pen.k),
                        height: px(22.0 * pen.k),
                        margin: UiRect::right(px(7.0 * pen.k)),
                        border: UiRect::all(px(1.5 * pen.k)),
                        border_radius: BorderRadius::all(px(7.5 * pen.k)),
                        justify_content: JustifyContent::Center,
                        ..default()
                    },
                    BorderColor::all(white),
                ))
                .with_child((
                    Node {
                        width: px(2.0 * pen.k),
                        height: px(6.0 * pen.k),
                        margin: UiRect::top(px(3.0 * pen.k)),
                        ..default()
                    },
                    BackgroundColor(white),
                ));
                match way {
                    // The ring on the dial.
                    Way::Any => drop(p.spawn((
                        Node {
                            width: px(17.0 * pen.k),
                            height: px(17.0 * pen.k),
                            border: UiRect::all(px(2.5 * pen.k)),
                            border_radius: BorderRadius::all(px(9.0 * pen.k)),
                            ..default()
                        },
                        BorderColor::all(GOLD.mix(&DARK, dim)),
                    ))),
                    Way::To => drop(p.spawn(pen.text(binds.mark(to, true), 21.0, white))),
                    Way::Away => drop(p.spawn(pen.text(binds.mark(opposite(to), true), 21.0, white))),
                    Way::Up => drop(p.spawn(pen.text(binds.mark(Act::Up, true), 21.0, white))),
                    Way::Down => drop(p.spawn(pen.text(binds.mark(Act::Down, true), 21.0, white))),
                }
            });
        }
        Symbol::And => drop(p.spawn(pen.text("+", 20.0, white))),
        Symbol::Then => drop(p.spawn(pen.text("\u{203a}", 28.0, white))),
        Symbol::When("x3") => drop(p.spawn(pen.text("\u{d7}3", 21.0, GOLD.mix(&DARK, dim)))),
        Symbol::When(w) => {
            let mut node = cap(6.0, 7.0);
            node.height = px(23.0 * pen.k);
            p.spawn((node, BorderColor::all(white.with_alpha(0.55)))).with_child(pen.text(
                if w == "FREE" { "LET GO" } else { w },
                13.0,
                white,
            ));
        }
    }
}

fn tick_box(p: &mut ChildSpawnerCommands, pen: Pen, fill: Color) {
    p.spawn((
        Node {
            width: px(15.0 * pen.k),
            height: px(15.0 * pen.k),
            flex_shrink: 0.0,
            border: UiRect::all(px(1.5 * pen.k)),
            border_radius: BorderRadius::all(px(4.0 * pen.k)),
            ..default()
        },
        BackgroundColor(fill),
        BorderColor::all(if fill == Color::NONE { SOFT } else { fill }),
    ));
}

/// The lesson and its steps.
fn plan(p: &mut ChildSpawnerCommands, pen: Pen, art: &Art, t: &Training, binds: &Binds, at: usize, to: Act) {
    let l = t.lesson();
    let mut node = pen.at(24.0, 24.0, 0.0, 0.0);
    (node.width, node.height) = (auto(), auto());
    node.min_width = px(330.0 * pen.k);
    node.flex_direction = FlexDirection::Column;
    node.row_gap = px(12.0 * pen.k);
    node.padding = UiRect::axes(px(18.0 * pen.k), px(13.0 * pen.k));
    node.border_radius = BorderRadius::all(px(12.0 * pen.k));
    p.spawn((node, BackgroundColor(Color::srgba(0.015, 0.022, 0.05, 0.80))))
        .with_children(|p| {
            let (word, tint) = match () {
                _ if t.demo.is_some() => ("WATCH".into(), GOLD),
                _ if l.steps.is_empty() => ("TRAINING".into(), SOFT),
                _ => (format!("{} / {}", t.at + 1, t.all.len() - 1), SOFT),
            };
            p.spawn(pen.text(word, 16.0, tint));
            p.spawn(loud(art, pen, &l.name.to_uppercase(), 32.0, Color::WHITE));
            for (i, s) in l.steps.iter().enumerate() {
                let stage = match i {
                    _ if i == at => Stage::Now,
                    _ if i < at => Stage::Done,
                    _ => Stage::Later,
                };
                let done = if stage == Stage::Done { GREEN } else { Color::NONE };
                step_row(p, pen, binds, t.by_pad, s, to, stage, Some(done));
            }
            let help = match (t.demo.as_ref().map(|d| d.whole), t.by_pad, l.steps.is_empty()) {
                (Some(_), false, _) => "Enter  skip",
                (Some(_), true, _) => "A  skip",
                (None, false, false) => "F1  watch     F2  again     Esc  lessons",
                (None, false, true) => "F2  again     Esc  lessons",
                (None, true, false) => "Select  watch     Start  lessons",
                (None, true, true) => "Start  lessons",
            };
            p.spawn(pen.text(help, 14.0, SOFT));
        });
}

/// The whole keyboard, small. What is on a key is told by its colour.
fn board_keys(p: &mut ChildSpawnerCommands, pen: Pen, b: &Binds, need: Held, left: f32, top: f32) {
    const KEY: f32 = 27.5;
    p.spawn((
        pen.block(left - 8.0, top - 8.0, 18.3 * KEY + 14.0, 5.0 * KEY + 14.0, 9.0),
        BackgroundColor(SHELL.with_alpha(0.86)),
        BorderColor::all(EDGE),
    ));
    for (r, row) in keyboard().into_iter().enumerate() {
        let mut x = left;
        for (key, wide) in row {
            if let Some(key) = key {
                let act = b.of(Press::Key(key));
                let mut node = pen.block(x, top + r as f32 * KEY, wide * KEY - 3.0, KEY - 3.0, 4.0);
                node.align_items = AlignItems::Center;
                node.justify_content = JustifyContent::Center;
                node.overflow = Overflow::clip();
                let name = match key {
                    _ if act.is_none() => String::new(),
                    k => key_name(k),
                };
                p.spawn((
                    Cap(act, act.is_some_and(|a| need.has(a))),
                    node,
                    BackgroundColor(DARK),
                    BorderColor::all(EDGE),
                ))
                .with_child(pen.text(name, 14.0, Color::WHITE));
            }
            x += wide * KEY;
        }
    }
}

/// The mouse, small, like the keyboard.
fn board_mouse(p: &mut ChildSpawnerCommands, pen: Pen, b: &Binds, need: Held, x: f32, y: f32) {
    use MouseButton as M;
    for (m, at) in [
        (M::Forward, (x - 8.0, y + 40.0, 18.0, 24.0, 5.0)),
        (M::Back, (x - 8.0, y + 67.0, 18.0, 24.0, 5.0)),
        (M::Left, (x, y, 37.0, 50.0, 17.0)),
        (M::Right, (x + 39.0, y, 37.0, 50.0, 17.0)),
        (M::Middle, (x + 31.0, y + 10.0, 14.0, 28.0, 7.0)),
    ] {
        if m == M::Left {
            p.spawn((
                pen.block(x, y, 76.0, 122.0, 34.0),
                BackgroundColor(SHELL.with_alpha(0.95)),
                BorderColor::all(EDGE),
            ));
        }
        let act = b.of(Press::Mouse(m));
        p.spawn((
            Cap(act, act.is_some_and(|a| need.has(a))),
            pen.block(at.0, at.1, at.2, at.3, at.4),
            BackgroundColor(DARK),
            BorderColor::all(EDGE),
        ));
    }
}

/// The controller's buttons, by what they do.
fn buttons(p: &mut ChildSpawnerCommands, pen: Pen, b: &Binds, need: Held, left: f32, top: f32) {
    let mut node = pen.at(left, top, 520.0, 150.0);
    node.flex_wrap = FlexWrap::Wrap;
    node.justify_content = JustifyContent::End;
    node.align_content = AlignContent::Start;
    (node.column_gap, node.row_gap) = (px(8.0 * pen.k), px(8.0 * pen.k));
    p.spawn(node).with_children(|p| {
        for a in Act::ALL {
            let Some(g) = b.pad(a).first() else { continue };
            p.spawn((
                Cap(Some(a), need.has(a)),
                Node {
                    padding: UiRect::axes(px(11.0 * pen.k), px(5.0 * pen.k)),
                    border: UiRect::all(px(1.5 * pen.k)),
                    border_radius: BorderRadius::all(px(8.0 * pen.k)),
                    ..default()
                },
                BackgroundColor(DARK),
                BorderColor::all(EDGE),
            ))
            .with_child(pen.text(format!("{}  {}", Press::Pad(*g).name(), a.short()), 17.0, Color::WHITE));
        }
    });
}

/// Where the stick is, and where it should be.
fn dial(p: &mut ChildSpawnerCommands, pen: Pen, aim: Option<f32>, x: f32, y: f32) {
    let ring = |r: f32, fill: Color, edge: Color| {
        let at = (DIAL - r) / 2.0;
        (pen.block(x + at, y + at, r, r, r), BackgroundColor(fill), BorderColor::all(edge))
    };
    p.spawn(ring(DIAL, SHELL.with_alpha(0.86), EDGE));
    p.spawn(ring(DIAL * 0.66, Color::NONE, EDGE.with_alpha(0.5)));
    p.spawn(ring(DIAL * 0.34, Color::NONE, EDGE.with_alpha(0.5)));
    let spot = |v: Vec2, size: f32| {
        let c = (Vec2::new(v.x, -v.y) + 1.0) * DIAL / 2.0 - size / 2.0;
        pen.block(x + c.x, y + c.y, size, size, size)
    };
    if let Some(deg) = aim {
        p.spawn((
            spot(Vec2::from_angle(deg.to_radians()), 26.0),
            BorderColor::all(GOLD),
            BackgroundColor(GOLD.with_alpha(0.22)),
        ));
    }
    p.spawn((
        Mouse,
        Visibility::Hidden,
        spot(Vec2::ZERO, 14.0),
        BackgroundColor(Act::Special.color()),
        BorderColor::all(Color::WHITE),
    ));
    p.spawn((Dot, spot(Vec2::ZERO, 18.0), BackgroundColor(PALE), BorderColor::all(Color::WHITE)));
    let mut node = pen.at(x - 30.0, y + DIAL + 6.0, DIAL + 60.0, 24.0);
    node.justify_content = JustifyContent::Center;
    p.spawn(node).with_child((Angle, pen.text("", 17.0, PALE)));
}

/// Lights up what is held.
#[allow(clippy::too_many_arguments, clippy::type_complexity)]
fn light(
    t: Res<Training>,
    time: Res<Time<Real>>,
    cams: Query<&Camera>,
    mut caps: Query<(&Cap, &mut BackgroundColor, &mut BorderColor)>,
    mut marks: Query<(&Mark, &mut BackgroundColor, &mut BorderColor), Without<Cap>>,
    mut dot: Query<&mut UiTransform, With<Dot>>,
    mut mouse: Query<(&mut UiTransform, &mut Visibility), (With<Mouse>, Without<Dot>)>,
    mut angle: Query<&mut Text, With<Angle>>,
) {
    let pulse = (time.elapsed_secs() * 5.0).sin() * 0.5 + 0.5;
    for (Cap(act, need), mut fill, mut edge) in &mut caps {
        let held = act.is_some_and(|a| t.acts.has(a));
        let color = act.map_or(DARK, Act::color);
        let (f, e) = match () {
            _ if held => (color.mix(&Color::WHITE, 0.45), Color::WHITE),
            _ if *need => (color, GOLD.mix(&color, 0.65 * pulse)),
            _ if act.is_some() => (color.mix(&DARK, 0.62), EDGE),
            _ => (DARK, EDGE.with_alpha(0.4)),
        };
        fill.set_if_neq(BackgroundColor(f));
        edge.set_if_neq(BorderColor::all(e));
    }
    for (Mark(act), mut fill, mut edge) in &mut marks {
        let held = act.map_or(t.stick.length() > 0.2, |a| t.acts.has(a));
        let color = act.unwrap_or(Act::Up).color();
        fill.set_if_neq(BackgroundColor(if held { color.mix(&Color::WHITE, 0.5) } else { color }));
        edge.set_if_neq(BorderColor::all(if held { Color::WHITE } else { color.mix(&Color::WHITE, 0.35) }));
    }
    let Some(room) = cams.iter().filter(|c| c.is_active).find_map(Camera::logical_viewport_size) else {
        return;
    };
    let k = (room.x / 1600.0).min(room.y / 900.0);
    for mut d in &mut dot {
        let to = Vec2::new(t.stick.x, -t.stick.y) * DIAL / 2.0 * k;
        d.translation = Val2::px(to.x, to.y);
    }
    for (mut at, mut seen) in &mut mouse {
        let to = t.aim.unwrap_or_default() * Vec2::new(1.0, -1.0) * DIAL / 2.0 * k;
        at.translation = Val2::px(to.x, to.y);
        seen.set_if_neq(if t.aim.is_some() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    let far = t.stick.length();
    let say = if far < 0.05 {
        String::new()
    } else {
        let deg = t.stick.to_angle().to_degrees().rem_euclid(360.0);
        format!("{:.1}\u{b0}   {:.0}%", if deg > 359.9 { 0.0 } else { deg }, far.min(1.0) * 100.0)
    };
    for mut a in &mut angle {
        a.set_if_neq(Text(say.clone()));
    }
}
