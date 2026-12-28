"""Bags with a flat base: a shell, and a lining that is turned through a gap in its base."""

def bag(fabric, width, height, depth, opening = None, allowance = 10 * mm):
    """One layer of a bag: a front and a back, whose lower corners are folded flat to a base.

    The sizes are finished ones. `opening` is a gap in the base seam, for a lining. Make each layer
    in a block of its own: `block("shell", bag, ...)`.

    Returns `front`, `back`, `base` (the seam), `opening`, and `steps`. The upper edges, `front.top`
    and `back.top`, are left to the design, or to `line_with()`.
    """
    w, h, n = width + depth, height + depth / 2, depth / 2
    shape = panel(
        "side",
        fabric = fabric,
        points = {
            "base_l": (n, 0 * mm),
            "base_r": (w - n, 0 * mm),
            "notch_r": (w - n, n),
            "side_r": (w, n),
            "top_r": (w, h),
            "top_l": (0 * mm, h),
            "side_l": (0 * mm, n),
            "notch_l": (n, n),
        },
        edges = {
            "base": line("base_l", "base_r"),
            "box_r_base": line("base_r", "notch_r"),
            "box_r_side": line("notch_r", "side_r"),
            "right": line("side_r", "top_r"),
            "top": line("top_r", "top_l"),
            "left": line("top_l", "side_l"),
            "box_l_side": line("side_l", "notch_l"),
            "box_l_base": line("notch_l", "base_l"),
        },
    )
    front, back = piece("front", shape), piece("back", shape)
    base = seam("base", front.base, back.base, allowance = allowance, opening = opening)
    seams = [
        base,
        seam("right", front.right, back.left, allowance = allowance),
        seam("left", front.left, back.right, allowance = allowance),
        # Folding a corner flat brings the base seam onto the side seam.
        seam("corner_r", [back.box_l_base, front.box_r_base], [back.box_l_side, front.box_r_side], allowance = allowance),
        seam("corner_l", [front.box_l_base, back.box_r_base], [front.box_l_side, back.box_r_side], allowance = allowance),
    ]
    require("finished width", front.base.length, equals = width)
    require("finished height", front.right.length, equals = height)
    require("finished depth", total_length([front.box_r_base, front.box_r_side]), equals = depth)
    return struct(front = front, back = back, base = base, opening = opening, steps = [sew(s) for s in seams])

def line_with(shell, lining, caught_front = [], caught_back = [], allowance = 10 * mm):
    """Joins two `bag()` layers at the top, and turns them through the lining's base.

    `caught_front` and `caught_back` hold straps, as in `seam(caught = ...)`. Returns all steps, with
    those of both layers. The lining needs an `opening`.
    """
    if not lining.opening:
        fail("line_with() takes the shell first and then the lining, which needs an opening in its base, such as opening = (30 * pct, 70 * pct)")
    require("the lining is as deep as the shell", lining.front.right.length, equals = shell.front.right.length, within = 5 * mm)
    front = seam("top_front", shell.front.top, lining.front.top, allowance = allowance, caught = caught_front)
    back = seam("top_back", shell.back.top, lining.back.top, allowance = allowance, caught = caught_back)
    return shell.steps + lining.steps + [
        sew(front),
        sew(back),
        turn(through = lining.base),
        close(lining.base),
        insert(lining.front, into = shell.front),
        press(front),
        press(back),
    ]
