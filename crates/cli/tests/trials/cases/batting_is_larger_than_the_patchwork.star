# Batting that is cut 3 cm larger all around than the squares are when they are sewn together.
# expect: warning stacking ""pad" reaches up to 42 mm over the edge of "s0_0" and all that is sewn to it"
# expect: says "cut it as large as the pieces are when they are sewn together"

load("@blocks/shapes.star", "rectangle")
load("parts/cloth.star", "batting", "cotton")

design("small patchwork")
cloth = cotton()
count, side = 3, 12 * cm
square = rectangle("square", cloth, side, side)
top = [[piece("s%d_%d" % (r, c), square) for c in range(count)] for r in range(count)]
columns = [seam("row%d_%d" % (r, c), top[r][c].right, top[r][c + 1].left, allowance = 7 * mm) for r in range(count) for c in range(count - 1)]
rows = [seam("rows%d" % r, [p.top for p in reversed(top[r])], [p.bottom for p in reversed(top[r + 1])], allowance = 7 * mm) for r in range(count - 1)]
back = piece("back", rectangle("back", cloth, count * side, count * side))
around = {
    "bottom": [p.bottom for p in top[0]],
    "right": [row[-1].right for row in top],
    "top": [p.top for p in reversed(top[-1])],
    "left": [row[0].left for row in reversed(top)],
}
opposite = {"bottom": back.bottom, "right": back.left, "top": back.top, "left": back.right}
sides = [seam("edge_" + s, around[s], opposite[s], allowance = 7 * mm, opening = (30 * pct, 70 * pct) if s == "bottom" else None) for s in around]
pad = piece("pad", rectangle("pad", batting(), count * side + 6 * cm, count * side + 6 * cm))
finish(edges(pad), "raw", allowance = 0 * mm)
steps([sew(s) for s in columns + rows] + [stack([pad, top[0][0]])] + [sew(s) for s in sides] + [turn(through = sides[0]), close(sides[0])])
