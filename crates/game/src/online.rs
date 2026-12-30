//! Playing somebody else over the internet: the page where two players swap codes, and the fight between
//! them. All that goes back and forth is in the `net` crate; here it is shown.

use crate::arena::{self, Stages};
use crate::controls::Controls;
use crate::hud::{self, Art, slab, text};
use crate::menu::{Mouse, Target, button, pressed};
use crate::pads;
use crate::pause::{self, Pause};
use crate::select::{KINDS, round, title};
use crate::sound::Play;
use crate::{COUNT, Happened, Match, Net, Screen, Tick, Undone};
use bevy::clipboard::{Clipboard, ClipboardRead};
use bevy::prelude::*;
use bevy::text::LineBreak;
use dreamland_engine::place::{Place, Places};
use dreamland_fight::bot::{Bot, Level, Policy};
use dreamland_fight::{Event, Input, Kind};
use dreamland_net::code::Wrong;
use dreamland_net::link::{Config, Stage};
use dreamland_net::rough::Weather;
use dreamland_net::{End, Link, STUN, Talk};

pub fn plugin(app: &mut App) {
    web::listen();
    app.add_systems(
        Update,
        (
            (work.run_if(in_state(Screen::Menu)), pump, draw.run_if(in_state(Screen::Menu)))
                .chain()
                .distributive_run_if(resource_exists::<Online>),
            (keys, overlay).chain().run_if(
                resource_exists::<Online>
                    .and_then(resource_exists::<Match>)
                    .and_then(in_state(Screen::Fight)),
            ),
            close.run_if(not(resource_exists::<Online>)),
        ),
    )
    .add_systems(
        FixedUpdate,
        fight.in_set(Tick).before(crate::tick).run_if(resource_exists::<Online>),
    )
    .add_systems(OnEnter(Screen::Fight), hang.run_if(resource_exists::<Online>))
    .add_systems(OnExit(Screen::Fight), away.before(crate::leave).run_if(resource_exists::<Online>))
    // There is no frame after the one that says so.
    .add_systems(
        Last,
        quit.after(bevy::window::exit_on_all_closed)
            .run_if(resource_exists::<Online>.and_then(on_message::<AppExit>)),
    );
}

/// Say bye when the window is closed, or the other player waits for nothing. A web page has its own way,
/// see `link/web.rs`.
fn quit(mut o: ResMut<Online>) {
    if let Some(t) = o.talk() {
        t.bye();
        // Letting go of the connection sends what is still held up.
        o.go(Step::Start, 1);
        #[cfg(not(target_arch = "wasm32"))]
        std::thread::sleep(std::time::Duration::from_millis(500));
    }
}

/// Something asked for when the game was started: `--lag 60,20,5`, or `?lag=60,20,5` on the page.
///
/// - `stun URL`: another server to ask for our address, or `none`
/// - `lag MS,JITTER,LOSS`: make the way out this bad
/// - `net`: numbers about the connection on screen
/// - `bot`: a bot plays for you, through everything a player would
pub fn asked(name: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        web::asked(name)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let args: Vec<String> = std::env::args().collect();
        let i = args.iter().position(|a| a.strip_prefix("--") == Some(name))?;
        Some(args.get(i + 1).filter(|a| !a.starts_with("--")).cloned().unwrap_or_default())
    }
}

enum Step {
    Start,
    /// We made the invitation.
    Host(Link),
    /// We answer one, once it is pasted.
    Join(Option<Link>),
    Talk(Box<Talk>),
}

/// The page is open while this is around, and it stays for the fights.
#[derive(Resource)]
pub struct Online {
    kind: Kind,
    row: usize,
    step: Step,
    /// What went wrong, or what to do next.
    note: Option<String>,
    paste: Option<ClipboardRead>,
    copied: bool,
    /// Seconds since this step began.
    since: f32,
    /// Which fight is on screen.
    number: u8,
    bot: Option<Bot>,
    numbers: bool,
    /// Our own pause menu was open just now.
    menu: bool,
}

impl Default for Online {
    fn default() -> Self {
        Self {
            kind: Kind::Third,
            row: 1,
            step: Step::Start,
            note: None,
            paste: None,
            copied: false,
            since: 0.0,
            number: 0,
            bot: asked("bot").map(|_| Bot::new(Level::Hard, crate::store::now().subsec_nanos())),
            numbers: asked("net").is_some(),
            menu: false,
        }
    }
}

/// What a line of the page does.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Row {
    Fighter,
    Stage,
    Invite,
    Answer,
    Copy,
    Paste,
    Ready,
}

#[derive(Component, Clone, Copy)]
enum Click {
    Line(Row),
    Back,
}

fn config() -> Config {
    Config {
        stun: match asked("stun") {
            Some(s) if s == "none" => None,
            Some(s) if !s.is_empty() => Some(s),
            _ => Some(STUN.into()),
        },
        weather: asked("lag").and_then(|s| Weather::read(&s)),
    }
}

