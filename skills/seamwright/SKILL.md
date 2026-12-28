---
name: seamwright
description: >-
  Design things that are sewn, and make patterns to print, with the seamwright MCP tools: bags,
  pouches, cushions, covers, stuffed toys, masks, and clothes in one or several sizes. Use when
  the user wants a sewing pattern, wants to change or check a seamwright design file (.star),
  asks whether or how something can be sewn, or wants pictures of the sewing steps.
---

# seamwright

A design is a file that you write. The `seamwright` tools check it, draw it, and write the
patterns. Each tool describes its own arguments. If the tools are missing, the command `seamwright`
does the same (`seamwright --help`). If that is missing too, tell the user to install it as the
[README](https://github.com/eindiran/seamwright) says.

## Before you design

Find out what the design depends on, and ask for what the user did not say:

- The size, and who or what it is for. A toy for a child under three has no buttons, beads, or
  other parts that can come off: `design("bear", for_age = 2)` has the check look for them. For a thing in
  a child's bed, add `in_bed = True`, look up the rules and the advice for it, and tell the user
- The fabric: what it is, how wide, and how thick. Without a thickness, bulky seams are not rated
- The sewing machine, when it is not a usual home machine
- The paper: A4 or letter

Do not hold up the work for a detail. Choose a usual value, mark it with `assumed()` and the reason,
and tell the user.

## Design

1. Read the page `design` of `read_guide`, and `trims` for straps, elastic, zips, or stuffing. Read the
   example that is nearest to the product, and look at the list of blocks
2. Decide what has to be true of the finished product before you draw it. Each such thing is a
   `require()`, which stands below the pieces that it measures
3. Write the pieces, the seams, and the steps. Run `check_design`, fix the first error, and run it
   again. The first answer without errors has the instructions: read whether each step can be done.
   After a small change, `lists` set to `never` leaves them out
4. Never weaken or delete a requirement to get rid of an error. When two of them cannot both be met,
   ask the user which one gives way
5. Take warnings seriously. For a step that is impossible, change the order or the design. For a
   difficult one, try what `instead` says, and tell the user about those that remain

## Look

- `render_design`: compare each outline with what it is meant to be. Look for edges that cross, a
  curve that bulges the wrong way, a left piece that is not mirrored, and marks in the wrong place
- `film_design`: read `finished.png`, `side.png`, `above.png`, and the picture of every step that joins,
  turns, closes, or stuffs, with the `05-between.png` of a seam that covers something. Compare them with the instructions. Make the film itself only when the user wants to
  watch it
- The film's cloth is a simple model. A note that a picture may be wrong is about the picture. The
  check and the ratings do not use it
- Say what you saw in the pictures. Do not call a design good before you looked

## Hand over

Write the patterns with `export_design`, and give the user:

- The PDF, with the patterns and a drawing of each step. It prints at 100 percent: the square on
  the first page shows whether the printer kept the scale
- Every assumption of the report
- The fabric and the things to buy. For several products, such as the covers of one bed, take them from
  `shop_for_designs`, whose pieces share the fabric. `sizes` says which sizes are made
- The steps that are difficult, with the reason
- For a cutting service, `dxf = "parts"`: a file for each shape, and `parts.csv` with how many of each. Pass
  on the warning about fabric that shrinks
- That nobody has sewn it yet. Suggest a trial in cheap fabric for clothes and for anything that has to
  fit
