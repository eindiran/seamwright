# A stuffed dinosaur with spikes along its back, for a child who is older than three.

load("@blocks/toy.star", "eyes", "gusset", "limbs", "points")

design("dinosaur", for_age = 3)

length = given("length", 26 * cm, source = "user message")
fleece = material("fleece", construction = "knit", usable_width = 150 * cm, mass = 220 * gsm, thickness = 1.6 * mm, stretch = (10 * pct, 25 * pct), color = "#5c8f4a", origin = assumed_from("typical polyester fleece"))
light = material("light fleece", construction = "knit", usable_width = 150 * cm, mass = 220 * gsm, thickness = 1.6 * mm, stretch = (10 * pct, 25 * pct), color = "#e6d9a8", origin = assumed_from("the same fleece in another color"))
felt = material("felt", construction = "nonwoven", usable_width = 90 * cm, thickness = 1.2 * mm, color = "#c4572e", origin = assumed_from("typical craft felt"))
fluff = filling("polyester fiberfill", firmness = "medium")
sa = 7 * mm

# The left side. It looks toward smaller x and stands on its lower edge, which the belly is sewn to.
s = length / 260
side = panel(
    "side",
    fabric = fleece,
    points = {
        "nose": (0 * s, 92 * s),
        "chest": (56 * s, 38 * s),
        "leg_a": (92 * s, 30 * s),
        "leg_b": (142 * s, 30 * s),
        "hip": (180 * s, 38 * s),
        "tail": (260 * s, 84 * s),
        "neck": (72 * s, 112 * s),
    },
    edges = {
        "throat": curve("nose", (4 * s, 66 * s), (32 * s, 44 * s), "chest"),
        "front_leg": line("chest", "leg_a"),
        "middle": line("leg_a", "leg_b"),
        "back_leg": line("leg_b", "hip"),
        "under_tail": curve("hip", (208 * s, 44 * s), (232 * s, 70 * s), "tail"),
        "back": curve("tail", (200 * s, 84 * s), (142 * s, 160 * s), "neck"),
        "head": curve("neck", (56 * s, 140 * s), (4 * s, 138 * s), "nose"),
    },
    marks = {"eye": (30 * s, 104 * s), "nostril": (9 * s, 96 * s)},
)
left, right = piece("side_left", side), piece("side_right", side, mirrored = True)

under = ["throat", "front_leg", "middle", "back_leg", "under_tail"]
belly = block("belly", gusset, fabric = light, along = [left.edge(name) for name in under], widths = [w * s for w in [0, 40, 52, 52, 40, 0]])
front = block("front_leg", limbs, fabric = fleece, top = left.front_leg.length, length = 48 * s, toe = 10 * s, allowance = sa, filling = fluff)
back = block("back_leg", limbs, fabric = fleece, top = left.back_leg.length, length = 48 * s, toe = 10 * s, allowance = sa, filling = fluff)
spikes = block("spikes", points, fabric = felt, length = left.back.length, count = 9, height = lambda i: (8 + 12 * sin(180 * deg * (i + 1) / 10)) * s)
look = block("eye", eyes, fabric = felt, left = left, right = right, at = "eye", radius = 6 * s)

seam("back", left.back, spikes.base, right.back, allowance = sa, title = "the back, with the points of the spikes inward")
seam("head", left.head, right.head, allowance = sa, title = "the head, from the neck to the nose")

def join(side, body, strip, front, back, gap = None):
    """Sews one side of the body to the belly, with the legs between them."""
    names = []
    for i, name in enumerate(under):
        leg = {"front_leg": front, "back_leg": back}.get(name)
        caught = [leg.outer.top, layer(leg.inner.top, face = "up")] if leg else []
        names.append("belly_%s_%s" % (name, side))
        layers = [body.edge(name)] + caught + [strip[i]]
        seam(names[-1], allowance = sa, opening = gap if name == "under_tail" else None, *layers)
    return [sew(name) for name in names]

seams_left = join("left", left, belly.left, front.left, back.left, gap = (10 * pct, 80 * pct))
seams_right = join("right", right, belly.right, front.right, back.right)

steps(
    look.steps + [embroider("a nostril", on = body, at = "nostril", thread = "black embroidery thread") for body in [left, right]] +
    front.left.steps + front.right.steps + back.left.steps + back.right.steps +
    [sew("back"), sew("head")] + seams_left + seams_right +
    [
        turn(through = "belly_under_tail_left"),
        stuff(through = "belly_under_tail_left", filling = fluff, note = "nose and tail first, in small pieces"),
        close("belly_under_tail_left"),
    ],
)

require("length", side.distance("nose", "tail"), equals = length, within = 5 * mm)
require("width of the belly", 52 * s, at_least = 4 * cm)
