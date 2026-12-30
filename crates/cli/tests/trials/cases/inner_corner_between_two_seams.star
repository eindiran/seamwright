# The inner corner of an L is where one seam ends and the next one begins.
# expect: ok
# expect: says "Clip the allowances almost to the stitching at the inner corner between A and B."

design("corner")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.9 * mm)
shape = outline("ell", [
    go("low", right = 30 * cm), go("a", up = 10 * cm), go("step", left = 15 * cm), go("b", up = 15 * cm),
    go("top", left = 15 * cm), go("side"),
], fabric = canvas)
one, two = piece("one", shape), piece("two", shape, mirrored = True)
seam("s1", one.step, two.step, allowance = 1 * cm)
seam("s2", one.b, two.b, allowance = 1 * cm)
seam("s3", one, two, but = ["step", "b"], allowance = 1 * cm, opening = (one.low.middle, 10 * cm))
steps([sew("s1"), sew("s2"), sew("s3"), turn(through = "s3"), close("s3")])
