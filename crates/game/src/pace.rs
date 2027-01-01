//! As little as possible between a press and the picture that shows it.
//!
//! The fight moves 60 times a second and the screen may not, so what is drawn lies between the last
//! two ticks, up to one tick late. On a screen that shows 60 pictures a second none of that is
//! needed: every picture gets one tick, and shows it as it is.

use bevy::prelude::*;
#[cfg(not(target_arch = "wasm32"))]
use bevy::render::view::window::{ExtractedWindow, SurfaceData};
#[cfg(not(target_arch = "wasm32"))]
use bevy::render::{Extract, ExtractSchedule};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;

/// How far to go from the tick before the last to the last one, in what is drawn.
#[derive(Resource)]
pub struct Between(pub f32);

/// Pictures a second that count as 60.
const SIXTY: std::ops::Range<f32> = 57.0..63.0;
/// Pictures in a row before it is believed.
const SURE: u32 = 30;

/// How many pictures a second, where that can be chosen: a page always goes with the screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub enum Frames {
    #[default]
    VSync,
    /// One picture for each tick, just as it is, whatever the screen could show.
    Locked,
    /// A little less than the screen can show, so that one that waits for each picture never has to hold
    /// one back.
    Below,
    /// Times what the screen shows.
    Double,
    Four,
    Eight,
    Unlimited,
}

impl Frames {
    pub const ALL: [Self; 7] = [
        Self::VSync,
        Self::Locked,
        Self::Below,
        Self::Double,
        Self::Four,
        Self::Eight,
        Self::Unlimited,
    ];

    /// The next one, or the one before, that there is on a screen with so many thousandths of a Hz.
    pub fn turned(self, step: i32, screen: u32) -> Self {
        let all = Self::ALL.iter().filter(|f| **f != Self::Below || below(screen).is_some());
        let all: Vec<_> = all.copied().collect();
        let i = all.iter().position(|f| *f == self).unwrap_or(0) as i32;
        all[(i + step).rem_euclid(all.len() as i32) as usize]
    }

    pub fn name(self, screen: u32) -> Cow<'static, str> {
        let name = match self {
            Self::Below => match below(screen) {
                Some(fps) => return format!("{fps} fps").into(),
                None => "VSync",
            },
            Self::VSync => "VSync",
            Self::Locked => "60 fps locked",
            Self::Double => "2x refresh rate",
            Self::Four => "4x refresh rate",
            Self::Eight => "8x refresh rate",
            Self::Unlimited => "Unlimited",
        };
        name.into()
    }

    /// The shortest a picture may take on a screen that shows so many a second.
    #[cfg(not(target_arch = "wasm32"))]
    fn least(self, screen: u32) -> Option<std::time::Duration> {
        let hz = f64::from(screen) / 1000.0;
        let times = match self {
            // The screen's own time is more even than any clock.
            Self::Locked if !SIXTY.contains(&(hz as f32)) => return Some(std::time::Duration::from_secs_f64(1.0 / 60.0)),
            Self::Below => return below(screen).map(|fps| std::time::Duration::from_secs_f64(1.0 / f64::from(fps))),
            Self::VSync | Self::Locked | Self::Unlimited => return None,
            Self::Double => 2.0,
            Self::Four => 4.0,
            Self::Eight => 8.0,
        };
        Some(std::time::Duration::from_secs_f64(1.0 / (hz * times)))
    }
}

/// Pictures a second for [`Frames::Below`], as NVIDIA's Reflex has it: further below the faster the screen.
/// At 60 there is none, as the fight needs them all.
fn below(screen: u32) -> Option<u32> {
    let hz = screen as f32 / 1000.0;
    (hz >= SIXTY.end).then(|| (hz - hz * hz / 3600.0) as u32)
}

#[cfg(not(target_arch = "wasm32"))]
const FILE: &str = "frames.ron";

#[cfg(not(target_arch = "wasm32"))]
fn load(mut setup: ResMut<crate::Setup>) {
    if let Some(f) = crate::store::read(FILE).and_then(|t| ron::from_str(&t).ok()) {
        setup.frames = f;
    }
}

