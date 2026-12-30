"""Like pieces: left and right pairs, and rows, rings, and grids that are sewn to each other."""

def pair(name, shape, fabric = None):
    """A left and a right piece: `left_NAME`, and `right_NAME`, which is cut with the pattern turned over."""
    return piece("left_" + name, shape, fabric), piece("right_" + name, shape, fabric, mirrored = True)

def row(name, pieces, right = "right", left = "left", allowance = 1 * cm, kind = "plain"):
    """Sews pieces side by side: the edge `right` of each one to the edge `left` of the next.

    `right` and `left` are the names of the edges, or lists of them from the same end. Returns `seams` and `steps`.
    """
    seams = [
        seam("%s_%d" % (name, i + 1), _named(pieces[i], right), _named(pieces[i + 1], left), allowance = allowance, kind = kind)
        for i in range(len(pieces) - 1)
    ]
    return struct(seams = seams, steps = [sew(s) for s in seams])

def ring(name, pieces, right = "right", left = "left", allowance = 1 * cm, kind = "plain", opening = None):
    """A `row()` whose last piece is sewn to the first one, such as the sides of a bag or the gores of a hat.

    `opening` is for the last seam. The rims are `rim_of(pieces[0].top)` and `rim_of(pieces[0].bottom)`.
    """
    if not pieces:
        fail("ring() needs one piece or more")
    joined = row(name, pieces, right, left, allowance, kind)
    last = seam("%s_%d" % (name, len(pieces)), _named(pieces[-1], right), _named(pieces[0], left), allowance = allowance, kind = kind, opening = opening)
    return struct(seams = joined.seams + [last], steps = joined.steps + [sew(last)])

def grid(name, rows, allowance = 0.25 * inch):
    """Sews rectangles to rows, and the rows to each other, as in a patchwork.

    `rows` starts with the lowest row, and each row at the left. Returns `seams` and `steps`.
    """
    if not rows or [r for r in rows if type(r) != "list" or not r]:
        fail("grid() takes a list of rows, and each row is a list of pieces")
    across = [row("%s_%d" % (name, i + 1), pieces, allowance = allowance) for i, pieces in enumerate(rows)]
    up = [
        seam("%s_rows_%d" % (name, i + 1), [p.top for p in reversed(rows[i])], [p.bottom for p in reversed(rows[i + 1])], allowance = allowance)
        for i in range(len(rows) - 1)
    ]
    seams = [s for r in across for s in r.seams] + up
    return struct(seams = seams, steps = [sew(s) for s in seams])

def _named(piece, names):
    """The edges of a piece with one or several names."""
    return [piece.edge(n) for n in ([names] if type(names) == "string" else names)]
