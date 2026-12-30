# The pocket on a lining is divided when the lining lies in the bag.
# expect: warning step-order ""pocket" lies in "back" by now, so the stitching goes through that as well"

load("@blocks/shapes.star", "rectangle", "circle")
load("@blocks/copies.star", "pair", "row", "ring", "grid")
load("@blocks/strips.star", "strip", "gusset")
load("@blocks/solids.star", "tray", "box", "cone", "ball")
canvas = material("canvas", construction = "woven", usable_width = 150 * cm, thickness = 0.5 * mm)
batting = material("batting", construction = "nonwoven", usable_width = 150 * cm, thickness = 3 * mm)
design("pouch")
W, H, sa = 24 * cm, 16 * cm, 1 * cm
body = rectangle("body", canvas, W, H)
front, back, lf, lb = [piece(n, body) for n in ["front", "back", "lining_front", "lining_back"]]
shape = outline("flap", [go("tip", right = W, round = 3 * cm), go("side", up = 10 * cm), go("hinge", left = W), go("left", round = 3 * cm)], fabric = canvas)
flap, under = piece("flap", shape), piece("under", shape, mirrored = True)
pocket = piece("pocket", rectangle("pocket", canvas, 14 * cm, 9 * cm, marks = {"divider": [(5 * cm, 0 * cm), (5 * cm, 9 * cm)]}))
hem(pocket.top, depth = 1.5 * cm)
hem(edges(pocket, but = "top"), depth = 1 * cm, folds = 1)
seam("around_flap", flap, under, but = "hinge", allowance = sa)
seam("shell", front, back, but = "top", allowance = sa)
seam("inner", lf, lb, but = "top", allowance = sa, opening = (lf.bottom.middle, 10 * cm))
seam("rim_front", front.top, lf.top, allowance = sa)
seam("rim_back", back.top, layer(flap.hinge, face = "down"), layer(under.hinge, face = "up"), lb.top, allowance = sa)
snap = closure("snap", "magnetic snap", (under, (W / 2, 2 * cm)), (front, (W / 2, H - 8 * cm)), meet = (under.hinge, front.top))
steps([
    work(pocket.top), work(edges(pocket, but = "top")),
    sew_on(pocket, onto = lb, at = from_edge(lb.bottom, 3 * cm), edges = edges(pocket, but = "top")),
    attach(snap),
    sew("around_flap"), turn(through = flap.hinge), topstitch("around_flap"),
    sew("rim_front"), sew("rim_back"), sew("shell"), sew("inner"),
    turn(through = "inner"), close("inner"), insert(lf, into = front), stitch(pocket, "divider"),
])
