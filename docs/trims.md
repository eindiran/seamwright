# Straps, cords, zips, bows, and stuffing

This page adds to `seamwright guide`. All sizes here are finished ones. The tool works out the
strips to cut and what to buy.

## Straps, belts, and ties

```python
handle = strap("handle", fabric = canvas, width = 3 * cm, length = 60 * cm)
belt = strap("belt", fabric = wool, width = 4 * cm, length = 95 * cm, ends = ("square", "pointed"))
webbing = strap("webbing", bought = "cotton webbing", width = 25 * mm, length = 1.2 * m)
```

Names are shared with pieces, so a strap needs a name of its own.

| Argument | Says |
| --- | --- |
| `fold` | `"in_four"`: four layers, stitched on both sides, with cut edges inside. `"tube"`: two layers, sewn right sides together and turned. The default is `"in_four"`, or `"tube"` with shaped ends |
| `ends` | `"open"`, `"square"`, `"pointed"`, or `"slanted"`, for both ends or as a pair of (start, end). The default is open, for an end that disappears in a seam |
| `allowance` | Of a tube. The default is 10 mm |
| `across` | `True` cuts the strip across the fabric. Along the grain, a long strap decides how much fabric to buy |

`length` leaves out what is caught in a seam. That is added to the strip, or to the length to buy. What lies
under the stitches of `attach()` is not added: make the strap longer by about its width for each such end.
A fabric strap that is not caught needs closed ends, or a `finish()` of `belt.start` and
`belt.end`. Put `handle.steps` where the strap is made, before it is used.

There are four ways to use one:

```python
# An end, or both, between the layers of a seam. Places are the middle of the strap, from the first
# point of the first edge that you list, or from where a list of edges starts.
# Both ends in one place make a loop.
seam("top", front.top, lining.top, allowance = 10 * mm,
     caught = [(handle.start, 9 * cm), (handle.end, width - 9 * cm)])

# Stitched onto a mark of a panel
attach(webbing.start, to = front, at = "strap")

# All of it along a mark that is a line, such as hook and loop tape. The middle of it lies on the line
hook = strap("hook", bought = "hook tape", width = 20 * mm, length = 84 * cm)
attach(hook, to = flap_lining, at = "closing")

# On its own, such as a belt
steps(belt.steps)
```

Cords and elastics can be `caught` too, such as the ear loops of a mask. The marks are added to every
layer. In a `"bound"` seam, `caught` makes the loop of a pot holder, on a side or at a corner. Add
bought buckles, rings, and snaps with `buy()`.

## Cords and elastic in a tunnel

```python
string = cord("drawstring", "cotton cord", diameter = 5 * mm, length = 110 * cm)
waist = elastic("waist", width = 20 * mm, length = 64 * cm)

hem([front.top, back.top], depth = 25 * mm, folds = 1)
steps([work([front.top, back.top]), thread(waist, through = [front.top, back.top],
                                           note = "through a gap of 5 cm in the hem")])
```

The hem is the tunnel, and has to be deep enough for all that goes through it. An elastic is shorter
than its tunnel, usually 75 to 95 percent of it, and gathers it. Around a tube there is no way in:

- End a side seam below the hem
- Or leave a gap in a side seam where the hem is: with a hem 2 cm deep at the end of a seam of 20 cm,
  `opening = (91 * pct, 99 * pct), open_for = "the cord"`
- Or say in the `note` where the gap or the eyelets are

For a shell and a lining in one hem, put the edges of both into `hem()`, one `work()`, and
`through`, and say in the note of `work()` that both are folded toward the lining. A tunnel between
two rows of stitching, away from the edge, is not modeled: draw the rows as `marks`, put the cord on
the list with `buy()`, and write the steps with `manual()`.

## Zips

Between a fabric and its lining, two seams hold a zip by its sides, `left` and `right`:

```python
closure = zipper("closure")          # a nylon zip, number 3: width = 24 * mm with its tape, allowance = 7 * mm
side = height - closure.visible / 2  # lying flat, the zip is folded over the top edge

seam("zip_front", front.top, closure.left, lining_front.top)       # takes the allowance of the zip
seam("zip_back", back.top, closure.right, lining_back.top)
steps([sew("zip_front"), press("zip_front"), topstitch("zip_front"), ...,
       open_zip(closure), sew("around"), sew("lining"), turn(through = "lining"), close("lining")])
```

