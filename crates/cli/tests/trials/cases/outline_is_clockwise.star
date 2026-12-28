# The edges are listed clockwise.
# expect: error clockwise-outline "runs clockwise"

load("parts/cloth.star", "canvas")

design("patch")
shape = panel("patch", fabric = canvas(),
    points = {"a": (0 * cm, 0 * cm), "b": (0 * cm, 20 * cm), "c": (20 * cm, 20 * cm), "d": (20 * cm, 0 * cm)},
    edges = {"one": line("a", "b"), "two": line("b", "c"), "three": line("c", "d"), "four": line("d", "a")})
patch = piece("patch", shape)
raw = [patch.one, patch.two, patch.three, patch.four]
finish(raw, "serged")
steps([work(raw)])
