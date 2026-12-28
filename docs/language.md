# Writing a design file

A design file says what the pieces of a sewn product are, how they join, in which order, and what
has to be true of the result. It is Starlark: Python syntax with `load()` for `import`, and without
`while`, classes, `try`, type annotations, or format specs. Use `fmt(x, "cm", 1)`.

Look at `seamwright blocks` first: part of the design may be there. Then work in this loop:

1. Write the file, and mark every number as given, measured, or assumed
2. `seamwright check design.star`, and fix the first error. Later ones often follow from it
3. `seamwright render design.star -o design.png`, and look at the picture
4. Put the listed assumptions to the user
5. `seamwright export design.star -o out` for the SVG, the PDF, and a JSON file for scripts. `--paper letter`
   is for North America, and `--style own.toml` for another look, from what `seamwright style` prints

Errors stop an export. Warnings do not, but nearly always point at a real mistake. Without errors the
check also prints the instructions: walk through them.

## Numbers

Every length needs a unit: `10 * mm`, `2.5 * cm`, `1.2 * m`, `0.5 * inch`. Angles use `deg`, fabric
weights use `gsm`, and `4 * pct` is the plain number 0.04. `sum`, `min`, `max`, `sqrt`, `hypot`,
`sin`, `cos`, `tan`, and `atan2` work on them.

Each of these returns its value, and the report lists the `assumed` ones:

```python
width = given("finished width", 22 * cm, source = "user message")
strap = measured("strap width", 38 * mm, source = "photo, scaled by the coin")
depth = assumed("base depth", 6 * cm, reason = "no depth was given")
```

## Materials

```python
canvas = material(
    "canvas",
    construction = "woven",             # or knit, or what does not fray: nonwoven (felt, batting), leather
    origin = assumed_from("typical 10 oz canvas"),
    usable_width = sourced(145 * cm, given_by("shop listing")),
    mass = 340 * gsm, thickness = 0.6 * mm, one_way = False,   # True for a pile or a print that has an up
    color = "#2e5d8a",                  # of its right side, for drawings and the film
    shrinkage = (3 * pct, 2 * pct),     # along the grain, across it
    stretch = (0 * pct, 5 * pct),       # the same way
)
```

`origin` applies to each property that is not wrapped in `sourced()`. The third kind of origin
is `measured_from()`. Leave out what is not known.

## Panels and pieces

A panel is a flat shape. Draw it on the **sewing line**, without seam allowance, with the right
side of the fabric facing you. y runs along the lengthwise grain. List the edges
**counterclockwise**, each starting at the point where the last one ended.

```python
flap = panel(
    "flap",
    fabric = canvas,
    points = {
        "bottom_l": (0 * mm, 0 * mm),
        "bottom_r": (width, 0 * mm),
        "top_r": (width, 12 * cm),
        "top_l": (0 * mm, 12 * cm),
    },
    edges = {
        "bottom": curve("bottom_l", (5 * cm, -3 * cm), (17 * cm, -3 * cm), "bottom_r"),
        "right": line("bottom_r", "top_r"),
        "top": line("top_r", "top_l"),
        "left": line("top_l", "bottom_l"),
    },
)
outer = piece("flap_outer", flap)
inner = piece("flap_inner", flap, mirrored = True)
```

| Edge | Draws |
| --- | --- |
| `line(from, to)` | A straight line between two named points |
| `arc(from, to, radius = 3 * cm)` | Part of a circle, up to a quarter. It bulges outward, or inward with a negative radius |
| `curve(from, (x, y), (x, y), to)` | A cubic Bezier with two control points |

`marks = {"snap": (11 * cm, 10 * cm), "divider": [(4 * cm, 0 * cm), (4 * cm, 12 * cm)]}` prints places and
lines inside the shape, for snaps, folds, and stitches.

A piece is one cut copy. Make one for every copy that is cut, and `mirrored = True` for the
other half of a left and right pair. Seams and steps use the edges of pieces:

- `outer.right` or `outer.edge(name)` is an edge, and `outer.right.length` its length
- `edges(outer)` lists all in the order of the panel, `edges(outer, but = "top")` from after the top to
  before it, and `backward = True` the other way around
- `outer.right.part(0, 0.5)` is its first half, from the edge's own first point, whichever way a
  seam runs
- `outer.distance("top_l", "bottom_r")` is the straight distance between two points or marks
- These words, `corner`, `darts`, and `pleats` cannot be names of edges

