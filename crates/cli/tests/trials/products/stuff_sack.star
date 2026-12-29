# A stuff sack with a round base and a drawstring, in three sizes that nest.
# expect: ok
# expect: says "stuff sack L: 0 errors, 0 warnings, 3 of 3 requirements met"
# expect: says "drawstring: 690 mm of nylon cord, 3 mm wide"
# expect: says "body: 1 of ripstop nylon, 460 x 310 mm"
# expect: says "as a French seam, 10 mm allowance in all. Sew it first with wrong sides together, 5 mm from the edges."
# expect: says "Trim the allowance to half, turn right sides together, press, and sew it again, 5 mm from the fold."

load("@blocks/shapes.star", "circle", "rectangle")

design("stuff sack")

size = sizes(
    ["S", "M", "L"],
    base = "M",
    diameter = [14, 18, 22] * cm,
    height = [26, 34, 42] * cm,
)

around = 3.14159265 * size.diameter
sa = assumed("seam allowance", 10 * mm, reason = "usual for bags, wide enough for a french seam")
tunnel = assumed("tunnel depth", 20 * mm, reason = "room for a 3 mm cord and its knot")

ripstop = material(
    "ripstop nylon",
    construction = "woven",
    thickness = 0.1 * mm,
    usable_width = 147 * cm,
    stretch = (0 * pct, 0 * pct),
    color = "#d9622b",
    assumed = "typical 1.6 oz ripstop nylon, 58 inches wide",
)

body = piece("body", rectangle("body", ripstop, around, size.height))
base = piece("base", circle("base", ripstop, size.diameter / 2))

# The gap in the side seam lies inside the tunnel, on the outside of the sack.
top_of_gap = (size.height - 3 * mm) / size.height
low_of_gap = (size.height - tunnel + 3 * mm) / size.height
seam("side", body.right, body.left, allowance = sa, kind = "french",
     opening = (low_of_gap, top_of_gap), open_for = "the cord")
seam("around", body.bottom, [base.se, base.sw, base.nw, base.ne], allowance = sa)
hem(body.top, depth = tunnel, folds = 2)

string = cord("drawstring", "nylon cord", diameter = 3 * mm, length = around + 25 * cm)

steps([
    sew("side"),
    work(body.top),
    sew("around", note = "clip the lower edge of the body every 2 cm first, and zigzag the allowances together"),
    turn(through = body.top),
    thread(string, through = body.top, note = "through the gap in the side seam"),
    manual("Put both ends of the cord through the cord lock and knot them together"),
])

require("the base fits the body", total_length([base.ne, base.nw, base.sw, base.se]), equals = body.bottom.length)
require("finished height", body.right.length, equals = size.height)
require("the way around", body.top.length / 3.14159265, equals = size.diameter)