- The fabric comes first in both seams, and the lining after the zip
- `open_zip()` comes before the seams that close the work, since it is turned through the zip
- Say what to buy with `zipper("closure", "metal zip", width = 32 * mm, length = 30 * cm)`. Without a
  length, the list says how long it has to be
- A seam can start or stop at the end of a zip. One that goes on over it, from one fabric to the other,
  cannot be written yet

Without a lining, sew the two fabrics together with an `opening`, and use `insert_zip()` for it.
`seamwright examples pencil_case` prints a whole design.

## Piping and binding

Cut a piping strip as a piece, and make it the middle layer of the seam. Its width reaches from the
seam around the cord to its other cut edge, so draw it as wide as the way around the cord plus one
allowance:

```python
wide = 3.1416 * 5 * mm + 10 * mm      # for a cord of 5 mm
finish(piping.other, "raw", allowance = 0 * mm)
seam("edge", top.edge, layer(piping.long, face = "up"), base.edge, allowance = 10 * mm)
steps([manual("Fold the strip around the cord, wrong sides together, and baste close to it"), sew("edge")])
```

Around a corner, the strip has to be cut on the bias: draw it at 45 degrees. Binding is on the
shopping list by its length. To cut it from your own fabric, add a `strap()` of that length and a
`manual()` step, or a piece on the bias.

## Bows

```python
ribbon = bow("bow", fabric = satin, width = 12 * cm, height = 6 * cm, tails = 9 * cm)
steps(ribbon.steps + [attach(ribbon, to = front, at = "neck")])
```

A bow is made up from a loop, a knot, and tails, which can be left out. `knot` is the width of the
knot, a third of the height unless you say otherwise. For a bow that the wearer ties, make a strap
that is long enough:

```python
sash = strap("sash", fabric = satin, width = 5 * cm, ends = "slanted",
             length = waist + tied_bow(loops = 12 * cm, tails = 30 * cm, width = 5 * cm))
```

## Stuffing

```python
fluff = filling("polyester fiberfill", firmness = "medium")      # or soft, firm
steps([..., turn(through = "side"), stuff(through = "side", filling = fluff), close("side")])
```

The shopping list has a rough volume, which is guessed from the area of the pieces around it, and the
weight of fiber, but not of anything else, such as rice. Give the volume when it is known, and for work with a lining, whose pieces count
twice: `stuff(..., volume = width * height * depth)`. A step for a cushion pad or a piece of foam, which
also goes on the shopping list: `insert_pad("cushion pad 40 x 40 cm", through = "side", size = (40 * cm, 40 * cm))`.
Without `size`, the gap is compared with the cover.

The pictures stand a toy on its limbs. When it lies in them, `on_top(left.back)` names its upper edge.

A limb is sewn, turned, and stuffed through its open end. Then a seam of the body catches it between
two layers, or it is sewn onto the finished body by hand:

```python
seam("shoulder", front.right.part(0.4, 0.6), layer(arm_a.top, face = "down"),
     layer(arm_b.top, face = "up"), back.left.part(0.4, 0.6), allowance = 7 * mm)

finish([arm_a.top, arm_b.top], "raw", allowance = 1 * cm)                  # is turned under
steps([..., close("side"), attach([arm_a.top, arm_b.top], to = front, at = "shoulder")])
```

`design("bunny", for_age = 1)` gives the age in years of the youngest child that it is for. The check
then warns about small parts under 3 years, and about cords and straps of 30 cm and more under 18 months.
`in_bed = True` is for what stays in a child's bed: cords count until 3 years there, and all padding in the
bed of a baby. It is no safety test, and knows few rules. Look up those for the product, and tell the user.

## Things to buy

`buy("snap", count = 1)` and `buy("lace", length = 1.5 * m)` add to the shopping list. Bought straps
and cords, zips, stuffing, and binding are on it by themselves.