impl Online {
    fn link(&self) -> Option<&Link> {
        match &self.step {
            Step::Host(l) | Step::Join(Some(l)) => Some(l),
            _ => None,
        }
    }

    fn talk(&mut self) -> Option<&mut Talk> {
        match &mut self.step {
            Step::Talk(t) => Some(t),
            _ => None,
        }
    }

    fn rows(&self) -> Vec<Row> {
        match &self.step {
            Step::Start => vec![Row::Fighter, Row::Invite, Row::Answer],
            Step::Join(None) => vec![Row::Paste],
            Step::Host(l) if l.stage() == Stage::Swapping => vec![Row::Copy, Row::Paste],
            Step::Join(Some(l)) if l.stage() == Stage::Swapping => vec![Row::Copy],
            Step::Talk(t) if t.met() && t.same() == Some(false) && t.me == 0 => vec![Row::Stage],
            Step::Talk(t) if t.met() && t.ready()[t.me].is_none() => {
                if t.me == 0 {
                    vec![Row::Fighter, Row::Stage, Row::Ready]
                } else {
                    vec![Row::Fighter, Row::Ready]
                }
            }
            _ => vec![],
        }
    }

    fn go(&mut self, step: Step, row: usize) {
        self.step = step;
        self.row = row;
        self.note = None;
        self.copied = false;
        self.paste = None;
        self.since = 0.0;
    }

    /// Back to the beginning, and say why.
    fn fail(&mut self, why: &str) {
        self.go(Step::Start, 1);
        self.note = Some(why.into());
    }

    fn copy(&mut self, clipboard: &mut Clipboard) {
        let Some(code) = self.link().and_then(Link::code).map(|c| c.write()) else {
            return;
        };
        web::offer(&code);
        self.copied = web::safe() && clipboard.set_text(code).map_err(|e| warn!("clipboard: {e}")).is_ok();
    }

    /// Somebody's code, or whatever else was in the clipboard.
    fn pasted(&mut self, text: &str) {
        let wrong = match &self.step {
            Step::Join(None) => match Link::join(text, config()) {
                Ok(l) => return self.go(Step::Join(Some(l)), 0),
                Err(e) => e,
            },
            Step::Host(l) => match l.accept(text) {
                Ok(()) => return self.note = None,
                Err(e) => e,
            },
            _ => return,
        };
        self.note = Some(
            match wrong {
                Wrong::Unknown => "There is no code in what you copied. It begins with DREAM.",
                Wrong::Broken => "Part of that code is missing. Copy all of it.",
                Wrong::Version { newer: true } => "That code is from a newer version of the game. Get the newest one to play together.",
                Wrong::Version { newer: false } => "That code is from an older version of the game. The other player needs the newest one.",
                Wrong::Invitation => "That is a reply. You need an invitation: ask for one, or make one yourself.",
                Wrong::Reply => "That is another invitation. One of you invites, the other answers.",
                Wrong::Stranger => "That is the reply to another invitation. Send them the one below.",
                Wrong::Yours => "That is your own invitation. Send it to the other player, and paste what they send back.",
            }
            .into(),
        );
    }
}

fn why(end: End) -> &'static str {
    match end {
        End::Left => "The other player left.",
        End::Lost => "The connection was lost.",
        End::Version { newer: true } => "The other player has a newer version of the game. Get the newest one to play together.",
        End::Version { newer: false } => "The other player has an older or different version of the game.",
        End::Apart { .. } => "The two games no longer agreed, so the fight was stopped. That is a mistake in the game, not yours.",
    }
}

/// What the page last showed: how far the connection is, whether both have met, who is ready, where it
/// will be, whether that is still being loaded here, and whether both have it.
type Seen = Option<(Option<Stage>, bool, [Option<Kind>; 2], String, bool, Option<bool>)>;

/// Gets the stage of the next fight, so that nobody has to wait for it once the fight begins.
fn load(t: &mut Talk, places: &mut Places, stages: &Stages, assets: &AssetServer) {
    let name = t.stage();
    if !t.wants() {
        // Leaving a fight has closed it, and there may be another one.
        if name != "floating" && t.same() == Some(true) {
            drop(places.open(name));
        }
        return;
    }
    if !stages.0.iter().any(|s| s == name) {
        return t.load(None);
    }
    let there = if name == "floating" {
        Ok(Some(dreamland_fight::Arena::floating()))
    } else {
        arena::fetch(name, assets)
            .and_then(|here| match here {
                true => places.open(name).map(|p| places.loaded().then_some(p)),
                false => Ok(None),
            })
            .and_then(|p| p.map(|p| arena::of(places.level_of(p))).transpose())
    };
    match there {
        Ok(None) => {}
        Ok(arena) => t.load(arena),
        Err(e) => {
            error!("{}: {e}", t.stage());
            t.load(None);
        }
    }
}

