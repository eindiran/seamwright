# The hook side of a tape goes on the wrong side of a lap, where the hem is folded to. It is set before the hem is worked.
# expect: warning step-order "the hook side of "tape" is set on "over" too early: the hem of over.bottom is folded over it later"

load("@blocks/shapes.star", "rectangle")

design("tape before hem")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.6 * mm)
sa = 1 * cm

front = piece("front", rectangle("front", canvas, 40 * cm, 40 * cm))
over = piece("over", rectangle("over", canvas, 40 * cm, 24 * cm))
under = piece("under", rectangle("under", canvas, 40 * cm, 20 * cm))
hem([over.bottom, under.top], depth = 3.2 * cm)
tape = closure("tape", "hook and loop tape", from_edge(over.bottom, 2 * cm), from_edge(under.top, 2 * cm), meet = (over.bottom, under.top), lap = 4 * cm, size = (30 * cm, 2 * cm))
low, high = 16 / 40, 20 / 40

seam("top", front.top, over.top, allowance = sa)
seam("bottom", front.bottom, under.bottom, allowance = sa)
seam("right_low", front.right.part(0, low), under.left.part(1 - 16 / 20, 1), allowance = sa)
seam("right_lap", front.right.part(low, high), over.left.part(1 - 4 / 24, 1), under.left.part(0, 4 / 20), allowance = sa)
seam("right_high", front.right.part(high, 1), over.left.part(0, 20 / 24), allowance = sa)
seam("left_low", front.left.part(1 - low, 1), under.right.part(0, 16 / 20), allowance = sa)
seam("left_lap", front.left.part(1 - high, 1 - low), over.right.part(0, 4 / 24), under.right.part(16 / 20, 1), allowance = sa)
seam("left_high", front.left.part(0, 1 - high), over.right.part(4 / 24, 1), allowance = sa)
seams = ["right_low", "right_lap", "right_high", "left_low", "left_lap", "left_high", "top", "bottom"]
steps([
    attach(tape),
    work([over.bottom, under.top]),
] + [sew(s) for s in seams] + [turn(through = over.bottom)])
