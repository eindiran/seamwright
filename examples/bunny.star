# A flat stuffed bunny with a bow at its neck, for a small child.

design("bunny", for_age = 1)

height = given("height without ears", 24 * cm, source = "user message")
fleece = material("fleece", construction = "knit", usable_width = 150 * cm, mass = 220 * gsm, origin = assumed_from("typical polyester fleece"))
satin = material("satin", construction = "woven", usable_width = 140 * cm, mass = 120 * gsm, origin = assumed_from("typical polyester satin"))

w = height * 0.32          # half the width of the body
neck = height * 0.55
shape = panel(
    "bunny",
    fabric = fleece,
    points = {
        "base": (0 * mm, 0 * mm),
        "neck": (w * 0.62, neck),
        "ear_out": (w * 0.75, height * 0.93),
        "ear_tip": (w * 0.62, height * 1.38),
        "crown": (0 * mm, height),
    },
    edges = {
        "body": curve("base", (w * 1.5, 0 * mm), (w * 1.25, neck * 0.9), "neck"),
        "cheek": curve("neck", (w * 1.25, neck * 1.15), (w * 1.2, height * 0.86), "ear_out"),
        "ear": curve("ear_out", (w * 0.95, height * 1.1), (w * 0.95, height * 1.36), "ear_tip"),
        "ear_inner": curve("ear_tip", (w * 0.2, height * 1.36), (w * 0.2, height), "crown"),
        "middle": line("crown", "base"),
    },
    fold = "middle",
    marks = {"bow": (0 * mm, neck)},
)
front = piece("front", shape)
back = piece("back", shape)

all_around = ["body_r", "cheek_r", "ear_r", "ear_inner_r", "ear_inner_l", "ear_l", "cheek_l", "body_l"]
seam(
    "outline",
    [front.edge(name) for name in all_around],
    [back.edge(name) for name in ["body_l", "cheek_l", "ear_l", "ear_inner_l", "ear_inner_r", "ear_r", "cheek_r", "body_r"]],
    allowance = 7 * mm,
    opening = (2 * pct, 10 * pct),
)

ribbon = bow("bow", fabric = satin, width = 11 * cm, height = 5 * cm, tails = 8 * cm)
fluff = filling("polyester fiberfill", firmness = "medium")

steps([
    sew("outline", note = "with a stretch stitch"),
    turn(through = "outline"),
    stuff(through = "outline", filling = fluff, note = "ears first, in small pieces"),
    close("outline"),
] + ribbon.steps + [
    attach(ribbon, to = front, at = "bow", note = "through all layers, so that a child cannot pull it off"),
])

require("height without ears", shape.distance("base", "crown"), equals = height)
