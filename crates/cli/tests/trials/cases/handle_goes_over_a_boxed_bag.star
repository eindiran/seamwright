# A bag whose long piece goes down its front, along its base, and up its back, between two sides. Its handle goes over the
# opening, and is shorter than that way.
# expect: ok

design("boxed bag")
canvas = material("canvas", construction = "woven", usable_width = 150 * cm, thickness = 0.6 * mm)
high, deep = 30 * cm, 12 * cm
long = 2 * high + deep
body = panel(
    "body",
    fabric = canvas,
    points = {"a": (0 * cm, 0 * cm), "b": (30 * cm, 0 * cm), "c": (30 * cm, long), "d": (0 * cm, long)},
    edges = {"low": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")},
    marks = {"one": (15 * cm, 4 * cm), "two": (15 * cm, long - 4 * cm)},
)
side = panel(
    "side",
    fabric = canvas,
    points = {"a": (0 * cm, 0 * cm), "b": (deep, 0 * cm), "c": (deep, high), "d": (0 * cm, high)},
    edges = {"base": line("a", "b"), "back": line("b", "c"), "mouth": line("c", "d"), "front": line("d", "a")},
)
bag, side_r, side_l = piece("bag", body), piece("side_r", side), piece("side_l", side, mirrored = True)
seam("right", bag.right, [side_r.back, side_r.base, side_r.front], allowance = 1 * cm)
seam("left", bag.left, [side_l.back, side_l.base, side_l.front], allowance = 1 * cm)
rim = [bag.low, side_r.mouth, bag.top, side_l.mouth]
hem(rim, depth = 2 * cm)
handle = strap("handle", bought = "webbing", width = 3 * cm, length = 45 * cm)
steps([
    sew("right"), sew("left"), turn(through = rim), work(rim),
    attach(handle.start, to = bag, at = "one"), attach(handle.end, to = bag, at = "two"),
])
