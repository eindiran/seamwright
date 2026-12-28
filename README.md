# seamwright

<img src="assets/logo.svg" alt="Two pieces of cloth sewn together, with a smiling face" width="96" align="right">

Sewing CAD for agents. A design is a short program that says what the pieces are, how they
join, in which order, and what has to be true of the finished product. seamwright checks it,
reports what is wrong with the line and a suggested fix, and writes patterns to print.

```bash
cargo run -- check examples/pouch.star
```

`seamwright guide` prints how to write a design, and `seamwright examples` lists the ones below.
`render` draws it as a PNG, and `export` writes an SVG, a PDF that prints at true size on A4 or letter
paper, the outlines as JSON, and with `--dxf parts` a DXF for each part. Every command that reads a
design takes `--json`. `--style` takes a look, `studio`, `mono`, or `blueprint`, or a file with your own
colors, fonts, and boxes. `seamwright style` prints every setting. `shop` adds up the fabric for several
designs. `film` shows the steps in motion, and needs [Blender](https://www.blender.org).

| Example | Shows |
| --- | --- |
| [pouch.star](examples/pouch.star) | A lining, a flat base, and turning through a gap |
| [glasses_case.star](examples/glasses_case.star) | Rounded corners, marks, and a seam of many edges |
| [pencil_case.star](examples/pencil_case.star) | A zip between the fabric and its lining |
| [cushion.star](examples/cushion.star) | Hems, a seam with three layers, and seams along part of an edge |
| [top.star](examples/top.star) | A garment with set-in sleeves, and lengths that the solver finds |
| [skirt.star](examples/skirt.star) | Darts that the solver sizes, a front that is cut on a fold, and six sizes |
| [shirt.star](examples/shirt.star) | The same top from built-in blocks, in five sizes |
| [tote.star](examples/tote.star) | Handles and ties that are caught in a seam |
| [bunny.star](examples/bunny.star) | A stuffed toy with a bow |
| [dinosaur.star](examples/dinosaur.star) | Limbs, spikes, eyes, and a belly from built-in blocks |
| [mask.star](examples/mask.star) | Pleats across two layers, and elastic that is caught in a seam |

Their patterns, reports, and pictures are in [examples](examples/README.md).

## For agents

`seamwright mcp` serves these commands as MCP tools. Install the command, which has to be on the
`PATH`, and then the plugin with the server and a skill:

```bash
cargo install --locked --git https://github.com/eindiran/seamwright seamwright
```

- Claude Code: `claude plugin marketplace add eindiran/seamwright`, then
  `claude plugin install seamwright@seamwright`
- Antigravity: `agy plugin install https://github.com/eindiran/seamwright`

## Layout

| Path | Holds |
| --- | --- |
| `crates/model` | The design as data: panels, pieces, seams, materials, steps, diagnostics |
| `crates/kernel` | Curves, cut lines, notches, checks, and the solver |
| `crates/lang` | The [Starlark](https://github.com/facebook/starlark-rust) front end, and the built-in blocks |
| `crates/cli` | The command, the styles, the sewing machines, the SVG, PNG, and PDF writers, and the scripts for Blender |
| `skills` | The skill for agents |
| `plugin.json`, `mcp_config.json` | The plugin for Antigravity, which has to be in the root |
| `claude`, `.claude-plugin` | The plugin for Claude Code. It is copied as a whole when it is installed, so it has a folder of its own |
| `docs/language.md`, `docs/trims.md`, `docs/sizes.md`, `docs/blocks.md`, `docs/making.md` | The guide for authors of designs |
| `docs/architecture.md` | The stages, the rules between them, and what comes next |

## Building

Install [rustup](https://rustup.rs), `cargo-audit`, `cargo-deny`,
[checkmake](https://github.com/checkmake/checkmake), [ty](https://github.com/astral-sh/ty), and
[pre-commit](https://pre-commit.com). Then run `make` for the list of targets.
`make check` runs everything.