### Darts

```python
front_shape = panel(..., darts = {
    "waist_dart": dart("waist", at = 45 * pct, width = 25 * mm, depth = 9 * cm),
    "bust": dart("side", at = 14 * cm, width = 3 * cm, tip = (12 * cm, 22 * cm), straight = True),
})
```

- Draw the edge as one line, as if there were no dart. `at` is the dart's middle on it, as a
  length or a fraction from the edge's first point. `depth` goes square into the panel
- `front.waist` is the sewn edge, shorter by `width`. Its `length`, `part()`, and seams skip the dart
- The edge is trued into one smooth curve over the sewn dart. That suits a waist, but it leaves a
  straight side seam hollow by 1 to 2 cm
- `straight = True` is for a side seam: a `line()` with one dart is straight when sewn. The piece gets
  wider at the dart by about as much, and the corners at both ends of the edge open by some degrees
- A dart has one tip. For a dart with two, split the panel at its widest place. Write the steps
  yourself: `[sew(d) for d in front.darts]`

### Pleats

`pleats = {"p1": pleat("right", at = 4 * cm, depth = 12 * mm, to = "left", toward = "down")}` works
like `darts`. `depth` is from the visible fold to the hidden one, so the edge gets shorter by twice
as much: draw the panel at its flat size. `toward` is where the visible fold points, as drawn. With
`to`, the folds run across to that edge. `[sew(p) for p in front.pleats]` are its steps. They come
before a seam across the pleats, or after it when all of its layers are pleated alike.

### Cutting on a fold

Draw one half, and name its center edge, which has to be straight along y: `fold = "center"`.

- The piece is the whole, unfolded shape. Names get `_r` at larger x and `_l` at smaller x:
  `front.side_r`, `front.waist_dart_l`, `front.corner("tip_r")`. Points on the fold keep theirs.
  The wearer's right side is at smaller x on a front, and at larger x on a back
- An edge that ends at the fold is one edge across it: `front.hem` is the whole hem
- The half is printed when both sides are cut and marked alike, and the whole piece if not

## Seams

```python
seam("side", front.right, back.left, allowance = 10 * mm)
seam("base", front.base, back.base, allowance = 10 * mm, opening = (30 * pct, 70 * pct))
seam("cuff", sleeve.wrist, layer(cuff.top, ease = 0 * pct, allowance = 8 * mm), allowance = 10 * mm)
seam("rim", [front.top, back.top], [facing_f.top, facing_b.top], allowance = 10 * mm)
```

- A seam has two or more layers, stacked in the order in which they are listed, the first at the
  bottom. A flap or piping caught in a seam is a third layer. After turning, the two layers whose
  right sides lay on each other are outside
- A layer is an edge, or a list of edges that follow each other along the seam. List every
  layer **from the same end** of the seam: the first edges of all layers meet
- A seam that crosses other seams passes through several pieces. For an armhole, start at the
  underarm: `[back.armhole, front.armhole]` over the shoulder, and `[sleeve.cap_back,
  sleeve.cap_front]` over the peak. The other armhole starts with the front: its sleeve is mirrored
- The first layer lies right side up, and the others right side down: right sides together. The
  right edge of one piece then meets the left edge of another copy that is not mirrored. A lining or
  other half of a shape that is not symmetric has to be the mirrored one. Say
  `layer(edge, face = "up")` for a layer that lies the other way, such as a flap that is turned
- Batting that a seam holds is its first or its last layer, against a wrong side, and is listed like the
  fabric beside it: `seam("around", edges(pad), edges(front), edges(back, backward = True))`
- Layers have to be equally long. `ease = 4 * pct` makes a layer 4 percent longer than the first
- An edge that meets different pieces along its length needs a seam for each `part()`
- `opening` is the part left unsewn, for turning or for a zip, as fractions of the whole seam. They
  count from the first point of the first edge that you list, or from where a list of edges starts,
  with darts and pleats folded. `open_for = "the cord"` says why one is never closed
- `kind` is `"plain"`, `"french"`, `"flat_felled"`, `"lapped"`, or `"bound"`, and changes the
  instructions. Layers of a lapped seam all lie right side up unless you say otherwise
- For a quilt or a pot holder, make every layer a layer of one `"bound"` seam with
  `allowance = 0 * mm`. The backing comes first and lies right side down: `edges(back, backward = True)`
