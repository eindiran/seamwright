"""Strips that follow edges: gussets, and the sides of cushions and covers."""

def strip(name, along, width, fabric):
    """A strip that is sewn to edges from end to end, such as those of the side of a bag.

    `along` is an edge, or lists the edges of one piece in their order, as `edges(side, but = "top")` does. `width` is the finished width, or
    a list of widths where the edges begin and end, one more than there are edges. A width of 0 is a point.

    Returns the piece as `strip`, and lists of its edges in the order of `along`: `near` for the piece of these edges, and `far`
    for a like piece at the other side. Its ends are the edges `start` and `end`, where they are no points.
    """
    along = along if type(along) == "list" else [along]
    widths = width if type(width) == "list" else [width] * (len(along) + 1)
    if len(widths) != len(along) + 1:
        fail("a strip along %d edges needs %d widths, but has %d" % (len(along), len(along) + 1, len(widths)))
    if min(widths) < 0 * mm or max(widths) <= 0 * mm:
        fail("a strip needs a width of more than 0, but has %s" % (width,))
    half = [w / 2 for w in widths]
    for i, e in enumerate(along):
        if abs(half[i + 1] - half[i]) >= e.length:
            fail("the strip cannot go from a width of %s to one of %s over %s: that edge is %s long" % (widths[i], widths[i + 1], e, e.length))
    up_by = lambda long, i: sqrt(long * long - (half[i + 1] - half[i]) * (half[i + 1] - half[i]))
    slopes = [atan2(half[i + 1] - half[i], up_by(e.length, i)) for i, e in enumerate(along)]
    # Where two parts meet, they run on into each other.
    leans = [slopes[0]] + [(a + b) / 2 for a, b in zip(slopes, slopes[1:])] + [slopes[-1]]
    right, left, y = [], [], 0 * mm
    for i, e in enumerate(along):
        a, b = [tan(lean - slopes[i]) for lean in (leans[i], leans[i + 1])]
        # A flat curve with these slopes at its ends is longer than its chord by this share.
        chord = e.length / (1 + (2 * a * a - a * b + 2 * b * b) / 30)
        low, y = y, y + up_by(chord, i)
        n = "" if len(along) == 1 else "_%d" % (i + 1)
        if abs(a) + abs(b) < 0.001:
            right.append(go("right" + n, to = (half[i + 1], y)))
            left.append(go("left" + n, to = (-half[i], low)))
        else:
            up, on = 90 * deg - leans[i], 90 * deg - leans[i + 1]
            right.append(go("right" + n, to = (half[i + 1], y), leave = up, arrive = on, length = e.length))
            left.append(go("left" + n, to = (-half[i], low), leave = -on, arrive = -up, length = e.length))
    start = [go("start", right = widths[0])] if widths[0] > 0 * mm else []
    end = [go("end", left = widths[-1])] if widths[-1] > 0 * mm else []
    made = piece(name, outline(name, start + right + end + list(reversed(left)), fabric = fabric, start = (-half[0], 0 * mm)))
    named = lambda side: [made.edge(side + ("" if len(along) == 1 else "_%d" % (i + 1))) for i in range(len(along))]
    return struct(strip = made, near = named("left"), far = named("right"), start = made.start if start else None, end = made.end if end else None)

def gusset(name, one, other, width, but, fabric, allowance = 1 * cm):
    """A `strip()` between two like pieces, around all of their edges but those that `but` names.

    `other` is a copy of `one`, or for a shape that is not symmetric a mirrored one. Returns what `strip()` does, with its two
    `seams` and their `steps`.
    """
    along = edges(one, but = but)
    made = strip(name, along, width, fabric)
    seams = [
        seam(name + "_near", along, made.near, allowance = allowance),
        seam(name + "_far", edges(other, like = along), made.far, allowance = allowance),
    ]
    return struct(strip = made.strip, near = made.near, far = made.far, start = made.start, end = made.end, seams = seams, steps = [sew(s) for s in seams])
