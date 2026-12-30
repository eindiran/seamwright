# A nine patch that is bound together with its batting and its backing: the rim of the patchwork is one layer of the binding.
# expect: ok
# expect: says "Sew A (top_1_1): p_0_0.right to p_0_1.left"

load("@blocks/copies.star", "grid")
load("@blocks/shapes.star", "rectangle")

design("nine patch")
light = material("light cotton", construction = "woven", usable_width = 110 * cm, thickness = 0.25 * mm)
dark = material("dark cotton", construction = "woven", usable_width = 110 * cm, thickness = 0.25 * mm)
wadding = material("batting", construction = "nonwoven", usable_width = 150 * cm, thickness = 2.5 * mm)
square, count = 4 * inch, 3

shapes = [rectangle("light", light, square, square), rectangle("dark", dark, square, square)]
rows = [[piece("p_%d_%d" % (r, c), shapes[(r + c) % 2]) for c in range(count)] for r in range(count)]
top = grid("top", rows)

whole = rectangle("whole", light, count * square, count * square)
backing, batting = piece("backing", whole), piece("batting", whole, wadding)
edge = seam("edge", backing, batting, rim_of(rows[0][0].bottom), kind = "bound", allowance = 0 * mm)

steps(top.steps + [stack([backing, batting, rows[0][0]]), sew(edge)])
