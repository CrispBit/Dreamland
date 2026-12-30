//! What is on screen during a fight: damage, stocks and energy, the count at the start, the result
//! at the end, and a marker for anyone out of view.

use crate::{COUNT, Happened, Match, Screen, Undone};
use bevy::prelude::*;
use bevy::text::FontWeight;
use dreamland_fight::fighter::STOCKS;
use dreamland_fight::{Action, Event, Kind};

pub fn plugin(app: &mut App) {
    // Bevy's built-in font has no curly quotes.
    let font = Font::from_bytes(include_bytes!("../../../assets/fonts/SourceSans3-Semibold.ttf").to_vec());
    let _ = app.world_mut().resource_mut::<Assets<Font>>().insert(AssetId::default(), font);
    // The menu is built before anything in Startup runs.
    app.init_resource::<Art>()
        .init_resource::<Pop>()
        .add_systems(OnEnter(Screen::Fight), |mut c: Commands, art: Res<Art>| {
            spawn(&mut c, &art, Screen::Fight);
            banner(&mut c, &art);
        })
        .add_systems(FixedUpdate, struck.in_set(crate::Tick).after(crate::tick))
        .add_systems(
            Update,
            (plates, numbers, combos, markers, announce, result).run_if(resource_exists::<Match>),
        );
}

/// Pictures and lettering.
#[derive(Resource)]
pub struct Art {
    pub heavy: Handle<Font>,
    faces: [Handle<Image>; Kind::ALL.len()],
}

impl Art {
    pub fn face(&self, k: Kind) -> Handle<Image> {
        self.faces[k as usize].clone()
    }

    /// Big slanted lettering, for numbers and shouting.
    pub fn loud(&self, s: &str, size: f32, color: Color) -> impl Bundle + use<> {
        (
            Text::new(s),
            TextFont {
                font: self.heavy.clone().into(),
                font_size: FontSize::Vh(size),
                weight: FontWeight::BLACK,
                ..default()
            },
            TextColor(color),
            TextShadow {
                offset: Vec2::splat(3.0),
                color: Color::srgba(0.0, 0.0, 0.02, 0.85),
            },
        )
    }
}

impl FromWorld for Art {
    fn from_world(world: &mut World) -> Self {
        let assets = world.resource::<AssetServer>();
        Self {
            heavy: assets.load("fonts/SourceSans3-BlackIt.ttf"),
            faces: ["third", "robot", "flyer", "ball"].map(|n| assets.load(format!("portraits/{n}.png"))),
        }
    }
}

/// How recently and how hard each fighter was hit, for the numbers to jump.
#[derive(Resource, Default)]
struct Pop {
    /// How freshly each has been hit.
    hit: [f32; 2],
    /// The string each is in, or was in last: hits, damage, and ticks since the last one.
    string: [(u8, f32, u32); 2],
}

/// Ticks a finished string stays up.
const SHOWN: u32 = 55;

#[derive(Component)]
pub struct Hud;
#[derive(Component)]
struct Percent(usize);
/// Hits in a row taken by a fighter, over its plate.
#[derive(Component)]
struct Combo(usize);
#[derive(Component)]
struct Name(usize);
#[derive(Component)]
struct Face(usize);
#[derive(Component)]
struct Stock(usize, u8);
#[derive(Component)]
struct EnergyRow(usize);
#[derive(Component)]
struct Energy(usize);
/// The dangerous ends of the energy bar.
#[derive(Component)]
struct Ends(usize);
#[derive(Component)]
struct Marker(usize);
#[derive(Component)]
struct Banner;
#[derive(Component)]
struct Card;
#[derive(Component)]
struct CardText(u8);

/// The main character has no name yet, and does not for a good part of the game.
pub fn name(kind: Kind) -> &'static str {
    match kind {
        Kind::Third => "???",
        Kind::Robot => "Robot",
        Kind::Flyer => "Flying robot",
        Kind::Ball => "Orb",
    }
}