/// Moves a connection along, whatever is on screen.
#[allow(clippy::too_many_arguments)]
fn pump(
    mut online: ResMut<Online>,
    time: Res<Time<Real>>,
    mut clipboard: ResMut<Clipboard>,
    screen: Res<State<Screen>>,
    mut next: ResMut<NextState<Screen>>,
    (mut places, stages, assets): (ResMut<Places>, Res<Stages>, Res<AssetServer>),
    mut commands: Commands,
    mut was: Local<Seen>,
) {
    // The page is only drawn again when there is something new on it.
    let o = online.bypass_change_detection();
    let mut touch = false;
    let before = o.since;
    o.since += time.delta_secs();
    // One line of the page depends on the time.
    touch |= (before < SLOW) != (o.since < SLOW);

    if let Some(text) = web::pasted() {
        o.pasted(&text);
        touch = true;
    }
    if let Some(got) = o.paste.as_mut().and_then(ClipboardRead::poll_result) {
        o.paste = None;
        match got {
            Ok(text) => o.pasted(&text),
            Err(e) => {
                warn!("clipboard: {e}");
                o.note = Some("The clipboard could not be read. Try Ctrl+V.".into());
            }
        }
        touch = true;
    }

    let stage = o.link().map(Link::stage);
    if was.as_ref().and_then(|w| w.0.clone()) != stage {
        match &stage {
            Some(Stage::Swapping) => {
                // It is copied already, so what comes next is the paste.
                o.copy(&mut clipboard);
                o.row = 1;
            }
            Some(Stage::NoWay) => {
                o.fail("No way through: one of the two networks does not let players connect directly. Another network may work, like a phone's.");
            }
            Some(Stage::Broken(e)) => {
                warn!("WebRTC: {e}");
                o.fail("The connection could not be set up here.");
            }
            _ => {}
        }
    }
    if stage == Some(Stage::Open)
        && let Step::Host(l) | Step::Join(Some(l)) = std::mem::replace(&mut o.step, Step::Start)
    {
        let me = usize::from(l.joins());
        // On the last row, which is Ready.
        o.go(Step::Talk(Box::new(Talk::new(Box::new(l), me, COUNT))), usize::MAX);
        o.number = 0;
    }

    let (mut met, mut ready) = (false, [None; 2]);
    let mut place = (String::new(), false, None);
    let (kind, robot) = (o.kind, o.bot.is_some());
    let mut begun = None;
    let mut end = None;
    if let Step::Talk(t) = &mut o.step {
        t.poll();
        if t.end().is_none() {
            load(t, &mut places, &stages, &assets);
        }
        if robot && t.met() && t.round().is_none_or(|r| r.state.over > 200) {
            t.get_ready(kind);
        }
        (met, ready, end) = (t.met(), t.ready(), t.end());
        place = (t.stage().into(), t.wants(), t.same());
        if t.number() != o.number {
            o.number = t.number();
            begun = t.round().map(|r| (r.replay(), t.me));
        }
    }
    if let Some((replay, me)) = begun {
        if let Err(e) = arena::enter(&mut places, &place.0) {
            error!("{e}");
        }
        let mut m = Match::at(replay.arena, replay.kinds, [None, None]);
        m.intro = COUNT;
        m.net = Some(Net { me, ..default() });
        commands.insert_resource(m);
        if *screen.get() != Screen::Fight {
            next.set(Screen::Fight);
        }
    }
    // In a fight, `keys` leaves once the player has seen why.
    if let (Some(e), Screen::Menu) = (end, screen.get()) {
        o.fail(why(e));
        touch = true;
    }
    let now = Some((o.link().map(Link::stage), met, ready, place.0, place.1, place.2));
    if *was != now {
        (touch, *was) = (true, now);
    }
    // Between two steps there are no lines at all.
    if let Some(last) = o.rows().len().checked_sub(1) {
        o.row = o.row.min(last);
    }
    if touch {
        online.set_changed();
    }
}

/// After this many seconds something is probably wrong.
const SLOW: f32 = 90.0;

