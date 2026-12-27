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
| Thickness of seams, hems, and strap ends | Layers at the thickest place, with crossing seams pressed open |
| Patches, straps, and topstitching inside a tube | The way around the tube there, and the way to its nearest opening |
| Tubes that are turned | Their width |

Two properties of a `material()` count here:

- `thickness`: without it, thickness is not rated. Leather counts double, and batting that is thicker
  than 1.5 mm counts at 35 percent
- `stretch`: without it, the fabric counts as firm. A knit is pulled over the arm, takes on a curve, and
  is folded over at a neckline

`--machine home` is the default, and `--machine industrial` has a table and no free arm. For your own,
save `seamwright machine > mine.toml`, measure it, and pass `--machine mine.toml`.

The limits of what fits come from the machine. The limits of what is difficult are rules of thumb.

Not rated:

- Steps by hand, such as `close()`, stitching a bow onto a stuffed toy, and what `manual()` says
- Slippery or stretching fabric, and turning at corners inside a tube
- Quilting, and the bulk of large work, such as a blanket that is rolled up beside the needle
- Whether a zipper foot gets past a pull or a corner
