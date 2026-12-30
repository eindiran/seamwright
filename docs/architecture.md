# Architecture

```mermaid
flowchart LR
    File["design.star"] -->|"lang: compile"| Design["Design: plain numbers"]
    Design -->|"solve: trial values"| File
    Design -->|"core: check"| Findings["Diagnostics"]
    Design -->|"core: patterns, parts"| Patterns["Outlines, notches, labels"]
    Design -->|"core: instructions"| Words["Cut list, steps"]
    Patterns -->|"cli: Sheet"| Canvas["SVG canvas"]
    Words --> Canvas
    Canvas --> Files["PDF, PNG, SVG"]
    Patterns -->|"cli: dxf"| Dxf["DXF"]
```

| Crate | Holds |
| --- | --- |
| `core` | The design as data, its geometry, the checks, the solver, the patterns, and the instructions. It knows no language and no file format |
| `lang` | The [Starlark](https://github.com/facebook/starlark-rust) front end: one module for each chapter of the [language reference](language.md), and the built-in blocks |
| `cli` | The command, the MCP server, and the files they write |

## Rules

- Data flows one way. A stage does not change the output of an earlier one
- A `Design` holds plain numbers for one size. `compile` returns one for each size, solved outward from the
  base, each from the answer of its neighbor
- A `Design` knows the source position of each item, and every finding points at one
- An error stops an export. A warning is nearly always a mistake. A note is no mistake
- Everything is named by the author. Nothing is addressed by index
- The program finds what is wrong and says what to change. It does not repair a design

## Core

| Module | Holds |
| --- | --- |
| `design` | Materials, panels, pieces, seams, trims, steps, conditions |
| `geometry` | Outlines, darts and folds, cut lines, the layers of a seam as paths, the places that seams join |
| `check` | What can be said without sewing: structure, lengths, corners that meet, straps, fabric width |
| `work` | The steps played through on a record of what is sewn, turned, stuffed, and still open. The order checks are in `order.rs` and `early.rs`, and `search.rs` plays through many orders to propose one |
| `sewability` | How well each step can be sewn on a home machine, in the state that the work has before it: thickness, room at the machine, and gaps to turn through |
| `solve` | The values of `free()` |

- A panel is drawn on the sewing line. The cut line follows from the allowances of its seams and finishes
- A dart becomes two edges of the outline with a seam between them, a pleat is a dart whose tip lies on the
  edge, and a half on a fold is unfolded. `geometry/draft.rs` does that before anything else sees the panel
- Each layer of a seam lists its edges from the same end. `Path` follows a layer, and notches, lengths,
  joints, and the solver all use it
- Two pieces make a pocket when their seams go around more than 135 degrees. A pocket has to be turned, and
  needs a way out
- The limits of `sewability` are those of a machine with a free arm 330 mm around, a reach of 170 mm, and
  8 mm under the lifted foot (`machine.rs`). What counts as difficult is a rule of thumb, named at its constant
- Pieces with the same cut line and sewing line share one pattern, whatever fabric they are cut from

## Solver

`free()` makes an unknown. The solver runs the file with trial values and compares the misses of its
conditions: the requirements, and the layer lengths of every seam. A run takes a fraction of a millisecond, so
slopes come from differences between runs, and every function of the language works with an unknown.

- Conditions are met by damped least squares inside the limits of the unknowns. When the author's start does
  not lead to an answer, others spread over the limits are tried
- Preferences come second. They move only along directions that change no condition
- A failed solve keeps its best attempt, and names a limit that is in the way or the smallest set of
  conditions that contradict each other

## Language

- Starlark cannot reach the network, and reads only files that lie beside the design. Limits on work, memory,
  and call depth stop a runaway design. They are no sandbox for hostile code
- `require()` takes its comparison as an argument, because `==` has to return a bool, and the solver needs to
  know by how much a condition is missed
- `block()` puts a name before all that a function makes. An error in a built-in block is reported at the
  author's own line

## Tests

- `crates/lang/tests` has small designs with known answers, and pairs of a right design and one mistake
- `crates/cli/tests/trials` has whole designs. The comment at the top of each says what has to come out. For
  a wrong answer from practice, add the design with the right answer
- `crates/cli/tests/command.rs` reads the written files back and measures them