- `title = "the back, from the tail to the neck"` is what a person calls the seam. The instructions say
  it instead of the names of the edges. Notches are added by themselves

Every edge of every piece needs a seam or a finish:

```python
hem([front.top, back.top], depth = 15 * mm, folds = 2)    # adds depth * folds outside the drawn edge
finish(strap.end, "raw", allowance = 5 * mm)              # or "serged", "bound"
```
Each edge that is not raw needs a `work()` step. Interfacing and loose batting are raw with `0 * mm`.

## Steps

```python
steps([
    stack([back, batting, front], note = "quilt in lines 3 cm apart"),
    sew("side"), sew("base"), turn(through = "base"),    # or through an edge that is still open
    close("base"),                       # or insert_zip("base"). With a lining, see `guide trims`
    work([front.top, back.top]),         # sews the hem or finish of edges in one go
    press("side", note = "toward the back"), topstitch("side"),
    sew_on(pocket, onto = front, at = (4 * cm, 9 * cm), edges = edges(pocket, but = "top")),
    stitch(pocket, along = "divider"),   # one or more marks that are lines, through all layers
    fuse(interfacing, onto = flap_outer), embroider("a nose", on = front, at = "nose", thread = "black thread"),
    insert(lining, into = front),        # one tube into another, by one piece of each
    manual("Attach the snap 2 cm below the rim"),
])
```

`stack()` lists the lowest layer first. Batting that no seam holds has the finished size, and goes
against a wrong side before the work is closed: `stack([pad, front]), sew("around"), turn(...)`. Where
it is smaller on purpose, `bare_for = "the flap"` says what stays free. `at` is where (0, 0) of the
patch's panel lies on the other panel as it is drawn, or the name of a mark there. `insert()` puts a
lining that is inside out into a turned shell, a turned shell into its lining before the rim seam, or a
lining that is joined at the rim into its shell. A limb, collar, or flap between two other layers is not
turned with them: `turn()` it before that seam. A seam comes after those that it crosses. All ends as one
thing, or as a left and a right one. `design("cover", make = 2)` makes two alike, and `seamwright shop`
adds up several designs.

## Requirements

State what the user asked for, measured on the edges and not by the formula that drew them. `within` is
the allowed miss: 0.5 mm, 0.5 degrees, or 0.001 for a plain number by default.

```python
require("finished height", front.right.length, equals = height)
require("room for a hand", total_length([front.top, back.top]), at_least = 20 * cm)
```

## Numbers to solve for

`free()` makes a number that the solver finds. Use it where a length depends on a curve, such as
a sleeve cap that has to fit an armhole, and for what the user left open.

```python
cap = free("cap height", start = 12 * cm, between = (6 * cm, 20 * cm))
peak = free("cap peak, toward the front", start = 0 * cm, between = (-4 * cm, 4 * cm))

seam("armhole", [back.armhole, front.armhole], layer([sleeve.cap_back, sleeve.cap_front], ease = 3 * pct), allowance = 10 * mm)
require("peak at the shoulder", sleeve.cap_back.length, equals = back.armhole.length * 1.03)
prefer("an easy sleeve", cap, equals = 14 * cm)
```

- Every `require()` and the layer lengths of every seam are conditions. `prefer()` takes the same
  arguments, decides what the conditions leave open, and never overrides one
- Give each unknown a condition or a preference that decides it, which an `at_least` or `at_most` that is
  already met does not. Among several answers, the solver takes one near the `start`
- Do not add or drop a seam or a requirement depending on an unknown: the file runs with many trial values
- When a solve fails, the report names what is in the way, and `render` draws the best attempt

### Smooth lines across a seam

`front.corner("tip")` is the angle inside a panel at one of its points. For a smooth line across the
seam between two panels, require `front.corner("tip") + back.corner("tip")` to equal `180 * deg`, and
put the first control point of each curve square to the seam.

## What the checks do not know

- How fabric drapes, and whether a stretch garment fits. State that yourself:
  `require("goes over the hip", waist * (1 + knit.stretch[1]), at_least = hip)`
- Anything written in `manual()`, which moves nothing in the pictures either
- Snaps and buckles. Put them on the shopping list with `buy("snap", count = 1)`, and check with
  `front.distance("snap", "top_l")` that both halves meet

More pages: `seamwright guide trims` (straps, elastic, zips, bows, stuffing), `sizes`, `blocks`, and `making`.
