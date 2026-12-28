//! Pictures and a film of the steps. Scripts inside Blender move the work and draw it.

use std::cell::Cell;
use std::ffi::OsStr;
use std::fs::{File, TryLockError};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, bail, ensure};
use seamwright_model::{Design, Machine};

use crate::scene::scene;

/// The first one is started, and reads the others.
const SCRIPTS: [(&str, &str); 10] = [
    ("film.py", include_str!("../blender/film.py")),
    ("bodies.py", include_str!("../blender/bodies.py")),
    ("cloth.py", include_str!("../blender/cloth.py")),
    ("covers.py", include_str!("../blender/covers.py")),
    ("form.py", include_str!("../blender/form.py")),
    ("play.py", include_str!("../blender/play.py")),
    ("poses.py", include_str!("../blender/poses.py")),
    ("stage.py", include_str!("../blender/stage.py")),
    ("steps.py", include_str!("../blender/steps.py")),
    ("work.py", include_str!("../blender/work.py")),
];

/// What a film writes besides a picture of each step.
pub(crate) const FINISHED: &str = "finished.png";
/// The finished work from two fixed sides, when it is a body.
pub(crate) const VIEWS: [&str; 2] = ["side.png", "above.png"];
pub(crate) const MOVIE: &str = "steps.mp4";
/// After the number of a step whose seam covers something: a second picture, of what lies between.
pub(crate) const BETWEEN: &str = "-between";

/// How often a running Blender is looked at, and how often the caller hears how far it is.
const LOOK: Duration = Duration::from_millis(50);
const TELL: Duration = Duration::from_secs(1);
/// Only one film is made at a time on a computer, since each takes all of the graphics processor.
const LOCK: &str = "seamwright-film.lock";

/// So many of them draw a film together. More do not make it faster, because they share the graphics
/// processor.
const BLENDERS: usize = 3;

pub struct Film<'a> {
    blender: PathBuf,
    /// Also a film, and not only pictures.
    pub has_film: bool,
    /// How long it waited until another film was done.
    pub waited: Cell<Duration>,
    watch: &'a dyn Watch,
}

/// Who waits for a film.
pub trait Watch {
    /// Blender is stopped when this is true.
    fn is_stopped(&self) -> bool {
        false
    }

    /// Called about once a second.
    fn tell(&self, _progress: &Progress) {}
}

/// Nobody hears of the progress, and nobody stops it.
impl Watch for () {}

/// How far a film is.
#[derive(Debug, PartialEq, Eq)]
pub struct Progress {
    /// Pictures and frames that are drawn.
    pub done: usize,
    /// `None` until the work has been moved through all steps.
    pub total: Option<usize>,
    pub doing: &'static str,
}

/// A step whose picture is missing or may be wrong.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Doubt {
    /// Its number in the instructions, which count from 1, or 0 for the finished work.
    pub step: usize,
    pub reason: String,
}

impl<'a> Film<'a> {
    /// `blender` is the program, or `None` to look for it.
    pub fn new(
        blender: Option<PathBuf>,
        has_film: bool,
        watch: &'a dyn Watch,
    ) -> anyhow::Result<Self> {
        let blender = blender.or_else(find_blender).context(
            "Blender draws the steps, and is not found. Install it from https://www.blender.org, or name the program with --blender",
        )?;
        Ok(Self {
            blender,
            has_film,
            waited: Cell::default(),
            watch,
        })
    }

    /// Waits until no other film is made on this computer. The lock ends with the file, also when the
    /// program is killed.
    fn wait_for_others(&self) -> anyhow::Result<File> {
        let path = std::env::temp_dir().join(LOCK);
        let file = File::create(&path).with_context(|| format!("making {}", path.display()))?;
        let mut told = Told::new();
        let begin = Instant::now();
        loop {
            match file.try_lock() {
                Ok(()) => {
                    self.waited.set(self.waited.get() + begin.elapsed());
                    return Ok(file);
                }
                Err(TryLockError::WouldBlock) => {}
                Err(TryLockError::Error(error)) => {
                    return Err(error).with_context(|| format!("locking {}", path.display()));
                }
            }
            told.pause(self.watch, || Progress {
                done: 0,
                total: None,
                doing: "waiting for another film on this computer",
            })?;
        }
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
        self.draw(design, machine, output, work.path())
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
        let running = draw("pictures", &pictures, &["--pictures"])?;
        let log = running.printed.clone();
        let all = || count(&std::fs::read_to_string(&log).unwrap_or_default());
        let printed = self.finish(running, &|| {
            let frames = |count| if self.has_film { count } else { 0 };
            let total = all().map(|(pictures, count)| pictures + frames(count));
            Progress {
                done: files_in(&pictures),
                total,
                doing: match total {
                    None => "moving the work through its steps",
                    Some(_) => "drawing the pictures",
                },
            }
        })?;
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
            let (drawn, frame_count) = count(&printed).unwrap_or_default();
            let progress = |doing| Progress {
                done: drawn + files_in(&frames),
                total: Some(drawn + frame_count),
                doing,
            };
            let _lock = self.wait_for_others()?;
            let shares: Vec<Running> = (0..BLENDERS).map(share).collect::<anyhow::Result<_>>()?;
            for share in shares {
                self.finish(share, &|| progress("drawing the film"))?;
            }
            // Blender takes a relative path from a place of its own.
            let movie = std::path::absolute(output)?.join(MOVIE);
            let join = ["join".as_ref(), frames.as_os_str(), movie.as_os_str()];
            let running = self.start(work, "join", &join)?;
            self.finish(running, &|| progress("putting the film together"))?;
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
    fn finish(
        &self,
        mut blender: Running,
        progress: &dyn Fn() -> Progress,
    ) -> anyhow::Result<String> {
        let mut told = Told::new();
        let status = loop {
            if let Some(status) = blender.child.try_wait()? {
                break status;
            }
            told.pause(self.watch, progress)?;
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

/// When the caller last heard of the progress.
struct Told(Instant);

impl Told {
    fn new() -> Self {
        Self(Instant::now())
    }

    /// Sleeps for a moment. An error says that nobody waits for the film any more.
    fn pause(&mut self, watch: &dyn Watch, progress: impl Fn() -> Progress) -> anyhow::Result<()> {
        ensure!(!watch.is_stopped(), "stopped before the pictures were done");
        if self.0.elapsed() >= TELL {
            watch.tell(&progress());
            self.0 = Instant::now();
        }
        std::thread::sleep(LOOK);
        Ok(())
    }
}

/// The numbers of pictures and frames, once the first Blender has printed them.
fn count(printed: &str) -> Option<(usize, usize)> {
    let line = printed.lines().find_map(|l| l.strip_prefix("COUNT "))?;
    let (pictures, frames) = line.split_once(' ')?;
    Some((pictures.parse().ok()?, frames.parse().ok()?))
}

fn files_in(directory: &Path) -> usize {
    std::fs::read_dir(directory).map_or(0, Iterator::count)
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
            let number = stem.strip_suffix(BETWEEN).unwrap_or(&stem);
            let is_step = number.len() >= 2 && number.bytes().all(|b| b.is_ascii_digit());
            if is_step && path.extension().is_some_and(|e| e == "png") {
                std::fs::remove_file(&path)?;
            }
        }
        // The film would show other steps than the pictures.
        for name in VIEWS.into_iter().chain([MOVIE]) {
            let file = to.join(name);
            if file.is_file() {
                std::fs::remove_file(file)?;
            }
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
