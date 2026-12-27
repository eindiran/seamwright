"""Panels that many designs start from."""

def rectangle(name, fabric, width, height, marks = {}):
    """A rectangle with its lower left corner at (0, 0).

    Its edges are `bottom`, `right`, `top`, and `left`, and its points `bl`, `br`, `tr`, and `tl`.
    """
    return panel(
        name,
        fabric = fabric,
        points = {"bl": (0 * mm, 0 * mm), "br": (width, 0 * mm), "tr": (width, height), "tl": (0 * mm, height)},
        edges = {
            "bottom": line("bl", "br"),
            "right": line("br", "tr"),
            "top": line("tr", "tl"),
            "left": line("tl", "bl"),
        },
        marks = marks,
    )

def circle(name, fabric, radius):
    """A circle around (0, 0), as four arcs: `ne`, `nw`, `sw`, and `se`, from the right counterclockwise."""
    return panel(
        name,
        fabric = fabric,
        points = {"e": (radius, 0 * mm), "n": (0 * mm, radius), "w": (-radius, 0 * mm), "s": (0 * mm, -radius)},
        edges = {
            "ne": arc("e", "n", radius = radius),
            "nw": arc("n", "w", radius = radius),
            "sw": arc("w", "s", radius = radius),
            "se": arc("s", "e", radius = radius),
        },
    )
