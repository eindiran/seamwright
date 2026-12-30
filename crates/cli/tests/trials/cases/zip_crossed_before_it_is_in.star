# A seam goes across the end of a zip that is not sewn in yet.
# expect: error step-order "seam "across" goes over an end of "closing", which is not sewn in yet"

load("@blocks/shapes.star", "rectangle")
design("zip gusset")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.9 * mm)
closing = zipper("closing")
half = rectangle("half", canvas, 20 * cm, 5 * cm)
front, back, under_front, under_back = [piece(n, half) for n in ["front", "back", "under_front", "under_back"]]
tab = piece("tab", rectangle("tab", canvas, 6 * cm, 10 * cm + closing.visible))
seam("zip_front", front.top, closing.left, under_front.top)
seam("zip_back", back.top, closing.right, under_back.top)
seam("across", [front.right, back.left], tab.left, allowance = 1 * cm)
finish([tab.top, tab.right, tab.bottom], "raw")
finish([front.left, front.bottom, back.right, back.bottom], "raw")
finish(edges(under_front, but = "top") + edges(under_back, but = "top"), "raw")
steps([sew("across"), sew("zip_front"), sew("zip_back")])
