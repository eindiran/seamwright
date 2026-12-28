# A lined pouch with a flat base, turned through a gap in the lining.

load("@blocks/bag.star", "bag", "line_with")

design("pouch")

width, height = 22 * cm, 15 * cm
depth = assumed("base depth", 6 * cm, reason = "holds a phone and a charger")

canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.6 * mm, assumed = "typical 10 oz canvas")
cotton = material("cotton", construction = "woven", usable_width = 110 * cm, thickness = 0.25 * mm, assumed = "typical quilting cotton")

shell = block("shell", bag, canvas, width, height, depth)
lining = block("lining", bag, cotton, width, height, depth, opening = (30 * pct, 70 * pct))
steps(line_with(shell, lining))
