# Fleece is no batting, so a seam takes it for a fabric that is seen.
# expect: warning stacking ""back", which is the same fabric as "front", is hidden between them"

load("@blocks/shapes.star", "rectangle")
design("mat")
cotton = material("cotton", construction = "woven", usable_width = 106 * cm, thickness = 0.25 * mm)
batting = material("fleece wadding", construction = "knit", usable_width = 150 * cm, thickness = 3 * mm)
w, h = 40 * cm, 30 * cm
front, back = piece("front", rectangle("face", cotton, w, h)), piece("back", rectangle("rear", cotton, w, h))
pad = piece("pad", rectangle("pad", batting, w, h))
seam("around", edges(pad), edges(front, backward = True), edges(back, backward = True), allowance = 1 * cm, opening = (10 * pct, 20 * pct))
steps([sew("around"), turn(through = "around"), close("around")])
