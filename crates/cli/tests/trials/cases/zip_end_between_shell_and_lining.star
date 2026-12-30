# A seam goes across the end of a zip with fabric on both of its sides in both layers.
# expect: ok

load("@blocks/shapes.star", "rectangle")
design("zip twice")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.9 * mm)
closing = zipper("closing")
half = rectangle("half", canvas, 20 * cm, 5 * cm)
front, back, under_front, under_back = [piece(n, half) for n in ["front", "back", "under_front", "under_back"]]
seam("zip_front", front.top, closing.left, under_front.top)
seam("zip_back", back.top, closing.right, under_back.top)
seam("across", [front.right, back.left], [under_front.left, under_back.right], allowance = 1 * cm)
finish([front.left, front.bottom, back.right, back.bottom], "raw")
finish([under_front.right, under_front.bottom, under_back.left, under_back.bottom], "raw")
steps([sew("zip_front"), sew("zip_back"), sew("across")])
