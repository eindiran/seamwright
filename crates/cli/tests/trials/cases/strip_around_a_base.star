# The strip has no corners of its own, so it is notched where it goes around those of the base.
# expect: ok
# expect: says "Notches, seen from the right side: the left edge at 310, 510, and 810 mm from the bottom to match B"

load("@blocks/shapes.star", "rectangle")
load("@blocks/strips.star", "strip")

design("strip without corner notches")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.6 * mm)
base = piece("base", rectangle("base", canvas, 30 * cm, 20 * cm))
wall = strip("wall", edges(base), 10 * cm, canvas)
seam("join", wall.start, wall.end, allowance = 1 * cm)
seam("edge", base, rim_of(wall.near[0]), allowance = 1 * cm)
hem(rim_of(wall.far[0]), depth = 1 * cm)
steps([sew("join"), work(rim_of(wall.far[0])), sew("edge"), turn(through = rim_of(wall.far[0]))])