#[allow(clippy::too_many_arguments)]
fn work(
    keys: Res<ButtonInput<KeyCode>>,
    binds: Res<crate::binds::Binds>,
    pads: Query<&Gamepad>,
    mut o: ResMut<Online>,
    mut clipboard: ResMut<Clipboard>,
    mut sounds: MessageWriter<Play>,
    (mut places, stages): (ResMut<Places>, Res<Stages>),
    mut commands: Commands,
    mut stick: Local<bool>,
    mouse: Mouse<Click>,
) {
    // The press that opened the page is still down.
    if o.is_added() {
        return;
    }
    let (mut x, mut y, mut go, back, start) = pressed(&keys, &pads, &binds);
    let s = pads.iter().map(|p| p.left_stick()).find(|s| s.length() > 0.6);
    if let (Some(s), false) = (s, *stick) {
        if s.x.abs() > s.y.abs() {
            x = s.x.signum() as i32;
        } else {
            y = -s.y.signum() as i32;
        }
    }
    *stick = s.is_some();
    let either = [KeyCode::ControlLeft, KeyCode::ControlRight, KeyCode::SuperLeft, KeyCode::SuperRight];
    // A quick tap can be over within a frame.
    let ctrl = keys.any_pressed(either) || keys.any_just_pressed(either) || keys.any_just_released(either);
    let rows = o.rows();
    // On the web page the browser says so itself, see `web`.
    let by_key = |k: KeyCode| ctrl && keys.just_pressed(k) && cfg!(not(target_arch = "wasm32"));
    let at = |r| rows.iter().position(|a| *a == r);
    if let Some(Click::Line(r)) = mouse.hover()
        && let Some(i) = at(r)
        && i != o.row
        && !go
        && x == 0
        && y == 0
    {
        o.row = i;
    }
    let mut row = rows.get(o.row).copied();
    if by_key(KeyCode::KeyV) {
        (row, go) = (Some(Row::Paste).filter(|r| rows.contains(r)), true);
    } else if by_key(KeyCode::KeyC) {
        (row, go) = (Some(Row::Copy).filter(|r| rows.contains(r)), true);
    } else if ctrl {
        return;
    }
    if let Some(Click::Line(r)) = mouse.click()
        && let Some(i) = at(r)
    {
        o.row = i;
        (row, go) = (Some(r), true);
    }
    if back || start || matches!(mouse.click(), Some(Click::Back)) {
        sounds.write(Play::new("menu_back"));
        if let Some(t) = o.talk() {
            t.bye();
        }
        if matches!(o.step, Step::Start) {
            places.keep(&[]);
            commands.remove_resource::<Online>();
        } else {
            o.go(Step::Start, 1);
        }
        return;
    }
    if y != 0 && rows.len() > 1 {
        o.row = (o.row as i32 + y).rem_euclid(rows.len() as i32) as usize;
        sounds.write(Play::new("menu_move"));
        return;
    }
    let step = if x != 0 { x } else { i32::from(go) };
    if row == Some(Row::Fighter) && step != 0 {
        o.kind = round(&KINDS, o.kind, step);
        sounds.write(Play::new("menu_move"));
        return;
    }
    if row == Some(Row::Stage) && step != 0 {
        if let Some(t) = o.talk() {
            let names: Vec<&str> = stages.0.iter().map(String::as_str).collect();
            let now = t.stage().to_string();
            t.choose(round(&names, &now, step));
        }
        sounds.write(Play::new("menu_move"));
        return;
    }
    let Some(row) = row.filter(|_| go) else { return };
    sounds.write(Play::new("menu_ok"));
    match row {
        Row::Fighter | Row::Stage => {}
        Row::Invite => o.go(Step::Host(Link::host(config())), 1),
        Row::Answer => o.go(Step::Join(None), 0),
        Row::Copy => o.copy(&mut clipboard),
        Row::Paste if web::safe() => o.paste = Some(clipboard.fetch_text()),
        Row::Paste => o.note = Some("Press Ctrl+V to paste it.".into()),
        Row::Ready => {
            let kind = o.kind;
            if let Some(t) = o.talk() {
                t.get_ready(kind);
            }
        }
    }
}

#[derive(Component)]
struct Page;

fn close(q: Query<Entity, With<Page>>, mut commands: Commands) {
    q.iter().for_each(|e| commands.entity(e).despawn());
}

const SOFT: Color = Color::srgba(0.75, 0.82, 0.92, 0.85);
const BLUE: Color = Color::srgb(0.6, 0.82, 1.0);
const WARM: Color = Color::srgb(1.0, 0.72, 0.5);
const WIDTH: f32 = 112.0;

