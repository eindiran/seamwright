//! Pictures and a film of the steps. Scripts inside Blender move the work and draw it.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use anyhow::{Context, bail, ensure};
use seamwright_model::{Design, Machine};

use crate::scene::scene;

/// The first one is started, and reads the others.
const SCRIPTS: [(&str, &str); 7] = [
    ("film.py", include_str!("../blender/film.py")),
    ("cloth.py", include_str!("../blender/cloth.py")),
    ("play.py", include_str!("../blender/play.py")),
    ("poses.py", include_str!("../blender/poses.py")),
    ("stage.py", include_str!("../blender/stage.py")),
    ("steps.py", include_str!("../blender/steps.py")),
    ("work.py", include_str!("../blender/work.py")),
];

/// So many of them draw a film together. More do not make it faster, because they share the graphics
/// processor.
const BLENDERS: usize = 3;

pub struct Film {
    blender: PathBuf,
    /// Also a film, and not only pictures.
    pub has_film: bool,
}

/// A step whose picture is missing or may be wrong.
#[derive(Debug, PartialEq, Eq)]
pub struct Doubt {
    /// Its number in the instructions, which count from 1.
    pub step: usize,
    pub reason: String,
}

impl Film {
    /// `blender` is the program, or `None` to look for it.
    pub fn new(blender: Option<PathBuf>, has_film: bool) -> anyhow::Result<Self> {
        let blender = blender.or_else(find_blender).context(
            "Blender draws the steps, and is not found. Install it from https://www.blender.org, or name the program with --blender",
        )?;
        Ok(Self { blender, has_film })
    }

    /// Writes a picture of each step, one of the finished work, and the film into a directory.
    pub fn shoot(
        &self,
        design: &Design,
        machine: &Machine,
        output: &Path,
    ) -> anyhow::Result<Vec<Doubt>> {
        std::fs::create_dir_all(output).with_context(|| format!("making {}", output.display()))?;
        // The scripts, and the frames of the film until they are put together.
        let work = std::env::temp_dir().join(format!("seamwright-film-{}", std::process::id()));
        std::fs::create_dir(&work).with_context(|| format!("making {}", work.display()))?;
        let result = self.draw(design, machine, output, &work);
        std::fs::remove_dir_all(&work).with_context(|| format!("removing {}", work.display()))?;
        result
    }

    fn draw(
        &self,
        design: &Design,
        machine: &Machine,
        output: &Path,
        work: &Path,
    ) -> anyhow::Result<Vec<Doubt>> {
        for (name, text) in SCRIPTS {
            std::fs::write(work.join(name), text)?;
        }
        let file = work.join("scene.json");
        std::fs::write(&file, serde_json::to_string(&scene(design, machine))?)?;
        let draw = |to: &Path, more: &[&str]| {
            let more = more.iter().map(OsStr::new);
            let all: Vec<&OsStr> = ["draw".as_ref(), file.as_os_str(), to.as_os_str()]
                .into_iter()
                .chain(more)
                .collect();
            self.start(work, &all)
        };
        let printed = finish(draw(output, &["--pictures"])?)?;
        if self.has_film {
            let frames = work.join("frames");
            std::fs::create_dir(&frames)?;
            let share = |i: usize| {
                draw(
                    &frames,
                    &["--frames", "--share", &format!("{i}/{BLENDERS}")],
                )
            };
            let shares: Vec<Child> = (0..BLENDERS).map(share).collect::<anyhow::Result<_>>()?;
            for share in shares {
                finish(share)?;
            }
            // Blender takes a relative path from a place of its own.
            let movie = std::path::absolute(output)?.join("steps.mp4");
            finish(self.start(
                work,
                &["join".as_ref(), frames.as_os_str(), movie.as_os_str()],
            )?)?;
            ensure!(movie.is_file(), "Blender wrote no film");
        }
        Ok(printed.lines().filter_map(doubt).collect())
    }

    fn start(&self, scripts: &Path, arguments: &[&OsStr]) -> anyhow::Result<Child> {
        Command::new(&self.blender)
            .args([
                "--background",
                "--factory-startup",
                "--python-exit-code",
                "3",
                "--python",
            ])
            .arg(scripts.join(SCRIPTS[0].0))
            .arg("--")
            .args(arguments)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .with_context(|| format!("starting {}", self.blender.display()))
    }
}

/// What it printed. An error has the end of that.
fn finish(blender: Child) -> anyhow::Result<String> {
    let done = blender.wait_with_output()?;
    let text = String::from_utf8_lossy(&done.stdout).into_owned();
    if !done.status.success() {
        let errors = String::from_utf8_lossy(&done.stderr);
        let lines: Vec<&str> = text.lines().chain(errors.lines()).collect();
        let last = lines[lines.len().saturating_sub(12)..].join("\n");
        bail!("Blender stopped with {}:\n{last}", done.status);
    }
    Ok(text)
}

fn doubt(line: &str) -> Option<Doubt> {
    let (step, reason) = line.strip_prefix("DOUBT ")?.split_once(' ')?;
    Some(Doubt {
        step: step.parse().ok()?,
        reason: reason.to_owned(),
    })
}

fn find_blender() -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let on_path = std::env::split_paths(&path).map(|directory| directory.join("blender"));
    let app = PathBuf::from("/Applications/Blender.app/Contents/MacOS/Blender");
    on_path.chain([app]).find(|program| program.is_file())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doubts_are_read_from_what_blender_prints() {
        let printed =
            "Blender 5.2\nDOUBT 13 seams are open by 19 percent\nSaved: 'x.png'\nDOUBT x y";
        let doubts: Vec<Doubt> = printed.lines().filter_map(doubt).collect();
        let expected = Doubt {
            step: 13,
            reason: "seams are open by 19 percent".to_owned(),
        };
        assert_eq!(doubts, [expected]);
    }
}
