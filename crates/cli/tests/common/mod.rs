//! What the tests with whole designs share: the command, the designs, and a way to run many at a time.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Runs the command. The variable `SEAMWRIGHT` names another build to run in its place, such as one of an
/// older commit.
pub fn seamwright(arguments: &[&str]) -> Output {
    let own = || env!("CARGO_BIN_EXE_seamwright").into();
    Command::new(std::env::var_os("SEAMWRIGHT").unwrap_or_else(own))
        .args(arguments)
        .output()
        .expect("the command runs")
}

pub fn plain(path: &Path) -> &str {
    path.to_str().expect("a plain path")
}

/// The design files of a folder of this package, without those that they load.
pub fn designs(folder: &str) -> Vec<PathBuf> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join(folder);
    let entries =
        std::fs::read_dir(&folder).unwrap_or_else(|e| panic!("{}: {e}", folder.display()));
    let paths = entries.map(|entry| entry.expect("a file").path());
    let mut found: Vec<PathBuf> = paths
        .filter(|path| path.extension().is_some_and(|e| e == "star"))
        .collect();
    found.sort();
    assert_ne!(found.len(), 0, "{} has designs", folder.display());
    found
}

/// Looks at each design, some at the same time, and fails with all that was wrong with any of them.
pub fn each(designs: &[PathBuf], at_a_time: usize, look: impl Fn(&Path) -> Vec<String> + Sync) {
    let next = AtomicUsize::new(0);
    let wrong = Mutex::new(Vec::new());
    std::thread::scope(|scope| {
        for _ in 0..at_a_time {
            scope.spawn(|| {
                while let Some(design) = designs.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let name = design.file_stem().expect("a name").display();
                    let found = look(design);
                    let mut wrong = wrong.lock().expect("no look panics here");
                    wrong.extend(found.into_iter().map(|w| format!("{name}: {w}")));
                }
            });
        }
    });
    let wrong = wrong.into_inner().expect("no look panics here");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