fn draw(o: Res<Online>, art: Res<Art>, old: Query<Entity, With<Page>>, mut commands: Commands) {
    if !o.is_changed() && !old.is_empty() {
        return;
    }
    old.iter().for_each(|e| commands.entity(e).despawn());
    let stage = o.link().map(Link::stage);
    let code = o.link().and_then(Link::code).filter(|_| stage == Some(Stage::Swapping));
    let copied = if o.copied {
        "It is in your clipboard."
    } else {
        "Copy it with Ctrl+C."
    };
    let mut says: Vec<String> = vec![];
    match (&o.step, &stage) {
        (Step::Start, _) => {
            says.push("Play somebody else, straight from one computer to the other. One of you invites, the other answers.".into());
            says.push(
                "Each sends the other a code, in any chat. A code has your internet address in it, so only give it to somebody you know."
                    .into(),
            );
        }
        (_, Some(Stage::Making)) => says.push(match config().stun {
            Some(s) => format!("Asking {s} what your address looks like from outside \u{2026}"),
            None => "Finding out how you can be reached \u{2026}".into(),
        }),
        (_, Some(Stage::Trying)) => says.push("Connecting \u{2026}".into()),
        (Step::Host(_), _) => {
            says.push(format!(
                "1.  Send this invitation to the other player, and keep this page open. {copied}"
            ));
            says.push("2.  They send back a reply. Copy it, and paste it here.".into());
        }
        (Step::Join(None), _) => says.push("Copy the invitation you were sent, and paste it here.".into()),
        (Step::Join(_), _) => {
            says.push(format!("Send this reply back. {copied}"));
            says.push(match o.since > SLOW {
                false => "It begins as soon as they have pasted it. Keep this page open.".into(),
                true => "Still waiting. If they have pasted it and nothing happens, one of the two networks does not let players connect directly.".into(),
            });
        }
        (Step::Talk(t), _) if t.met() => {
            says.push(match t.ready()[1 - t.me] {
                Some(k) => format!("Connected. The other player is ready: {}.", hud::name(k)),
                None => "Connected. The other player is choosing.".into(),
            });
            match (t.same(), t.me) {
                (Some(false), 0) => says.push(format!(
                    "They do not have the stage {}, or another version of it. Choose another.",
                    title(t.stage())
                )),
                (Some(false), _) => {
                    says.push("They chose a stage that you do not have, or in another version. They have to choose another.".into())
                }
                (_, 0) => {}
                _ => says.push(format!("The stage is {}.", title(t.stage()))),
            }
            if t.wants() {
                says.push("Loading the stage \u{2026}".into());
            } else if t.ready()[t.me].is_some() {
                says.push("Waiting for them \u{2026}".into());
            }
        }
        (Step::Talk(_), _) => says.push("Connected. Comparing versions \u{2026}".into()),
    }
    // A browser that answers stops looking as soon as it gets through, so there it means nothing.
    if matches!(o.step, Step::Host(_)) && code.as_ref().is_some_and(|c| !c.reaches()) {
        says.push("No address was found that can be reached from outside, so this only works inside your own network.".into());
    }
    let block = |top: f32| Node {
        width: vh(WIDTH),
        margin: UiRect::top(vh(top)),
        ..default()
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
                row_gap: vh(1.2),
                ..default()
            },
        ))
        .with_children(|p| {
            p.spawn((art.loud("Online", 7.0, Color::WHITE), block(0.0)));
            for s in &says {
                p.spawn((text(s, 2.5, BLUE), block(0.0)));
            }
            if let Some(c) = &code {
                p.spawn((
                    Node {
                        padding: UiRect::all(vh(1.6)),
                        border_radius: BorderRadius::all(vh(1)),
                        ..block(0.6)
                    },
                    BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.4)),
                ))
                .with_child((text(c.write(), 2.1, SOFT), TextLayout::linebreak(LineBreak::AnyCharacter)));
            }
            if let Some(n) = &o.note {
                p.spawn((text(n, 2.5, WARM), block(0.6)));
            }
            for (i, row) in o.rows().into_iter().enumerate() {
                line(p, &art, &o, i, row);
            }
            let away = if matches!(o.step, Step::Start) { "Back" } else { "Stop" };
            p.spawn(Node {
                align_items: AlignItems::Center,
                column_gap: vh(3),
                ..block(1.0)
            })
            .with_children(|p| {
                p.spawn((Click::Back, button(format!("{away}   Esc / Start"))));
                if !o.rows().is_empty() {
                    p.spawn(text("Enter / A: choose", 2.0, SOFT));
                }
            });
        });
}

fn line(p: &mut ChildSpawnerCommands, art: &Art, o: &Online, i: usize, row: Row) {
    let on = i == o.row;
    let (name, value) = match row {
        Row::Fighter => ("Your fighter", hud::name(o.kind).to_string()),
        Row::Stage => (
            "Stage",
            if let Step::Talk(t) = &o.step {
                title(t.stage())
            } else {
                String::new()
            },
        ),
        Row::Invite => ("Invite", "Make a code for somebody".into()),
        Row::Answer => ("Answer", "Somebody sent you a code".into()),
        Row::Copy => ("Copy", if o.copied { "Done".into() } else { String::new() }),
        Row::Paste => ("Paste", String::new()),
        Row::Ready => ("Ready", String::new()),
    };
    let value = if on && matches!(row, Row::Fighter | Row::Stage) {
        format!("\u{2039}  {value}  \u{203a}")
    } else {
        value
    };
    p.spawn((
        Click::Line(row),
        Target,
        Node {
            width: vh(WIDTH),
            height: vh(8.4),
            align_items: AlignItems::Center,
            padding: UiRect::horizontal(vh(2.4)),
            border: UiRect::all(vh(0.3)),
            border_radius: BorderRadius::all(vh(1)),
            ..default()
        },
        BackgroundColor(Color::srgba(0.09, 0.13, 0.22, 0.6)),
        if on {
            slab(hud::side(0), 0.95)
        } else {
            BackgroundGradient::default()
        },
        BorderColor::all(if on { Color::srgb(0.45, 0.78, 1.0) } else { Color::NONE }),
    ))
    .with_children(|p| {
        p.spawn((
            art.loud(name, 4.2, if on { Color::WHITE } else { SOFT }),
            Node {
                width: vh(40),
                ..default()
            },
            Pickable::IGNORE,
        ));
        p.spawn((text(value, 2.6, if on { BLUE } else { SOFT }), Pickable::IGNORE));
    });
}

