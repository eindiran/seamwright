//! Looks for Blender. Tests that need it pass without a look when it is not installed.

use std::path::PathBuf;

const APPLICATION: &str = "/Applications/Blender.app/Contents/MacOS/Blender";

pub fn find() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let on_path = std::env::split_paths(&path).map(|d| d.join("blender"));
    let found = on_path
        .chain([PathBuf::from(APPLICATION)])
        .find(|p| p.is_file());
    if found.is_none() {
        eprintln!("skipped, because Blender is not installed");
    }
    found
}
