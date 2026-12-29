# A fitted sheet for a twin mattress: one piece with its corners cut out and sewn up, and an elastic in the hem all around.
# expect: ok
# expect: says "fitted sheet: 0 errors, 0 warnings, 3 of 3 requirements met"
# expect: says "69 x 106 in, measured on the fabric with the second length along the grain. Cut out, seen from the right side: 15 x 15 in at each corner"
# expect: says "length of the elastic, as a part of the hem is 75 percent"
# expect: says "elastic: 170 1/2 in of elastic, 1/2 in wide, 1 in of it to lap its ends"
# expect: says "lap its ends by 1 in, and sew them together"

design("fitted sheet")

width = 38 * inch
length = 75 * inch
depth = assumed("height of the mattress", 10 * inch, reason = "a common twin mattress")
under = assumed("how far it goes under the mattress", 4 * inch, reason = "so that it stays when somebody turns over")
sa = assumed("seam allowance", 0.5 * inch, reason = "enough for a French seam")
casing = assumed("depth of the hem", 0.75 * inch, reason = "holds an elastic of half an inch")
pull = assumed("length of the elastic, as a part of the hem", 75 * pct, reason = "gathers the hem under the mattress, and still stretches over a corner")

percale = material("cotton percale", construction = "woven", usable_width = 104 * inch, thickness = 0.2 * mm, color = "#e8ecef", assumed = "sheeting by the yard, 108 inches wide")

drop = depth + under
x0, x1, x2, x3 = 0 * inch, drop, drop + width, 2 * drop + width
y0, y1, y2, y3 = 0 * inch, drop, drop + length, 2 * drop + length

shape = panel(
    "sheet",
    fabric = percale,
    points = {
        "a": (x1, y0), "b": (x2, y0), "c": (x2, y1), "d": (x3, y1), "e": (x3, y2), "f": (x2, y2),
        "g": (x2, y3), "h": (x1, y3), "i": (x1, y2), "j": (x0, y2), "k": (x0, y1), "l": (x1, y1),
    },
    edges = {
        "foot": line("a", "b"), "foot_right_1": line("b", "c"), "foot_right_2": line("c", "d"),
        "right": line("d", "e"), "head_right_1": line("e", "f"), "head_right_2": line("f", "g"),
        "head": line("g", "h"), "head_left_1": line("h", "i"), "head_left_2": line("i", "j"),
        "left": line("j", "k"), "foot_left_1": line("k", "l"), "foot_left_2": line("l", "a"),
    },
)
sheet = piece("sheet", shape)

corners = [seam(c, sheet.edge(c + "_1"), sheet.edge(c + "_2"), allowance = sa, kind = "french") for c in ["foot_right", "head_right", "head_left", "foot_left"]]
rim = [sheet.foot, sheet.right, sheet.head, sheet.left]
hem(rim, depth = casing)
band = elastic("elastic", width = 0.5 * inch, length = pull * total_length(rim))

steps([sew(c) for c in corners] + [
    turn(through = rim),
    work(rim, note = "Leave 2 inches open for the elastic"),
    thread(band, through = rim, note = "It goes in through the gap in the hem"),
    manual("Stitch the gap in the hem shut"),
])

require("width over the mattress", sheet.foot.length, at_least = width)
require("height at the corner", sheet.edge("foot_right_1").length, equals = drop)
# Stretched, the hem has to go around the mattress. Pulled together, it has to be shorter than its way around underneath.
require("the elastic pulls the hem under", pull * total_length(rim), at_most = 2 * (width + length) - 8 * under)
