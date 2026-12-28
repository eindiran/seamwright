# A band between a round top and a brim of two rings, whose seam holds three layers.
# expect: ok
# expect: says "brim: cut 4 from canvas"

load("@blocks/shapes.star", "circle", "rectangle")
load("parts/cloth.star", "canvas")

design("bucket hat")
cloth = canvas()
head = given("head", 58 * cm, source = "user message")
inner = head / 3.14159265
top = piece("top", circle("top", cloth, inner / 2))
band = piece("band", rectangle("band", cloth, head, 8 * cm))
# Half a flared ring: a quarter of a circle whose inner arc is half the head.
flare = panel("brim", fabric = cloth,
    points = {"in_1": (inner, 0 * cm), "out_1": (inner + 6 * cm, 0 * cm), "out_2": (0 * cm, inner + 6 * cm), "in_2": (0 * cm, inner)},
    edges = {
        "end_1": line("in_1", "out_1"),
        "outer": arc("out_1", "out_2", radius = inner + 6 * cm),
        "end_2": line("out_2", "in_2"),
        "inner": arc("in_2", "in_1", radius = -inner),
    })
over_1, over_2, under_1, under_2 = [piece(name, flare) for name in ["over_1", "over_2", "under_1", "under_2"]]
seam("band", band.right, band.left, allowance = 10 * mm)
seam("crown", band.top, [top.se, top.sw, top.nw, top.ne], allowance = 10 * mm)
for name, one, two in [("over", over_1, over_2), ("under", under_1, under_2)]:
    seam(name + "_a", one.end_2, two.end_1, allowance = 10 * mm)
    seam(name + "_b", two.end_2, one.end_1, allowance = 10 * mm)
seam("rim", [over_1.outer, over_2.outer], [under_2.outer, under_1.outer], allowance = 8 * mm)
seam("join", band.bottom, [over_1.inner, over_2.inner], layer([under_2.inner, under_1.inner], face = "up"), allowance = 10 * mm)
steps([
    sew("band"), sew("crown"), turn(through = band.bottom),
    sew("over_a"), sew("over_b"), sew("under_a"), sew("under_b"), sew("rim"), turn(through = over_1.inner), topstitch("rim"),
    sew("join"),
])
