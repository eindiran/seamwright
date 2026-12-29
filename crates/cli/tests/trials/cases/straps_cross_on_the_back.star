# A top whose two straps cross. It is open all around its hem, and each strap along both sides, so it is easy to turn.
# expect: ok

load("@blocks/shapes.star", "rectangle")

design("top with crossed straps")
cotton = material("cotton", construction = "woven", usable_width = 150 * cm, thickness = 0.3 * mm)
body = panel(
    "body",
    fabric = cotton,
    points = {
        "a": (0 * cm, 0 * cm), "b": (40 * cm, 0 * cm), "c": (40 * cm, 30 * cm), "r2": (34 * cm, 30 * cm),
        "r1": (30 * cm, 30 * cm), "l2": (10 * cm, 30 * cm), "l1": (6 * cm, 30 * cm), "d": (0 * cm, 30 * cm),
    },
    edges = {
        "hem": line("a", "b"), "right": line("b", "c"), "top_r": line("c", "r2"), "strap_r": line("r2", "r1"),
        "top": line("r1", "l2"), "strap_l": line("l2", "l1"), "top_l": line("l1", "d"), "left": line("d", "a"),
    },
)
front, back = piece("front", body), piece("back", body)
strip = rectangle("strip", cotton, 4 * cm, 45 * cm)
one, two = piece("one", strip), piece("two", strip)
seam("side_r", front.right, back.left, allowance = 1 * cm)
seam("side_l", front.left, back.right, allowance = 1 * cm)
seam("one_front", front.strap_l, one.bottom, allowance = 5 * mm)
seam("two_front", front.strap_r, two.bottom, allowance = 5 * mm)
seam("one_back", back.strap_l, one.top, allowance = 5 * mm)
seam("two_back", back.strap_r, two.top, allowance = 5 * mm)
rest = [p.edge(e) for p in [front, back] for e in ["top_r", "top", "top_l", "hem"]] + [s.edge(e) for s in [one, two] for e in ["left", "right"]]
finish(rest, "serged")
steps([sew(s) for s in ["one_front", "two_front", "one_back", "two_back", "side_r", "side_l"]] + [work(rest), turn(through = [front.hem, back.hem])])
