//! Pictures and a film of the steps. Scripts inside Blender move the work and draw it.

use std::ffi::OsStr;
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use anyhow::{Context, bail, ensure};
use seamwright_model::{Design, Machine};

use crate::scene::{is_not_drawn, scene};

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

/// What a film writes besides a picture of each step.
pub(crate) const FINISHED: &str = "finished.png";
pub(crate) const MOVIE: &str = "steps.mp4";

/// How often a running Blender is looked at.
const LOOK: Duration = Duration::from_millis(50);

/// So many of them draw a film together. More do not make it faster, because they share the graphics
/// processor.
const BLENDERS: usize = 3;

pub struct Film<'a> {
    blender: PathBuf,
    /// Also a film, and not only pictures.
    pub has_film: bool,
    /// Blender is stopped when this is true.
    is_stopped: &'a dyn Fn() -> bool,
}

/// A step whose picture is missing or may be wrong.
#[derive(Debug, PartialEq, Eq)]
pub struct Doubt {
    /// Its number in the instructions, which count from 1.
    pub step: usize,
    pub reason: String,
}

impl<'a> Film<'a> {
    /// `blender` is the program, or `None` to look for it. `is_stopped` is asked while Blender runs.
    pub fn new(
        blender: Option<PathBuf>,
        has_film: bool,
        is_stopped: &'a dyn Fn() -> bool,
    ) -> anyhow::Result<Self> {
        let blender = blender.or_else(find_blender).context(
            "Blender draws the steps, and is not found. Install it from https://www.blender.org, or name the program with --blender",
        )?;
        Ok(Self {
            blender,
            has_film,
            is_stopped,
        })
    }

    /// Writes a picture of each step, one of the finished work, and the film into a directory.
    pub fn shoot(
        &self,
        design: &Design,
        machine: &Machine,
        output: &Path,
    ) -> anyhow::Result<Vec<Doubt>> {
        std::fs::create_dir_all(output).with_context(|| format!("making {}", output.display()))?;
        // Blender would find out much later that it cannot write there.
        tempfile::tempfile_in(output)
            .with_context(|| format!("writing to {}", output.display()))?;
        // The scripts, and the frames of the film until they are put together.
        let work = tempfile::Builder::new()
            .prefix("seamwright-film-")
            .tempdir()
            .context("making a temporary directory")?;
        let mut doubts = self.draw(design, machine, output, work.path())?;
        let missing = design.steps.iter().enumerate();
        let missing = missing.filter(|(_, step)| is_not_drawn(&step.operation));
        doubts.extend(missing.map(|(i, _)| {
            Doubt {
                step: i + 1,
                reason:
                    "what is sewn on by hand is not shown, neither here nor in the later pictures"
                        .to_owned(),
            }
        }));
        Ok(doubts)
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
        let draw = |name: &str, to: &Path, more: &[&str]| {
            let more = more.iter().map(OsStr::new);
            let all: Vec<&OsStr> = ["draw".as_ref(), file.as_os_str(), to.as_os_str()]
                .into_iter()
                .chain(more)
                .collect();
            self.start(work, name, &all)
        };
        let pictures = work.join("pictures");
        std::fs::create_dir(&pictures)?;
        let printed = self.finish(draw("pictures", &pictures, &["--pictures"])?)?;
        replace_pictures(&pictures, output)
            .with_context(|| format!("writing the pictures to {}", output.display()))?;
        if self.has_film {
            let frames = work.join("frames");
            std::fs::create_dir(&frames)?;
            let share = |i: usize| {
                draw(
                    &format!("share-{i}"),
                    &frames,
                    &["--frames", "--share", &format!("{i}/{BLENDERS}")],
                )
            };
            let shares: Vec<Running> = (0..BLENDERS).map(share).collect::<anyhow::Result<_>>()?;
            for share in shares {
                self.finish(share)?;
            }
            // Blender takes a relative path from a place of its own.
            let movie = std::path::absolute(output)?.join(MOVIE);
            self.finish(self.start(
                work,
                "join",
                &["join".as_ref(), frames.as_os_str(), movie.as_os_str()],
            )?)?;
            ensure!(movie.is_file(), "Blender wrote no film");
        }
        Ok(printed.lines().filter_map(doubt).collect())
    }

    /// `name` is for the file with what it prints.
    fn start(&self, scripts: &Path, name: &str, arguments: &[&OsStr]) -> anyhow::Result<Running> {
        let printed = scripts.join(format!("{name}.log"));
        let log = File::create(&printed)?;
        let child = Command::new(&self.blender)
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
            // The input of the MCP server is its connection to the client.
            .stdin(Stdio::null())
            .stdout(log.try_clone()?)
            .stderr(log)
            .spawn()
            .with_context(|| format!("starting {}", self.blender.display()))?;
        Ok(Running { child, printed })
    }

    /// Waits for it. Returns what it printed, and an error has the end of that.
    fn finish(&self, mut blender: Running) -> anyhow::Result<String> {
        let status = loop {
            if let Some(status) = blender.child.try_wait()? {
                break status;
            }
            ensure!(
                !(self.is_stopped)(),
                "stopped before the pictures were done"
            );
            std::thread::sleep(LOOK);
        };
        let text = String::from_utf8_lossy(&std::fs::read(&blender.printed)?).into_owned();
        if !status.success() {
            let lines: Vec<&str> = text.lines().collect();
            let last = lines[lines.len().saturating_sub(12)..].join("\n");
            bail!("Blender stopped with {status}:\n{last}");
        }
        Ok(text)
    }
}

/// A Blender at work. It ends when nobody waits for it any more, such as after an error in another.
struct Running {
    child: Child,
    /// The file with what it prints.
    printed: PathBuf,
}

impl Drop for Running {
    fn drop(&mut self) {
        // Both fail only when it has ended already.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// Puts pictures into a directory, and takes away those of an earlier film. Of a directory without
/// a finished.png, only files with the same names are replaced.
fn replace_pictures(from: &Path, to: &Path) -> std::io::Result<()> {
    if to.join(FINISHED).is_file() {
        for entry in std::fs::read_dir(to)? {
            let path = entry?.path();
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            let is_step = stem.len() >= 2 && stem.bytes().all(|b| b.is_ascii_digit());
            if is_step && path.extension().is_some_and(|e| e == "png") {
                std::fs::remove_file(&path)?;
            }
        }
        // It would show other steps than the pictures.
        let movie = to.join(MOVIE);
        if movie.is_file() {
            std::fs::remove_file(movie)?;
        }
    }
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        std::fs::copy(entry.path(), to.join(entry.file_name()))?;
    }
    Ok(())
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
