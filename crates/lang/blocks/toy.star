"""Parts of stuffed toys: limbs, a gusset between two sides, eyes, and a strip of points."""

load("@blocks/shapes.star", "circle")

def gusset(fabric, along, widths):
    """A strip between the two sides of a body, such as a belly or the top of a head.

    `along` are the edges of one side that it is sewn to, in their order from end to end. Each part of the
    strip is as long as its edge, which takes no solving. `widths` are the finished widths where those edges
    begin and end, one more than there are edges. A width of 0 is a point.
    Returns the piece as `strip`, and its edges `left` and `right` in the order of `along`. A side whose
    edges in this order run counterclockwise around its panel is sewn to `left`, and its mirrored twin to
    `right`. Ends that are not points are the edges `first` and `last` of the strip.
    """
    if len(widths) != len(along) + 1:
        fail("a gusset along %d edges needs %d widths, and has %d" % (len(along), len(along) + 1, len(widths)))
    half = [w / 2 for w in widths]
    count = len(along)
    chord = [(half[i + 1] - half[i]) / along[i].length for i in range(count)]
    # How far the outline leans outward where two parts meet, so that they run on into each other.
    lean = [chord[0]] + [(chord[i] + chord[i + 1]) / 2 for i in range(count - 1)] + [chord[-1]]
    points, edges = {}, {}
    y = 0 * mm
    if half[0] > 0 * mm:
        points["middle_0"] = (0 * mm, y)
        edges["first"] = line("middle_0", "side_0")
    points["side_0"] = (half[0], y)
    for i in range(count):
        height = rise(half[i + 1] - half[i], length = along[i].length, lean = (lean[i], lean[i + 1]))
        third = height / 3
        edges["part_%d" % i] = curve(
            "side_%d" % i,
            (half[i] + lean[i] * third, y + third),
            (half[i + 1] - lean[i + 1] * third, y + height - third),
            "side_%d" % (i + 1),
        )
        y += height
        points["side_%d" % (i + 1)] = (half[i + 1], y)
    top, bottom = "side_%d" % count, "side_0"
    if half[-1] > 0 * mm:
        points["middle_1"] = (0 * mm, y)
        edges["last"] = line(top, "middle_1")
        top = "middle_1"
    if half[0] > 0 * mm:
        bottom = "middle_0"
    edges["center"] = line(top, bottom)
    strip = piece("strip", panel("strip", fabric = fabric, points = points, edges = edges, fold = "center"))
    parts = lambda side: [strip.edge("part_%d_%s" % (i, side)) for i in range(count)]
    return struct(strip = strip, left = parts("l"), right = parts("r"))

def limbs(fabric, top, length, toe = 0 * mm, allowance = 7 * mm, filling = None):
    """A left and a right limb of two layers each, such as legs or arms.

    `top` is the finished width of the open end, and `toe` how far the foot reaches toward smaller x.
    Returns `left` and `right`. Each has the pieces `outer` and `inner`, and the `steps` that sew it, turn it,
    and stuff it when there is a `filling()`. To catch it in a seam of the body:
    `seam("leg", side.leg, limb.outer.top, layer(limb.inner.top, face = "up"), belly.leg, ...)`.
    """
    shape = panel(
        "limb",
        fabric = fabric,
        points = {
            "top_l": (0 * mm, 0 * mm),
            "toe": (-toe, -length * 0.85),
            "heel": (top * 0.8, -length),
            "top_r": (top, 0 * mm),
        },
        edges = {
            "front": curve("top_l", (top * 0.04, -length * 0.5), (-toe * 0.9, -length * 0.55), "toe"),
            "sole": curve("toe", (-toe - top * 0.04, -length * 1.08), (top * 0.4, -length * 1.04), "heel"),
            "calf": curve("heel", (top * 1.05, -length * 0.96), (top * 0.95, -length * 0.4), "top_r"),
            "top": line("top_r", "top_l"),
        },
    )

    def limb(side, mirrored):
        outer = piece(side + "_outer", shape, mirrored = mirrored)
        inner = piece(side + "_inner", shape, mirrored = not mirrored)
        around = seam(side, [outer.front, outer.sole, outer.calf], [inner.front, inner.sole, inner.calf], allowance = allowance)
        steps = [sew(around), turn(through = outer.top)]
        if filling:
            steps.append(stuff(through = outer.top, filling = filling, note = "leave the last 2 cm empty, and baste the end flat"))
        return struct(outer = outer, inner = inner, steps = steps)

    return struct(left = limb("left", False), right = limb("right", True))

def eyes(fabric, left, right, at, radius):
    """Two round patches of a fabric that does not fray, one on each side of a head.

    `at` is a place on the panel of the sides, or the name of a mark there. Returns `left`, `right`, and `steps`.
    """
    shape = circle("eye", fabric, radius)

    def eye(name, onto):
        patch = piece(name, shape)
        around = [patch.ne, patch.nw, patch.sw, patch.se]
        finish(around, "raw", allowance = 0 * mm)
        return patch, sew_on(patch, onto = onto, at = at, edges = around)

    (one, first), (other, second) = eye("left", left), eye("right", right)
    return struct(left = one, right = other, steps = [first, second])

def points(fabric, length, count, height, band = 3 * mm):
    """A strip of points, such as spikes or teeth, of a fabric that does not fray.

    Its straight edge `base` is caught in a seam that is `length` long. `height` is one length, or a function
    that returns the height of point 0, 1, 2 and so on, from the lower end of the strip. `band` is what shows
    between the seam and the points. Returns the piece.
    """
    height_of = height if type(height) == "function" else lambda i: height
    step = length / count
    corners = {"base_a": (0 * mm, 0 * mm), "low_0": (band, 0 * mm)}
    edges = {"end_a": line("base_a", "low_0")}
    for i in range(count):
        corners["tip_%d" % i] = (band + height_of(i), step * (i + 0.5))
        corners["low_%d" % (i + 1)] = (band, step * (i + 1))
        edges["up_%d" % i] = line("low_%d" % i, "tip_%d" % i)
        edges["down_%d" % i] = line("tip_%d" % i, "low_%d" % (i + 1))
    corners["base_b"] = (0 * mm, length)
    edges["end_b"] = line("low_%d" % count, "base_b")
    strip = piece("strip", panel("strip", fabric = fabric, points = corners, edges = edges | {"base": line("base_b", "base_a")}))
    finish([strip.edge(name) for name in edges], "raw", allowance = 0 * mm)
    return strip
