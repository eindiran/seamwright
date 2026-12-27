# A flat, lined pencil case with a zip along its top. It is turned through the zip and a gap in the lining.

load("@blocks/shapes.star", "rectangle")

design("pencil case")

length = given("finished length", 21 * cm, source = "customer message")
height = given("finished height, lying flat", 8 * cm, source = "customer message")
pencil = assumed("a new pencil", 19 * cm, reason = "the longest usual one")
shorter = assumed("lining less high than the outside", 3 * mm, reason = "it lies inside, and would bunch up at the base")

canvas = material(
    "canvas",
    construction = "woven",
    usable_width = 145 * cm,
    mass = 340 * gsm,
    thickness = 0.6 * mm,
    shrinkage = (3 * pct, 2 * pct),
    origin = assumed_from("typical 10 oz canvas"),
)
cotton = material(
    "cotton lining",
    construction = "woven",
    usable_width = 110 * cm,
    mass = 120 * gsm,
    thickness = 0.25 * mm,
    shrinkage = (4 * pct, 3 * pct),
    origin = assumed_from("typical quilting cotton"),
)

# Lying flat, the zip is folded over the top edge, so half of what shows of it counts in the height.
closure = zipper("closure")
side = height - closure.visible / 2

outside = rectangle("outside", canvas, length, side)
inside = rectangle("inside", cotton, length, side - shorter)
front, back = piece("front", outside), piece("back", outside)
lining_front, lining_back = piece("lining_front", inside), piece("lining_back", inside)

seam("zip_front", front.top, closure.left, lining_front.top)
seam("zip_back", back.top, closure.right, lining_back.top)
seam(
    "around",
    [front.left, front.bottom, front.right],
    [back.right, back.bottom, back.left],
    allowance = 10 * mm,
)
seam(
    "lining",
    [lining_front.left, lining_front.bottom, lining_front.right],
    [lining_back.right, lining_back.bottom, lining_back.left],
    allowance = 10 * mm,
    opening = (36 * pct, 64 * pct),
)

steps([
    sew("zip_front"),
    press("zip_front"),
    topstitch("zip_front", note = "2 mm from the fold, through canvas, tape, and lining"),
    sew("zip_back", note = "The sides have to be level with those of the front"),
    press("zip_back"),
    topstitch("zip_back", note = "Keep the front out of the way"),
    open_zip(closure),
    sew("around"),
    sew("lining"),
    turn(through = "lining", note = "Push the corners out with a blunt stick"),
    close("lining"),
    manual("Push the lining into the case"),
])

require("finished length", front.bottom.length, equals = length)
require("finished height", front.right.length + closure.visible / 2, equals = height)
require("room for a new pencil", lining_front.bottom.length, at_least = pencil + 1 * cm)
