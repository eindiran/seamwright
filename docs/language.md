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
   customer in North America

Errors stop an export. Warnings do not, but read them: they often point at a real mistake.
A passing check does not prove that a design can be sewn, so walk through the printed
instructions as if you were sewing it.

## Numbers

Every length needs a unit: `10 * mm`, `2.5 * cm`, `0.5 * inch`. Angles use `deg`, fabric
weights use `gsm`, and `4 * pct` is the plain number 0.04.

`sum`, `min`, `max`, `sqrt`, `hypot`, `sin`, `cos`, `tan`, and `atan2` work on them. `+`, `-`,
and comparisons need the same unit on both sides.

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

`marks` prints places and lines inside the shape, for snaps, pockets, straps, and folds. Steps
can refer to them by name:

```python
panel(..., marks = {
    "snap": (11 * cm, 10 * cm),
    "strap": [(4 * cm, 12 * cm), (7 * cm, 12 * cm)],
})
```

A piece is one cut copy. Make one for every copy that is cut, and `mirrored = True` for the
other half of a left and right pair. Seams and steps use pieces: `outer.right` is an edge,
`outer.right.length` its length, and `outer.right.part(0, 0.5)` its first half. `part()`
counts from the edge's own first point, whichever way a seam runs along it. Use
`outer.edge(name)` when the name is in a variable.

Edges cannot be named `name`, `length`, `part`, or `edge`.

## Seams

```python
seam("side", front.right, back.left, allowance = 10 * mm)
seam("base", front.base, back.base, allowance = 10 * mm, opening = (30 * pct, 70 * pct))
seam("cuff", sleeve.wrist, layer(cuff.top, ease = 0 * pct, allowance = 8 * mm), allowance = 10 * mm)
seam("rim", [front.top, back.top], [facing_f.top, facing_b.top], allowance = 10 * mm)
```

- A seam has two or more layers. A strap or zip tape caught in a seam is a third layer
- A layer is an edge, or a list of edges that follow each other along the seam. List every
  layer **from the same end** of the seam: the first edges of all layers meet
- The first layer lies right side up, and the others right side down: right sides together.
  Say `layer(edge, face = "up")` for a layer that lies the other way
- With right sides together, the right edge of one piece meets the left edge of another copy
  that is not mirrored
- Layers have to be equally long. `ease = 4 * pct` says that a layer is meant to be 4 percent
  longer than the first one
- Layers are stacked in the order in which they are listed, the first at the bottom
- An edge that meets different pieces along its length needs a seam for each part:
  `front.left.part(0, 0.4)`, then `front.left.part(0.4, 1)`
- `opening` is the part left unsewn for turning, as fractions of the whole seam
- `kind` is `"plain"`, `"french"`, `"flat_felled"`, `"lapped"`, or `"bound"`. It changes the
  instructions only. Binding is not added to the cutting list

Every edge of every piece needs a seam or a finish:

```python
hem([front.top, back.top], depth = 15 * mm, folds = 2)
finish(strap.end, "raw", allowance = 5 * mm)      # or "serged", "bound"
```

A hem adds `depth * folds` of fabric outside the drawn edge, which is where the last fold ends
up. Each hem, serged, or bound edge needs a `work()` step. A raw edge does not, so use `"raw"`
with `allowance = 0 * mm` for interfacing, and for a strap that is folded into itself: draw
the strap at its full unfolded width, mark the fold lines, and describe the folding in a
`manual()` step.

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

`steps()` may be called more than once. Every seam is sewn once, every opening is closed, and
work that ends up with nothing open has to be turned first.

## Requirements

State what the user asked for, measured on the drawn edges. Do not repeat the formula that
drew them.

```python
require("finished height", front.right.length, equals = height)
require("room for a hand", total_length([front.top, back.top]), at_least = 20 * cm)
```

`within` is the allowed miss, 0.5 mm unless you say otherwise.

## What the checks do not know

- Whether a seam can be reached under the presser foot at that point
- How thick layers add up, and how fabric drapes or stretches
- Shrinkage, which is recorded but not added. Wash the fabric before cutting
- Anything written in `manual()`, and whether it agrees with the other steps
- Straps, snaps, zips, and binding that are not pieces. List what to buy for the user
