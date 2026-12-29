# A bag that is 20 cm wide behind a neck of 8 mm. The opening is wide enough, and the neck is not.
# expect: warning cannot-sew "and what is pulled through there is a bundle"

design("bottle")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.5 * mm)
shape = panel(
    "half",
    fabric = canvas,
    points = {
        "a": (0 * cm, 0 * cm), "b": (20 * cm, 0 * cm), "c": (20 * cm, 10 * cm), "d": (8 * mm, 10 * cm),
        "e": (8 * mm, 20 * cm), "f": (20 * cm, 20 * cm), "g": (20 * cm, 40 * cm), "h": (0 * cm, 40 * cm),
    },
    edges = {
        "mouth": line("a", "b"), "low": line("b", "c"), "under": line("c", "d"), "neck": line("d", "e"),
        "over": line("e", "f"), "high": line("f", "g"), "top": line("g", "h"), "back": line("h", "a"),
    },
)
a, b = piece("front", shape), piece("back", shape, mirrored = True)
seam("around", edges(a, but = "mouth"), edges(b, but = "mouth"), allowance = 5 * mm)
finish([a.mouth, b.mouth], "raw")
steps([sew("around"), turn(through = [a.mouth, b.mouth])])
