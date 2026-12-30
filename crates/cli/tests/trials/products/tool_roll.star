# A tool roll of vegetable-tanned leather. The outer side is two pieces, since no hide is wide enough, lapped in the middle.
# A row of pockets is stitched onto the inside with raw edges, and the top folds down over the tools.
# expect: ok
# expect: says "tool roll: 0 errors, 0 warnings, 2 of 2 requirements met"
# expect: says "lapped over each other by 3/4 in, 3/8 in allowance"
# expect: says "Stitch through all layers at large along the lines "large divider 1" and "large divider 2", and back and forth at the ends."

load("@blocks/shapes.star", "rectangle")

design("tool roll")

# The width of each pocket, from the left as seen from the inside. No hide is wide enough for one strip.
tools = [[2, 2, 2.5, 3, 3.5] * inch, [3, 4, 6] * inch]
width = 26 * inch
height = assumed("height below the flap", 14 * inch, reason = "for tools of up to 13 inches")
flap = assumed("flap over the tools", 4 * inch, reason = "keeps them from sliding out")
pocket_height = assumed("height of the pockets", 7 * inch, reason = "holds a tool below its middle")
edge = assumed("stitching from the raw edge", 0.125 * inch, reason = "usual for leather")
lap = assumed("overlap in the middle", 0.75 * inch, reason = "room for two lines of stitching")

hide = material("veg-tan leather", construction = "leather", usable_width = 22 * inch, thickness = 1.6 * mm, color = "#a9713f", assumed = "4 ounce cowhide, a double shoulder")

half = rectangle("half", hide, width / 2, height + flap, marks = {"flap": [(0 * inch, height), (width / 2, height)], "tie": (width / 2 - 1 * inch, height / 2)})
left, right = piece("left", half), piece("right", half)
def strip(name, widths):
    lines = {"%s divider %d" % (name, i + 1): [(sum(widths[:i + 1]), 0 * inch), (sum(widths[:i + 1]), pocket_height)] for i in range(len(widths) - 1)}
    return piece(name, rectangle(name, hide, sum(widths), pocket_height, marks = lines))

# Seen from the inside, the right half of the outer side lies at the left.
small, large = strip("small", tools[0]), strip("large", tools[1])
strips = [(small, tools[0]), (large, tools[1])]

middle = seam("middle", left.right, right.left, allowance = lap / 2, kind = "lapped")
low = pocket_height / (height + flap)
edge_small = seam("edge_small", layer([right.right.part(0, low), right.bottom], face = "down"), layer([small.left, small.bottom], face = "up"), allowance = edge)
edge_large = seam("edge_large", layer([left.bottom, left.left.part(1 - low, 1)], face = "down"), layer([large.bottom, large.right], face = "up"), allowance = edge)
finish([small.top, small.right, large.top, large.left, left.top, right.top], "raw", allowance = edge)
finish([left.left, right.right], "raw", allowance = edge)

tie = strap("tie", bought = "leather lace", width = 0.375 * inch, length = 40 * inch)

steps([
    sew(middle),
    topstitch(middle, note = "Two lines, each 1/8 inch from an edge"),
    sew(edge_small),
    sew(edge_large),
    manual("Stitch the two inner ends of the pockets down, 1/8 inch from their edges"),
    [stitch(strip, ["%s divider %d" % (strip.name, i + 1) for i in range(len(widths) - 1)]) for strip, widths in strips],
    [attach("rivet", to = strip, at = (sum(widths[:i + 1]), pocket_height - 0.25 * inch)) for strip, widths in strips for i in range(len(widths) - 1)],
    attach(tie.start, to = right, at = "tie"),
])

require("room for the tools", small.top.length + large.top.length, equals = width)
require("each strip fills its half", small.bottom.length, equals = right.bottom.length)
