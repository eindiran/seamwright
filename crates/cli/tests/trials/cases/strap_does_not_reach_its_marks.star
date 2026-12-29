# A handle of 5 cm whose ends are stitched down 10 cm apart. One of 20 cm stands up between them.
# expect: warning trim-place ""short" is 50 mm long, but its ends are 100 mm apart on "panel""

design("two handles")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.5 * mm)
shape = panel(
    "panel",
    fabric = canvas,
    points = {"a": (0 * cm, 0 * cm), "b": (20 * cm, 0 * cm), "c": (20 * cm, 20 * cm), "d": (0 * cm, 20 * cm)},
    edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")},
    marks = {n: (x * cm, y * cm) for n, x, y in [("a1", 5, 5), ("a2", 15, 5), ("b1", 5, 15), ("b2", 15, 15)]},
)
p = piece("panel", shape)
hem(edges(p), depth = 1 * cm)
short, long = [strap(n, bought = "webbing", width = 2 * cm, length = l * cm) for n, l in [("short", 5), ("long", 20)]]
steps([
    work(edges(p)),
    attach(short.start, to = p, at = "a1"), attach(short.end, to = p, at = "a2"),
    attach(long.start, to = p, at = "b1"), attach(long.end, to = p, at = "b2"),
])
