---
name: seamwright
description: >-
  Design things that are sewn, and make patterns to print or cut, with the seamwright tools: bags, pouches,
  cushions, covers, stuffed toys, and clothes in one or several sizes. Use when the user wants a sewing
  pattern, wants to change or check a seamwright design file (.star), or asks whether something can be sewn.
---

# seamwright

A design is a program that you write to a file. [language.md](language.md) is the reference: read it before the first
design. If the tools are missing, the command `seamwright` does the same. If that is missing too, tell the user to
install it as the [README](https://github.com/eindiran/seamwright) says.

## Before you design

Ask for what the user did not say and the design depends on: the size, the fabric with its width and thickness, and
A4 or letter paper. Do not hold up the work for a detail: choose a usual value, mark it with `assumed()`, and tell the
user.

## Design

1. Decide what has to be true of the finished product. Each such thing is a `require()`
2. Write the pieces, the seams, and the steps. `plan_steps` proposes an order, and steps that are missing. Read it as a
   suggestion: it does not know what you want pressed or topstitched
3. Run `check_design`, fix the first error, and run it again. Later errors often follow from the first one
4. Take warnings seriously, and read the steps: can each one be done? For a step that is hard to sew, try what the
   help says
5. Look at `render_design`. A design that checks as right can still have the wrong shape: compare each outline with
   what it is meant to be

Never weaken or delete a requirement to get rid of an error. When two cannot both be met, ask the user which one gives
way.

## Hand over

Write the files with `export_design`, and tell the user:

- The PDF prints at 100 percent. The square on its first page shows whether the printer kept the scale
- The `print-shop` files have the same patterns without pages to tape. Shops take the PDF, whose sheets are A0. In the US
  that is an engineering print from a 36 inch roll. Ask for actual size, and measure the square before cutting. The SVG
  has everything on one long sheet, for a plotter
- Large rectangles are not printed, with or without square corners cut out. The cut list has their sizes, cut-outs,
  pleats, and notches, to measure them on the fabric
- The DXF files are for a cutting service: one closed outline each, in millimeters, with how many to cut in the name
- Every assumption, and the steps that are hard to sew
- To wash the fabric before cutting, because no pattern allows for shrinking
- That nobody has sewn it yet. Suggest a trial in cheap fabric for anything that has to fit
