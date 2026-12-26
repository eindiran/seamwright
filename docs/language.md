# Writing a design file

A design file says what the pieces of a sewn product are, how they join, in which order, and
what has to be true of the result. It is Starlark: Python syntax without `import`, `while`,
classes, `try`, or file access. Type annotations and format specs such as `{x:.1f}` do not
work either. Use `fmt(x, "cm", 1)`.

Work in this loop:

1. Write the file, and mark every number as given, measured, or assumed
2. `seamwright check design.star`, and fix the first error. Later ones often follow from it
3. `seamwright render design.star -o design.png`, and look at the picture
4. Put the listed assumptions to the user
5. `seamwright export design.star -o out` for the SVG and the PDF. Add `--paper letter` for a
   customer in North America, and `--style own.toml` for other colors, fonts, or boxes. Start that
   file from what `seamwright style` prints

Errors stop an export. Warnings do not, but often point at a real mistake. A passing check does
not prove that a design can be sewn: walk through the printed instructions.

## Numbers

Every length needs a unit: `10 * mm`, `2.5 * cm`, `0.5 * inch`. Angles use `deg`, fabric
weights use `gsm`, and `4 * pct` is the plain number 0.04. `sum`, `min`, `max`, `sqrt`, `hypot`,
`sin`, `cos`, `tan`, and `atan2` work on them.

```python
width = given("finished width", 22 * cm, source = "user message")
strap = measured("strap width", 38 * mm, source = "photo, scaled by the coin")
depth = assumed("base depth", 6 * cm, reason = "no depth was given")
```

Each returns its value. The report lists every `assumed` number.

## Materials

```python
canvas = material(
    "canvas",
    construction = "woven",             # or knit, nonwoven, leather
    origin = assumed_from("typical 10 oz canvas"),
    usable_width = sourced(145 * cm, given_by("shop listing")),
    mass = 340 * gsm,
    thickness = 0.6 * mm,
    shrinkage = (3 * pct, 2 * pct),     # warp, weft
)
```

`origin` applies to each property that is not wrapped in `sourced()`. The third kind of origin
is `measured_from()`. `stretch` and `one_way = True` are optional too. Leave out what is not
known.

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

`marks` prints places and lines inside the shape, for snaps, pockets, straps, and folds:

```python
panel(..., marks = {"snap": (11 * cm, 10 * cm), "strap": [(4 * cm, 12 * cm), (7 * cm, 12 * cm)]})
```

A piece is one cut copy. Make one for every copy that is cut, and `mirrored = True` for the
other half of a left and right pair. Seams and steps use the edges of pieces:

| On a piece | Is |
| --- | --- |
| `outer.right`, `outer.edge(name)` | An edge |
| `outer.right.length` | Its length |
| `outer.right.part(0, 0.5)` | Its first half, from the edge's own first point, whichever way a seam runs |
| `outer.distance("top_l", "bottom_r")` | The straight distance between two points |

These words, `corner`, and `darts` cannot be names of edges.

### Darts

```python
front_shape = panel(..., darts = {
    "waist_dart": dart("waist", at = 45 * pct, width = 25 * mm, depth = 9 * cm),
    "bust": dart("side", at = 14 * cm, width = 3 * cm, tip = (12 * cm, 22 * cm)),
})
steps([sew(d) for d in front.darts])     # front = piece("front", front_shape)
```

- Draw the edge as one line, as if there were no dart. `at` is the dart's middle on it, as a
  length or a fraction from the edge's first point. `depth` goes square into the panel
- Sewn, the dart makes the edge shorter by `width`. `front.waist` is the sewn edge without the
  dart: its `length`, `part()`, seams, and finishes leave the dart out
- The legs are made equally long, the edge is bent to run on smoothly over the sewn dart, and the
  cut line gets the peak that the folded dart needs
- Each piece gets a seam for each dart, `"front.waist_dart"`. Only the step is yours to write
- A dart has one tip. For a dart with two, split the panel at its widest place

### Cutting on a fold

