# Architecture

## Goals

- An agent can turn a conversation into a pattern, find its own mistakes, and fix them
- Seams, materials, and the order of work are part of the model, along with the outlines
- The same design file gives the same patterns on every run
- A lengths-must-match rule is stated once, and the solver finds the numbers that meet it

Out of scope: a graphical editor, and predicting how a fabric drapes.

## Terms

| Term | Meaning | Mechanical CAD equivalent |
| --- | --- | --- |
| Panel | A flat shape on the sewing line, with named points and edges | Part, sheet-metal flat |
| Dart | A wedge that is sewn shut and stays on the piece | Pie cut, closed by a weld |
| Piece | One cut copy of a panel, possibly mirrored | Part instance |
| Seam | Two or more layers of edges sewn along one line | Mate and weld symbol |
| Finish | What happens to an edge that is in no seam: hem, raw, serged, bound | Edge break callout |
| Trim | A strap, belt, tie, or cord, sewn from a strip or bought | Hardware, bar stock |
| Unknown | A number that the solver finds | Undriven sketch dimension |
| Requirement | A condition on the finished product | Driving dimension, inspection dimension |
| Step | One operation in the order of work | Routing sheet line |
| Input | A number from the user, a measurement, or an assumption | Configuration parameter |
| Pattern | A printed shape, shared by pieces whose cut lines and notches agree | Flat pattern drawing |

## Stages

```mermaid
flowchart LR
    Source["design.star"] -->|"lang"| Design["Design: plain numbers"]
    Design -->|"solve: misses"| Trial["Trial values"]
    Trial -->|"run again"| Source
    Design -->|"check"| Report["Diagnostics, assumptions, instructions"]
    Design -->|"cut_patterns"| Cut["Cut lines, notches, seam letters"]
    Cut -->|"draw"| Drawing["Drawing in millimeters"]
    Style["style.toml"] -->|"Look"| Drawing
    Drawing --> Files["SVG, PNG, PDF"]
```

- Data flows one way. No stage changes the output of an earlier one, and every file is written
  from the same `Drawing`, so they cannot disagree
- `Design` holds the source position of each item. Later checks report it
- Every stage runs from the start on each change. The MCP server keeps the last checks of files that did
  not change (`Memory` in `job.rs`), and nothing else is cached
- A `Design` always holds plain numbers. The solver changes them by running the file again
- Errors stop an export. Warnings do not

## Language

[language.md](language.md) is the guide for authors, and `seamwright guide` prints it.

- A design file is Starlark, evaluated in Rust. It cannot reach the network, or read files other than
  with `load()`: from its own folder, or from the built-in blocks. Evaluation stops at fixed limits on work, memory, and call depth. The limits catch
  runaway designs. They are no sandbox for hostile code
- Points and edges are named by the author. Nothing is addressed by index, so an edit does not
  silently move a reference to another edge
- `require()` takes its comparison as an argument, because Starlark requires `==` to return a
  bool, and the solver needs to know by how much a condition is missed
- `given`, `measured`, and `assumed` record where each number came from. The report lists the
  assumed ones, so that the agent can put them to the user
- The `starlark` crate has a large dependency tree. Only `lang` depends on it

## Blocks

- `Loader` in `crates/lang` reads each file once per solve, because the solver runs a design many times.
  A loaded file that makes pieces is refused: it would make them in no design
- `block()` pushes a name onto the draft's scope, and every function that names something adds it. Steps
  look for a seam in the innermost scope first
- An error in a built-in block is reported at the author's own line, found on the call stack
- The built-in blocks are taken from the examples, and a test compares their cut lines

## Seams

- All layers of a seam list their edges from the same end, so matching ends are visible in the
  source. The direction along each edge follows from which side of the layer faces up and
  whether the piece is mirrored (`Seam::is_reversed`)
- Each layer has its own ease and allowance. Ease is a ratio to the first layer
- Notches, joints, lengths, and the solver follow a layer through one description of it, `Path`
  in `crates/kernel`
- Notches are placed at matching fractions of all layers, and where a seam starts or stops
  inside an edge. A joint in one layer is marked on the layers where it does not show
- Pieces that share a pattern can have different seams at the same edge, so the pattern prints a
  letter for each piece

## Darts and folds

`crates/kernel/src/draft.rs` turns what an author draws into a whole panel before anything else
sees it, so checks and the solver have no rules of their own for either.

- A dart is two more edges of the outline, its legs, with a seam between them. The edge it sits on
  is split. `Panel::chains` keeps the author's name for the parts, and messages use it
- Closing a dart turns its edge by the dart's angle. The edge keeps its ends, its corners, and its
  place at the dart by default, so the turn stays in it as a curve. With `straight`, the edge moves
  outward at the dart and the turn goes into the corners. A waist needs the first and a side seam the
  second, and both are drawn as lines, so the author chooses
