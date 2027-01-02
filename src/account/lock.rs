//! Lets one `pkscan` at a time work with the login.

use std::fs::{self, File};
use std::path::{Path, PathBuf};

/// A file in the directory of the person for what programs note down. It stays empty.
pub fn find_path() -> Result<PathBuf, String> {
    let from_environment = |name: &str| {
        std::env::var_os(name)
            .map(PathBuf::from)
            .filter(|path| path.is_absolute())
    };
    let directory = if cfg!(windows) {
        from_environment("LOCALAPPDATA")
    } else {
        from_environment("XDG_STATE_HOME").or_else(|| {
            std::env::home_dir()
                .filter(|path| path.is_absolute())
                .map(|home| home.join(".local/state"))
        })
    };
    directory
        .map(|directory| directory.join("pkscan").join("login.lock"))
        .ok_or_else(|| "The home directory is not known".to_owned())
}

/// Waits until no other program has the lock. It ends with the file, also when the program is killed.
pub fn take(path: &Path) -> Result<File, String> {
    let fail = |error| format!("Could not lock {}: {error}", path.display());
    if let Some(directory) = path.parent() {
        fs::create_dir_all(directory).map_err(fail)?;
    }
    let file = File::options()
        .create(true)
        .truncate(false)
        .write(true)
        .open(path)
        .map_err(fail)?;
    file.lock().map_err(fail)?;
    Ok(file)
}
