# Making it

This page adds to `seamwright guide`. `check` rates every step for a sewing machine, in the state that
the work has at that point. What it says nothing about is natural to sew.

- **Impossible** steps are warnings with the code `cannot-sew`. They cannot be done in this way on this
  machine
- **Difficult** steps are listed below the instructions. They work with care, by hand, or with a trick
- `instead` is another way, most often another order. Try it first: sewing flat before a tube is closed
  makes most difficult steps natural

| Rated | Measured |
| --- | --- |
| Rings: a cuff, a rim, a sleeve in a closed armhole, a round base, a zip in a closed pouch | The way around, against the free arm and the foot |
| Layers that curve against each other in a ring | How far they part over the length of the foot |
| Hems on curves and in corners | How much the allowance has to stretch or bunch up |
| Thickness of seams, hems, strap ends, and of a `stack()` whose note says that it is quilted | Layers at the thickest place, with crossing seams pressed open, and the folded end of a zip |
| Patches, straps, and topstitching inside a tube | The way around the tube there, and the way to its nearest opening |
| Topstitching, quilting lines, and patches on large work | The roll of fabric to the right of the needle, against the opening of the machine |
| A base with corners that closes a tube | What stands up beside the needle, and turns with it |
| Turning, also of a strap or a limb | The gap, against all that goes through it, pulled together to a bundle. Work of 40 cm and more needs a hand to reach in |
| Stuffing | The gap: two fingers for a small form, and a hand for a large one |
| Patches with a small curve | Its radius |

Two properties of a `material()` count here:

- `thickness`: without it, thickness, rolls, and most gaps are not rated. Under the foot, leather counts double, and
  batting that is thicker than 1.5 mm counts at 35 percent
- `stretch`: without it, the fabric counts as firm. A knit is pulled over the arm, takes on a curve, and
  is folded over at a neckline

`--machine home` is the default, and `--machine industrial` has a table and no free arm. For your own,
save `seamwright machine > mine.toml`, measure it, and pass `--machine mine.toml`.

The limits of what fits come from the machine. The limits of what is difficult are rules of thumb.

## Seeing it

`seamwright film design.star -o out` has [Blender](https://www.blender.org) act the steps out. It writes
a picture of each step, `finished.png`, and `steps.mp4`, and for work that stands also `side.png` and
`above.png`. Where a seam covers a layer or a strap, `05-between.png` shows it before, and `05.png` the
seam. `--no-film` leaves the film out, and takes seconds.

- Look at the pictures before you hand a design over: a piece that is sewn on upside down, or work that
  stays inside out, is easier to see than to read
- The right side of a fabric has the full color, and its wrong side is pale. A step that is not natural
  to sew has its rating below it
- `the picture of step N may be wrong` is about the picture. `check` decides about the design
- The cloth shows how the pieces lie. It is no fitting: it has no weight and no body in it, and folds of
  thick fabric look like thin ones
- A toy stands on its limbs, or as its largest piece is drawn. `on_top(left.back)` names the edge that is
  on top instead
- The picture of a turning step shows the work on its way
- What only a `manual()` says is not acted out

## Cut by a service, or drawn on in another program

`seamwright export design.star -o out --dxf parts` writes a DXF for each shape to cut, and `parts.csv` with
the fabric, the count, and the size of each. All sizes are written, and `--sizes M` takes one.

- A file has one closed outline and nothing else, in millimeters at true size, with the allowance. No piece
  is halved on a fold, and what is cut turned over has a file of its own. Notches are left out
- The fabric lies with its right side up and its grain along +y. Tell the service
- Shapes are for washed fabric. A warning names each fabric that shrinks

`--dxf garment` writes one file for a garment CAD program, with all sizes. Each piece is a block, and its
lines are on numbered layers: 1 cut line, 7 grain, 8 marks and notches, 14 sewing line, 15 names. The base
size also has its notches as points on layer 4. The layers follow ASTM D6673, and the file was not checked
against that standard or in such a program. It has no grading rules, so another program cannot make more
sizes from it.

Both are DXF release 12. Its polylines are read by [Inkscape](https://inkscape.org) and
[FreeCAD](https://www.freecad.org), and not by [OpenSCAD](https://openscad.org).

## Not rated

- Steps by hand, such as `close()`, sewing a limb or a bow onto a stuffed toy, and what `manual()` says
- Slippery or stretching fabric, and turning at corners inside a tube
- Lines of quilting that no seam lies under, and layers that hang into the way, such as the lining of a
  skirt
- Whether a zipper foot gets past a pull or a corner
