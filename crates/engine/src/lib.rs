//! The engine under Dreamland, on top of Bevy: levels made in Blender, the look (slightly toon light,
//! skies, painted ground), and drawing effects in one go. It knows nothing of the fight
//! or the story, so another game could stand on it.
//!
//! - [`level`]: what levels are made of, reading them, walking in them, and finding mistakes in them.
//! - [`place`]: puts levels on screen and swaps between them.
//! - [`toon`], [`sky`], [`mips`], [`view`]: how it all looks, and [`quality`] how much of it there is.
//! - [`rays`]: light traced with rays, on cards that can.
//! - [`fx`]: many small pictures in two meshes.

pub mod fx;
pub mod late;
pub mod lawn;
pub mod level;
pub mod mips;
pub mod place;
pub mod quality;
#[cfg(not(target_arch = "wasm32"))]
pub mod rays;
pub mod sky;
pub mod smaller;
pub mod toon;
pub mod view;

use bevy::prelude::*;

/// All of it. Put Bevy's own plugins in first.
pub struct EnginePlugin;

impl Plugin for EnginePlugin {
    fn build(&self, app: &mut App) {
        app.add_plugins((
            bevy_skein::SkeinPlugin { handle_brp: false },
            level::part::plugin,
            toon::plugin,
            mips::plugin,
            quality::plugin,
            sky::plugin,
            place::plugin,
            fx::batch::plugin,
            late::plugin,
            lawn::plugin,
            smaller::plugin,
        ));
        #[cfg(not(target_arch = "wasm32"))]
        app.add_plugins(rays::plugin);
    }
}

/// Runs the game. In a page it goes on by itself.
/// Drawing with WebGL 2: one directional light with one cascade, and no compute shaders.
pub const WEBGL: bool = cfg!(all(target_arch = "wasm32", not(feature = "webgpu")));

#[cfg(target_arch = "wasm32")]
pub fn run(mut app: App) {
    app.run();
}

/// Runs the game and ends the program. Some graphics drivers fall over when a program ends while they
/// are still busy with a shader, as when somebody quits during loading, so leave without waking them.
#[cfg(not(target_arch = "wasm32"))]
pub fn run(mut app: App) -> ! {
    use std::io::Write;
    let code = match app.run() {
        AppExit::Success => 0,
        AppExit::Error(n) => n.get(),
    };
    let _ = (std::io::stdout().flush(), std::io::stderr().flush());
    #[cfg(unix)]
    // SAFETY: it ends the process at once. Nothing in the game waits for the end to be saved.
    unsafe {
        libc::_exit(code.into())
    }
    #[cfg(not(unix))]
    std::process::exit(code.into())
}
