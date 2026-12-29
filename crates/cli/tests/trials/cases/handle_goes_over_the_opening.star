# A bag from one piece that is folded at its base. Its handle goes over the opening, and is shorter than the way around
# the base. The second bag has sides of their own, around which its piece is bent.
# expect: ok

design("folded bag")
canvas = material("canvas", construction = "woven", usable_width = 150 * cm, thickness = 0.6 * mm)
marks = {"one": (15 * cm, 4 * cm), "two": (15 * cm, 66 * cm)}
body = panel(
    "body",
    fabric = canvas,
    points = {"a": (0 * cm, 0 * cm), "b": (30 * cm, 0 * cm), "m": (30 * cm, 35 * cm), "c": (30 * cm, 70 * cm), "d": (0 * cm, 70 * cm), "n": (0 * cm, 35 * cm)},
    edges = {"low": line("a", "b"), "r1": line("b", "m"), "r2": line("m", "c"), "high": line("c", "d"), "l1": line("d", "n"), "l2": line("n", "a")},
    marks = marks,
)
bag = piece("bag", body)
seam("right", bag.r1, bag.r2, allowance = 1 * cm)
seam("left", bag.l2, bag.l1, allowance = 1 * cm)
hem([bag.low, bag.high], depth = 2 * cm)
handle = strap("handle", bought = "webbing", width = 3 * cm, length = 45 * cm)
steps([
    work([bag.low, bag.high]), sew("right"), sew("left"), turn(through = [bag.low, bag.high]),
    attach(handle.start, to = bag, at = "one"), attach(handle.end, to = bag, at = "two"),
])
