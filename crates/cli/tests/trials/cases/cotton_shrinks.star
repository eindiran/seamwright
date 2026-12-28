# Fabric that shrinks by 10 percent along the grain and 5 percent across it is cut larger.
# expect: ok
# expect: says "side: cut 2 from cotton (320 mm across the grain, 320 mm along it)"
# expect: says "It shrinks by 10 percent along and 5 percent across"

load("@blocks/shapes.star", "rectangle")

design("cushion")
cotton = material("cotton", construction = "woven", usable_width = 110 * cm, shrinkage = (10 * pct, 5 * pct), origin = assumed_from("a test"))
side = rectangle("side", cotton, 30 * cm, 30 * cm)
front, back = piece("front", side), piece("back", side)
seam("around", [front.bottom, front.right, front.top, front.left], [back.bottom, back.left, back.top, back.right], allowance = 10 * mm, opening = (5 * pct, 15 * pct))
steps([sew("around"), turn(through = "around"), close("around")])
