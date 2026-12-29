# The canopy of a parasol: eight gores that meet in one point.
# expect: warning cannot-sew "9.6 mm of fabric lie on each other in the point where 8 corners meet at seam "rib_7""
design("parasol canopy")
canvas = material("acrylic canvas", construction = "woven", usable_width = 150 * cm, thickness = 1.2 * mm, color = "#d8b13c", assumed = "awning acrylic")
n = 8
radius = 1 * m
low = radius * tan(180 * deg / n)
gore = panel(
    "gore",
    fabric = canvas,
    points = {"top": (0 * cm, radius), "low": (low, 0 * cm), "mid": (0 * cm, 0 * cm)},
    edges = {"hem": line("mid", "low"), "side": curve("low", (low * 0.75, radius * 0.33), (low * 0.28, radius * 0.66), "top"), "center": line("top", "mid")},
    fold = "center",
)
gores = [piece("gore_%d" % i, gore) for i in range(n)]
order = []
for i in range(n):
    seam("rib_%d" % i, gores[i].side_r, gores[(i + 1) % n].side_l, allowance = 1 * cm)
    order.append(sew("rib_%d" % i))
hem([g.hem for g in gores], depth = 1.5 * cm)
require("tip", gores[0].corner("top"), at_most = 360 * deg / n)
steps(order + [work([g.hem for g in gores]), turn(through = [g.hem for g in gores])])