/// One tick of a fight with somebody else, in place of [`crate::tick`].
fn fight(
    mut o: ResMut<Online>,
    mut m: ResMut<Match>,
    mut pad: ResMut<Controls>,
    mut happened: MessageWriter<Happened>,
    mut undone: MessageWriter<Undone>,
    mut clock: ResMut<Time<Virtual>>,
    places: Res<Places>,
) {
    let o = o.bypass_change_detection();
    let (m, mut mine) = (&mut *m, pad.take());
    let Step::Talk(t) = &mut o.step else { return };
    if m.net.is_none() || t.number() != o.number {
        return;
    }
    if let (Some(bot), Some(r)) = (&mut o.bot, t.round()) {
        mine = if r.frame < COUNT {
            Input::default()
        } else {
            bot.act(&r.state.world, t.me)
        };
    }
    // Not before there is something to see. The other side waits as long.
    if t.round().is_some_and(|r| r.frame == 0) && places.here() != Place::HOME && !places.drawn() {
        return;
    }
    let done = t.tick(mine);
    let Some(r) = t.round() else { return };
    let was = m.fight.winner.is_some();
    m.fight = r.state.world.clone();
    m.intro = COUNT.saturating_sub(r.frame);
    // Not before it is certain: it is hard to take back.
    m.over = if r.won().is_some() { r.state.over } else { 0 };
    m.fight.winner = r.won();
    m.paused = t.paused() && t.end().is_none();
    if let Some(n) = &mut m.net {
        (n.back, n.wait) = (done.back, !done.moved);
    }
    for (events, on) in [(&done.news.undo, false), (&done.news.show, true)] {
        for e in events {
            if let Event::Hit { who, electric, .. } = e {
                m.shocked[*who] = *electric && on;
            }
        }
    }
    undone.write_batch(done.news.undo.into_iter().map(Undone));
    happened.write_batch(done.news.show.into_iter().map(Happened));
    let slow = m.fight.winner.is_some() && m.over < 16 && t.end().is_none();
    let speed = if slow { 0.22 } else { 1.0 };
    if clock.relative_speed() != speed {
        clock.set_relative_speed(speed);
    }
    if m.fight.winner.is_some() && !was {
        m.replay = r.replay();
        crate::save(m);
    }
}

/// Leaving in the middle of a fight, from the pause menu: that ends it for both.
fn away(mut o: ResMut<Online>, mut m: ResMut<Match>, mut commands: Commands) {
    o.menu = false;
    let Some(t) = o.talk() else { return };
    let Some(r) = t.round().filter(|r| r.won().is_none()) else { return };
    // As far as it went.
    m.replay = r.replay();
    if t.end().is_none() {
        t.bye();
        commands.remove_resource::<Online>();
    }
}

/// Stop, go on, again, and back to the page.
fn keys(
    keys: Res<ButtonInput<KeyCode>>,
    binds: Res<crate::binds::Binds>,
    pads: Query<&Gamepad>,
    mouse: Mouse<hud::After>,
    mut options: Query<(&hud::After, &mut Node)>,
    mut o: ResMut<Online>,
    mut m: ResMut<Match>,
    mut next: ResMut<NextState<Screen>>,
    page: Option<Res<Pause>>,
    mut commands: Commands,
) {
    let (_, _, go, back, start) = pressed(&keys, &pads, &binds);
    let go = go || mouse.click() == Some(hud::After::Again);
    let back = back || mouse.click() == Some(hud::After::Back);
    let o = o.bypass_change_detection();
    let (kind, open, was) = (o.kind, page.is_some(), o.menu);
    o.menu = open;
    let Some(t) = o.talk() else { return next.set(Screen::Menu) };
    if open != was {
        t.pause(open);
    }
    let ended = t.end().is_some();
    let mut foot = String::new();
    if open && (ended || !t.paused()) {
        // They go on, or are gone. The page of controls may be open over the menu.
        pads::close(&mut commands);
        pause::close(&mut commands);
        o.menu = false;
    } else if ended {
        if go || back || start {
            next.set(Screen::Menu);
        }
    } else if m.over > 110 {
        let [mine, theirs] = [t.ready()[t.me], t.ready()[1 - t.me]];
        for (action, mut node) in &mut options {
            let display = if mine.is_none() { Display::Flex } else { Display::None };
            if *action == hud::After::Again && node.display != display {
                node.display = display;
            }
        }
        foot = match (mine, theirs) {
            (Some(_), _) => "Waiting for the other player".into(),
            (None, Some(_)) => "They are ready.".into(),
            _ => String::new(),
        };
        if back || start {
            next.set(Screen::Menu);
        } else if go {
            t.get_ready(kind);
        }
    }
    if let Some(n) = &mut m.net {
        (n.foot, n.ended) = (foot, ended);
    }
}

#[derive(Component)]
enum Over {
    Notice,
    Small,
    Numbers,
}