/// Each side's colour, the same as its shield.
pub fn side(who: usize) -> Color {
    if who == 0 {
        Color::srgb(0.16, 0.5, 1.0)
    } else {
        Color::srgb(1.0, 0.36, 0.16)
    }
}

pub fn text(s: impl Into<String>, size: f32, color: Color) -> impl Bundle {
    (
        Text::new(s),
        TextFont {
            font_size: FontSize::Vh(size * 1.2),
            ..default()
        },
        TextColor(color),
        TextShadow::default(),
    )
}

/// A slab that fades out to one side.
pub fn slab(color: Color, dark: f32) -> BackgroundGradient {
    let c = color.to_linear();
    let shade = |k: f32, a: f32| Color::from(LinearRgba::new(c.red * k, c.green * k, c.blue * k, a));
    LinearGradient::to_right(vec![
        ColorStop::percent(shade(0.30, dark), 0.0),
        ColorStop::percent(shade(0.10, dark), 55.0),
        ColorStop::percent(shade(0.02, 0.0), 100.0),
    ])
    .into()
}

fn round(size: f32) -> Node {
    Node {
        width: vh(size),
        height: vh(size),
        border_radius: BorderRadius::MAX,
        ..default()
    }
}

/// Two plates low in the middle, as close to the fight as they can be without covering it.
pub fn spawn(commands: &mut Commands, art: &Art, screen: Screen) {
    commands
        .spawn((
            Hud,
            DespawnOnExit(screen),
            Node {
                width: percent(100),
                position_type: PositionType::Absolute,
                bottom: vh(2.6),
                justify_content: JustifyContent::Center,
                column_gap: vw(20),
                ..default()
            },
        ))
        .with_children(|row| {
            for who in 0..2 {
                plate(row, art, who, screen == Screen::Fight);
            }
        });
    for who in 0..2 {
        commands
            .spawn((
                Hud,
                Marker(who),
                DespawnOnExit(screen),
                Node {
                    position_type: PositionType::Absolute,
                    border: UiRect::all(vh(0.5)),
                    overflow: Overflow::clip(),
                    ..round(10.0)
                },
                BorderColor::all(side(who)),
                BackgroundColor(Color::srgb(0.05, 0.07, 0.11)),
                Visibility::Hidden,
            ))
            .with_child((
                Face(who),
                ImageNode::default(),
                Node {
                    width: percent(100),
                    height: percent(100),
                    border_radius: BorderRadius::MAX,
                    ..default()
                },
            ));
    }
}

