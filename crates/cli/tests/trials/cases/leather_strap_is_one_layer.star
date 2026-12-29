# A belt of leather is a strip as it is cut. One end is caught in a seam, and the other one stitched down.
# expect: ok
# expect: says "belt: 1 of leather, 25 x 310 mm"
# expect: says "Stitch belt.end onto front at "buckle""

design("belt loop")
leather = material("leather", construction = "leather", usable_width = 60 * cm, thickness = 2 * mm)
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.5 * mm)
shape = panel(
    "half",
    fabric = canvas,
    points = {"a": (0 * cm, 0 * cm), "b": (30 * cm, 0 * cm), "c": (30 * cm, 30 * cm), "d": (0 * cm, 30 * cm)},
    edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")},
    marks = {"buckle": (15 * cm, 10 * cm)},
)
front, back = piece("front", shape), piece("back", shape)
belt = strap("belt", fabric = leather, width = 25 * mm, length = 30 * cm)
seam("top", front.top, back.top, allowance = 1 * cm, caught = [(belt.start, 15 * cm)])
hem(edges(front, but = "top") + edges(back, but = "top"), depth = 1 * cm)
steps([sew("top"), work(edges(front, but = "top") + edges(back, but = "top")), attach(belt.end, to = front, at = "buckle")])