Draw one half, and name its center edge, which has to be straight along y:
`panel("front", ..., fold = "center")`.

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
  bottom. A strap or zip tape caught in a seam is a third layer
- A layer is an edge, or a list of edges that follow each other along the seam. List every
  layer **from the same end** of the seam: the first edges of all layers meet
- A seam that crosses other seams passes through several pieces. For an armhole, start at the
  underarm and list both layers from there: `[back.armhole, front.armhole]` over the shoulder,
  and `[sleeve.cap_back, sleeve.cap_front]` over the peak. The other armhole then starts with
  the front, because its sleeve is mirrored
- The first layer lies right side up, and the others right side down: right sides together. The
  right edge of one piece then meets the left edge of another copy that is not mirrored. Say
  `layer(edge, face = "up")` for a layer that lies the other way
- Layers have to be equally long. `ease = 4 * pct` makes a layer 4 percent longer than the first
- An edge that meets different pieces along its length needs a seam for each `part()`
- `opening` is the part left unsewn for turning, as fractions of the whole seam
- `kind` is `"plain"`, `"french"`, `"flat_felled"`, `"lapped"`, or `"bound"`, and changes the
  instructions. Layers of a lapped seam all lie right side up unless you say otherwise. Binding
  is not added to the cutting list
- Notches are added by themselves: along long seams, at the ends of an opening, where a seam
  starts or stops inside an edge, and where a crossing seam meets a smooth edge, such as the peak
  of a sleeve

Every edge of every piece needs a seam or a finish:

```python
hem([front.top, back.top], depth = 15 * mm, folds = 2)
finish(strap.end, "raw", allowance = 5 * mm)      # or "serged", "bound"
```

A hem adds `depth * folds` of fabric outside the drawn edge, which is where the last fold ends
up. Each hem, serged, or bound edge needs a `work()` step. A raw edge does not, so use `"raw"`
with `allowance = 0 * mm` for interfacing, and for a strap that is folded into itself: draw it
unfolded, mark the fold lines, and describe the folding in a `manual()` step.

## Steps

```python
steps([
    sew("side"),
    sew("base"),
    turn(through = "base"),              # or an edge that is still open
    close("base"),
    work(front.top),                     # sews the hem or finish of an edge
    press("side", note = "toward the back"),
    topstitch("side"),
    fuse(interfacing, onto = flap_outer),
    manual("Attach the snap 2 cm below the rim"),
])
```

`steps()` may be called more than once. Work that ends up with nothing open has to be turned first.

## Requirements

State what the user asked for, measured on the edges. Do not repeat the formula that drew them.

```python
require("finished height", front.right.length, equals = height)
require("room for a hand", total_length([front.top, back.top]), at_least = 20 * cm)
```

`within` is the allowed miss. It starts at 0.5 mm, 0.5 degrees, or 0.001 for a plain number.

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

- Every `require()` and the layer lengths of every seam are conditions. Do not repeat a seam's
  lengths in a `require()`
- `prefer()` takes the same arguments. It decides what the conditions leave open and never
  overrides one
- Give each unknown a condition or a preference that decides it. An `at_least` or `at_most` that
  is already met decides nothing. The report warns about an unknown that is left open
- Among several answers, the solver takes one near the `start`
- The file is run many times with trial values. Do not add or drop a seam or a requirement
  depending on an unknown

When a solve fails, the report names the limit or the conditions in the way. `render` draws the
best attempt.

### Smooth lines across a seam

`front.corner("tip")` is the angle inside a panel at one of its points. Two panels make a smooth
line across the seam between them when their corners add up to 180 degrees:

```python
require("smooth at the shoulder", front.corner("tip") + back.corner("tip"), equals = 180 * deg)
```

To get there, put the first control point of each curve square to the seam.

## What the checks do not know

- Whether a seam can be reached under the presser foot at that point
- How thick layers add up, and how fabric drapes or stretches
- Shrinkage, which is recorded but not added. Wash the fabric before cutting
- Anything written in `manual()`, and whether it agrees with the other steps
- Straps, snaps, zips, and binding that are not pieces. List what to buy for the user