/// What a fight online has on screen besides the fight.
fn hang(mut commands: Commands, art: Res<Art>) {
    let at = |top: f32| Node {
        position_type: PositionType::Absolute,
        width: percent(100),
        top: vh(top),
        justify_content: JustifyContent::Center,
        ..default()
    };
    commands
        .spawn((DespawnOnExit(Screen::Fight), GlobalZIndex(4), at(14.0)))
        .with_child((Over::Notice, TextLayout::justify(Justify::Center), art.loud("", 6.0, Color::WHITE)));
    commands
        .spawn((DespawnOnExit(Screen::Fight), GlobalZIndex(4), at(21.5)))
        .with_child((Over::Small, pause::Open, hud::After::Back, Target, text("", 2.4, BLUE)));
    commands.spawn((
        Over::Numbers,
        DespawnOnExit(Screen::Fight),
        TextLayout::justify(Justify::Right),
        text("", 1.8, SOFT),
        Node {
            position_type: PositionType::Absolute,
            right: vh(2),
            top: vh(2),
            ..default()
        },
    ));
}

fn overlay(mut o: ResMut<Online>, m: Res<Match>, mut q: Query<(&Over, &mut Text)>, mut shown: Local<(f32, u32)>, time: Res<Time<Real>>) {
    let o = o.bypass_change_detection();
    let (numbers, menu, lag) = (o.numbers, o.menu, asked("lag"));
    let Some(t) = o.talk() else { return };
    let (notice, small) = match t.end() {
        Some(e) => (
            match e {
                End::Left => "THE OTHER PLAYER LEFT",
                End::Lost => "CONNECTION LOST",
                _ => "THE FIGHT WAS STOPPED",
            },
            "Back   Enter / A",
        ),
        None if menu => ("", ""),
        None if m.paused => ("PAUSED", "Open menu   Esc / Start"),
        None if t.asleep() => ("WAITING", "The other player's game is in the background"),
        None if t.waiting() && m.over == 0 => ("WAITING", "Nothing comes from the other player"),
        None => ("", ""),
    };
    let s = t.round().map(|r| (r.stats, r.frame)).unwrap_or_default();
    // Smoothly, or nobody could read it.
    if shown.1 == 0 || time.elapsed_secs() > shown.0 + 0.5 {
        *shown = (time.elapsed_secs(), s.0.ping);
    }
    let mut tell = if shown.1 > 0 { format!("{} ms", shown.1) } else { String::new() };
    if numbers {
        let (s, frame) = s;
        let mut lines = vec![format!("ping {} ms", shown.1)];
        if let Some(w) = lag.and_then(|l| Weather::read(&l)) {
            lines.push(format!(
                "added on the way out: {} ms, up to {} more, {}% lost",
                w.delay, w.jitter, w.loss
            ));
        }
        lines.push(format!("frame {frame}"));
        lines.push(format!("rolled back {} times, {} frames", s.times, s.again));
        lines.push(format!("at most {} at once", s.deepest));
        lines.push(format!("waited {} ticks", s.waited));
        tell = lines.join("\n");
    }
    for (part, mut text) in &mut q {
        text.set_if_neq(Text(match part {
            Over::Notice => notice.into(),
            Over::Small => small.into(),
            Over::Numbers => tell.clone(),
        }));
    }
}

/// What a page lets us do with the clipboard. A browser hands over a paste only if the page listens for
/// it, and takes a copy the same way. Its other way in (`Clipboard`) asks the player for permission, and
/// is missing where the page did not come over https.
#[cfg(target_arch = "wasm32")]
mod web {
    use std::sync::Mutex;
    use wasm_bindgen::prelude::*;
    use web_sys::ClipboardEvent;

    static CAME: Mutex<Option<String>> = Mutex::new(None);
    static OURS: Mutex<Option<String>> = Mutex::new(None);

    pub fn listen() {
        let Some(w) = web_sys::window() else { return };
        let paste = Closure::<dyn FnMut(ClipboardEvent)>::new(|e: ClipboardEvent| {
            let text = e.clipboard_data().and_then(|d| d.get_data("text").ok());
            if let (Some(t), Ok(mut came)) = (text, CAME.lock()) {
                *came = Some(t);
                e.prevent_default();
            }
        });
        let copy = Closure::<dyn FnMut(ClipboardEvent)>::new(|e: ClipboardEvent| {
            if let (Some(d), Ok(ours)) = (e.clipboard_data(), OURS.lock())
                && let Some(t) = &*ours
                && d.set_data("text/plain", t).is_ok()
            {
                e.prevent_default();
            }
        });
        let _ = w.add_event_listener_with_callback("paste", paste.as_ref().unchecked_ref());
        let _ = w.add_event_listener_with_callback("copy", copy.as_ref().unchecked_ref());
        // For as long as the page is there.
        paste.forget();
        copy.forget();
    }

    pub fn pasted() -> Option<String> {
        CAME.lock().ok()?.take()
    }

    pub fn offer(code: &str) {
        if let Ok(mut o) = OURS.lock() {
            *o = Some(code.into());
        }
    }

    pub fn safe() -> bool {
        web_sys::window().is_some_and(|w| w.is_secure_context())
    }

