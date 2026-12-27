//! Block files: what `load()` reads from the folder of the design and from the built-in library.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, bail};
use seamwright_model::Design;
use starlark::environment::{FrozenModule, Globals, Module};
use starlark::eval::{Evaluator, FileLoader};

use crate::draft::Draft;
use crate::{limit, syntax};

/// What the paths of the built-in blocks start with.
pub(crate) const LIBRARY: &str = "@blocks/";
/// The blocks that make a panel and nothing else.
pub(crate) const SHAPES: &str = "@blocks/shapes.star";

const BUILT_IN: [(&str, &str); 6] = [
    ("bag.star", include_str!("../blocks/bag.star")),
    ("pocket.star", include_str!("../blocks/pocket.star")),
    ("shapes.star", include_str!("../blocks/shapes.star")),
    ("skirt.star", include_str!("../blocks/skirt.star")),
    ("top.star", include_str!("../blocks/top.star")),
    ("toy.star", include_str!("../blocks/toy.star")),
];

/// The files of the built-in library, with their contents.
#[must_use]
pub fn library() -> &'static [(&'static str, &'static str)] {
    &BUILT_IN
}

/// Reads each file once, however often the solver runs the design.
pub(crate) struct Loader<'a> {
    globals: &'a Globals,
    /// The folder of the design file. Paths start there, also in a file that is loaded itself.
    folder: PathBuf,
    modules: RefCell<HashMap<String, FrozenModule>>,
    /// The files that are being read, to notice one that loads itself.
    open: RefCell<Vec<String>>,
    /// The files of the project that were read, with their contents.
    pub loaded: RefCell<Vec<(PathBuf, String)>>,
}

impl<'a> Loader<'a> {
    pub fn new(globals: &'a Globals, design_file: &str) -> Self {
        let folder = Path::new(design_file).parent().unwrap_or(Path::new(""));
        Self {
            globals,
            folder: folder.to_owned(),
            modules: RefCell::default(),
            open: RefCell::default(),
            loaded: RefCell::default(),
        }
    }

    /// The name of a file for messages, and its contents.
    fn read(&self, path: &str) -> anyhow::Result<(String, String)> {
        if let Some(name) = path.strip_prefix(LIBRARY) {
            let found = BUILT_IN.iter().find(|(known, _)| *known == name);
            let (_, source) = found.with_context(|| {
                let known: Vec<String> = BUILT_IN
                    .iter()
                    .map(|(n, _)| format!("{LIBRARY}{n}"))
                    .collect();
                format!(
                    "there is no block file \"{path}\". The built-in ones are {}",
                    known.join(", ")
                )
            })?;
            return Ok((path.to_owned(), (*source).to_owned()));
        }
        let is_inside = Path::new(path)
            .components()
            .all(|part| matches!(part, Component::Normal(_) | Component::CurDir));
        if !is_inside {
            bail!(
                "\"{path}\" is outside the folder of the design. Block files lie in it, or in a folder below"
            );
        }
        let file = self.folder.join(path);
        // A link could lead outside as well.
        let folder = if self.folder.as_os_str().is_empty() {
            Path::new(".")
        } else {
            &self.folder
        };
        let (real, root) = (file.canonicalize(), folder.canonicalize());
        let real = real.with_context(|| format!("reading {}", file.display()))?;
        if !root.is_ok_and(|root| real.starts_with(root)) {
            bail!("\"{path}\" leads outside the folder of the design");
        }
        let source = std::fs::read_to_string(&file)
            .with_context(|| format!("reading {}", file.display()))?;
        let name = file.display().to_string();
        self.loaded.borrow_mut().push((file, source.clone()));
        Ok((name, source))
    }

    fn evaluate(&self, path: &str) -> starlark::Result<FrozenModule> {
        let (file, source) = self.read(path).map_err(starlark::Error::new_other)?;
        let ast = syntax(&file, &source)?;
        let draft = Draft::default();
        let module = Module::with_temp_heap(|module| -> starlark::Result<FrozenModule> {
            {
                let mut evaluator = Evaluator::new(&module);
                limit(&mut evaluator)?;
                evaluator.set_print_handler(&draft);
                evaluator.set_loader(self);
                evaluator.extra = Some(&draft);
                evaluator.eval_module(ast, self.globals)?;
            }
            module
                .freeze()
                .map_err(|e| starlark::Error::new_other(anyhow::anyhow!("{e:?}")))
        })?;
        if *draft.design.borrow() != Design::default() {
            return Err(starlark::Error::new_other(anyhow::anyhow!(
                "{file} makes pieces or seams while it is loaded. Put them into a function, which the design calls"
            )));
        }
        Ok(module)
    }
}

impl FileLoader for Loader<'_> {
    fn load(&self, path: &str) -> starlark::Result<FrozenModule> {
        if let Some(known) = self.modules.borrow().get(path) {
            return Ok(known.clone());
        }
        if self.open.borrow().iter().any(|p| p == path) {
            let chain = self.open.borrow().join(" loads ");
            return Err(starlark::Error::new_other(anyhow::anyhow!(
                "the block files load each other in a circle: {chain} loads {path}"
            )));
        }
        self.open.borrow_mut().push(path.to_owned());
        let module = self.evaluate(path);
        self.open.borrow_mut().pop();
        let module = module?;
        self.modules
            .borrow_mut()
            .insert(path.to_owned(), module.clone());
        Ok(module)
    }
}
