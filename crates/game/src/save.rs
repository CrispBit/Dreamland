//! The story's save slots, and the page that shows them. Each slot is one time through the story. It is
//! saved by itself wherever a new part begins, and carries on from there.

use crate::hud::{Art, slab, text};
use crate::menu::{Mouse, Target, button};
use crate::sound::Play;
use crate::{Screen, store};
use bevy::prelude::*;
use dreamland_engine::level::load;
use serde::{Deserialize, Serialize};

pub const SLOTS: usize = 5;
/// How much of the full story can be played so far, in percent. Raise it as the story grows.
pub const READY: u32 = 1;

/// Where a save carries on, in the order of the story.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize)]
pub enum Reached {
    Lab,
    Outside,
    Lessons,
    Robot,
    Flyer,
    /// All there is so far. What is added later begins here.
    Done,
}

impl Reached {
    pub fn name(self) -> &'static str {
        match self {
            Self::Lab => "The lab",
            Self::Outside => "Outside",
            Self::Lessons => "The yard",
            Self::Robot => "The robot",
            Self::Flyer => "The flying robot",
            Self::Done => "To be continued",
        }
    }

    fn picture(self) -> &'static str {
        match self {
            Self::Lab => "saves/lab.jpg",
            Self::Outside => "saves/outside.jpg",
            Self::Lessons => "saves/yard.jpg",
            Self::Robot => "saves/robot.jpg",
            Self::Flyer => "saves/flyer.jpg",
            Self::Done => "saves/done.jpg",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize)]
pub struct Save {
    pub at: Reached,
    /// Seconds played, and when it was saved, in seconds since 1970.
    pub played: u64,
    pub when: u64,
}

/// What is in the slots, and which is being played. None is not kept: pictures and tests.
#[derive(Resource, Default)]
pub struct Saves {
    pub slot: Option<usize>,
    pub all: [Option<Save>; SLOTS],
}

fn file(slot: usize) -> String {
    format!("story-{}.ron", slot + 1)
}

impl Saves {
    fn read() -> Self {
        Self {
            slot: None,
            all: std::array::from_fn(|i| {
                let text = store::read(&file(i)).filter(|t| !t.trim().is_empty())?;
                ron::from_str(&text)
                    .map_err(|e| warn!("save slot {} cannot be read: {e}", i + 1))
                    .ok()
            }),
        }
    }

    pub fn current(&self) -> Option<Save> {
        self.all[self.slot?]
    }

    /// Whether getting there is news. Playing an old part again never takes anything back.
    fn further(&self, at: Reached) -> bool {
        self.slot.is_some() && self.current().is_none_or(|s| at > s.at || at == Reached::Done)
    }

    /// Put it in the slot that is played. Says whether it is kept.
    pub fn keep(&mut self, at: Reached, played: u64) -> bool {
        let Some(slot) = self.slot.filter(|_| self.further(at)) else {
            return false;
        };
        let save = Save {
            at,
            played,
            when: store::now().as_secs(),
        };
        let done = ron::to_string(&save)
            .map_err(|e| e.to_string())
            .and_then(|t| store::write(&file(slot), &t));
        match done {
            Ok(()) => self.all[slot] = Some(save),
            Err(ref e) => warn!("could not save the story: {e}"),
        }
        done.is_ok()
    }

    fn delete(&mut self, slot: usize) {
        match store::write(&file(slot), "") {
            Ok(()) => self.all[slot] = None,
            Err(e) => warn!("could not delete a save: {e}"),
        }
    }
}

/// The page is open while this is around.
#[derive(Resource, Default)]
pub struct Slots {
    row: usize,
    /// Asked to delete the one in this row.
    sure: bool,
}

#[derive(Component)]
struct Page;

#[derive(Component, Clone, Copy, PartialEq, Eq)]
enum Click {
    Slot(usize),
    Delete(usize),
    Confirm,
    Back,
}

pub fn plugin(app: &mut App) {
    app.init_resource::<Saves>()
        .add_systems(OnEnter(Screen::Menu), |mut s: ResMut<Saves>| *s = Saves::read())
        .add_systems(OnExit(Screen::Menu), |mut c: Commands| c.remove_resource::<Slots>())
        .add_systems(
            Update,
            (
                (work, draw)
                    .chain()
                    .distributive_run_if(resource_exists::<Slots>.and_then(in_state(Screen::Menu))),
                warm.run_if(resource_exists_and_changed::<Slots>),
                close.run_if(not(resource_exists::<Slots>)),
            ),
        );
    #[cfg(target_arch = "wasm32")]
    app.add_systems(Update, tell);
}

/// The web page shows where to get the game itself while the slots are up (`#get` in `web/index.html`).
/// It has to be the page's own link: browsers stop a game from opening one.
#[cfg(target_arch = "wasm32")]
fn tell(open: Option<Res<Slots>>, mut was: Local<bool>) {
    let open = open.is_some();
    if std::mem::replace(&mut *was, open) != open
        && let Some(html) = web_sys::window().and_then(|w| w.document()?.document_element())
    {
        let _ = html.set_attribute("data-at", if open { "story" } else { "" });
    }
}

