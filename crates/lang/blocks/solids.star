"""Solids laid flat. Each returns its pieces, its `rim` where it is open, and its `steps`.

Make each layer in a block of its own: `block("shell", box, ...)`. To join a lining, sew the two rims to each other, and
turn the work through the `opening` of the lining, which is its width.
"""

load("@blocks/copies.star", "ring")
load("@blocks/shapes.star", "rectangle")

def tray(fabric, width, length, height, allowance = 1 * cm, kind = "plain"):
    """An open box from one piece whose corners are cut out: a fitted sheet, a tablecloth, or a cover.

    Returns `tray`, `corners` (the seams), `rim`, and `steps`.
    """
    wide, long = width + 2 * height, length + 2 * height
    names = ["front", "right", "back", "left"]
    tray = piece("tray", outline("tray", [
        go("front", right = wide, cut = height),
        go("right", up = long, cut = height),
        go("back", left = wide, cut = height),
        go("left", cut = height),
    ], fabric = fabric))
    corners = []
    for i, n in enumerate(names):
        corner = n + "_" + names[(i + 1) % 4]
        corners.append(seam(corner, tray.edge(corner + "_1"), tray.edge(corner + "_2"), allowance = allowance, kind = kind))
    return struct(tray = tray, corners = corners, rim = rim_of(tray.front), steps = [sew(c) for c in corners])

def box(fabric, shape, height, lid = False, parts = 1, allowance = 1 * cm, opening = None):
    """A base of any shape with a wall around it: a basket from a `circle()`, or with a lid a cushion from a `rectangle()`.

    The wall starts at the first edge of the shape. For a narrow fabric, cut it in several `parts`. `opening` is the width of
    a gap in the last seam, in the middle of an edge. Returns `base`, `walls`, `lid`, `last` (the seam with the opening), `rim`
    without a lid, and `steps`.
    """
    _check_count("parts", parts, 1)
    base = piece("base", shape, fabric)
    wall = rectangle("wall", fabric, total_length(edges(base)) / parts, height)
    walls = [piece("wall_%d" % (i + 1), wall) for i in range(parts)]
    sides = ring("side", walls, allowance = allowance)
    seams = [seam("foot", base, rim_of(walls[0].bottom), allowance = allowance, opening = None if lid else _gap(edges(base), opening))]
    top = None
    if lid:
        # The lid lies over the base, and both start at the same place of the wall.
        top = piece("lid", shape, fabric, mirrored = True)
        first = edges(top)[-1]
        seams.append(seam("top", rim_of(first), rim_of(walls[1 % parts].top), allowance = allowance, opening = _gap(rim_of(first).edges, opening)))
    return struct(base = base, walls = walls, lid = top, last = seams[-1], rim = None if lid else rim_of(walls[0].top), steps = sides.steps + [sew(s) for s in seams])

def cone(fabric, across, height, top = 0 * mm, allowance = 1 * cm, opening = None):
    """The side of a cone, such as a hat or a tent, or of one without its tip, whose upper end is `top` wide.

    Returns `cone`, `side` (the seam), `rim`, `upper_rim` when it has no tip, and `steps`.
    """
    if top >= across:
        fail("a cone is wider at its lower end: across is %s, and top %s" % (across, top))
    slant = hypot((across - top) / 2, height)
    outer = slant * across / (across - top)
    inner = outer - slant
    turn = 180 * deg * (across - top) / slant
    count = turn // (90 * deg) + 1
    # Around the tip, with the middle straight below it.
    at = lambda far, i: (far * sin(turn * (i / count - 0.5)), -far * cos(turn * (i / count - 0.5)))
    points = {"low_%d" % i: at(outer, i) for i in range(count + 1)}
    around = {"hem_%d" % (i + 1): arc("low_%d" % i, "low_%d" % (i + 1), radius = outer) for i in range(count)}
    if top > 0 * mm:
        points.update({"high_%d" % i: at(inner, i) for i in range(count + 1)})
        around["right"] = line("low_%d" % count, "high_%d" % count)
        around.update({"top_%d" % (count - i): arc("high_%d" % (i + 1), "high_%d" % i, radius = -inner) for i in reversed(range(count))})
        around["left"] = line("high_0", "low_0")
    else:
        points["tip"] = (0 * mm, 0 * mm)
        around["right"] = line("low_%d" % count, "tip")
        around["left"] = line("tip", "low_0")
    cone = piece("cone", panel("cone", fabric = fabric, points = points, edges = around))
    side = seam("side", cone.right, cone.left, allowance = allowance, opening = _gap([cone.right], opening))
    return struct(cone = cone, side = side, rim = rim_of(cone.hem_1), upper_rim = rim_of(cone.top_1) if top > 0 * mm else None, steps = [sew(side)])

def ball(fabric, across, gores = 6, allowance = 6 * mm, opening = None):
    """A ball of gores, or with a loose fabric a round cushion. `opening` is the width of a gap in the last seam.

    Returns `gores`, `last` (the seam with the opening), and `steps`.
    """
    _check_count("gores", gores, 3)
    high, half = pi * across / 4, pi * across / (2 * gores)
    # One curve from tip to tip that is within 2 percent of the true one.
    out, up = 4 / 3 * half, 0.849 * high
    lean, full = atan2(up, out), hypot(out, up) / (2 * high)
    shape = outline("gore", [
        go("right", to = (0 * mm, high), leave = lean, arrive = 180 * deg - lean, full = full),
        go("left", leave = lean - 180 * deg, arrive = -lean, full = full),
    ], fabric = fabric, start = (0 * mm, -high))
    pieces = [piece("gore_%d" % (i + 1), shape) for i in range(gores)]
    joined = ring("side", pieces, allowance = allowance, opening = _gap([pieces[-1].right], opening))
    return struct(gores = pieces, last = joined.seams[-1], steps = joined.steps)

def _check_count(name, count, least):
    """Refuses what is no whole number, or too small."""
    if type(count) != "int" or count < least:
        fail("%s is a whole number from %d on, but is %s" % (name, least, count))

def _gap(rim, opening):
    """An opening by its width: in the middle of the first edge, or of the rim when that is too short, as on a circle."""
    if type(opening) == "tuple":
        fail("the opening of a solid is the width of a gap, such as 10 * cm")
    if not opening:
        return None
    if opening < 0.9 * rim[0].length:
        return (rim[0].middle, opening)
    half = opening / total_length(rim) / 2
    return (0.5 - half, 0.5 + half)
