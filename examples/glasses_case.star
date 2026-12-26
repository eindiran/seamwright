# A soft case with rounded lower corners, a fleece lining, and a snap. Open at the top.

design("glasses case")

long = given("glasses, folded length", 16 * cm, source = "user message")
tall = given("glasses, height", 5.5 * cm, source = "user message")
thick = given("glasses, thickness", 4 * cm, source = "user message")
ease = assumed("ease around", 3 * cm, reason = "3 mm fleece takes up room. Try it with a mock-up")
above = assumed("height above the glasses", 4 * cm, reason = "room for the snap")
radius = assumed("corner radius", 3 * cm, reason = "nicely rounded, but no size was given")
sa = 7 * mm

width = tall + thick + ease / 2
height = long + thick / 2 + above

denim = material("denim", construction = "woven", usable_width = 140 * cm, origin = assumed_from("typical light denim"))
fleece = material("fleece", construction = "knit", usable_width = 145 * cm, origin = assumed_from("typical fleece"))

def face(name, fabric, marks = {}):
    return panel(
        name,
        fabric = fabric,
        points = {
            "bottom_l": (radius, 0 * mm),
            "bottom_r": (width - radius, 0 * mm),
            "side_r": (width, radius),
            "top_r": (width, height),
            "top_l": (0 * mm, height),
            "side_l": (0 * mm, radius),
        },
        edges = {
            "bottom": line("bottom_l", "bottom_r"),
            "corner_r": arc("bottom_r", "side_r", radius = radius),
            "right": line("side_r", "top_r"),
            "top": line("top_r", "top_l"),
            "left": line("top_l", "side_l"),
            "corner_l": arc("side_l", "bottom_l", radius = radius),
        },
        marks = marks,
    )

def pouch(prefix, shape, opening = None):
    front = piece(prefix + "_front", shape)
    back = piece(prefix + "_back", shape)
    seam(
        prefix + "_side",
        [front.left, front.corner_l, front.bottom, front.corner_r, front.right],
        [back.right, back.corner_r, back.bottom, back.corner_l, back.left],
        allowance = sa,
        opening = opening,
    )
    return front, back

outer_front, outer_back = pouch("outer", face("outer", denim, marks = {"snap": (width / 2, height - 2 * cm)}))
lining_front, lining_back = pouch("lining", face("lining", fleece), opening = (8 * pct, 30 * pct))
seam("rim", [outer_front.top, outer_back.top], [lining_front.top, lining_back.top], allowance = sa)

steps([
    sew("outer_side"),
    sew("lining_side"),
    manual("Clip the allowances around the lower corners"),
    sew("rim"),
    turn(through = "lining_side"),
    close("lining_side"),
    press("rim", note = "from the denim side, with low heat"),
    topstitch("rim"),
    manual("Set the snap at its marks, through denim and fleece"),
])

require("room around the glasses", total_length([outer_front.top, outer_back.top]), at_least = 2 * (tall + thick) + 2 * cm)
require("room along the glasses", outer_front.right.length, at_least = long + 2 * cm)
