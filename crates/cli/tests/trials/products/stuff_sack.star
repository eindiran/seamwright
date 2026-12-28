# A stuff sack with a round base and a drawstring, in three sizes that nest.
# expect: ok
# expect: says "every requirement met in 3 of 3 sizes"
# expect: says "nylon cord, 3 mm thick: 69 / 82 / 95 cm"
# expect: says "body: cut 1 from ripstop nylon (460 / 585 / 711 mm across the grain, 310 / 390 / 470 mm along it)"

load("@blocks/shapes.star", "circle", "rectangle")

design("stuff sack")

size = sizes(
    ["S", "M", "L"],
    base = "M",
    origin = assumed_from("the brief gives no sizes: about 4, 9, and 17 liters, for clothes in a pack"),
    diameter = [14, 18, 22] * cm,
    height = [26, 34, 42] * cm,
)

around = 3.14159265 * size.diameter
sa = assumed("seam allowance", 10 * mm, reason = "usual for bags, wide enough for a french seam")
tunnel = assumed("tunnel depth", 20 * mm, reason = "room for a 3 mm cord and its knot")

ripstop = material(
    "ripstop nylon",
    construction = "woven",
    mass = 50 * gsm,
    thickness = 0.1 * mm,
    usable_width = 147 * cm,
    shrinkage = (0 * pct, 0 * pct),
    stretch = (0 * pct, 0 * pct),
    color = "#d9622b",
    origin = assumed_from("typical 1.6 oz ripstop nylon, 58 inches wide"),
)

body = piece("body", rectangle("body", ripstop, around, size.height))
base = piece("base", circle("base", ripstop, size.diameter / 2))

# The gap in the side seam lies inside the tunnel, on the outside of the sack.
top_of_gap = (size.height - 3 * mm) / size.height
low_of_gap = (size.height - tunnel + 3 * mm) / size.height
seam("side", body.right, body.left, allowance = sa, kind = "french",
     opening = (low_of_gap, top_of_gap), open_for = "the cord",
     title = "the side")
seam("around", body.bottom, [base.se, base.sw, base.nw, base.ne], allowance = sa, title = "the round base")
hem(body.top, depth = tunnel, folds = 2)

string = cord("drawstring", "nylon cord", diameter = 3 * mm, length = around + 25 * cm)
buy("cord lock for a 3 mm cord", count = 1)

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