fn close(q: Query<Entity, With<Page>>, mut commands: Commands) {
    q.iter().for_each(|e| commands.entity(e).despawn());
}

/// A page has a lot to fetch, so it begins with whatever the line leads to, before anybody presses anything.
fn warm(page: Res<Slots>, saves: Res<Saves>, assets: Res<AssetServer>, mut had: Local<[bool; 2]>) {
    let later = saves.all[page.row].is_some_and(|s| s.at > Reached::Lab);
    if std::mem::replace(&mut had[usize::from(later)], true) {
        return;
    }
    // A mistake is told once it is needed.
    let _ = load::fetch(if later { "outside" } else { "lab" }, &assets);
    if later {
        for m in ["second", "robot", "flyer"] {
            load::warm(&format!("models/{m}.glb"), &assets);
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn work(
    keys: Res<ButtonInput<KeyCode>>,
    binds: Res<crate::binds::Binds>,
    pads: Query<&Gamepad>,
    mut page: ResMut<Slots>,
    mut saves: ResMut<Saves>,
    mut commands: Commands,
    mut next: ResMut<NextState<Screen>>,
    mut sounds: MessageWriter<Play>,
    mut stick: Local<bool>,
    mouse: Mouse<Click>,
) {
    // The press that opened the page is still down.
    if page.is_added() {
        return;
    }
    let (_, mut y, mut go, back, start) = crate::menu::pressed(&keys, &pads, &binds);
    let push = pads.iter().map(|p| p.left_stick().y).find(|y| y.abs() > 0.6);
    if let (Some(s), false) = (push, *stick) {
        y = -s.signum() as i32;
    }
    *stick = push.is_some();
    let mut delete =
        keys.any_just_pressed([KeyCode::Delete, KeyCode::Backspace]) || pads.iter().any(|p| p.just_pressed(GamepadButton::North));
    let click = mouse.click();
    match click {
        Some(Click::Slot(i)) if !page.sure => {
            page.row = i;
            go = true;
        }
        Some(Click::Delete(i)) if !page.sure => {
            page.row = i;
            (go, delete) = (false, true);
        }
        Some(Click::Confirm) if page.sure => go = true,
        _ => {}
    }
    if y != 0 {
        page.row = (page.row as i32 + y).rem_euclid(SLOTS as i32) as usize;
        page.sure = false;
        sounds.write(Play::new("menu_move"));
    } else if back || start || click == Some(Click::Back) {
        sounds.write(Play::new("menu_move"));
        if page.sure {
            page.sure = false;
        } else {
            commands.remove_resource::<Slots>();
        }
    } else if go {
        sounds.write(Play::new("menu_ok"));
        if page.sure {
            saves.delete(page.row);
            page.sure = false;
        } else {
            saves.slot = Some(page.row);
            next.set(Screen::Story);
        }
    } else if delete && saves.all[page.row].is_some() {
        page.sure = true;
        sounds.write(Play::new("menu_move"));
    } else if !page.sure
        && let Some(Click::Slot(i) | Click::Delete(i)) = mouse.hover()
        && i != page.row
    {
        page.row = i;
    }
}

/// How long ago, which needs no calendar and no time zone.
fn ago(secs: u64) -> String {
    let of = |n: u64, what: &str| format!("{n} {what}{} ago", if n == 1 { "" } else { "s" });
    match secs {
        0..60 => "Just now".into(),
        60..3600 => of(secs / 60, "minute"),
        3600..86400 => of(secs / 3600, "hour"),
        _ => of(secs / 86400, "day"),
    }
}

fn played(secs: u64) -> String {
    format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}

fn draw(
    page: Res<Slots>,
    saves: Res<Saves>,
    art: Res<Art>,
    assets: Res<AssetServer>,
    old: Query<Entity, With<Page>>,
    mut commands: Commands,
) {
    if !page.is_changed() && !saves.is_changed() {
        return;
    }
    old.iter().for_each(|e| commands.entity(e).despawn());
    let soft = Color::srgba(0.75, 0.82, 0.92, 0.85);
    let blue = Color::srgb(0.6, 0.82, 1.0);
    let now = store::now().as_secs();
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
            p.spawn(Node {
                width: vh(112),
                justify_content: JustifyContent::SpaceBetween,
                align_items: AlignItems::End,
                margin: UiRect::bottom(vh(1)),
                ..default()
            })
            .with_children(|p| {
                p.spawn(art.loud("Story", 7.0, Color::WHITE));
                p.spawn(text(format!("{READY}% of the full story is ready"), 2.6, blue));
            });
            for (i, save) in saves.all.iter().enumerate() {
                let on = i == page.row;
                let fill = match on {
                    true => slab(crate::hud::side(0), 0.95),
                    false => BackgroundGradient::default(),
                };
                p.spawn((
                    Target,
                    Click::Slot(i),
                    Node {
                        width: vh(112),
                        height: vh(13.6),
                        align_items: AlignItems::Center,
                        column_gap: vh(3),
                        padding: UiRect::all(vh(0.9)),
                        border: UiRect::all(vh(0.3)),
                        border_radius: BorderRadius::all(vh(1)),
                        ..default()
                    },
                    BackgroundColor(Color::srgba(0.09, 0.13, 0.22, 0.6)),
                    fill,
                    BorderColor::all(if on { Color::srgb(0.45, 0.78, 1.0) } else { Color::NONE }),
                ))
                .with_children(|p| {
                    let frame = Node {
                        width: vh(20.4),
                        height: vh(11.5),
                        flex_shrink: 0.0,
                        border_radius: BorderRadius::all(vh(0.6)),
                        ..default()
                    };
                    match save {
                        Some(s) => drop(p.spawn((frame, ImageNode::new(assets.load(s.at.picture()))))),
                        None => drop(p.spawn((frame, BackgroundColor(Color::srgba(0.0, 0.0, 0.0, 0.35))))),
                    }
                    p.spawn(Node {
                        flex_direction: FlexDirection::Column,
                        flex_grow: 1.0,
                        row_gap: vh(0.6),
                        ..default()
                    })
                    .with_children(|p| {
                        let name = save.map_or("New game", |s| s.at.name());
                        p.spawn(art.loud(name, 4.2, if save.is_some() || on { Color::WHITE } else { soft }));
                        if on && page.sure {
                            p.spawn(text("Delete this save for good?", 2.2, Color::srgb(1.0, 0.72, 0.5)));
                        } else if let Some(s) = save {
                            p.spawn(text(ago(now.saturating_sub(s.when)), 2.2, soft));
                        }
                    });
                    if let Some(s) = save {
                        p.spawn((
                            text(played(s.played), 2.6, soft),
                            Node {
                                margin: UiRect::right(vh(2)),
                                ..default()
                            },
                        ));
                        if !page.sure {
                            p.spawn((Click::Delete(i), button("Delete")));
                        }
                    }
                });
            }
            p.spawn(Node {
                width: vh(112),
                align_items: AlignItems::Center,
                column_gap: vh(4),
                ..default()
            })
            .with_children(|p| {
                if page.sure {
                    p.spawn((Click::Back, button("Keep   Esc / Start")));
                    p.spawn((Click::Confirm, button("Delete for good   Enter / A")));
                } else {
                    p.spawn((Click::Back, button("Back   Esc / Start")));
                    p.spawn(text("Enter / A: play        Delete / Y: delete", 2.0, soft));
                }
            });
        });
}

/// Something in the slots, for a picture.
pub fn pose(row: usize, sure: bool) -> (Slots, Saves) {
    let now = store::now().as_secs();
    let s = |at, played, ago| {
        Some(Save {
            at,
            played,
            when: now.saturating_sub(ago),
        })
    };
    let all = [
        s(Reached::Done, 1512, 40),
        s(Reached::Flyer, 1127, 7300),
        s(Reached::Lessons, 640, 190_000),
        s(Reached::Outside, 95, 700_000),
        None,
    ];
    (Slots { row, sure }, Saves { slot: None, all })
}

/// As if a save there had been picked. Nothing is written: see `story::keep`.
pub fn carry_on(at: Reached) -> Saves {
    let mut s = Saves {
        slot: Some(0),
        ..default()
    };
    s.all[0] = Some(Save { at, played: 0, when: 0 });
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_save_only_ever_moves_on() {
        let save = |at| Some(Save { at, played: 5, when: 9 });
        let mut s = Saves::default();
        assert!(!s.further(Reached::Done), "without a slot nothing is kept");
        s.slot = Some(2);
        assert!(s.further(Reached::Lab));
        s.all[2] = save(Reached::Robot);
        assert!(s.further(Reached::Flyer) && !s.further(Reached::Robot) && !s.further(Reached::Outside));
        s.all[2] = save(Reached::Done);
        assert!(s.further(Reached::Done) && !s.further(Reached::Flyer));
    }

    #[test]
    fn a_save_is_read_as_it_was_written() {
        let s = Save {
            at: Reached::Flyer,
            played: 3725,
            when: 1_790_000_000,
        };
        assert_eq!(ron::from_str::<Save>(&ron::to_string(&s).unwrap()).unwrap(), s);
        assert_eq!(
            (played(3725), ago(86400), ago(150)),
            ("1:02:05".into(), "1 day ago".into(), "2 minutes ago".into())
        );
    }

    /// Writes real files: `XDG_CONFIG_HOME=/some/empty/folder cargo test -p dreamland on_disk -- --ignored`.
    #[test]
    #[ignore]
    fn saves_last_on_disk() {
        let mut s = Saves::read();
        assert_eq!(s.all, [None; SLOTS], "not an empty folder");
        s.slot = Some(3);
        assert!(s.keep(Reached::Flyer, 77));
        assert!(!s.keep(Reached::Outside, 99));
        let mut again = Saves::read();
        assert_eq!(again.all[3].map(|s| (s.at, s.played)), Some((Reached::Flyer, 77)));
        assert_eq!(again.all.iter().flatten().count(), 1);
        again.delete(3);
        assert_eq!(Saves::read().all, [None; SLOTS]);
    }
}
