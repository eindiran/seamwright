# A patchwork is quilted when it is sewn to the wall of a pouf. It is in the way since that seam, and not since its rows.
# expect: warning cannot-sew "the stitching on "p_1_1" is inside a tube"
# expect: says "do it before seam "edge", while the work lies flat"

load("@blocks/copies.star", "grid")
load("@blocks/shapes.star", "rectangle")

design("quilted too late")
cotton = material("cotton", construction = "woven", usable_width = 200 * cm, thickness = 0.25 * mm)
batting = material("batting", construction = "nonwoven", usable_width = 200 * cm, thickness = 3 * mm)
rows = [[piece("p_%d_%d" % (r, c), rectangle("p_%d_%d" % (r, c), cotton, 10 * cm, 10 * cm)) for c in range(4)] for r in range(4)]
top = grid("top", rows)
shape = rectangle("under", cotton, 40 * cm, 40 * cm)
backing, pad = piece("backing", shape), piece("pad", shape, batting)
wall = piece("wall", rectangle("wall", cotton, 160 * cm, 25 * cm))
seam("join", wall.left, wall.right, allowance = 1 * cm)
hem(wall.top, depth = 1 * cm)
seam("edge", layer(backing, face = "down"), layer(pad, face = "down"), layer(rim_of(rows[0][0].bottom), face = "up"), layer(rim_of(wall.bottom), face = "down"), allowance = 1 * cm)
steps(top.steps + [
    stack([backing, pad, rows[1][1]]),
    sew("join"),
    sew("edge"),
    stitch(rows[1][1], parallel(5 * cm, 45 * deg)),
    work(wall.top),
    turn(through = wall.top),
])
