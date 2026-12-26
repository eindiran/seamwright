# Straps, cords, bows, and stuffing

This page adds to `seamwright guide`. All sizes here are finished ones. The tool works out the
strips to cut and what to buy.

## Straps, belts, and ties

```python
handle = strap("handle", fabric = canvas, width = 3 * cm, length = 60 * cm)
belt = strap("belt", fabric = wool, width = 4 * cm, length = 95 * cm, ends = ("square", "pointed"))
webbing = strap("webbing", bought = "cotton webbing", width = 25 * mm, length = 1.2 * m)
```

| Argument | Says |
| --- | --- |
| `fold` | `"in_four"`: four layers, stitched on both sides, with cut edges inside. `"tube"`: two layers, sewn right sides together and turned. The default is `"in_four"`, or `"tube"` with shaped ends |
| `ends` | `"open"`, `"square"`, `"pointed"`, or `"slanted"`, for both ends or as a pair of (start, end). The default is open, for an end that disappears in a seam |
| `allowance` | Of a tube. The default is 10 mm |

`length` leaves out what is caught in a seam. That is added to the strip, or to the length to buy.
A fabric strap that is not caught needs closed ends, or a `finish()` of `belt.start` and
`belt.end`. Put `handle.steps` where the strap is made, before it is used.

There are three ways to use one:

```python
# An end, or both, between the layers of a seam. Places are the middle of the strap, from the start
# of the seam, which is the first point of the first layer's first edge as you list it.
seam("top", front.top, lining.top, allowance = 10 * mm,
     caught = [(handle.start, 9 * cm), (handle.end, width - 9 * cm)])

# Stitched onto a mark of a panel
attach(webbing.start, to = front, at = "strap")

# On its own, such as a belt
steps(belt.steps)
```

The marks for a caught strap are added to every layer. Add bought buckles, rings, and snaps with
`buy()`.

## Cords and elastic in a tunnel

```python
string = cord("drawstring", "cotton cord", diameter = 5 * mm, length = 110 * cm)
elastic = strap("elastic", bought = "flat elastic", width = 20 * mm, length = 64 * cm)

hem([front.top, back.top], depth = 15 * mm)
steps([work(front.top), work(back.top), thread(string, through = [front.top, back.top])])
```

The hem is the tunnel, and has to be deep enough. An elastic that is shorter than its tunnel gathers
it, and the instructions say from what to what. Leave a way in: end the side seam below the hem, or
leave a gap in the hem, and say which in the `note` of the step.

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

The weight on the shopping list comes from a rough volume, which is guessed from the area of the
pieces that are joined by then. Give the volume when it is known, and for work with a lining,
whose pieces count twice: `stuff(..., volume = width * height * depth)`. For a cushion pad or a
piece of foam, use `buy()` and a `manual()` step.

## Things to buy

`buy("zip, 40 cm", count = 1)` and `buy("lace", length = 1.5 * m)` add to the shopping list. Bought
straps and cords, stuffing, and binding are on it by themselves.