    pub fn asked(name: &str) -> Option<String> {
        let all = web_sys::window()?.location().search().ok()?;
        web_sys::UrlSearchParams::new_with_str(&all).ok()?.get(name)
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod web {
    pub fn listen() {}

    pub fn pasted() -> Option<String> {
        None
    }

    pub fn offer(_: &str) {}

    pub fn safe() -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pause::tests::{app, press, to};
    use dreamland_net::rough::pipe;
    use std::time::Duration;

    /// Two games side by side, in the middle of a fight.
    fn fighting() -> [App; 2] {
        let near = Weather { delay: 5.0, ..default() };
        let mut talks = pipe(near, 1)
            .into_iter()
            .enumerate()
            .map(|(me, p)| Talk::new(Box::new(p), me, COUNT));
        let mut apps = [0, 1].map(|me| {
            let mut app = app();
            app.init_resource::<Places>()
                .add_message::<Happened>()
                .add_message::<Undone>()
                .add_systems(
                    Update,
                    (keys, fight)
                        .chain()
                        .run_if(resource_exists::<Online>.and_then(resource_exists::<Match>)),
                )
                .add_systems(
                    OnExit(Screen::Fight),
                    (away.run_if(resource_exists::<Online>), crate::leave).chain(),
                );
            let mut m = Match::new([Kind::Third, Kind::Robot], [None, None]);
            m.net = Some(Net { me, ..default() });
            m.record = false;
            app.insert_resource(m).insert_resource(Online {
                step: Step::Talk(Box::new(talks.next().unwrap())),
                number: 1,
                ..default()
            });
            app
        });
        for ready in [false, true] {
            both(&mut apps);
            if ready {
                let kinds = [Kind::Third, Kind::Robot];
                for (app, k) in apps.iter_mut().zip(kinds) {
                    app.world_mut().resource_mut::<Online>().talk().unwrap().get_ready(k);
                }
            }
        }
        both(&mut apps);
        assert!(apps.iter().all(|a| frame(a) > 0));
        apps
    }

    fn both(apps: &mut [App; 2]) {
        for _ in 0..40 {
            for app in apps.iter_mut() {
                if let Some(mut o) = app.world_mut().get_resource_mut::<Online>() {
                    o.talk().unwrap().poll();
                }
                app.update();
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn frame(app: &App) -> u32 {
        match &app.world().resource::<Online>().step {
            Step::Talk(t) => t.round().map_or(0, |r| r.frame),
            _ => 0,
        }
    }

    fn state(apps: &[App; 2]) -> [(bool, bool); 2] {
        apps.each_ref()
            .map(|a| (a.world().resource::<Match>().paused, a.world().contains_resource::<Pause>()))
    }

    #[test]
    fn a_pause_is_for_both() {
        let mut apps = fighting();
        press(&mut apps[0], KeyCode::Escape);
        both(&mut apps);
        assert_eq!(state(&apps), [(true, true), (true, false)], "only one of them has the menu");
        let was = apps.each_ref().map(frame);
        both(&mut apps);
        assert_eq!(apps.each_ref().map(frame), was, "it goes on while paused");
        // The other one opens it as well, and the controls over it. Then the first goes on.
        press(&mut apps[1], KeyCode::Escape);
        to(&mut apps[1], "Controls");
        press(&mut apps[1], KeyCode::Enter);
        both(&mut apps);
        assert!(apps[1].world().contains_resource::<pads::Pads>());
        assert_eq!(state(&apps), [(true, true); 2]);
        press(&mut apps[0], KeyCode::Enter);
        both(&mut apps);
        assert_eq!(state(&apps), [(false, false); 2]);
        assert!(!apps[1].world().contains_resource::<pads::Pads>());
        assert!(frame(&apps[1]) > was[1]);
        // The one who did not stop it may go on too.
        press(&mut apps[0], KeyCode::Escape);
        both(&mut apps);
        press(&mut apps[1], KeyCode::Escape);
        press(&mut apps[1], KeyCode::Escape);
        both(&mut apps);
        assert_eq!(state(&apps), [(false, false); 2]);
    }

    #[test]
    fn whoever_leaves_ends_it_for_both() {
        let mut apps = fighting();
        press(&mut apps[0], KeyCode::Escape);
        both(&mut apps);
        press(&mut apps[1], KeyCode::Escape);
        to(&mut apps[0], "Main menu");
        press(&mut apps[0], KeyCode::Enter);
        both(&mut apps);
        assert!(!apps[0].world().contains_resource::<Online>());
        assert_eq!(*apps[0].world().resource::<State<Screen>>().get(), Screen::Menu);
        assert_eq!(state_of(&mut apps[1]), (Some(End::Left), false));
        // Nothing opens any more: it only leads back to the page.
        press(&mut apps[1], KeyCode::Escape);
        both(&mut apps);
        assert_eq!(*apps[1].world().resource::<State<Screen>>().get(), Screen::Menu);
        assert!(!apps[1].world().contains_resource::<Pause>());
    }

    fn state_of(app: &mut App) -> (Option<End>, bool) {
        let open = app.world().contains_resource::<Pause>();
        (app.world_mut().resource_mut::<Online>().talk().unwrap().end(), open)
    }
}
