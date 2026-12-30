# A lined bag whose lining is pushed into the shell, although no step has turned the two.
# expect: error no-way-to-turn "the right sides are still inside at seam "rim", "shell""

load("@blocks/shapes.star", "rectangle")

design("lined bag that is never turned")

canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.5 * mm)
front, back, lining_front, lining_back = [
    piece(name, rectangle(name, canvas, 24 * cm, 16 * cm))
    for name in ["front", "back", "lining_front", "lining_back"]
]
seam("shell", front, back, but = "top", allowance = 1 * cm)
seam("inner", lining_front, lining_back, but = "top", allowance = 1 * cm, opening = (lining_front.bottom.middle, 10 * cm))
seam("rim", rim_of(front.top), rim_of(lining_front.top), allowance = 1 * cm)

# Pushing the lining into the shell leaves the shell as it is, with its right side in.
steps([sew("inner"), sew("shell"), sew("rim"), insert(lining_front, into = front), close("inner")])