/// Waits between pictures, while keys and buttons are still collected, so the wait delays nothing.
#[cfg(not(target_arch = "wasm32"))]
fn limit(
    mut setup: ResMut<crate::Setup>,
    screens: Query<&bevy::window::Monitor>,
    mut window: Single<&mut Window, With<bevy::window::PrimaryWindow>>,
    mut winit: ResMut<bevy::winit::WinitSettings>,
    mut had: Local<Option<(Frames, u32)>>,
) {
    use bevy::window::PresentMode;
    use bevy::winit::UpdateMode;
    // Which screen it is on is not known everywhere, so the fastest.
    let hz = screens.iter().filter_map(|m| m.refresh_rate_millihertz).max().unwrap_or(60_000);
    let now = (setup.frames, hz);
    if *had == Some(now) {
        return;
    }
    if had.is_some_and(|h| h.0 != now.0)
        && let Ok(t) = ron::to_string(&now.0)
        && let Err(e) = crate::store::write(FILE, &t)
    {
        warn!("could not keep the frame limit: {e}");
    }
    *had = Some(now);
    setup.screen = hz;
    info!("frame limit: {} on a screen with {} Hz", now.0.name(hz), f64::from(hz) / 1000.0);
    window.present_mode = match now.0 {
        Frames::VSync | Frames::Locked | Frames::Below => PresentMode::AutoVsync,
        _ => PresentMode::AutoNoVsync,
    };
    // On the screen's time a queue is only delay. Off it, one more picture to draw on while the screen
    // still has the last, or it would be waited for all the same.
    let queue = if matches!(now.0, Frames::VSync | Frames::Locked | Frames::Below) {
        1
    } else {
        2
    };
    window.desired_maximum_frame_latency = std::num::NonZero::new(queue);
    // A window without the focus stays at 60, Bevy's default.
    winit.focused_mode = match now.0.least(hz) {
        None => UpdateMode::Continuous,
        Some(wait) => UpdateMode::Reactive {
            wait,
            react_to_device_events: false,
            react_to_user_events: false,
            react_to_window_events: false,
        },
    };
}

/// Bevy looks at the length of the queue only for a new surface, so a change needs one.
#[cfg(not(target_arch = "wasm32"))]
fn renew(
    windows: Extract<Query<(bevy::render::sync_world::RenderEntity, &Window)>>,
    shown: Query<&ExtractedWindow>,
    mut commands: Commands,
) {
    for (e, w) in &windows {
        if shown
            .get(e)
            .is_ok_and(|s| s.desired_maximum_frame_latency != w.desired_maximum_frame_latency)
        {
            commands
                .entity(e)
                .remove::<(ExtractedWindow, bevy::window::RawHandleWrapper, SurfaceData)>();
        }
    }
}

pub fn plugin(app: &mut App) {
    #[cfg(not(target_arch = "wasm32"))]
    if let Some(render) = app.get_sub_app_mut(bevy::render::RenderApp) {
        render.add_systems(ExtractSchedule, renew);
    }
    #[cfg(not(target_arch = "wasm32"))]
    app.add_systems(Startup, load.run_if(resource_exists::<crate::Setup>))
        .add_systems(Update, limit.run_if(resource_exists::<bevy::winit::WinitSettings>));
    // A stall must not turn the next input into a long run of identical ticks.
    let step = Time::<Fixed>::from_hz(60.0).timestep();
    app.world_mut().resource_mut::<Time<Virtual>>().set_max_delta(step * 4);
    app.insert_resource(Between(1.0))
        .add_systems(RunFixedMainLoop, keep.in_set(RunFixedMainLoopSystems::AfterFixedMainLoop));
}

/// Seconds a picture takes, smoothed, and for how long that has been a sixtieth.
#[derive(Default)]
struct Beat(f32, u32);

fn keep(
    mut beat: Local<Beat>,
    real: Res<Time<Real>>,
    clock: Res<Time<Virtual>>,
    mut fixed: ResMut<Time<Fixed>>,
    mut between: ResMut<Between>,
    screens: Query<&bevy::window::Monitor>,
    setup: Option<Res<crate::Setup>>,
) {
    // Slow motion needs what lies between all the same.
    let locked = setup.is_some_and(|s| s.frames == Frames::Locked) && clock.relative_speed() == 1.0;
    // On a faster screen a game that only just makes 60 would change from one way to the other and back,
    // and each time the picture jumps by most of a tick.
    let fastest = screens.iter().filter_map(|m| m.refresh_rate_millihertz).max();
    let sixty = locked || fastest.is_none_or(|hz| SIXTY.contains(&(hz as f32 / 1000.0)));
    let took = real.delta_secs();
    // One that took far too long says nothing about the screen.
    if took > 0.0 && took < 0.05 {
        beat.0 = if beat.0 == 0.0 { took } else { beat.0 + (took - beat.0) * 0.1 };
    }
    beat.1 = if sixty && beat.0 > 0.0 && SIXTY.contains(&(1.0 / beat.0)) {
        beat.1 + 1
    } else {
        0
    };
    if beat.1 < SURE || clock.is_paused() || clock.effective_speed() != 1.0 {
        between.0 = if locked || clock.delta() >= fixed.timestep().mul_f32(1.5) {
            1.0
        } else {
            fixed.overstep_fraction()
        };
        return;
    }
    // Half a tick in hand, so that a picture a little early or late still gets exactly one.
    let (half, has) = (fixed.timestep() / 2, fixed.overstep());
    if has > half {
        fixed.discard_overstep(has - half);
    } else {
        fixed.accumulate_overstep(half - has);
    }
    between.0 = 1.0;
}

#[cfg(test)]
mod tests {
    use super::*;
    use bevy::time::TimeUpdateStrategy;
    use std::time::Duration;

    #[derive(Resource, Default)]
    struct Ticks(u32);

    /// Ticks in each picture, and what `Between` was, once it has settled.
    fn run(lengths: impl Iterator<Item = f64>) -> Vec<(u32, f32)> {
        run_on(None, Frames::VSync, lengths)
    }

