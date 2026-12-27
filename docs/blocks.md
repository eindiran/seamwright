# Blocks

This page adds to `seamwright guide`. A block is a function that makes part of a design: its panels,
pieces, seams, and requirements. Some come with the tool, and you can write your own.

```python
load("@blocks/bag.star", "bag", "line_with")          # comes with the tool
load("parts/flap.star", "flap")                       # a file beside the design, or in a folder below

shell = block("shell", bag, fabric = canvas, width = 22 * cm, height = 15 * cm, depth = 6 * cm)
lining = block("lining", bag, fabric = cotton, width = 22 * cm, height = 15 * cm, depth = 6 * cm,
               opening = (30 * pct, 70 * pct))
steps(line_with(shell, lining))
```

`seamwright blocks` lists the built-in files with their functions, and `seamwright blocks bag` prints
one. To change more than its arguments allow, save it beside the design and load that copy.

## Names

- `block("shell", bag, ...)` calls `bag(...)`, and puts `shell_` before the names of all that it makes.
  Its piece `front` is `shell_front`, so a design can use a block twice
- Without `block()`, call the function as any other, `bag(fabric = canvas, ...)`. The names stay as they
  are, which works once
- The names of edges, points, darts, and marks do not change: `shell.front.top`
- In a block, `sew("base")` means the block's own seam `base`. Outside, it is `sew("shell_base")`
- Make a mirrored pair in one block. Two blocks have two panels, and print two patterns

## Patches

`sew_on()` stitches a finished piece flat onto a panel: a pocket, a flap, a label. The blocks in
`@blocks/pocket.star` use it.

- `at` is where the point (0, 0) of the piece's panel lies on the other panel, or the name of a mark
  there. The pattern shows the piece there
- `edges` are stitched down. The others stay open, such as the mouth of a pocket
- Hem the piece and sew its own seams first. Sew it on while the panel is a single layer
- A panel that is cut on a fold is printed whole when only one side has a patch

## Toys

`@blocks/toy.star` has parts of a stuffed animal, and `seamwright examples dinosaur` uses all of them.

- `gusset()` makes a belly or the top of a head that is as long as the edges of the sides, part by part
- `limbs()` makes a left and a right one that are sewn, turned, and stuffed before the body holds them
- `points()` makes spikes or teeth, and `eyes()` two patches
- A curve that has to be as long as an edge needs no `free()`. With `lean = (a, b)`, the numbers of
  millimeters that it goes to the side for each one up at its ends, `up = rise(across, length = edge.length,
  lean = lean)` is its height. Its control points are `(a * up / 3, up / 3)` and
  `(across - b * up / 3, up * 2 / 3)`, seen from its start

## Writing one

```python
# parts/flap.star
def flap(fabric, width, height, allowance = 10 * mm):
    """A flap of two layers that is turned through its upper edge. Returns `outer`, `under`, and `steps`."""
    shape = panel("shape", fabric = fabric, ...)
    outer, under = piece("outer", shape), piece("under", shape)
    around = seam("around", [outer.right, ...], [under.left, ...], allowance = allowance)
    require("finished height", outer.right.length, equals = height)
    return struct(outer = outer, under = under, steps = [sew(around), turn(through = outer.top)])
```

- A file that is loaded defines functions and values. It makes no pieces by itself
- Take the fabric and finished sizes as arguments. Return the pieces that a design joins or finishes,
  and the steps, which the design puts in order
- Put requirements into the block. They are checked for every design that uses it
- `free()` in a block is solved with the rest of the design
- Paths start at the folder of the design, also in a file that is loaded. They cannot lead out of it

An error inside a built-in block is reported at the line that calls it.