- The cut line across a dart is the image of the edge beside it, mirrored at the leg and at the
  dart's fold line. `Mouth` in `crates/kernel` decides which way the dart is pressed, for the cut
  line and for the instructions: down at a side, and otherwise toward the center
- In a hem, the legs are folded back and forth like the hem, so that it lies flat on the piece
- A pleat is a dart whose tip lies on the edge. One that runs across the piece has two ends, and a
  step folds both
- A half on a fold is unfolded. It is halved again for printing, when both halves are cut and
  marked alike

## Straps, cords, and stuffing

- A trim has finished sizes. One of fabric is also a piece, with a panel that `lang` works out from
  the width, the fold, and the ends. Its long edges have the finish `Inside`, which needs no work
- A seam holds the ends of trims that it catches, each at a fraction of its length. The end gets the
  seam's allowance, and every layer gets the marks. The layers do not have to be split for it
- The weight of stuffing rests on a guess of the volume: 0.6 of a ball with the surface of its form

## Sizes

- A design with `sizes()` runs, solves, and is checked once for each size. `Design::sizes` has the table
  and says which size a design is. Nothing in the kernel stretches a pattern from one size to another
- The base size is solved first. The others follow outward, each from its neighbor's answer, so that a
  range has one kind of answer. A single size is solved through the same neighbors, and comes out the
  same as in the whole range
- `SizeRange` in `crates/cli` holds the sizes that were asked for. A `Nest` is one pattern in all of
  them. Texts that differ in numbers only are joined into one (`merge.rs`)
- Words and letters on a nested pattern are placed for its smallest size, so that they lie inside all

## Making

- `handle.rs` rates each step in the state that the work has before it, played through by the same `Work`
  as the order checks. The result is a list of obstacles, and a step without one is natural to sew
- What fits is measured against a `Machine`. What is difficult is a rule of thumb, named at its constant
- A line of stitches is open, flat around one piece, or round a tube. A seam is a ring when any of its
  layers is round. What closed each tube is found by leaving out one seam at a time
- `surface.rs` measures around a tube and to its openings, straight across the pieces and from piece to
  piece at places along the seams. The way around passes no place that lies much deeper than where it
  starts. Work whose opening is much wider or narrower than that way lies flat there
- `spread.rs` follows the cloth away from a stitch, over the seams, to the edge of the work. What does not
  fit between the needle and the pillar makes a roll, whose size is compared with the opening
- `hem.rs` rates hems on curves and in corners
- The expected ratings of known steps are a table in `crates/lang/tests/handling.rs`. Whole designs in
  `crates/cli/tests/trials` say what a check has to find. A wrong answer from practice is added there first

## Film

- `ring.rs` in the kernel samples the outlines so that the layers of a seam have points at the same
  places. `scene.rs` writes them for Blender with the steps, their text, and their rating
- The scripts in `crates/cli/blender` are part of the program. `steps.py` acts each step out on `play.py`,
  which moves the pieces and collects frames. `stage.py` draws them. Only `stage.py`, `film.py`, and the
  triangulation in `work.py` use Blender, which runs as a separate process. seamwright works without it
- Work that can be spread flat is laid, folded, and opened out stiffly. Other work goes through `cloth.py`,
  where the points that a seam holds are one point. Blender's own cloth crumples a small piece
- What is stuffed or has no open edge in the end, such as a toy or a bag with a lining, is shown in its
  finished form at every step (`bodies.py`). Sewn up step by step, its errors would add up. `form.py` gives
  each point a place whose distances are as long as the ways along the cloth (multidimensional scaling), and
  `cloth.py` blows the form up. Two sheets of one outline, as in a mat, stay flat, or folded at a curve
- Turning is a motion toward the mirror image, with the deepest part first. Patches and batting ride on
  their piece. Batting that a seam holds is no layer of the form
- The scripts use Blender's API (GPL). They are separate files, and MIT is compatible
- After each step the cloth is checked for strain, sharp folds, each open seam, and pieces that go through
  each other, and a step whose picture may be wrong is named. The finished work is also checked for wrong
  sides. When there is a doubt, `film.py` plays the steps in two other ways and keeps the best
- Ratings come from lengths on the flat pieces. Cloth that is simulated has no part in them, because the
  lengths explain nearly all steps of known difficulty. `cloth.py` knows no contact, and would need it

## Agents

- `job.rs` has what the command and the MCP server do with a design. `main.rs` prints it, and `mcp.rs`
  returns it as tools. A design with errors is a result, and a tool error means that the tool could not work
- Blender stops when its call is canceled or the client goes away. A computer makes one film at a time

## Style

- `crates/cli/styles/studio.toml` is the default look and the list of every setting, with its
  explanation. The code has no defaults of its own. Another style is laid over it
