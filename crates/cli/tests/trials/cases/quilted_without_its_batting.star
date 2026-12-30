# The batting that the binding holds is not in the stack that is quilted.
# expect: warning step-order ""pad" does not lie under "s00" yet, so the quilting goes through without it"

load("@blocks/shapes.star", "rectangle", "circle")
load("@blocks/copies.star", "pair", "row", "ring", "grid")
load("@blocks/strips.star", "strip", "gusset")
load("@blocks/solids.star", "tray", "box", "cone", "ball")
canvas = material("canvas", construction = "woven", usable_width = 150 * cm, thickness = 0.5 * mm)
batting = material("batting", construction = "nonwoven", usable_width = 150 * cm, thickness = 3 * mm)
design("mat")
rows = [[piece("s%d%d" % (i, j), rectangle("s%d%d" % (i, j), canvas, 10 * cm, 10 * cm)) for j in range(4)] for i in range(3)]
top = grid("top", rows)
whole = rectangle("whole", canvas, 40 * cm, 30 * cm)
back, pad = piece("back", whole), piece("pad", whole, batting)
edge = seam("edge", back, pad, rim_of(rows[0][0].bottom), kind = "bound", allowance = 0 * mm)
steps(top.steps + [stack([back, rows[0][0]]), stitch(rows[0][0], parallel(5 * cm, 45 * deg)), sew(edge)])
