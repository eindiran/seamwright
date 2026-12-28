# A quilt of squares on one backing. Squares at opposite edges do not turn their corners at the same places.
# expect: ok
# expect: says "binding for seam "edge": 4350 mm, 150 mm of it for corners and ends"
# expect: says "wadding: 1 of batting, 900 x 1200 mm, measured on the fabric"

load("@blocks/shapes.star", "rectangle")

design("patchwork quilt")
red = material("red cotton", construction = "woven", usable_width = 106 * cm, thickness = 0.25 * mm, color = "#c4615a")
white = material("white cotton", construction = "woven", usable_width = 106 * cm, thickness = 0.25 * mm, color = "#f2ede4")
batting = material("batting", construction = "nonwoven", usable_width = 150 * cm, thickness = 4 * mm, color = "#e8e2d0")
square, sa = 30 * cm, 7 * mm
columns, rows = 3, 4
patch = {0: rectangle("red square", red, square, square), 1: rectangle("white square", white, square, square)}
top = [[piece("p%d%d" % (r + 1, c + 1), patch[(r + c) % 2]) for c in range(columns)] for r in range(rows)]
back = piece("back", rectangle("backing", white, columns * square, rows * square))
wadding = piece("wadding", rectangle("wadding", batting, columns * square, rows * square))

for r in range(rows):
    for c in range(columns - 1):
        seam("row%d_%d" % (r + 1, c + 1), top[r][c].right, top[r][c + 1].left, allowance = sa)
for r in range(rows - 1):
    seam("rows_%d" % (r + 1), [p.bottom for p in top[r]], [p.top for p in top[r + 1]], allowance = sa)

outline = [p.bottom for p in top[-1]] + [top[r][-1].right for r in reversed(range(rows))] + [p.top for p in reversed(top[0])] + [top[r][0].left for r in range(rows)]
seam("edge", edges(back, backward = True), edges(wadding), outline, kind = "bound", allowance = 0 * mm)
require("fits a cot blanket", total_length([p.top for p in top[0]]), equals = 90 * cm)
steps(
    [sew("row%d_%d" % (r + 1, c + 1)) for r in range(rows) for c in range(columns - 1)] +
    [sew("rows_%d" % (r + 1)) for r in range(rows - 1)] +
    [stack([back, wadding, top[0][0]], note = "Quilt in the ditch of all seams"), sew("edge")],
)
