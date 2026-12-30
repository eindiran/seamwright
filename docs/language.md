# Language reference

<!-- epistem:ignore doc-size: language reference, looked up by function, with one entry for each -->

A design file is a program in [Starlark](https://github.com/bazelbuild/starlark/blob/master/spec.md): Python
syntax without `while`, classes, exceptions, and imports. It describes a product from the shape to the work:

- A **panel** is a flat shape, drawn on the sewing line
- A **piece** is one copy of a panel that is cut from fabric
- A **seam** joins edges of pieces, and a **finish** is what happens to an edge that is in no seam
- The **steps** are the order of work
- A **requirement** is a condition that the finished product has to meet

The examples below continue each other, and make a small bag. Names are texts, and each is used once. In a signature, the
arguments after `*` are given by name.

## Numbers

| Name | Is |
| --- | --- |
| `mm`, `cm`, `m`, `inch` | Units of length |
| `deg` | The unit of angles |
| `pct` | 0.01, so `4 * pct` is the plain number 0.04 |
| `pi` | 3.14159... |

A file that gives more lengths in `inch` than in `cm` and `m` gets its cut list, steps, and requirements in inches.
Findings are always in millimeters.

Every length and angle needs its unit. Numbers with units add, compare, multiply, and divide, and a unit applies
to a whole list.

```python
width, height = 36 * cm, 40 * cm
half = width / 2
places = [8, 28] * cm
```

| Function | Returns |
| --- | --- |
| `sum(numbers)`, `min(...)`, `max(...)`, `abs(x)` | As in Python |
| `a // b`, `a % b` | How many times one length fits into another, as a whole number for `range()`, and what is left |
| `sqrt(x)`, `hypot(a, b)` | Square root, and the length of the diagonal |
| `sin(angle)`, `cos(angle)`, `tan(angle)` | Plain numbers |
| `atan2(y, x)` | The angle of the direction (x, y) |
| `total_length(edges)` | The combined length of a list of edges |

## Design

### design

`design(name)`

Names the product. The name is the title of the PDF and the start of every file name.

```python
design("small bag")
```

### assumed

`assumed(name, value, *, reason)`

Returns `value`, and lists it for the user to confirm. Use it for every number that the user did not give.

```python
sa = assumed("seam allowance", 1 * cm, reason = "usual for a bag")
```

### material

`material(name, *, construction, usable_width, thickness, stretch, one_way = False, color, assumed)`

A fabric, batting, felt, or leather. Leave out what is not known: the checks that need it are skipped.

| Argument | Meaning |
| --- | --- |
| `construction` | `"woven"`, `"knit"`, `"nonwoven"` (felt, batting, interfacing), or `"leather"`. Required |
| `usable_width` | Width of the fabric without its selvages. Pieces have to fit across it |
| `thickness` | Of one layer, with its pile. Without it, bulky seams are not rated |
| `stretch` | How far it stretches, along the grain and across it: `(10 * pct, 40 * pct)`, or one number |
| `one_way` | `True` for a pile or a print with an up, which is y on every panel |
| `color` | For drawings, such as `"#c9b48a"` |
| `assumed` | Where these numbers come from, when the user did not give them. It is listed like `assumed()` |

The properties can be read, such as `canvas.thickness` and `jersey.stretch[1]`.

```python
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.6 * mm, assumed = "typical 10 oz canvas")
cotton = material("cotton", construction = "woven", usable_width = 110 * cm, thickness = 0.25 * mm)
batting = material("batting", construction = "nonwoven", usable_width = 150 * cm, thickness = 3 * mm)
```

## Shapes

### panel

`panel(name, *, points, edges, fabric = None, marks = {}, darts = {}, pleats = {}, fold = None)`

A flat shape. Draw it on the **sewing line**, without seam allowance, as seen from the right side of the fabric. y
runs along the lengthwise grain.

This is the long form, for a shape that is known by its points. [`outline()`](#outline) draws most shapes with less.

| Argument | Meaning |
| --- | --- |
| `points` | Name to place `(x, y)` |
| `edges` | Name to `line()`, `arc()`, `bend()`, or `curve()`. List them **counterclockwise**, each from the point where the last one ended |
| `marks` | Name to a place `(x, y)`, or to a list of places for a line. They are printed on the pattern |
| `darts`, `pleats` | Name to `dart()` or `pleat()` |
| `fold` | The name of a straight edge along y. The panel is drawn as a half, and is mirrored at this edge |
| `fabric` | For the pieces that name none of their own |

An edge cannot be named `name`, `length`, `part`, `at`, `edge`, `corner`, `distance`, `darts`, or `pleats`.

On a folded panel, names get `_r` at larger x and `_l` at smaller x: `side_r`, `tip_l`. An edge that ends at the fold
is one edge across it, and keeps its name. A mark is doubled even where it touches the fold, so draw a line across the
fold on a panel without one. The fold is no edge of the piece.

```python
flap_shape = panel(
    "flap",
    fabric = canvas,
    points = {"top": (0 * cm, 12 * cm), "low": (0 * cm, 0 * cm), "side": (9 * cm, 4 * cm), "corner": (9 * cm, 12 * cm)},
    edges = {
        "round": bend("low", "side", leave = "right", arrive = "up"),
        "side": line("side", "corner"),
        "hinge": line("corner", "top"),
        "center": line("top", "low"),
    },
    marks = {"snap": (0 * cm, 3 * cm)},
    fold = "center",
)
```

### outline

`outline(name, path, *, fabric = None, start = (0, 0), marks = {}, darts = {}, pleats = {}, fold = None)`

A panel whose edges are drawn one after the other, counterclockwise. It saves naming and placing the points, and takes the
other arguments of `panel()`.

```py
canvas = material("canvas", construction = "woven")
apron = outline(
    "apron",
    [
        go("hem", right = 36 * cm, round = 6 * cm),
        go("side", up = 58 * cm),
        go("armhole", to = (14 * cm, 86 * cm), leave = "square", arrive = "up"),
        go("top", x = 0 * cm),
        go("center"),
    ],
    fold = "center",
)
```

### go

`go(name, ...)`

An edge of an outline, from where the last one ended. It is straight unless something below makes it a curve. The last edge
needs no end, and leads back to the start.

| Argument | Meaning |
| --- | --- |
| `right`, `left`, `up`, `down` | How far it goes |
| `x`, `y`, `to` | Where it ends: at this x, at this y, or at the place `(x, y)` |
| `angle` | Its direction, from the right, with `by` for how far, or with an `x` or `y` to reach |
| `leave`, `arrive`, `full`, `length` | Make it a `bend()` |
| `bulge` | Makes it an `arc()` |
| `round` | The radius of the corner at its end. The round edge between `hem` and `side` is `hem_side` |
| `cut` | Cuts a square out of the corner at its end, for a box: a length, or one along each edge. The new edges are `hem_side_1` and `hem_side_2` |
| `notch` | `(place, width, depth)` of a notch with its middle at a place on the edge, or a list of them. A negative depth is a tab. The edge `hem` becomes `hem_1`, `hem_in_1`, `hem_end_1`, `hem_out_1`, and `hem_2` |

The point between `hem` and `side` is `hem_side`, for `corner()` and `distance()`. Only corners of straight edges can be
round or cut.

### offset

`offset(name, panel, by, *, but = None)`

The same shape with its outline moved outward, or inward with a negative length, such as a lining that is a little smaller.
The names stay. `but` has edges that stay where they are, by their names. Darts are drawn after it, on a panel without any.

### split

`split((name, name), start, end, *, cut = "cut")`

Cuts a panel in two along the line between two places on its edges, for a yoke or a panel in two colors. The first name is for
the part above the line, or at the left of an upright one. Both parts get the new edge `cut`. A part that is cut again
needs another name for the next one, such as `cut = "waist"`:

```py
load("@blocks/shapes.star", "rectangle")
canvas = material("canvas", construction = "woven")
skirt = rectangle("skirt", canvas, 40 * cm, 60 * cm)
yoke, lower = split(("yoke", "lower"), skirt.left.at(12 * cm), skirt.right.at(-12 * cm))
flared = spread("flared", lower.bottom, lower.cut, by = 15 * cm)
```

### facing_of

`facing_of(name, edges, depth)`

A band inside a panel along one or several of its edges, for a neckline or an armhole. Its edges keep their names, also those
of the parts of their neighbors, and the new one is `inner`. Cut its piece `mirrored`, unless it is symmetric. Sew it to the
edges that it follows, and `turn(through = facing.inner)` folds it to the inside.

### spread

`spread(name, edge, opposite, *, by)`

A shape that is wider by a length along one edge, and as wide as before along the one across from it: a flared skirt, or a
sleeve with a gathered cap. A pair of lengths is for both edges. The edges beside them keep their lengths, and the middle its
grain. The two are single edges, or lists in the order of the outline. It opens to three quarters of a circle at
most: make a full one of several panels.

### line

`line(from, to)`

A straight edge between two named points.

### arc

`arc(from, to, *, radius)` or `arc(from, to, *, bulge)`

Part of a circle, up to a quarter of it. `bulge` is how far it rises over the straight line between its ends. It goes
outward, and inward with a negative radius or bulge.

### bend

`bend(from, to, *, leave = "smooth", arrive = "smooth", full = 0.4)` or with `length` in place of `full`

A curve by the directions at its ends. Use it for armholes, necklines, and other free shapes.

| Argument | Meaning |
| --- | --- |
| `leave`, `arrive` | The direction in which the curve starts and ends, along the outline: `"smooth"` runs on from the neighboring edge, `"square"` is square to it, or `"up"`, `"down"`, `"left"`, `"right"`, or an angle from the right, such as `100 * deg` |
| `full` | How far it keeps these directions, as a share of the straight distance. 0.4 is about a circle for a quarter turn, and 0 is straight. A pair is for the two ends |
| `length` | Makes the curve this long instead, such as `back.armhole.length`, without a `free()` |

### curve

`curve(from, control_1, control_2, to)`

A cubic Bezier curve. The control points are places `(x, y)`. `bend()` is easier to get right.

### dart

`dart(edge, *, at, width, depth, tip, straight = False)`

A wedge on an edge that is sewn shut. Draw the edge as if there were no dart.

| Argument | Meaning |
| --- | --- |
| `at` | The middle of the dart on the edge: a length, or a fraction from its first point |
| `width` | How much of the edge the dart takes away |
| `depth` or `tip` | How far it goes square into the panel, or the place of its tip. Give one of them |
| `straight` | `True` keeps a side seam with one dart straight when it is sewn. Else the edge is trued into one curve, as at a waist |

The edge is shorter by `width` from then on. Its length, its parts, and its seams skip the dart.

### pleat

`pleat(edge, *, at, depth, to = None, toward = "down")`

Fabric that is folded onto itself at an edge. Draw the panel at its flat size. The visible fold comes to lie where the
other end of what is taken up was.

| Argument | Meaning |
| --- | --- |
| `at` | Where the hidden fold lies, in the middle of what is taken up: a length, or a fraction of the edge. The pleat takes `depth` of the edge on each side of it. It can reach to an end of the edge, which hides a seam behind it, and it can touch the next pleat |
| `depth` | From the visible fold to the hidden one. The edge gets shorter by twice as much |
| `to` | The opposite edge, for folds that are held at both ends, such as those of a face mask. In a skirt they hang free: leave it out |
| `toward` | Where the visible fold points, as the panel is drawn: `"up"`, `"down"`, `"left"`, or `"right"` |

### piece

`piece(name, panel, fabric = None, *, mirrored = False)`

One cut copy of a panel. Make one for every copy, and set `mirrored` for the other half of a left and right pair. The
shell, the lining, and the batting of one shape are pieces of one panel: `piece("lining", shape, cotton)`.

```python
flap, flap_under = piece("flap", flap_shape), piece("flap_under", flap_shape)
```

| Expression | Is |
| --- | --- |
| `flap.hinge`, `flap.edge("hinge")` | An edge |
| `flap.hinge.length` | Its length |
| `flap.hinge.part(0, 0.5)` | Its first half, counted from the edge's own first point |
| `flap.hinge.middle`, `flap.hinge.at(2 * cm)` | Places on it, also as a share of its length. A negative one counts from its end |
| `flap.corner("side_r")` | The angle inside the panel at a point |
| `flap.distance("top", "snap")` | The straight distance between two points or marks |
| `flap.darts`, `flap.pleats` | Lists of their seams, for `sew()` |

### from_edge

`from_edge(edge, distance)`

The place at a distance from an edge, square into the piece. It lies across from the middle of the edge, or from a place on
it: `from_edge(front.top.at(5 * cm), 2 * cm)`. `sew_on()` puts the near side of a pocket there, and `attach()` an end of a strap.

### edges

`edges(piece, *, but = None, backward = False, like = None)`

All edges of a piece in order, for `hem()` and `finish()`, or for a seam that passes several pieces. `but` leaves out one
or several, and the list starts after them. `backward` lists them the other way around, for the layer of a seam that lies
face down. The list starts with the same edge then, so that edge has to be symmetric. A mirrored piece is turned around
already, and needs no `backward`.

`like` takes edges of a like piece, and gives those that lie on them when both lie right sides together, in the same order:
`edges(back, like = [front.side, front.round])`.

### rim_of

`rim_of(edge)`

The rim that an edge lies on: all edges that run on from it around an opening of the work, over the seams that are made so
far. The upper rim of a tube is `rim_of(front.top)`, whatever pieces it has.

- A rim is taken wherever a list of edges is: `hem(rim, ...)`, `turn(through = rim)`, `total_length(rim)`
- `rim.length` is its length, and `rim.edges` the list
- A `seam()` of two rims, or of a rim and a whole piece such as a base, finds out how they lie on each other

## Seams

### seam

`seam(name, *layers, but = None, allowance, kind = "plain", opening = None, open_for = None, caught = [])`

Sews two or more layers along one line. A layer is a piece, a rim, an edge, a list of edges that follow each other, or a
`layer()` of one of them.

- **Pieces** of one shape, or of like ones, are sewn all around, or `but` for the edges with these names on the first
  piece: `seam("around", front, back, but = "top", allowance = sa)`. The edges that lie on each other are found, and
  need no order
- **Rims** go around together: `seam("top", rim_of(shell.front.top), rim_of(lining.front.top), allowance = sa)`. They need
  no order either: their corners meet. Rims without corners start at the edges that name them
- List every layer of edges **from the same end** of the seam: the first edges of all layers meet. A single edge needs no
  direction: the way that its layer faces decides which of its ends meets which
- The first layer lies at the bottom with its right side up, and the others lie on it with their right side down. So
  the right edge of one piece meets the left edge of another
- All layers have the same length, except for their `ease`
- An edge that meets different pieces along its length needs a seam for each `part()`

| Argument | Meaning |
| --- | --- |
| `allowance` | Fabric beside the seam |
| `kind` | `"plain"`, `"french"`, `"flat_felled"`, `"lapped"`, or `"bound"`: raw edges with binding around them, and an allowance of 0 |
| `opening` | The part that stays unsewn at first, to turn the work or for a zip: the place of its middle and its width, `(front.bottom.middle, 10 * cm)`, or two places, or two shares of the seam. Keep it between two corners |
| `open_for` | Why an opening is never closed, such as `"the cord"` |
| `caught` | Ends of straps between the layers, each with the place of its middle: `[(handle.start, front.top.at(8 * cm))]`, or a length along the seam |

The layers of a French seam lie as for its second row, and its allowance is for both rows. The layers of a lapped seam
lie with their right sides up and the last one on top, sewing line on sewing line. So they overlap by both of their
allowances: for an overlap of 2 cm, each has 1 cm.

Places on a seam count from the first point of the first edge that you list.

```python
load("@blocks/shapes.star", "rectangle")

body = rectangle("body", canvas, width, height)
inside = rectangle("inside", cotton, width, height)
front, back = piece("front", body), piece("back", body)
lining_front, lining_back = piece("lining_front", inside), piece("lining_back", inside)

seam("flap", flap, flap_under, but = "hinge", allowance = sa)
seam("around", front, back, but = "top", allowance = sa)
seam("lining", lining_front, lining_back, but = "top", allowance = sa, opening = (lining_front.bottom.middle, 12 * cm))
```

### layer

`layer(edges, *, face, ease = 0, allowance)`

A layer of a seam that needs more than its edges.

| Argument | Meaning |
| --- | --- |
| `face` | Where its right side points: `"up"` or `"down"` |
| `ease` | `4 * pct` makes it 4 percent longer than the first layer, to be eased in. Above 10 percent it is gathered, or the first layer is stretched, when that is a rib or another fabric that gives so far. `-15 * pct` makes it shorter, to be stretched itself |
| `allowance` | An allowance of its own |

What a seam catches between two pieces, such as a flap, is turned first, and its two layers lie face down and face up.

```python
handle = strap("handle", fabric = canvas, width = 3 * cm, length = 50 * cm)
gap = (width - flap.hinge.length) / 2 / width
seam("top_front", front.top, lining_front.top, allowance = sa, caught = [(handle.start, places[0]), (handle.end, places[1])])
seam("top_back_1", back.top.part(0, gap), lining_back.top.part(1 - gap, 1), allowance = sa)
seam("top_back_2", back.top.part(gap, 1 - gap), layer(flap.hinge, face = "down"), layer(flap_under.hinge, face = "up"), lining_back.top.part(gap, 1 - gap), allowance = sa)
seam("top_back_3", back.top.part(1 - gap, 1), lining_back.top.part(0, gap), allowance = sa)
```

### hem

`hem(edges, *, depth, folds = 2)`

Folds edges over and stitches them. The fabric for the folds is added outside the drawn edge.

### finish

`finish(edges, kind, *, allowance = 0)`

Any other end of an edge that is in no seam: `"raw"`, `"serged"`, or `"bound"`.

Every edge of every piece needs a seam, a hem, or a finish. All but raw ones need a `work()` step. Batting and felt that
no seam holds stay as they are cut, and need none.

```python
pocket = piece("pocket", rectangle("pocket", canvas, 16 * cm, 14 * cm))
hem(pocket.top, depth = 2 * cm)
hem(edges(pocket, but = "top"), depth = 1 * cm, folds = 1)
```

## Straps, cords, and zips

### strap

`strap(name, *, fabric or bought, width, length, fold = "in_four", ends = "open", allowance = 1 * cm, held_by = None)`

A strap, belt, or tie, with its finished size. The strip to cut follows from it, and so does the piece with its name.

| Argument | Meaning |
| --- | --- |
| `fabric` or `bought` | A material, or the name of a bought tape: `bought = "cotton webbing"` |
| `length` | Without what a seam catches, which is added |
| `fold` | `"in_four"`: four layers, stitched along both sides. `"tube"`: two layers, sewn and turned. `"none"`: one layer as it is cut, for leather, where it is the default, and felt |
| `ends` | Of a strap of fabric: `"open"` for an end that disappears in a seam, or `"closed"` for one that shows or is sewn on. A pair for the start and the end |
| `allowance` | Of a tube |
| `held_by` | What holds a strap that is not sewn on, such as `"the two rings"` |

`handle.start` and `handle.end` are its ends. They are caught in a seam, or sewn on with `attach()`.

### cord

`cord(name, bought = "cord", *, diameter, length)`

### elastic

`elastic(name, bought = "elastic", *, width, length)`

A cord or an elastic for `thread()`. An elastic is usually 75 to 95 percent as long as the hem that it gathers.

### zipper

`zipper(name, *, width = 24 * mm, allowance = 7 * mm, length = None)`

A zip that two seams hold by its sides, each between a fabric and its lining. `width` includes the tape. `length` is that of
the zip to buy, which has to be longer than the seams at it. Without it, the cut list says how long. For a zip in the opening
of one seam, use `insert_zip()`.

`left` and `right` are its sides, and `visible` is the width that shows. Both seams list the fabric first, then the side
of the zip, then the lining, and take their allowance from the zip. A seam across an end of the zip lists the pieces on
both sides of it, such as `[gusset_front.low, gusset_back.low]`, and that width is counted between them. The instructions
say when to open it, so that the work can be turned:

```py
load("@blocks/shapes.star", "rectangle")
canvas = material("canvas", construction = "woven")
front, back, lining_front, lining_back = [piece(n, rectangle(n, canvas, 20 * cm, 8 * cm)) for n in ["front", "back", "lining_front", "lining_back"]]
closure = zipper("closure")
seam("zip_front", front.top, closure.left, lining_front.top)
seam("zip_back", back.top, closure.right, lining_back.top)
```

### closure

`closure(name, what, one, other, *, meet = None, apart = None, lap = None, size = None)`

Two halves on two pieces that hold the finished work closed, such as a snap, a button, or a hook and loop tape. `what` is what
to buy, in words.

| Argument | Meaning |
| --- | --- |
| `one`, `other` | Where each half goes: `from_edge(front.top, 5 * cm)`, or the piece with a mark or a place, `(front, "snap")`. The piece on top comes first, with the buttonhole or the hook side |
| `meet` | An edge of each piece that lie on each other when the work is closed, such as `(flap_lining.hinge, front.top)`. With it, a warning tells when the halves miss each other |
| `apart` | How far these edges stay apart, with the right sides facing each other: the depth of a bag that a flap goes over |
| `lap` | For two right sides that point up, how far the first piece lies over the second one, such as the fronts of a coat |
| `size` | Of a tape or a patch, along the edges and across them |

The halves are printed on their patterns. `attach(snap)` sets both, and `attach(snap.one)` and `attach(snap.other)` one each,
for a half that disappears under a lining.

## Steps

### steps

`steps(list)`

The order of work. A second call goes on where the first one stopped. Every step but `manual()` takes `note = "..."`,
which is added to the instructions.

| Step | Does |
| --- | --- |
| `sew(seam)` | Sews a seam, a dart, or a pleat. A list, such as `sew(front.darts)`, makes a step for each |
| `close(seam)` | Closes the opening of a seam |
| `insert_zip(seam, *, what = "zip")` | Sews a zip into the opening of a seam. A lining has an opening of the same length there, with `open_for = "the zip"`, and is sewn to the tape by hand in a `manual()` step |
| `work(edges)` | Works the hem or the finish of edges, in one go |
| `press(on)`, `topstitch(on)` | Presses, or stitches along, a seam or edges |
| `turn(through)` | Turns the work right side out, through an open seam, a `zipper()`, or edges that are still open |
| `insert(piece, *, into)` | Puts finished work into other work, by one piece of each: a lining into its shell |
| `stack(pieces)` | Lays pieces on each other, the lowest first, and bastes them |
| `stitch(piece, along)` | Stitches through a piece and all that it lies on: along a mark that is a line, such as the divider of a pocket, or in rows for quilting, as `parallel(8 * cm, 45 * deg)` makes them. A list has several |
| `sew_on(piece, *, onto, at, edges)` | Stitches a finished piece flat onto another one. `at` is `from_edge(front.top, 5 * cm)`, or the place of its point (0, 0), or a mark. The piece is not turned: for a pocket that is upside down on its panel, draw it with the mouth at the bottom |
| `attach(what, *, to, at)` | Stitches a strap or one end of it onto a mark, or an end to a place, which gets a mark. A text is hardware that is set there, such as `"rivet"`. A `closure()` needs no `to` and `at`. A strap goes along a mark that is a line, which is the middle of the strap: all of it, or an end of a webbing that leaves the piece as a handle at the last place of the line. A stuffed limb is sewn on by hand |
| `thread(what, *, through)` | Pulls a cord or an elastic through hems |
| `stuff(through, what, *, size = None)` | Fills the work with what `what` names. A pad that keeps its form has a `size` `(width, height)` |
| `manual(text)` | Anything else, in your words. No check looks at it |

- Straps are made before the first step
- Sew what is flat first: hems, pockets, and topstitching before the seams that close a tube around them
- A seam comes after those that it crosses. A limb is turned before a seam catches it
- Work that goes around a hole, such as a ring or a lined vest, is turned before its last seam closes the way around
- The work ends right side out, and as one thing or as a pair, such as two mitts
- Padding that is not `"nonwoven"`, such as fleece, is the last layer of a seam that is turned
- `seamwright plan FILE` proposes an order for the steps that are there, and adds those that are missing: seams, hems, turns,
  and closings. It writes pieces by their names, and changes no file

```python
steps([
    work(pocket.top),
    work(edges(pocket, but = "top")),
    sew_on(pocket, onto = front, at = from_edge(front.bottom, 12 * cm), edges = edges(pocket, but = "top")),
    sew("flap"),
    turn(through = flap.hinge),
    sew("top_front"),
    sew("top_back_1"), sew("top_back_2"), sew("top_back_3"),
    sew("around"),
    sew("lining"),
    turn(through = "lining"),
    close("lining"),
    insert(lining_front, into = front),
    attach("rivet", to = front, at = from_edge(front.right.at(-3 * cm), 2 * cm)),
])
```

### smock

`smock(piece, grid, count, *, at = None, lines = None, repeat = None)`

A step that draws points of a flat piece together, a few at a time, so that it gets smaller and stands up in folds. The lines
are printed on the pattern.

| Argument | Meaning |
| --- | --- |
| `grid` | The size of a square of the grid |
| `count` | How often the pattern repeats, across and up. A honeycomb repeats after two squares each way |
| `at` | The lower left corner of the smocked part. Without it, the part lies in the middle of the piece |
| `lines`, `repeat` | A pattern of your own: lists of places on the grid that are drawn together, and how many squares it takes until it repeats, such as `lines = [[(0, 0), (1, 1)], [(1, 2), (0, 3)]], repeat = (2, 4)`. Without them it is a honeycomb, which gets half as wide |

`flat_width` and `flat_height` are the size of the part before, and `width` and `height` the largest one that it can have
after. Draw the piece as large as it is before, and give its layer in a seam the difference as `ease`. That counts from the
first layer, so a smocked edge cannot be sewn to a gathered one: put a band between them.

```py
cotton = material("cotton", construction = "woven", usable_width = 140 * cm)
yoke = piece("yoke", outline("yoke", [go("low", right = 30 * cm), go("a", up = 12 * cm), go("high", x = 0 * cm), go("b")], fabric = cotton))
skirt = piece("skirt", outline("skirt", [go("hem", right = 58 * cm), go("a", up = 60 * cm), go("high", x = 0 * cm), go("b")], fabric = cotton))
folds = smock(skirt, 2 * cm, (14, 3), at = (1 * cm, 47 * cm))
taken_up = folds.flat_width - folds.width
seam("waist", yoke.low, layer(skirt.high, ease = taken_up / yoke.low.length), allowance = 1 * cm)
hem([yoke.a, yoke.b, yoke.high, skirt.a, skirt.b, skirt.hem], depth = 1 * cm)
steps([folds, sew("waist"), work([yoke.a, yoke.b, yoke.high, skirt.a, skirt.b, skirt.hem])])
```

## Conditions

### require

`require(name, value, *, equals or at_least or at_most, within)`

Something that has to be true of the product. Measure it on the edges, so that a slip in the drawing shows. `within` is
the allowed miss: 0.5 mm, 0.5 degrees, or 0.001 for a plain number unless you give it.

```python
require("finished height", front.right.length, equals = height)
require("room for a folder", front.top.length, at_least = 33 * cm)
```

### free

`free(name, *, start, between = None)`

A number that the solver finds, so that every requirement is met and the layers of every seam have the same length.
`between` is a pair of limits. Give each unknown a condition or a preference that decides it. The file runs with many
trial values: do not add or drop a seam or a requirement depending on one.

### prefer

`prefer(name, value, *, equals or at_least or at_most, within)`

Decides what the requirements leave open, and never overrides one.

```py
cap = free("cap height", start = 12 * cm, between = (6 * cm, 20 * cm))
slope = free("slope", start = 20 * cm)
require("the cap fits the armhole", hypot(cap, slope), equals = 24 * cm)
prefer("an easy sleeve", cap, equals = 14 * cm)
```

For a curve that runs on smoothly over a seam, require `front.corner("tip") + back.corner("tip")` to equal `180 * deg`.
[top.star](../examples/top.star) solves a whole sleeve.

## Sizes

### sizes

`sizes(names, *, base, assumed, measurement = [...], ...)`

Makes the design in several sizes. The file runs once for each, and `size.chest` is the value for the current one. List
the sizes from small to large, and each measurement with one value for each size. `assumed` says where the numbers come
from, when the user did not give them.

```py
size = sizes(["S", "M", "L"], base = "M", chest = [88, 96, 104] * cm, sleeve = [58, 60, 62] * cm, assumed = "a common size chart")
quarter = (size.chest + 12 * cm) / 4
print(size.name, quarter)
```

Each size gets its own patterns, and a picture shows the smallest one unless you name another. The base size is solved
first, and its neighbors start from its answer.

## Blocks

A block is a function that makes part of a design. `load(file, name, ...)` reads it from a file beside the design or in a
folder below, or from the built-in files:

| File | Function | Makes |
| --- | --- | --- |
| `@blocks/shapes.star` | `rectangle(name, fabric, width, height, marks = {})` | A panel with the edges `bottom`, `right`, `top`, `left` |
| | `circle(name, fabric, radius)` | A panel with the edges `ne`, `nw`, `sw`, `se` |
| `@blocks/copies.star` | `pair(name, shape, fabric = None)` | A left and a right piece. The right one is cut turned over |
| | `row(name, pieces, right = "right", left = "left", allowance = 1 * cm, kind = "plain")` | Sews pieces side by side: the edge `right` of each to the edge `left` of the next. Returns `seams`, `steps` |
| | `ring(...)`, as `row()`, and `opening = None` | Sews the last piece to the first one as well, such as the sides of a bag or the gores of a hat. The opening is in the last seam |
| | `grid(name, rows, allowance = 0.25 * inch)` | Sews rectangles to rows, and the rows to each other. The lowest row comes first |
| `@blocks/strips.star` | `strip(name, along, width, fabric)` | A strip that is sewn to edges from end to end. `width` can be a list for where the edges begin and end, with 0 for a point. Returns `strip`, its edges `near` and `far` in the order of `along`, `start`, `end` |
| | `gusset(name, one, other, width, but, fabric, allowance = 1 * cm)` | A strip between two like pieces, around all edges but those that `but` names. Returns the same, `seams`, and `steps` |
| `@blocks/solids.star` | `tray(fabric, width, length, height, allowance = 1 * cm, kind = "plain")` | An open box from one piece with cut corners: a fitted sheet or a cover. Returns `tray`, `corners`, `rim`, `steps` |
| | `box(fabric, shape, height, lid = False, parts = 1, allowance = 1 * cm, opening = None)` | A base of any shape with a wall around it, in several parts for a narrow fabric. Returns `base`, `walls`, `lid`, `last` (the seam at the lid, or else at the base), `rim`, `steps` |
| | `cone(fabric, across, height, top = 0 * mm, allowance = 1 * cm, opening = None)` | A hat, or with a `top` that is open a lampshade or the brim of a hat. `height` is upright, not along the slope. Returns `cone`, `side`, `rim`, `upper_rim`, `steps` |
| | `ball(fabric, across, gores = 6, allowance = 6 * mm, opening = None)` | A ball of gores. Returns `gores`, `last`, `steps` |
| `@blocks/bag.star` | `bag(fabric, width, height, depth, opening = None, allowance = 1 * cm)` | One layer of a bag with a flat base. Returns `front`, `back`, `base`, `steps` |
| | `line_with(shell, lining, caught_front = [], caught_back = [], allowance = 1 * cm)` | Joins two bags at the top. Returns all steps |
| `@blocks/pocket.star` | `patch_pocket(fabric, onto, at, width, height, mouth = 2 * cm, turn_in = 1 * cm, marks = {})` | A hemmed pocket. `at` is the place of its lower left corner. Returns `pocket`, `steps` |
| | `flap(fabric, onto, at, width, height, allowance = 1 * cm)` | A flap that is sewn on along its upper edge. `at` is the place of its lower left corner when it is closed. Returns `outer`, `under`, `steps` |

### block

`block(name, function, ...)`

Calls a function, and puts `name` before the names of all that it makes, so that a function can be used twice. In the
example, the piece `front` of the block is named `shell_front`.

```py
load("@blocks/bag.star", "bag", "line_with")

canvas = material("canvas", construction = "woven", usable_width = 145 * cm)
shell = block("shell", bag, canvas, 22 * cm, 15 * cm, 6 * cm)
lining = block("lining", bag, canvas, 22 * cm, 15 * cm, 6 * cm, opening = (30 * pct, 70 * pct))
steps(line_with(shell, lining))
```

In a block of your own, take the fabric and the finished sizes as arguments, put its requirements inside, and return the
pieces and the steps with `struct(front = front, steps = [...])`. A file that is loaded makes nothing by itself.

The `opening` of a solid is the width of a gap in its last seam. To line one, make it twice and sew the rims to each other:

```py
load("@blocks/shapes.star", "circle")
load("@blocks/solids.star", "box")

canvas = material("canvas", construction = "woven", usable_width = 145 * cm)
round = circle("round", canvas, 10 * cm)
shell = block("shell", box, canvas, round, 18 * cm)
lining = block("lining", box, canvas, round, 18 * cm, opening = 10 * cm)
seam("rim", shell.rim, lining.rim, allowance = 1 * cm)
steps(shell.steps + lining.steps + [
    sew("rim"),
    turn(through = lining.last),
    close(lining.last),
    insert(lining.base, into = shell.base),
])
```

## Recipes

**Cord in a hem.** Hem the opening, and leave a gap for the cord in the side seam where the hem is:
`opening = (91 * pct, 99 * pct), open_for = "the cord"`. Then `work()` the hem, and `thread()` the cord. An elastic around a
waist goes in through a gap in the hem itself: say so in the note.

**Batting.** Loose batting has the finished size. Lay it on a wrong side before the
work is closed: `stack([pad, front])`. Batting that a seam holds is its first or last layer.

**Quilting.** `stack([backing, batting, top])`, and then `stitch(top, parallel(10 * cm, 45 * deg))` before the edge is bound.
The rows go over all that is sewn to `top`, one of them through its middle, and are printed on the pattern or the layout. Two
angles in a list make diamonds. In the seams of a patchwork, it is `topstitch(seam)`.

**Patchwork.** `grid("top", rows)` sews it. The edge all around is `rim_of(rows[0][0].bottom)`. The picture and the PDF show
the layout.

**Quilt or pot holder.** Make every piece a layer of one `"bound"` seam with an allowance of 0, the backing first:
`seam("edge", back, batting, top, kind = "bound", allowance = 0 * mm)`.

**Limb of a toy.** Sew two layers, turn them through the open end, and stuff them through it. Then a seam of the body
catches the end, or `attach([arm.top, arm_under.top], to = body, at = "shoulder")` sews it on by hand.

**Trousers.** Draw the front and the back of a leg with the side seam at the left of both. One leg is the front as drawn and
the back `mirrored`, and the other leg the front `mirrored` and the back as drawn. Sew the sides and the inseams of both
legs, turn one leg right side out, and sew the crotch in one line: `[back_left.crotch, front_left.crotch]` to
`[back_right.crotch, front_right.crotch]`.

**Piping.** Draw a strip as wide as the way around the cord plus one allowance. Make it the middle layer of the seam, with
`face = "up"`, and fold it around the cord in a `manual()` step before.

**Interfacing.** Cut it as a piece with raw edges, and lay it on with `stack([front, interfacing], note = "fuse it")`.
