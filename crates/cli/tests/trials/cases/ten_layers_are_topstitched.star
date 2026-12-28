# The machine does not sew through ten layers of batting, also when they were put in before.
# expect: warning cannot-sew "in the stitching along seam "around", and 8 mm fit under the foot"

load("@blocks/shapes.star", "rectangle")
design("mat")
cotton = material("cotton", construction = "woven", usable_width = 106 * cm, thickness = 0.25 * mm)
batting = material("batting", construction = "nonwoven", usable_width = 150 * cm, thickness = 3 * mm)
w, h = 40 * cm, 30 * cm
front, back = piece("front", rectangle("face", cotton, w, h)), piece("back", rectangle("rear", cotton, w, h))
padding = rectangle("pad", batting, w, h)
pads = [piece("pad_" + str(i), padding) for i in range(10)]
for p in pads:
    finish(edges(p), "raw")
seam("around", edges(front), edges(back, backward = True), allowance = 1 * cm, opening = (10 * pct, 20 * pct))
steps([stack(pads + [front]), sew("around"), turn(through = "around"), close("around"), topstitch("around"), manual("Quilt through all layers")])