    /// The same on a screen that shows so many thousandths of a picture a second.
    fn run_on(screen: Option<u32>, frames: Frames, lengths: impl Iterator<Item = f64>) -> Vec<(u32, f32)> {
        let mut app = App::new();
        app.insert_resource(crate::Setup { frames, ..default() });
        app.world_mut().spawn(bevy::window::Monitor {
            name: None,
            physical_height: 2160,
            physical_width: 3840,
            physical_position: IVec2::ZERO,
            refresh_rate_millihertz: screen,
            scale_factor: 1.0,
            video_modes: vec![],
        });
        app.add_plugins((MinimalPlugins, plugin))
            .insert_resource(Time::<Fixed>::from_hz(60.0))
            .init_resource::<Ticks>()
            .add_systems(FixedUpdate, |mut t: ResMut<Ticks>| t.0 += 1);
        let mut out = vec![];
        for s in lengths {
            app.insert_resource(TimeUpdateStrategy::ManualDuration(Duration::from_secs_f64(s)));
            let had = app.world().resource::<Ticks>().0;
            app.update();
            out.push((app.world().resource::<Ticks>().0 - had, app.world().resource::<Between>().0));
        }
        out.split_off(120)
    }

    #[test]
    fn at_sixty_every_picture_shows_the_newest_tick() {
        // Never quite 60, and never quite even.
        for hz in [59.94, 60.0, 60.3] {
            let seen = run((0..900).map(|i| 1.0 / hz + f64::from(i % 7 - 3) * 0.001));
            assert!(seen.iter().all(|s| *s == (1, 1.0)), "{hz}");
        }
    }

    #[test]
    fn a_picture_that_was_missed_is_made_up_for() {
        let seen = run((0..300).map(|i| if i == 200 { 2.0 / 60.0 } else { 1.0 / 60.0 }));
        assert_eq!(seen.iter().map(|s| s.0).sum::<u32>(), 181);
    }

    #[test]
    fn a_stall_does_not_leave_a_queue_of_ticks() {
        let seen = run(std::iter::repeat_n(1.0 / 60.0, 120).chain([2.0, 1.0 / 60.0]));
        assert_eq!(seen, [(4, 1.0), (1, 1.0)]);
        for hz in [15, 30] {
            let seen = run(std::iter::repeat_n(1.0 / hz as f64, 120 + hz));
            assert_eq!(seen.iter().map(|s| s.0).sum::<u32>(), 60);
            assert!(seen.iter().all(|s| s.1 == 1.0));
        }
    }

    #[test]
    fn a_faster_screen_gets_what_lies_between() {
        let seen = run((0..600).map(|_| 1.0 / 144.0));
        let ticks: u32 = seen.iter().map(|s| s.0).sum();
        assert!((199..=201).contains(&ticks), "{ticks}");
        assert!(seen.iter().any(|s| s.1 < 0.3) && seen.iter().any(|s| s.1 > 0.7));
    }

    /// The picture moves on by as much time as has passed, also when the pictures come at about 60 a second.
    #[test]
    fn a_faster_screen_never_skips() {
        let hz = |i: usize| 62.0 + 6.0 * (i as f64 / 40.0).sin();
        let seen = run_on(Some(180_063), Frames::VSync, (0..3000).map(|i| 1.0 / hz(i)));
        for (i, p) in seen.windows(2).enumerate() {
            let went = f64::from(p[1].0) + f64::from(p[1].1) - f64::from(p[0].1);
            assert!((went - 60.0 / hz(i + 121)).abs() < 0.01, "{i}: {went}");
        }
    }

    #[test]
    fn a_little_below_the_screen_says_how_many() {
        for (screen, name) in [(180_063, "171 fps"), (144_000, "138 fps"), (120_000, "116 fps"), (75_000, "73 fps")] {
            assert_eq!(Frames::Locked.turned(1, screen).name(screen), name);
            assert_eq!(Frames::Double.turned(-1, screen), Frames::Below);
        }
        // Kept from a faster screen, it is VSync on one with 60.
        for screen in [59_940, 60_000] {
            assert_eq!(Frames::Locked.turned(1, screen), Frames::Double);
            assert_eq!(Frames::Below.name(screen), "VSync");
            assert_eq!(Frames::Below.least(screen), None);
        }
    }

    #[test]
    fn locked_every_picture_is_one_whole_tick_on_any_screen() {
        for hz in [60_000, 144_000, 180_063] {
            let seen = run_on(
                Some(hz),
                Frames::Locked,
                (0..900).map(|i| 1.0 / 60.0 + f64::from(i % 7 - 3) * 0.001),
            );
            assert!(seen.iter().all(|s| *s == (1, 1.0)), "{hz}");
            // Too slow for it, no time is lost.
            let slow = run_on(Some(hz), Frames::Locked, std::iter::repeat_n(1.0 / 40.0, 240));
            assert!((179..=181).contains(&slow.iter().map(|s| s.0).sum::<u32>()) && slow.iter().all(|s| s.1 == 1.0));
        }
    }
}
