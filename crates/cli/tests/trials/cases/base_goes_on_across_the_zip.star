# A round case from one strip that a zip closes to a tube. The base lies across the end of the zip, so it is longer than
# the strip by what shows of the zip.
# expect: ok
# expect: says "An end of closure lies in this layer, 10 mm wide"

load("@blocks/shapes.star", "circle", "rectangle")

design("round case")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.5 * mm)
radius, high = 6 * cm, 24 * cm
closure = zipper("closure")
wide = 2 * pi * radius - closure.visible
body, facing = piece("body", rectangle("body", canvas, wide, high)), piece("facing", rectangle("facing", canvas, 3 * cm, high))
facing_2 = piece("facing_2", rectangle("facing_2", canvas, 3 * cm, high))
disc = circle("disc", canvas, radius)
base, lid = piece("base", disc), piece("lid", disc)
seam("zip_l", body.left, closure.right, facing.right)
seam("zip_r", body.right, closure.left, facing_2.left)
seam("low", body.bottom, [base.se, base.ne, base.nw, base.sw], allowance = 1 * cm)
seam("high", body.top, [lid.nw, lid.sw, lid.se, lid.ne], allowance = 1 * cm)
finish(edges(facing, but = "right") + edges(facing_2, but = "left"), "raw")
steps([sew("zip_l"), sew("zip_r"), sew("low"), sew("high"), turn(through = closure)])
