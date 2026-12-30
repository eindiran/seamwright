# A star cushion. Front and back are cut alike, and no edge of a star lies on itself when the star is turned over.
# expect: ok
# expect: says "Sew A (around): front all around to back all around, right sides together, 7 mm allowance."

design("star cushion")
cotton = material("cotton", construction = "woven", usable_width = 110 * cm, thickness = 0.25 * mm)
out, dip = 20 * cm, 9 * cm

points, outline = {}, {}
for i in range(5):
    a = 90 * deg + 72 * deg * i
    points["tip_%d" % i] = (out * cos(a), out * sin(a))
    points["dip_%d" % i] = (dip * cos(a + 36 * deg), dip * sin(a + 36 * deg))
for i in range(5):
    outline["a%d" % i] = line("tip_%d" % i, "dip_%d" % i)
    outline["b%d" % i] = line("dip_%d" % i, "tip_%d" % ((i + 1) % 5))
star = panel("star", points = points, edges = outline)

front, back = piece("front", star, cotton), piece("back", star, cotton)
seam("around", front, back, allowance = 7 * mm, opening = (41 * pct, 49 * pct))
steps([sew("around"), turn(through = "around"), stuff("around", "fiberfill"), close("around")])
