# The back of a shape with a left and a right is cut like its front.
# expect: error loose-joint "from back.base on to back.right"
# expect: says "or cut the piece the other way around with mirrored"

load("parts/cloth.star", "batting", "cotton")

design("two pads")
names = ["base", "right", "roof_right", "roof_left", "left"]
def house(name, fabric):
    return panel(name, fabric = fabric,
        points = {"a": (0 * cm, 0 * cm), "b": (20 * cm, 0 * cm), "c": (20 * cm, 15 * cm), "d": (8 * cm, 22 * cm), "e": (0 * cm, 15 * cm)},
        edges = {"base": line("a", "b"), "right": line("b", "c"), "roof_right": line("c", "d"), "roof_left": line("d", "e"), "left": line("e", "a")})
def around(p):
    return [p.edge(name) for name in names]

side, soft = house("side", cotton()), house("soft", batting())
front, back = piece("front", side), piece("back", side)
pads = [piece("pad_%d" % i, soft) for i in (1, 2)]
seam("around", around(pads[0]), around(pads[1]), around(front), around(back), allowance = 10 * mm, opening = (2 * pct, 18 * pct))
steps([sew("around"), turn(through = "around"), close("around")])
