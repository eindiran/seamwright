# A ball of six gores in three colors.
# expect: ok
# expect: says "gore yellow: cut 2 from yellow"

load("parts/cloth.star", "cotton")

design("ball")
half, wide = 14 * cm, 4.7 * cm
def gore(name, fabric):
    return panel(name, fabric = fabric,
        points = {"south": (0 * cm, -half), "north": (0 * cm, half)},
        edges = {
            "right": curve("south", (wide, -half * 0.45), (wide, half * 0.45), "north"),
            "left": curve("north", (-wide, half * 0.45), (-wide, -half * 0.45), "south"),
        })
shapes = [gore("gore " + color, cotton(color, thickness = 1 * mm)) for color in ["red", "yellow", "blue"]]
gores = [piece("gore_%d" % i, shapes[i % 3]) for i in range(6)]
for i in range(6):
    seam("side_%d" % i, gores[i].right, gores[(i + 1) % 6].left, allowance = 6 * mm, opening = (35 * pct, 65 * pct) if i == 5 else None)
steps([sew("side_%d" % i) for i in range(6)])
steps([turn(through = "side_5"), stuff(through = "side_5", filling = filling("polyester fiberfill")), close("side_5")])
