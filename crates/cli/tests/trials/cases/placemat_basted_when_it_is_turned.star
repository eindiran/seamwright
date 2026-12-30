# The same, with the two layers basted first. Their right sides are outside by then.
# expect: ok
# expect: says "Lay on each other, from the bottom: one (right side down), two (right side up)."

load("@blocks/shapes.star", "rectangle")
design("placemat")
cotton = material("cotton", construction = "woven", usable_width = 140 * cm, thickness = 0.5 * mm)
one, two = [piece(n, rectangle(n, cotton, 40 * cm, 30 * cm)) for n in ["one", "two"]]
seam("around", one, two, allowance = 1 * cm, opening = (one.bottom.middle, 12 * cm))
steps([
    sew("around"),
    turn(through = "around"),
    close("around"),
    stack([one, two]),
    stitch(two, parallel(2 * cm)),
])