fn plate(row: &mut ChildSpawnerCommands, art: &Art, who: usize, stocks: bool) {
    row.spawn((
        Node {
            width: vh(40),
            height: vh(14.5),
            align_items: AlignItems::Center,
            border_radius: BorderRadius::left(vh(7.2)),
            ..default()
        },
        slab(side(who), 0.88),
    ))
    .with_children(|p| {
        p.spawn((
            Combo(who),
            art.loud("", 5.2, Color::WHITE),
            Node {
                position_type: PositionType::Absolute,
                left: vh(15.5),
                top: vh(-7.4),
                ..default()
            },
        ));
        p.spawn((
            Node {
                border: UiRect::all(vh(0.55)),
                overflow: Overflow::clip(),
                flex_shrink: 0.0,
                ..round(14.5)
            },
            BorderColor::all(side(who)),
            BackgroundColor(Color::srgb(0.045, 0.06, 0.10)),
        ))
        .with_child((
            Face(who),
            ImageNode::default(),
            Node {
                width: percent(100),
                height: percent(100),
                border_radius: BorderRadius::MAX,
                ..default()
            },
        ));
        p.spawn(Node {
            flex_direction: FlexDirection::Column,
            margin: UiRect::left(vh(1.6)),
            width: vh(23),
            ..default()
        })
        .with_children(|p| {
            p.spawn(Node {
                height: vh(2.6),
                column_gap: vh(1.2),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_children(|p| {
                p.spawn((Name(who), text("", 1.75, Color::srgb(0.86, 0.9, 0.97))));
                // A lesson is one life each, so there is nothing to count.
                for i in 0..if stocks { STOCKS } else { 0 } {
                    p.spawn((Stock(who, i), round(1.7), BackgroundColor(side(who))));
                }
            });
            p.spawn(Node {
                height: vh(8.2),
                align_items: AlignItems::Center,
                ..default()
            })
            .with_child((Percent(who), art.loud("0%", 9.2, Color::WHITE)));
            p.spawn((
                EnergyRow(who),
                Node {
                    width: percent(100),
                    height: vh(1.5),
                    border: UiRect::all(vh(0.18)),
                    border_radius: BorderRadius::all(vh(0.75)),
                    overflow: Overflow::clip(),
                    ..default()
                },
                BorderColor::all(Color::srgba(0.75, 0.85, 1.0, 0.5)),
                BackgroundColor(Color::srgba(0.02, 0.03, 0.06, 0.9)),
            ))
            .with_children(|bar| {
                // Both ends are dangerous.
                for left in [0.0, 85.0] {
                    bar.spawn((
                        Ends(who),
                        Node {
                            position_type: PositionType::Absolute,
                            left: percent(left),
                            width: percent(15),
                            height: percent(100),
                            ..default()
                        },
                        BackgroundColor(Color::srgba(0.85, 0.08, 0.1, 0.6)),
                    ));
                }
                bar.spawn((
                    Energy(who),
                    Node {
                        height: percent(100),
                        ..default()
                    },
                    BackgroundColor(Color::srgb(0.2, 0.6, 1.0)),
                ));
            });
        });
    });
}

#[derive(Component, Clone, Copy, PartialEq, Eq)]
pub(crate) enum After {
    Again,
    Back,
}

#[derive(Component)]
struct Options;

fn banner(commands: &mut Commands, art: &Art) {
    commands
        .spawn((
            DespawnOnExit(Screen::Fight),
            Node {
                width: percent(100),
                height: percent(84),
                position_type: PositionType::Absolute,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            },
        ))
        .with_child((
            Banner,
            TextLayout::justify(Justify::Center),
            art.loud("", 26.0, Color::WHITE),
            UiTransform::default(),
        ));
    // The result, shown once the last hit has been seen.
    commands
        .spawn((
            Card,
            DespawnOnExit(Screen::Fight),
            GlobalZIndex(3),
            Visibility::Hidden,
            Node {
                position_type: PositionType::Absolute,
                left: vw(0),
                top: vh(20),
                width: vw(62),
                height: vh(46),
                flex_direction: FlexDirection::Column,
                justify_content: JustifyContent::Center,
                padding: UiRect::left(vw(8)),
                row_gap: vh(1),
                ..default()
            },
            slab(Color::srgb(0.2, 0.4, 0.8), 0.94),
        ))
        .with_children(|p| {
            p.spawn((CardText(0), art.loud("", 13.0, Color::WHITE)));
            p.spawn((CardText(1), text("", 2.9, Color::srgb(0.86, 0.91, 1.0))));
            p.spawn((CardText(2), text("", 2.3, Color::srgb(0.55, 0.78, 1.0))));
            p.spawn((
                Options,
                Node {
                    display: Display::None,
                    column_gap: vh(1.5),
                    ..default()
                },
            ))
            .with_children(|p| {
                p.spawn((After::Again, crate::menu::button("Again   Enter / A")));
                p.spawn((After::Back, crate::menu::button("Choose again   Esc / Select")));
            });
        });
}

fn struck(m: Res<Match>, mut pop: ResMut<Pop>, mut happened: MessageReader<Happened>, mut undone: MessageReader<Undone>) {
    for p in &mut pop.hit {
        *p *= 0.86;
    }
    for s in &mut pop.string {
        s.2 = s.2.saturating_add(1);
    }
    for Undone(e) in undone.read() {
        if let Event::Hit { who, .. } = e {
            (pop.hit[*who], pop.string[*who]) = (0.0, (0, 0.0, SHOWN));
        }
    }
    for Happened(e) in happened.read() {
        if let Event::Hit { who, damage, strung, .. } = e {
            pop.hit[*who] = pop.hit[*who].max((0.35 + damage / 20.0).min(1.0));
            pop.string[*who] = (*strung, m.fight.fighters[*who].strung_damage, 0);
        }
    }
}

/// White, then through yellow and red to a dark, dangerous red.
fn heat(v: f32) -> Color {
    const STEPS: [(f32, [f32; 3]); 6] = [
        (0.0, [1.0, 1.0, 1.0]),
        (25.0, [1.0, 0.94, 0.68]),
        (55.0, [1.0, 0.74, 0.28]),
        (90.0, [1.0, 0.36, 0.14]),
        (130.0, [0.86, 0.08, 0.10]),
        (190.0, [0.52, 0.02, 0.10]),
    ];
    let i = STEPS.iter().rposition(|s| v >= s.0).unwrap_or(0);
    let (a, b) = (STEPS[i], STEPS[(i + 1).min(5)]);
    let k = if b.0 > a.0 { ((v - a.0) / (b.0 - a.0)).min(1.0) } else { 0.0 };
    let c = |n: usize| a.1[n] + (b.1[n] - a.1[n]) * k;
    Color::srgb(c(0), c(1), c(2))
}

fn numbers(m: Res<Match>, pop: Res<Pop>, time: Res<Time<Real>>, mut q: Query<(&Percent, &mut Text, &mut TextColor, &mut UiTransform)>) {
    let t = time.elapsed_secs() * 60.0;
    for (p, mut text, mut color, mut place) in &mut q {
        let f = &m.fight.fighters[p.0];
        text.set_if_neq(Text(format!("{:.0}%", f.percent.floor())));
        let k = pop.hit[p.0];
        let c = heat(f.percent).mix(&Color::srgb(1.0, 0.25, 0.2), (k - 0.5).max(0.0));
        color.set_if_neq(TextColor(c));
        let shake = if k > 0.05 { k * 1.3 } else { 0.0 };
        *place = UiTransform {
            // It grows from its middle. Keep it off the name and the stocks above.
            translation: Val2::new(vh((t * 1.3).sin() * shake), vh((t * 1.9).cos() * shake + k * 0.8)),
            scale: Vec2::splat(1.0 + k * 0.24),
            rotation: Rot2::radians((t * 1.1).sin() * 0.07 * shake),
        };
    }
}

/// "4 hits 31%" over the plate of whoever is taking them.
fn combos(pop: Res<Pop>, mut q: Query<(&Combo, &mut Text, &mut TextColor, &mut UiTransform)>) {
    for (c, mut text, mut color, mut place) in &mut q {
        let (hits, damage, age) = pop.string[c.0];
        let up = hits > 1 && age < SHOWN;
        text.set_if_neq(Text(if up { format!("{hits} hits  {damage:.0}%") } else { String::new() }));
        // Lands big on each hit, then fades.
        let slam = (-(age as f32) * 0.35).exp();
        let left = ((SHOWN as f32 - age as f32) / 12.0).clamp(0.0, 1.0);
        // From yellow to red hot.
        let tint = Color::srgb(1.0, 0.86, 0.30).mix(&Color::srgb(1.0, 0.36, 0.14), (f32::from(hits) * 0.12 - 0.24).clamp(0.0, 1.0));
        color.set_if_neq(TextColor(tint.with_alpha(left)));
        place.scale = Vec2::splat(1.0 + slam * 0.35 + (f32::from(hits) * 0.03).min(0.24));
    }
}

#[allow(clippy::type_complexity)]
#[allow(clippy::too_many_arguments)]
fn plates(
    m: Res<Match>,
    art: Res<Art>,
    mut names: Query<(&Name, &mut Text)>,
    mut faces: Query<(&Face, &mut ImageNode)>,
    mut stocks: Query<(&Stock, &mut BackgroundColor), Without<Energy>>,
    mut rows: Query<(&EnergyRow, &mut Visibility)>,
    mut ends: Query<(&Ends, &mut Visibility), Without<EnergyRow>>,
    mut bars: Query<(&Energy, &mut Node, &mut BackgroundColor)>,
) {
    let f = &m.fight.fighters;
    for (n, mut t) in &mut names {
        let who = name(f[n.0].kind);
        t.set_if_neq(Text(match (m.seats, &m.net) {
            (Some(_), _) => format!("P{}  {who}", n.0 + 1),
            (_, Some(net)) if net.me == n.0 => format!("You: {who}"),
            _ => who.into(),
        }));
    }
    for (n, mut i) in &mut faces {
        let want = art.face(f[n.0].kind);
        if i.image != want {
            i.image = want;
        }
    }
    for (s, mut c) in &mut stocks {
        let on = f[s.0].stocks > s.1;
        c.set_if_neq(BackgroundColor(if on { side(s.0) } else { Color::srgba(1.0, 1.0, 1.0, 0.10) }));
    }
    for (r, mut v) in &mut rows {
        v.set_if_neq(if f[r.0].kind != Kind::Robot {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for (e, mut v) in &mut ends {
        v.set_if_neq(if f[e.0].uses_energy() {
            Visibility::Inherited
        } else {
            Visibility::Hidden
        });
    }
    for (e, mut n, mut c) in &mut bars {
        let f = &f[e.0];
        if !f.uses_energy() {
            // The flyer's: how long its leaves will hold, or how rested they are.
            n.width = percent(f.lift);
            let low = !f.spent && f.lift < 25.0 && m.fight.time % 16 < 8;
            c.set_if_neq(BackgroundColor(match f.spent {
                true => Color::srgb(0.55, 0.55, 0.5),
                _ if low => Color::srgb(1.0, 0.95, 0.9),
                _ => Color::srgb(0.45, 0.85, 0.3),
            }));
            continue;
        }
        let v = f.energy;
        n.width = percent(v);
        let danger = !(15.0..=85.0).contains(&v) && m.fight.time % 16 < 8;
        // Out where the remote does not reach.
        let lost = f.kind == Kind::Ball && dreamland_fight::ball::signal(f) <= 0.0;
        c.set_if_neq(BackgroundColor(if lost {
            Color::srgb(0.5, 0.5, 0.55)
        } else if danger {
            Color::srgb(1.0, 0.95, 0.9)
        } else {
            Color::srgb(0.2, 0.6, 1.0)
        }));
    }
}

/// A face at the edge of the screen for a fighter who is outside it.
fn markers(m: Res<Match>, cam: Single<(&Camera, &GlobalTransform), With<Camera3d>>, mut q: Query<(&Marker, &mut Node, &mut Visibility)>) {
    let (cam, eye) = *cam;
    let Some(size) = cam.logical_viewport_size() else { return };
    for (k, mut node, mut v) in &mut q {
        let f = &m.fight.fighters[k.0];
        let gone = matches!(f.action, Action::Out | Action::Respawn);
        let at = cam.world_to_viewport(eye, f.centre()).ok();
        let out = at.filter(|p| !gone && (p.x < 0.0 || p.y < 0.0 || p.x > size.x || p.y > size.y));
        v.set_if_neq(if out.is_some() { Visibility::Visible } else { Visibility::Hidden });
        if let Some(p) = out {
            let half = size.y * 0.05;
            let edge = half * 1.3;
            node.left = px(p.x.clamp(edge, size.x - edge) - half);
            node.top = px(p.y.clamp(edge, size.y - edge * 4.2) - half);
        }
    }
}

/// The count, GO and GAME.
fn announce(m: Res<Match>, mut q: Single<(&mut Text, &mut TextColor, &mut UiTransform), With<Banner>>, between: Res<crate::pace::Between>) {
    let (text, color, place) = &mut *q;
    let k = between.0;
    let beat = (COUNT - m.intro) as f32 + k;
    // Lands big, settles, then goes.
    let slam = |t: f32, long: f32| {
        let settle = 1.0 + 1.1 * (-t * 0.28).exp();
        let leave = ((t - long + 8.0) / 8.0).clamp(0.0, 1.0);
        (settle + leave * 0.5, 1.0 - leave)
    };
    let (s, (scale, alpha), tint) = if m.fight.winner.is_some() && m.over < 90 {
        // The clock is slow here at first.
        let t = if m.over < 16 { m.over as f32 * 4.0 } else { m.over as f32 + 48.0 };
        ("GAME!".to_string(), slam(t, 138.0), Color::srgb(1.0, 0.86, 0.5))
    } else if m.intro > 0 {
        let n = (beat / 35.0) as u32;
        let t = beat - n.min(3) as f32 * 35.0;
        if n < 3 {
            ((3 - n).to_string(), slam(t, 35.0), Color::WHITE)
        } else {
            ("GO!".into(), slam(t, 45.0), Color::srgb(0.5, 0.82, 1.0))
        }
    } else {
        (String::new(), (1.0, 0.0), Color::WHITE)
    };
    text.set_if_neq(Text(s));
    color.set_if_neq(TextColor(tint.with_alpha(alpha)));
    place.scale = Vec2::splat(scale);
}

fn result(
    m: Res<Match>,
    mut card: Single<(&mut Visibility, &mut Node), With<Card>>,
    mut options: Single<&mut Node, (With<Options>, Without<Card>)>,
    mut lines: Query<(&CardText, &mut Text)>,
    time: Res<Time<Real>>,
    mut slide: Local<f32>,
) {
    let display = if m.over > 110 && m.net.as_ref().is_none_or(|n| !n.ended) {
        Display::Flex
    } else {
        Display::None
    };
    if options.display != display {
        options.display = display;
    }
    let Some(w) = m.fight.winner.filter(|_| m.over > 96) else {
        *slide = 0.0;
        card.0.set_if_neq(Visibility::Hidden);
        return;
    };
    *slide += (1.0 - *slide) * (time.delta_secs() * 11.0).min(1.0);
    card.0.set_if_neq(Visibility::Visible);
    card.1.left = vw(-62.0 * (1.0 - *slide));
    let f = &m.fight.fighters;
    let head = match m.human().filter(|_| m.seats.is_none()) {
        Some(h) if h == w => "YOU WIN".to_string(),
        Some(_) => "YOU LOSE".to_string(),
        None if m.seats.is_some() => format!("PLAYER {} WINS", w + 1),
        None => format!("{} WINS", name(f[w].kind).to_uppercase()),
    };
    let me = m.human().filter(|_| m.seats.is_none()).unwrap_or(w);
    let secs = m.replay.frames.len().saturating_sub(COUNT as usize) / 60;
    let body = format!(
        "Damage dealt   {:.0}%\nDamage taken   {:.0}%\nTime   {}:{:02}",
        f[me].damage_dealt,
        f[1 - me].damage_dealt,
        secs / 60,
        secs % 60
    );
    for (c, mut t) in &mut lines {
        match c.0 {
            0 => t.set_if_neq(Text(head.clone())),
            1 => t.set_if_neq(Text(body.clone())),
            _ => m.net.as_ref().is_some_and(|n| t.set_if_neq(Text(n.foot.clone()))),
        };
    }
}
