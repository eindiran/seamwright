# A lined cover for a machine: two sides that are lower at the front, and one strip over it that is narrower at the top.
# expect: ok
# expect: says "Put shell_right and lining_left into each other, right sides together."

load("@blocks/strips.star", "gusset")

design("machine cover")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.5 * mm)
cotton = material("cotton", construction = "woven", usable_width = 145 * cm, thickness = 0.2 * mm)
wide, top = 25 * cm, 12 * cm

side = outline("side", [
    go("hem", right = 38 * cm),
    go("front", up = 18 * cm),
    go("front_round", to = (26 * cm, 30 * cm), leave = "smooth", arrive = "smooth"),
    go("top", to = (8 * cm, 34 * cm)),
    go("back_round", to = (0 * cm, 22 * cm), leave = "smooth", arrive = "smooth"),
    go("back"),
])

def layer_of(fabric):
    right, left = piece("right", side, fabric), piece("left", side, fabric, mirrored = True)
    over = gusset("over", right, left, width = [wide, wide, top, top, wide, wide], but = "hem", fabric = fabric)
    return struct(right = right, over = over, rim = rim_of(right.hem), steps = over.steps)

shell, lining = block("shell", layer_of, canvas), block("lining", layer_of, cotton)
hem_ring = seam("hem", shell.rim, lining.rim, allowance = 1 * cm, opening = (lining.right.hem.middle, 15 * cm))

steps(shell.steps + lining.steps + [
    sew(hem_ring),
    turn(through = hem_ring),
    close(hem_ring),
    insert(lining.right, into = shell.right),
    topstitch(hem_ring),
])
require("over the machine", total_length(shell.over.near), at_least = 80 * cm)
