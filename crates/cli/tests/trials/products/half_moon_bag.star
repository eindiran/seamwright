# A half-moon hip bag: a zip in the gusset, a lining of ripstop, and two loops for a belt.
# expect: ok
# expect: says "An end of closure lies in this layer, 16 mm wide"
# expect: says "loop_0 + loop_1: 2 x 60 mm of 38 mm webbing"
# expect: says "Turn the work right side out through closure."
# expect: says "the bottom edge at 37 and 53 mm from the left to match D"
design("half-moon hip bag")
cork = material("cork fabric", construction = "woven", usable_width = 68 * cm, thickness = 0.8 * mm, stretch = 1 * pct, color = "#b98b5e", assumed = "cork on a polyester backing")
ripstop = material("ripstop", construction = "woven", usable_width = 150 * cm, thickness = 0.1 * mm, stretch = 2 * pct, color = "#2d5d7a", assumed = "70D nylon")
r = 13 * cm
depth = 7 * cm
sa = 1 * cm

def side(name, fabric):
    return panel(
        name,
        fabric = fabric,
        marks = {"a": (-r * 0.6, 6 * cm), "b": (r * 0.6, 6 * cm)},
        points = {"l": (-r, 0 * cm), "r": (r, 0 * cm), "top": (0 * cm, r)},
        edges = {"base": line("l", "r"), "arc_r": arc("r", "top", radius = r), "arc_l": arc("top", "l", radius = r)},
    )

def half_gusset(name, fabric, wide):
    long = pi * r
    return panel(
        name,
        fabric = fabric,
        points = {"a": (0 * cm, 0 * cm), "b": (wide, 0 * cm), "c": (wide, long), "d": (0 * cm, long)},
        edges = {"low": line("a", "b"), "outer": line("b", "c"), "high": line("c", "d"), "inner": line("d", "a")},
    )

closure = zipper("closure", width = 30 * mm)
strip = (depth - closure.visible) / 2
shell, inside = side("shell", cork), side("lining", ripstop)
front, back = piece("front", shell), piece("back", shell)
lining_front, lining_back = piece("lining_front", inside), piece("lining_back", inside)
gusset, gusset_lining = half_gusset("gusset", cork, strip), half_gusset("gusset_lining", ripstop, strip)
g_front, g_back = piece("gusset_front", gusset), piece("gusset_back", gusset)
gl_front, gl_back = piece("gusset_lining_front", gusset_lining), piece("gusset_lining_back", gusset_lining)
floor = panel(
    "floor",
    fabric = cork,
    points = {"a": (0 * cm, 0 * cm), "b": (depth, 0 * cm), "c": (depth, 2 * r), "d": (0 * cm, 2 * r)},
    edges = {"low": line("a", "b"), "outer": line("b", "c"), "high": line("c", "d"), "inner": line("d", "a")},
)
base = piece("base", floor)

loops = [strap("loop_%d" % i, bought = "38 mm webbing", width = 38 * mm, length = 6 * cm) for i in range(2)]
seam("zip_front", g_front.outer, closure.left, gl_front.outer)
seam("zip_back", g_back.inner, closure.right, gl_back.inner)
seam("end_a", [g_front.low, g_back.low], base.high, allowance = sa)
seam("end_b", [g_back.high, g_front.high], base.low, allowance = sa)
seam("front", [g_front.inner, base.inner], [front.arc_l, front.arc_r, front.base], allowance = sa)
seam("back", [back.arc_r, back.arc_l, back.base], [g_back.outer, base.outer], allowance = sa)
finish([gl_front.low, gl_front.high, gl_front.inner], "raw", allowance = sa)
finish([gl_back.low, gl_back.high, gl_back.outer], "raw", allowance = sa)
finish(edges(lining_front), "raw", allowance = sa)
finish(edges(lining_back), "raw", allowance = sa)
steps([
    sew("zip_front"), sew("zip_back"),
    topstitch("zip_front"), topstitch("zip_back"),
    stack([lining_front, front]), stack([lining_back, back]),
    attach(loops[0].start, to = back, at = "a"), attach(loops[1].start, to = back, at = "b"),
    sew("end_a"), sew("end_b"),
    sew("front"), sew("back"),
    turn(through = closure),
])
