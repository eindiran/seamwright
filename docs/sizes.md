# Sizes

This page adds to `seamwright guide`. A design with a size table runs once for each size. Every size
is drawn, solved, and checked by itself, and the patterns are printed on top of each other.

```python
size = sizes(
    ["XS", "S", "M", "L", "XL"],          # from small to large. 36, 38, 40 works too
    base = "M",
    origin = given_by("the customer's size chart"),
    chest = [80, 88, 96, 104, 112] * cm,
    waist = grade(80 * cm, by = 8 * cm),
    sleeve = sourced(grade(60 * cm, by = [5, 5, 8, 8] * mm), assumed_from("no sleeve length was given")),
)
half = (size.chest + 14 * cm) / 4
```

- A measurement is a list with one value for each size, or `grade()`: the value of the base size, and
  the step from one size to the next, or a list of the steps
- `size.chest` is the value of the size that the file runs for, and `size.name` its name. The rest of
  the file is written as for one size
- Put the measurements of the body into the table, and let the design follow from them. What is the
  same in every size, such as an allowance, stays outside
- Every size needs the same pieces, edges, seams, and steps. Numbers, marks, and `buy()` can differ,
  as in `count = 5 if size.name in ["XS", "S"] else 6`
- The base size is solved first, and each other size starts from the answer of its neighbor. Give
  `free()` limits that suit every size, and write a `prefer()` in terms of the measurements when what
  is preferred grows with them
- State how the measurements relate, because nothing else checks that the right columns were filled in:
  `require("the hip is wider than the waist", size.hip, at_least = size.waist)`
- A person who falls between two sizes needs no table: write their measurements with `measured()`

## Which sizes

`check`, `render`, and `export` take all sizes. `--sizes M` or `--sizes S,M` takes some of them, with
the same result for each. For one person, export one size: its pattern has the sewing lines, and
takes fewer pages.

In the lists, "80 / 84 / 88 mm" has a number for each size. Where the words differ too, an entry is
given for each size.

## Nested patterns

- The sizes lie on each other where their panels have the same origin. Put (0, 0) at a point that
  stays, such as the center of the hem
- Each size has a cut line of its own color and dash, with its name on it. `[sizes]` in a style file
  sets them. Printed without color, up to eight sizes can be told apart
- Sewing lines are left out. The allowances are in the instructions

## Checks

A finding names the sizes that have it, with the numbers of the first one. These need several sizes:

| Code | Finding |
| --- | --- |
| `size-table` | A measurement goes up and down from size to size, which is an error. Or one value breaks an even column, a column shrinks while others grow, or the sizes are not listed from small to large |
| `sizes-differ` | A size has another piece, edge, seam, or step |
| `uneven-grade` | The pattern jumps between two sizes, although the measurements grow evenly. Most often an unknown has stopped at its limit |

The checks do not know whether a step, or a whole column, suits real bodies. A step of 5 cm where 5 mm
was meant passes, so read the table of sizes in the report.
