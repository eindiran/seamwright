# A lined pouch that is turned through its lining. It comes out only with the zip open.
# expect: ok
# expect: says "3. Open closure halfway. Sew C (outer)"

load("@blocks/shapes.star", "rectangle")
design("pouch")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.6 * mm)
front, back, lf, lb = [piece(n, rectangle(n, canvas, 20 * cm, 14 * cm)) for n in ["front", "back", "lining_front", "lining_back"]]
z = zipper("closure")
seam("zip_front", front.top, z.left, lf.top)
seam("zip_back", back.top, z.right, lb.top)
seam("outer", edges(front, but = "top"), edges(back, but = "top", backward = True), allowance = 1 * cm)
seam("inner", edges(lf, but = "top"), edges(lb, but = "top", backward = True), allowance = 1 * cm, opening = (40 * pct, 60 * pct))
steps([sew("zip_front"), sew("zip_back"), sew("outer"), sew("inner"), turn(through = "inner"), close("inner"), insert(lf, into = front)])
