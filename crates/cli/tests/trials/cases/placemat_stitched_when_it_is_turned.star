# Two layers are sewn, turned, closed, and then stitched through in rows, as anybody can do from outside.
# expect: ok
# expect: says "Quilt through all layers at two in rows 20 mm apart"

load("@blocks/shapes.star", "rectangle")
design("placemat")
cotton = material("cotton", construction = "woven", usable_width = 140 * cm, thickness = 0.5 * mm)
one, two = [piece(n, rectangle(n, cotton, 40 * cm, 30 * cm)) for n in ["one", "two"]]
seam("around", one, two, allowance = 1 * cm, opening = (one.bottom.middle, 12 * cm))
steps([
    sew("around"),
    turn(through = "around"),
    close("around"),
    stitch(two, parallel(2 * cm)),
])
