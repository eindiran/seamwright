//! Pictures of the steps. The tests that draw need Blender, and pass without a look when it is not
//! installed.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const BLENDER: &str = "/Applications/Blender.app/Contents/MacOS/Blender";

fn blender() -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    let on_path = std::env::split_paths(&path).map(|d| d.join("blender"));
    let found = on_path
        .chain([PathBuf::from(BLENDER)])
        .find(|p| p.is_file());
    if found.is_none() {
        eprintln!("skipped, because Blender is not installed");
    }
    found
}

fn film(example: &str, more: &[&str], output: &Path) -> Output {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    Command::new(env!("CARGO_BIN_EXE_seamwright"))
        .current_dir(root)
        .args([
            "film",
            &format!("examples/{example}.star"),
            "--no-film",
            "-o",
        ])
        .arg(output)
        .args(more)
        .output()
        .expect("the program starts")
}

/// Straps, a lining, and turning are in the tote. The mask has pleats, and the skirt darts and a zip.
#[test]
fn every_step_has_a_picture_that_is_not_in_doubt() {
    if blender().is_none() {
        return;
    }
    let one = |(example, steps): (&'static str, usize)| {
        std::thread::spawn(move || {
            let directory = tempfile::tempdir().expect("a directory");
            let out = film(example, &[], directory.path());
            let said = String::from_utf8_lossy(&out.stderr).into_owned();
            assert!(out.status.success(), "{example}: {said}");
            assert!(!said.contains("may be wrong"), "{example}: {said}");
            for step in 1..=steps {
                let picture = directory.path().join(format!("{step:02}.png"));
                let size = std::fs::metadata(&picture).map_or(0, |m| m.len());
                assert!(size > 20_000, "{example}: step {step} has {size} bytes");
            }
            assert!(directory.path().join("finished.png").is_file(), "{example}");
        })
    };
    let all: Vec<_> = [
        ("tote", 17),
        ("mask", 15),
        ("skirt", 16),
        ("pencil_case", 12),
    ]
    .map(one)
    .into();
    for thread in all {
        thread.join().expect("the pictures are as they should be");
    }
}

#[test]
fn the_scripts_place_pieces_as_they_should() {
    let Some(blender) = blender() else {
        return;
    };
    let tests = Path::new(env!("CARGO_MANIFEST_DIR")).join("blender/test_poses.py");
    let out = Command::new(blender)
        .args([
            "--background",
            "--factory-startup",
            "--python-exit-code",
            "3",
            "--python",
        ])
        .arg(tests)
        .output()
        .expect("Blender starts");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(said.matches("passed test_").count(), 9, "{said}");
}

#[test]
fn a_program_that_is_not_there_is_named() {
    let directory = tempfile::tempdir().expect("a directory");
    let out = film(
        "pouch",
        &["--blender", "/nowhere/blender"],
        directory.path(),
    );
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(said.contains("/nowhere/blender"), "{said}");
}
