# The left side of a lining lies at the right side of its shell. The lengths match, but the ring around the hem goes on
# along a piece that is sewn to the other edge.
# expect: error loose-joint "seam "hem" goes from lining_front.bottom on to lining_right.bottom, but the two do not meet"
# expect: says "List them as [lining_front.bottom, lining_left.bottom, lining_back.bottom, lining_right.bottom]"

load("@blocks/shapes.star", "rectangle")
load("parts/cloth.star", "canvas", "cotton")

design("lined tube")

def tube(fabric):
    side = rectangle("side", fabric, 20 * cm, 30 * cm)
    names = ["front", "right", "back", "left"]
    pieces = [piece(name, side) for name in names]
    seams = [
        seam("side_%d" % i, pieces[i].right, pieces[(i + 1) % 4].left, allowance = 1 * cm)
        for i in range(4)
    ]
    return struct(pieces = {name: pieces[i] for i, name in enumerate(names)}, steps = [sew(s) for s in seams])

shell, lining = block("shell", tube, canvas()), block("lining", tube, cotton())
seam(
    "hem",
    [shell.pieces[n].bottom for n in ["front", "right", "back", "left"]],
    [lining.pieces[n].bottom for n in ["front", "right", "back", "left"]],
    allowance = 1 * cm,
)
finish([p.top for p in shell.pieces.values() + lining.pieces.values()], "serged", allowance = 5 * mm)
steps(shell.steps + lining.steps + [
    sew("hem"),
    turn(through = [p.top for p in shell.pieces.values()]),
    work([p.top for p in shell.pieces.values()]),
    work([p.top for p in lining.pieces.values()]),
])
