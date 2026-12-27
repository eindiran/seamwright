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
    film_of(&format!("examples/{example}.star"), more, output)
}

fn film_of(design: &str, more: &[&str], output: &Path) -> Output {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    Command::new(env!("CARGO_BIN_EXE_seamwright"))
        .current_dir(root)
        .args(["film", design, "--no-film", "-o"])
        .arg(output)
        .args(more)
        .output()
        .expect("the program starts")
}

/// Straps, a lining, and turning are in the tote. The mask has pleats, and the skirt darts and a zip. The
/// dinosaur is stuffed, and has limbs and spikes in its seams.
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
            // The mask lies on the table to its end.
            let stands = directory.path().join("side.png").is_file();
            assert_eq!(stands, example != "mask", "{example}");
            assert_eq!(said.contains("side.png, above.png"), stands, "{said}");
        })
    };
    let all: Vec<_> = [
        ("tote", 17),
        ("mask", 15),
        ("skirt", 16),
        ("pencil_case", 12),
        ("dinosaur", 31),
    ]
    .map(one)
    .into();
    for thread in all {
        thread.join().expect("the pictures are as they should be");
    }
}

/// A round base in a bag with a lining, limbs that are sewn onto a stuffed bear by hand, and a mat that is
/// turned and lies flat. The scripts themselves say when a wrong side is outside, or when a limb is not
/// seen in the end.
#[test]
fn bags_bears_and_mats_are_whole_in_the_end() {
    if blender().is_none() {
        return;
    }
    for name in ["round_bag", "bear", "place_mat"] {
        let directory = tempfile::tempdir().expect("a directory");
        let design = format!("crates/cli/tests/{name}.star");
        let out = film_of(&design, &[], directory.path());
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{name}: {said}");
        assert!(!said.contains("may be wrong"), "{name}: {said}");
        let stands = directory.path().join("side.png").is_file();
        assert_eq!(stands, name != "place_mat", "{name}");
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
        .arg(&tests)
        .output()
        .expect("Blender starts");
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "{said}{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let written = std::fs::read_to_string(&tests).expect("the tests can be read");
    let count = written.matches("\ndef test_").count();
    assert_eq!(said.matches("passed test_").count(), count, "{said}");
}

/// A program in the place of Blender that writes empty pictures of the steps up to a number.
fn quick_blender(folder: &Path, steps: usize) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let program = folder.join(format!("blender-{steps}"));
    let names: Vec<String> = (1..=steps).map(|i| format!("\"$1/{i:02}.png\"")).collect();
    let names = names.join(" ");
    let text = format!("#!/bin/sh\nshift 9\ntouch {names} \"$1/finished.png\"\n");
    std::fs::write(&program, text).expect("a script");
    let can_run = std::fs::Permissions::from_mode(0o755);
    std::fs::set_permissions(&program, can_run).expect("it can be run");
    program
}

#[test]
fn an_earlier_film_leaves_no_pictures() {
    let directory = tempfile::tempdir().expect("a directory");
    let output = directory.path().join("film");
    let names = || {
        let files = std::fs::read_dir(&output).expect("a directory");
        let mut names: Vec<String> = files
            .map(|file| file.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        names
    };
    let shoot = |steps| {
        let program = quick_blender(directory.path(), steps);
        let out = film("pouch", &["--blender", program.to_str().unwrap()], &output);
        assert!(out.status.success(), "{out:?}");
    };
    std::fs::create_dir(&output).unwrap();
    // Nothing says that these are of a film.
    std::fs::write(output.join("07.png"), "").unwrap();
    shoot(3);
    assert_eq!(
        names(),
        ["01.png", "02.png", "03.png", "07.png", "finished.png"]
    );
    for own in ["notes.txt", "2.png", "12a.png", "steps.mp4"] {
        std::fs::write(output.join(own), "").unwrap();
    }
    shoot(2);
    assert_eq!(
        names(),
        [
            "01.png",
            "02.png",
            "12a.png",
            "2.png",
            "finished.png",
            "notes.txt"
        ]
    );
}

#[test]
fn a_directory_that_cannot_be_written_is_named_at_once() {
    use std::os::unix::fs::PermissionsExt;
    let directory = tempfile::tempdir().expect("a directory");
    let closed = std::fs::Permissions::from_mode(0o555);
    std::fs::set_permissions(directory.path(), closed).unwrap();
    // This program would fail with another message.
    let out = film("pouch", &["--blender", "/usr/bin/false"], directory.path());
    let said = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{said}");
    assert!(said.contains("Permission denied"), "{said}");
    assert!(said.contains(directory.path().to_str().unwrap()), "{said}");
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