- A look changes no line that is cut or sewn. The kernel does not know about it
- Fonts are the system's, or a file. The SVG holds letters as outlines, and the PDF embeds the
  letters it uses, so both look the same on a machine without the font
- Paper is white: the PDF darkens colors that are too light for it, and leaves colored areas out
  unless the style asks for them. A picture for a screen has larger letters than paper
- Titles, letters, and grain lines are put where they cover nothing and cross no border between two
  pages (`room.rs`). Patterns that fit on one page share it
- The PDF's drawing of a step is flat, and needs no Blender. `lay.rs` puts the pieces on each other along
  the seam, or beside each other where the seam is round or curves, and `figure.rs` draws them

## Solver

`free()` in a design makes an unknown. The solver runs the design file with trial values and
compares the misses of its conditions: the requirements, and the layer lengths of every seam. A
run takes a fraction of a millisecond, so slopes come from differences between runs. This way
every function of the language works with an unknown, and no second, symbolic form of the
geometry is needed.

- Conditions are met by damped least squares (Levenberg-Marquardt) inside the unknowns' limits.
  Misses are scaled by what is allowed. When the author's start does not lead to an answer, eight
  others spread over the limits are tried
- Preferences come second. Each step moves along directions that change no condition, and is
  then pulled back onto the conditions, so a preference never costs a requirement
- Directions with no effect on any condition or preference give the unknowns that nothing decides
- A failed solve keeps the best attempt. It is solved again without the limits, to name one that is
  in the way. If that does not help, conditions are left out in turn until a smallest set remains
  that contradicts itself. The set is tried once more from many starts, and when it can be met after
  all, the report names the conditions of which any one can go
- A run that fails, or that changes the list of conditions, counts as a step in a wrong direction

## Checks

Each check has a stable code (`Code` in `crates/model`), a message, a source position, and a
suggested change where one is known.

| Group | Checks |
| --- | --- |
| Structure | Undefined names, open, clockwise, or self-crossing outlines, bad edge runs |
| Seams | Layer lengths against ease, allowances that do not hold, pieces of one shape that do not lie on each other, corners that seams tear apart, twisted boxes, two seams that turn a piece around against each other, an edge that runs on where its partner jumps, edges that follow each other but are not joined, left and right pieces that are not sewn in as mirror images, edges in no seam and without a finish, finishes that a seam covers, edges used twice |
| Cutting | Edges without length, pieces narrower than their allowance, allowances that overlap, marks outside their panel, pieces wider than the fabric |
| Straps and stuffing | Straps that hang over a seam, lie in its opening, over a corner, or on each other, or are held at one end only, tunnels that are too narrow or have no way in, elastic that does not hold, straps used before they are made, work stuffed before it is turned or with an open edge |
| Order | Seams never sewn or sewn twice, seams that cross a dart or a seam that is not sewn yet, work before its seam, turning with no way out, limbs that a seam catches inside out, batting that does not fit or comes too late, work that ends inside out or in several parts |
| Solver | Limits in the way, conditions that contradict each other, unknowns that nothing decides |
| Finished size | Requirements |
| Children | Small parts and long cords, when `for_age` gives the age of the child, and padding in the bed of a baby |
| Sizes | Measurements that go up and down, sizes with other pieces or steps, patterns that jump while the measurements grow evenly |

The order checks play the steps through on a record of what is sewn, closed, joined, and still has
its right sides inside. Two pieces make a pocket when their seams go around more than 135 degrees, or
more than 100 where both pieces turn the same way, as at the tip of a triangle. Pleats can be folded
after a seam across them, when every layer has the same ones.
A piece that every seam holds between two others is a flap, and does not count as an opening. What the
outer layers of a seam only catch is a form of its own (`form_of`), which is turned and stuffed apart.

## Planned

Lines of quilting, and then DXF for pattern software.

## Tests

| Layer | Method |
| --- | --- |
| Geometry | Known answers, and offsets of random convex shapes that keep their distance |
| Solver | Problems built backward from a known answer, contradictions, limits, and designs that fail at some values. The lengths of a solved garment are measured again by a separate script |
| Checks | An example is broken in one way per case, and only the matching code may come back |
| Exports | The PDF and SVG are read back by other crates and measured, including the calibration square and the step between pages. The SVG's lines are compared with stored ones |
| Agents | Fresh agents get the tool and a customer's message, without the source |
| Garments | Small designs with patterns worked out by hand |
| Physical | The calibration square is measured on paper, then a sample is sewn |

## Open questions

- How a seam goes on over the end of a zip, as at the side of a boxed bag. Today it starts or stops there
- How a piece that covers only part of a seam is written, such as a pocket. Today the seam is split
  into parts
- Whether stretch fabrics need negative ease in the solver or only in the inputs
- How ease is spread along a seam. Today it is even, and a set-in sleeve wants it near the peak
