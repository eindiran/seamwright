# A lined pouch with a pocket, a loop, and an opening, all placed by the edges that they lie on.
# expect: ok
# expect: says "Catch loop.start and loop.end between the layers at the notches."
# expect: says "Stitch tag.start onto front at "tag start", with a box and a cross."

load("@blocks/shapes.star", "rectangle")

design("pouch")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.6 * mm)
cotton = material("cotton", construction = "woven", usable_width = 110 * cm, thickness = 0.25 * mm)

shape = rectangle("side", canvas, 24 * cm, 18 * cm)
front, back = piece("front", shape), piece("back", shape)
lining_front, lining_back = piece("lining_front", shape, cotton), piece("lining_back", shape, cotton)
pocket = piece("pocket", rectangle("pocket", canvas, 12 * cm, 9 * cm))
loop = strap("loop", bought = "cotton tape", width = 15 * mm, length = 8 * cm)
tag = strap("tag", bought = "cotton tape", width = 15 * mm, length = 3 * cm)

hem(pocket.top, depth = 1.5 * cm)
hem(edges(pocket, but = "top"), depth = 1 * cm, folds = 1)
seam("around", front, back, but = "top", allowance = 1 * cm)
seam("lining", lining_front, lining_back, but = "top", allowance = 1 * cm, opening = (lining_front.bottom.middle, 9 * cm))
seam("rim_front", front.top, lining_front.top, allowance = 1 * cm)
seam("rim_back", back.top, lining_back.top, allowance = 1 * cm, caught = [(loop.start, back.top.middle), (loop.end, back.top.middle)])

steps([
    work(pocket.top),
    work(edges(pocket, but = "top")),
    sew_on(pocket, onto = front, at = from_edge(front.top, 5 * cm), edges = edges(pocket, but = "top")),
    attach(tag.start, to = front, at = from_edge(front.right.middle, 2 * cm)),
    sew("rim_front"), sew("rim_back"), sew("around"), sew("lining"),
    turn(through = "lining"), close("lining"), insert(lining_front, into = front),
])
