# The zip is bought, and is opened before the work is turned through it.
# expect: ok
# expect: says "1 x zip, for an opening of 450 mm"
# expect: says "Open the zip in A (top). Turn the work right side out through A (top)."

load("@blocks/shapes.star", "circle", "rectangle")
design("zip list")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.9 * mm)
wall = piece("wall", rectangle("wall", canvas, 50 * cm, pi * 26 * cm))
end = circle("end", canvas, 13 * cm)
end_a, end_b = piece("end_a", end), piece("end_b", end)
sa = 1 * cm
seam("top", wall.top, wall.bottom, allowance = sa, opening = (wall.top.middle, 45 * cm))
seam("a", rim_of(wall.left), end_a, allowance = sa)
seam("b", rim_of(wall.right), end_b, allowance = sa)
steps([
    attach("D ring", to = wall, at = (10 * cm, 60 * cm)),
    sew("top"), insert_zip("top"), sew("a"), sew("b"), turn(through = "top")])
