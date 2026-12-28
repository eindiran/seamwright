# A round lined basket for toys, with a patch pocket and two handles, turned through a gap in the lining.
# expect: ok
# expect: says "2 of 2 requirements met"
# expect: says "Turn shell_wall + shell_base right side out and put it into lining_wall + lining_base"

load("@blocks/shapes.star", "circle", "rectangle")

design("basket")

across = given("diameter", 20 * cm, source = "user message")
height = given("height", 18 * cm, source = "user message")

canvas = material(
    "canvas", construction = "woven", usable_width = 145 * cm, mass = 340 * gsm, thickness = 0.6 * mm,
    shrinkage = (3 * pct, 2 * pct), origin = assumed_from("typical 10 oz canvas"),
)
cotton = material(
    "cotton", construction = "woven", usable_width = 110 * cm, mass = 120 * gsm, thickness = 0.25 * mm,
    shrinkage = (4 * pct, 3 * pct), origin = assumed_from("typical quilting cotton"),
)

around = 3.14159265 * across
sa = 10 * mm

def bucket(prefix, fabric, opening = None):
    wall = piece(prefix + "_wall", rectangle(prefix + "_wall", fabric, around, height))
    base = piece(prefix + "_base", circle(prefix + "_base", fabric, across / 2))
    seam(prefix + "_side", wall.right, wall.left, allowance = sa, opening = opening)
    seam(prefix + "_round", wall.bottom, [base.se, base.sw, base.nw, base.ne], allowance = sa)
    return wall, base

shell, shell_base = bucket("shell", canvas)
lining, lining_base = bucket("lining", cotton, opening = (25 * pct, 80 * pct))

pocket = piece("pocket", rectangle("pocket", canvas, 12 * cm, 10 * cm))
hem(pocket.top, depth = 15 * mm, folds = 2)
for side in [pocket.left, pocket.bottom, pocket.right]:
    finish(side, "raw", allowance = 10 * mm)

near = strap("handle_near", fabric = canvas, width = 25 * mm, length = 26 * cm)
far = strap("handle_far", fabric = canvas, width = 25 * mm, length = 26 * cm)

quarter = around / 4
gap = 5 * cm
seam(
    "rim", shell.top, lining.top, allowance = sa,
    caught = [
        (near.start, quarter - gap), (near.end, quarter + gap),
        (far.start, 3 * quarter - gap), (far.end, 3 * quarter + gap),
    ],
)

steps(near.steps + far.steps)
steps([
    work(pocket.top),
    manual("Press the sides and the bottom of the pocket under by 1 cm"),
    sew_on(pocket, onto = shell, at = (quarter - 6 * cm, 4 * cm), edges = [pocket.left, pocket.bottom, pocket.right]),
    sew("shell_side"),
    press("shell_side", note = "open"),
    sew("shell_round"),
    sew("lining_side"),
    sew("lining_round"),
    sew("rim"),
    turn(through = "lining_side"),
    close("lining_side"),
    manual("Push the lining into the shell"),
    press("rim"),
    topstitch("rim"),
])

require("diameter", shell_base.distance("e", "w"), equals = across)
require("height", shell.right.length, equals = height)
