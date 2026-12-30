# A five-pointed star in long fur, 40 cm across.
# expect: ok
# expect: says "Clip the allowance at the inner corners."
# expect: says "Cut the allowances off at a slant at the 5 outer corners, 3 mm from the stitching. Turn the work right side out"
design("fur star")
fur = material("long fur", construction = "knit", usable_width = 150 * cm, thickness = 12 * mm, stretch = (5 * pct, 15 * pct), one_way = True, color = "#efe6d2", assumed = "faux fur with a 20 mm pile")
sa = 1 * cm
out, inner = 20 * cm, 8.5 * cm
points, outline = {}, {}
for i in range(5):
    a = 90 * deg + 72 * deg * i
    points["tip_%d" % i] = (out * cos(a), out * sin(a))
    points["dip_%d" % i] = (inner * cos(a + 36 * deg), inner * sin(a + 36 * deg))
for i in range(5):
    outline["a_%d" % i] = line("tip_%d" % i, "dip_%d" % i)
    outline["b_%d" % i] = line("dip_%d" % i, "tip_%d" % ((i + 1) % 5))
shape = panel("star", fabric = fur, points = points, edges = outline)
front, back = piece("front", shape), piece("back", shape, mirrored = True)
seam("around", edges(front), edges(back), allowance = sa, opening = (42 * pct, 48 * pct))
require("across the tips", front.distance("tip_0", "tip_2"), at_least = 38 * cm)
steps([sew("around"), turn(through = "around"), stuff("around", "fiberfill"), close("around")])
