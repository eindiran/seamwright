# A padded, lined mat of one shape. The pieces name their fabrics, and the batting lies loose between the layers.
# expect: ok
# expect: says "front: 1 of canvas, 420 x 320 mm"
# expect: says "back: 1 of cotton, 420 x 320 mm"
# expect: says "pad: 1 of batting, 400 x 300 mm"

load("@blocks/shapes.star", "rectangle")

design("mat")
canvas = material("canvas", construction = "woven", usable_width = 140 * cm, thickness = 0.6 * mm)
cotton = material("cotton", construction = "woven", usable_width = 110 * cm, thickness = 0.25 * mm)
batting = material("batting", construction = "nonwoven", usable_width = 90 * cm, thickness = 3 * mm)

shape = rectangle("mat", canvas, 40 * cm, 30 * cm)
front, back, pad = piece("front", shape), piece("back", shape, cotton), piece("pad", shape, batting)
seam("around", edges(front), edges(back, backward = True), allowance = 1 * cm, opening = (5 * pct, 20 * pct))
steps([stack([pad, front]), sew("around"), turn(through = "around"), close("around")])
