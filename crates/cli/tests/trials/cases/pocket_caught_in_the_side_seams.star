# A slip pocket as wide as the front, whose lower corners are caught in the seams. The front is seen above it.
# expect: ok

load("@blocks/shapes.star", "rectangle")

design("caught pocket")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.6 * mm)
cotton = material("cotton", construction = "woven", usable_width = 110 * cm, thickness = 0.25 * mm)
sa = 1 * cm
front = piece("front", rectangle("front", canvas, 30 * cm, 40 * cm))
back = piece("back", rectangle("back", cotton, 30 * cm, 40 * cm))
pocket = piece("pocket", rectangle("pocket", canvas, 30 * cm, 20 * cm))
hem(pocket.top, depth = 2 * cm)
seam("low", [front.left.part(0.5, 1), front.bottom, front.right.part(0, 0.5)], layer(edges(pocket, but = "top"), face = "up"), [back.right.part(0, 0.5), back.bottom, back.left.part(0.5, 1)], allowance = sa)
seam("high", [front.right.part(0.5, 1), front.top, front.left.part(0, 0.5)], [back.left.part(0, 0.5), back.top, back.right.part(0.5, 1)], allowance = sa, opening = (front.top.middle, 12 * cm))
steps([work(pocket.top), stack([front, pocket]), sew("low"), sew("high"), turn(through = "high"), close("high")])
