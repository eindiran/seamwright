# The points are in an order that draws a bow tie.
# expect: error crossed-outline "near (100.0 mm, 100.0 mm)"

load("parts/cloth.star", "canvas")

design("patch")
shape = panel("patch", fabric = canvas(),
    points = {"a": (0 * cm, 0 * cm), "b": (20 * cm, 20 * cm), "c": (20 * cm, 0 * cm), "d": (0 * cm, 20 * cm)},
    edges = {"one": line("a", "b"), "two": line("b", "c"), "three": line("c", "d"), "four": line("d", "a")})
patch = piece("patch", shape)
raw = [patch.one, patch.two, patch.three, patch.four]
finish(raw, "serged")
steps([work(raw)])
