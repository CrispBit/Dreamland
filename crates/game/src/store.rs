//! What the game keeps, and the time: files, or the browser's own store on a page.

#[cfg(not(target_arch = "wasm32"))]
mod place {
    use bevy::prelude::*;
    use std::path::PathBuf;

    fn path(name: &str) -> Option<PathBuf> {
        let base = std::env::var_os("XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::home_dir().map(|h| h.join(".config")));
        Some(base?.join("dreamland").join(name))
    }

    pub fn read(name: &str) -> Option<String> {
        std::fs::read_to_string(path(name)?).ok()
    }

    pub fn write(name: &str, text: &str) -> Result<(), String> {
        let path = path(name).ok_or("there is no home folder")?;
        let dir = path.parent().ok_or("there is no folder")?;
        std::fs::create_dir_all(dir)
            .and_then(|()| std::fs::write(&path, text))
            .map_err(|e| format!("{}: {e}", path.display()))
    }

    pub fn now() -> std::time::Duration {
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
    }

    pub fn keep_replay(data: &[u8]) {
        let base = std::env::var_os("XDG_DATA_HOME")
            .map(PathBuf::from)
            .or_else(|| std::env::home_dir().map(|h| h.join(".local/share")));
        let Some(dir) = base.map(|b| b.join("dreamland/replays")) else {
            return;
        };
        let path = dir.join(format!("{}.dlr", now().as_secs()));
        match std::fs::create_dir_all(&dir).and_then(|()| std::fs::write(&path, data)) {
            Ok(()) => info!("saved replay {}", path.display()),
            Err(e) => warn!("could not save replay {}: {e}", path.display()),
        }
    }
}

#[cfg(target_arch = "wasm32")]
mod place {
    fn store() -> Option<web_sys::Storage> {
        web_sys::window()?.local_storage().ok()?
    }

    pub fn read(name: &str) -> Option<String> {
        store()?.get_item(&format!("dreamland/{name}")).ok()?
    }

    pub fn write(name: &str, text: &str) -> Result<(), String> {
        let store = store().ok_or("the browser keeps nothing here")?;
        store
            .set_item(&format!("dreamland/{name}"), text)
            .map_err(|_| "the browser would not keep it".into())
    }

    pub fn now() -> std::time::Duration {
        std::time::Duration::from_secs_f64(js_sys::Date::now() / 1000.0)
    }

    /// There is nowhere for them to go from a page.
    pub fn keep_replay(_: &[u8]) {}
}

pub use place::{keep_replay, now, read, write};
