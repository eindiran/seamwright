# seamwright

<!-- Not relative paths: they lead to raw.githubusercontent.com, which answers Safari with 429. -->
<img src="https://cdn.jsdelivr.net/gh/eindiran/seamwright@master/assets/logo.svg" alt="Two pieces of cloth sewn together, with a smiling face" width="96" align="right">

Parametric CAD for sewing, designed for agents. Write short programs in [Starlark](https://starlark-lang.org/)-based DSL: seamwright
checks and compiles them, then outputs patterns to print and `.dxf` files to cut.

**WARNING**: seamwright is still an early WIP, pre-1.0. Expect significant and breaking changes as it progresses.

## Example

```python
load("@blocks/shapes.star", "rectangle")

design("phone pouch")

phone = 15 * cm
width, height = 11 * cm, phone + 2 * cm

canvas = material("canvas", construction = "woven", usable_width = 145 * cm)
side = rectangle("side", canvas, width, height)
front, back = piece("front", side), piece("back", side)

seam("around", edges(front, but = "top"), edges(back, but = "top", backward = True), allowance = 1 * cm)
hem([front.top, back.top], depth = 2 * cm)
steps([work([front.top, back.top]), sew("around"), turn(through = front.top)])

require("the phone fits", front.right.length, at_least = phone + 1 * cm)
```

```bash
seamwright export pouch.star
```

#### Output Pattern

<img src="https://cdn.jsdelivr.net/gh/eindiran/seamwright@master/assets/pouch.png" alt="What to cut, the three sewing steps, and the pattern of the side with its seam lines and notches">

#### Render

<img src="https://cdn.jsdelivr.net/gh/eindiran/seamwright@master/assets/pouch-render.jpg" alt="A render of the finished pouch, with a phone looking out of its opening">

## Install

```bash
cargo install --locked seamwright
```

The plugin gives an agent the tools and the language. For Claude Code:

```bash
claude plugin marketplace add eindiran/seamwright && claude plugin install seamwright@seamwright
```

For Antigravity:

```bash
agy plugin install https://github.com/eindiran/seamwright
```

## Documentation

- [Language reference](/docs/language.md)
- [Examples](/examples)
- [Architecture](/docs/architecture.md)
