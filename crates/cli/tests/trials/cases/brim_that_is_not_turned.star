# The two layers of a brim are sewn right sides together, and then to the band of a hat as if they were turned.
# expect: error no-way-to-turn "over_cone + under_cone is caught in seam "join" inside out"

load("@blocks/shapes.star", "circle")
load("@blocks/solids.star", "cone")

design("hat with a brim")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.5 * mm)
crown = cone(canvas, 18 * cm, 9 * cm, top = 14 * cm)
top = piece("top", circle("top", canvas, 7 * cm))
over, under = [block(n, cone, canvas, 28 * cm, 4 * cm, top = 18 * cm) for n in ["over", "under"]]
seam("crown", crown.upper_rim, top, allowance = 1 * cm)
seam("rim", over.rim, under.rim, allowance = 1 * cm)
seam("join", crown.rim, over.upper_rim, layer(under.upper_rim, face = "up"), allowance = 1 * cm)
steps(crown.steps + [sew("crown"), turn(through = crown.rim)] + over.steps + under.steps + [sew("rim"), sew("join")])
