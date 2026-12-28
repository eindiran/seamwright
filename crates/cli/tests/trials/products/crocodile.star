# A stuffed crocodile with an open mouth, a belly gusset, four legs, and spikes along the back.
# expect: ok
# expect: says "3 of 3 requirements met"
# expect: says "leg_back: cut 4 from green cotton fleece, 2 of them with the pattern turned over"
# expect: says "Turn leg_front_left_inner + leg_front_left_outer right side out"

load("@blocks/shapes.star", "circle")

design("crocodile")

length = given("length from snout to tail", 45 * cm, source = "user message")
depth = assumed("body width at the belly", 9 * cm, reason = "round enough to stand on four legs")
sa = assumed("seam allowance", 7 * mm, reason = "usual for soft toys")

fleece = material(
    "green cotton fleece",
    construction = "knit",
    usable_width = 150 * cm,
    mass = 280 * gsm,
    thickness = 1.8 * mm,
    stretch = (10 * pct, 25 * pct),
    shrinkage = (5 * pct, 5 * pct),
    origin = assumed_from("typical brushed cotton sweatshirt fleece"),
)
light = material(
    "light belly fabric",
    construction = "knit",
    usable_width = 150 * cm,
    mass = 200 * gsm,
    thickness = 0.8 * mm,
    stretch = (10 * pct, 25 * pct),
    shrinkage = (5 * pct, 5 * pct),
    origin = assumed_from("typical cotton interlock, pale green or cream"),
)
felt = material(
    "felt",
    construction = "nonwoven",
    usable_width = 90 * cm,
    mass = 250 * gsm,
    thickness = 1.5 * mm,
    origin = assumed_from("typical craft felt"),
)

def pt(x, y):
    return (x * mm, y * mm)

# The side: head up, back at larger x. As drawn it is the crocodile's left side.

eye_at = pt(64, 338)
side = panel(
    "side",
    fabric = fleece,
    points = {
        "tail_tip": pt(10, 0),
        "rump": pt(80, 205),
        "neck": pt(76, 310),
        "brow_f": pt(84, 352),
        "snout_f": pt(72, 420),
        "nose_tip": pt(46, 460),
        "cheek_u": pt(41, 354),
        "cheek_l": pt(20, 352),
        "chin_tip": pt(6, 446),
        "jaw_b": pt(-13, 402),
        "leg_f_a": pt(-6, 334),
        "leg_f_b": pt(-9, 292),
        "leg_b_a": pt(-10, 202),
        "leg_b_b": pt(-6, 160),
        "belly_end": pt(2, 70),
    },
    edges = {
        "tail_top": curve("tail_tip", pt(24, 6), pt(60, 130), "rump"),
        "back": curve("rump", pt(86, 228), pt(82, 285), "neck"),
        "brow": curve("neck", pt(74, 322), pt(94, 335), "brow_f"),
        "snout_top": curve("brow_f", pt(76, 366), pt(72, 395), "snout_f"),
        "nose": curve("snout_f", pt(72, 450), pt(64, 462), "nose_tip"),
        "jaw_u": curve("nose_tip", pt(41, 430), pt(43, 385), "cheek_u"),
        "cheek": curve("cheek_u", pt(39, 336), pt(21, 334), "cheek_l"),
        "jaw_l": curve("cheek_l", pt(17, 380), pt(10, 415), "chin_tip"),
        "chin": curve("chin_tip", pt(-8, 450), pt(-16, 430), "jaw_b"),
        "throat": curve("jaw_b", pt(-10, 376), pt(-6, 356), "leg_f_a"),
        "leg_f": line("leg_f_a", "leg_f_b"),
        "mid": curve("leg_f_b", pt(-12, 262), pt(-13, 232), "leg_b_a"),
        "leg_b": line("leg_b_a", "leg_b_b"),
        "tail_under": curve("leg_b_b", pt(-3, 130), pt(1, 100), "belly_end"),
        "tail_end": curve("belly_end", pt(3, 40), pt(0, 8), "tail_tip"),
    },
    marks = {
        "eye": eye_at,
        "nostril": pt(60, 446),
    },
)
left = piece("side_left", side)
right = piece("side_right", side, mirrored = True)

# The belly, from the chin to under the tail, half drawn on the fold.

# Along each side of the belly, its length has to be the length of the side's edge. The solver moves
# the points along the body until it is.
y_jaw = free("belly: end of the jaw", start = 400 * mm, between = (370 * mm, 430 * mm))
y_fa = free("belly: front leg starts", start = 334 * mm, between = (300 * mm, 360 * mm))
y_fb = free("belly: front leg ends", start = 292 * mm, between = (255 * mm, 315 * mm))
y_ba = free("belly: back leg starts", start = 202 * mm, between = (170 * mm, 245 * mm))
y_bb = free("belly: back leg ends", start = 160 * mm, between = (130 * mm, 200 * mm))
y_end = free("belly: end under the tail", start = 70 * mm, between = (30 * mm, 110 * mm))
y_chin = 446 * mm
half = depth / 2

belly_panel = panel(
    "belly",
    fabric = light,
    points = {
        "end": (0 * mm, y_end),
        "bb": (34 * mm, y_bb),
        "ba": (half - 1 * mm, y_ba),
        "fb": (half - 1 * mm, y_fb),
        "fa": (37 * mm, y_fa),
        "jaw": (24 * mm, y_jaw),
        "chin_r": (15 * mm, y_chin),
        "chin_c": (0 * mm, y_chin),
    },
    edges = {
        "tail_under": curve("end", (10 * mm, y_end + 35 * mm), (24 * mm, y_bb - 35 * mm), "bb"),
        "leg_b": line("bb", "ba"),
        "mid": curve("ba", (half + 1 * mm, y_ba + 23 * mm), (half + 1 * mm, y_fb - 23 * mm), "fb"),
        "leg_f": line("fb", "fa"),
        "throat": curve("fa", (32 * mm, y_fa + 25 * mm), (26 * mm, y_jaw - 22 * mm), "jaw"),
        "jaw_side": curve("jaw", (22 * mm, y_jaw + 20 * mm), (19 * mm, y_chin - 12 * mm), "chin_r"),
        "chin": line("chin_r", "chin_c"),
        "center": line("chin_c", "end"),
    },
    fold = "center",
)
belly = piece("belly", belly_panel)

# The top of the head: a gusset from the neck to the nose.

h_crown = free("length of the head gusset", start = 165 * mm, between = (120 * mm, 220 * mm))
crown_panel = panel(
    "head_top",
    fabric = fleece,
    points = {
        "neck": pt(0, 0),
        "nose_r": (17 * mm, h_crown),
        "nose_c": (0 * mm, h_crown),
    },
    edges = {
        "rim": curve("neck", (40 * mm, h_crown * 0.35), (17 * mm, h_crown * 0.6), "nose_r"),
        "nose": line("nose_r", "nose_c"),
        "center": line("nose_c", "neck"),
    },
    fold = "center",
)
crown = piece("head_top", crown_panel)

# Inside of the mouth: the palate above the hinge, the lower jaw below.

u = free("length of the palate", start = 110 * mm, between = (80 * mm, 140 * mm))
d = free("length of the lower jaw's lining", start = 98 * mm, between = (70 * mm, 130 * mm))
cheek = left.cheek.length
mouth_panel = panel(
    "mouth",
    fabric = light,
    points = {
        "chin_c": (0 * mm, -d),
        "chin_r": (15 * mm, -d),
        "cheek_l": (32 * mm, -cheek / 2),
        "cheek_u": (32 * mm, cheek / 2),
        "nose_r": (17 * mm, u),
        "nose_c": (0 * mm, u),
    },
    edges = {
        "chin": line("chin_c", "chin_r"),
        "lower": curve("chin_r", (22 * mm, -d * 0.8), (32 * mm, -d * 0.5), "cheek_l"),
        "cheek": line("cheek_l", "cheek_u"),
        "upper": curve("cheek_u", (32 * mm, u * 0.5), (24 * mm, u * 0.8), "nose_r"),
        "nose": line("nose_r", "nose_c"),
        "center": line("nose_c", "chin_c"),
    },
    fold = "center",
)
mouth = piece("mouth", mouth_panel)

# Spikes: a felt strip with teeth, in the seam of the back.

def zigzag(name, total, count, height_at, band):
    """A strip whose straight edge `base` is caught in a seam, with `count` points on the other side.

    `band` is the felt that shows between the seam and the valleys."""
    step = total / count
    points = {"base_a": (0 * mm, 0 * mm), "p0": (band, 0 * mm)}
    edges = {"end_a": line("base_a", "p0")}
    for i in range(count):
        points["t%d" % i] = (band + height_at(i), step * (i + 0.5))
        points["p%d" % (i + 1)] = (band, step * (i + 1))
    points["base_b"] = (0 * mm, total)
    # Counterclockwise: up along the points at larger x, and back down along the straight edge.
    for i in range(count):
        edges["a%d" % i] = line("p%d" % i, "t%d" % i)
        edges["b%d" % i] = line("t%d" % i, "p%d" % (i + 1))
    edges["end_b"] = line("p%d" % count, "base_b")
    edges["base"] = line("base_b", "base_a")
    return panel(name, fabric = felt, points = points, edges = edges)

spike_count = 13
spine_length = total_length([left.tail_top, left.back])

def spike_height(i):
    # Small at the tip of the tail, and highest over the hips.
    return (8 + 14 * sin(180 * deg * (i + 1.5) / (spike_count + 3))) * mm

def felt_strip(name, total, count, height_at, band):
    strip = piece(name, zigzag(name, total, count, height_at, band))
    for edge in ["end_a", "end_b"] + ["%s%d" % (k, i) for k in ["a", "b"] for i in range(count)]:
        finish(strip.edge(edge), "raw", allowance = 0 * mm)
    return strip

spikes = felt_strip("spikes", spine_length, spike_count, spike_height, 3 * mm)
teeth = felt_strip("teeth", total_length([left.jaw_u, crown.nose, right.jaw_u]), 26, lambda i: 6 * mm, 2 * mm)

# Eyes of the light fabric. The pupil is embroidered.
eye_shape = circle("eye", light, 9 * mm)
eyes = {"left": piece("eye_left", eye_shape), "right": piece("eye_right", eye_shape)}
for eye in eyes.values():
    finish([eye.ne, eye.nw, eye.sw, eye.se], "raw", allowance = 0 * mm)

# Legs: two layers each, short, with the toes to the front.

def leg(name, top, drop, toe):
    """An outer and an inner layer. The toes point to smaller x, the front of the left side."""
    shape = panel(
        name,
        fabric = fleece,
        points = {
            "top_l": (0 * mm, 0 * mm),
            "toe": (-toe, -drop + 8 * mm),
            "heel": (top * 0.8, -drop),
            "top_r": (top, 0 * mm),
        },
        edges = {
            "front": curve("top_l", (2 * mm, -drop * 0.5), (-toe * 0.9, -drop * 0.55), "toe"),
            "sole": curve("toe", (-toe - 2 * mm, -drop - 4 * mm), (top * 0.4, -drop - 2 * mm), "heel"),
            "calf": curve("heel", (top * 1.05, -drop + 2 * mm), (top * 0.95, -drop * 0.4), "top_r"),
            "top": line("top_r", "top_l"),
        },
    )
    return shape

leg_front = leg("leg_front", left.leg_f.length, 50 * mm, 14 * mm)
leg_back = leg("leg_back", left.leg_b.length, 55 * mm, 16 * mm)

def leg_pair(name, shape, on_left):
    outer = piece(name + "_outer", shape, mirrored = not on_left)
    inner = piece(name + "_inner", shape, mirrored = on_left)
    seam(
        name,
        [outer.front, outer.sole, outer.calf],
        [inner.front, inner.sole, inner.calf],
        allowance = sa,
    )
    return outer, inner

legs = {
    "leg_front_left": leg_pair("leg_front_left", leg_front, True),
    "leg_front_right": leg_pair("leg_front_right", leg_front, False),
    "leg_back_left": leg_pair("leg_back_left", leg_back, True),
    "leg_back_right": leg_pair("leg_back_right", leg_back, False),
}

seam("spine", [left.tail_top, left.back], spikes.base, [right.tail_top, right.back], allowance = sa)
seam("head_left", [left.brow, left.snout_top, left.nose], crown.rim_l, allowance = sa)
seam("head_right", [right.brow, right.snout_top, right.nose], crown.rim_r, allowance = sa)
seam("tail", left.tail_end, right.tail_end, allowance = sa)

def join_belly(name, s, suffix, front, back, opening = None):
    e = lambda n: belly.edge(n + suffix)
    seam("chin_" + name, [s.chin, s.throat], [e("jaw_side"), e("throat")], allowance = sa)
    seam("belly_leg_front_" + name, s.leg_f, front[0].top, layer(front[1].top, face = "up"), e("leg_f"), allowance = sa)
    seam("belly_" + name, s.mid, e("mid"), allowance = sa, opening = opening)
    seam("belly_leg_back_" + name, s.leg_b, back[0].top, layer(back[1].top, face = "up"), e("leg_b"), allowance = sa)
    seam("tail_belly_" + name, s.tail_under, e("tail_under"), allowance = sa)

join_belly("left", left, "_r", legs["leg_front_left"], legs["leg_back_left"], opening = (8 * pct, 92 * pct))
join_belly("right", right, "_l", legs["leg_front_right"], legs["leg_back_right"])

seam("cheek_left", left.cheek, mouth.cheek_r, allowance = sa)
seam("cheek_right", right.cheek, mouth.cheek_l, allowance = sa)
seam("mouth_upper", [left.jaw_u, crown.nose, right.jaw_u], teeth.base, [mouth.upper_r, mouth.nose, mouth.upper_l], allowance = sa)
seam("mouth_lower", [left.jaw_l, belly.chin, right.jaw_l], [mouth.lower_r, mouth.chin, mouth.lower_l], allowance = sa)

fluff = filling("polyester fiberfill", firmness = "medium")

leg_steps = []
for name in legs:
    leg_steps += [
        sew(name, note = "with a narrow zigzag or a stretch stitch"),
        turn(through = legs[name][0].top),
        manual("Stuff the leg loosely, leave the top 1 cm empty, and baste its two layers together at the top"),
    ]

steps([
    sew_on(eyes["left"], onto = left, at = eye_at, edges = [eyes["left"].ne, eyes["left"].nw, eyes["left"].sw, eyes["left"].se]),
    sew_on(eyes["right"], onto = right, at = eye_at, edges = [eyes["right"].ne, eyes["right"].nw, eyes["right"].sw, eyes["right"].se]),
    manual("Embroider a pupil on each eye, and a nostril at each mark. No buttons: the toy is for a child under three"),
])
steps(leg_steps)
steps([
    sew("spine", note = "with the points of the spikes toward the inside"),
    sew("head_left"),
    sew("head_right"),
    sew("tail"),
])
for s in ["left", "right"]:
    steps([sew(n + s) for n in ["chin_", "belly_leg_front_", "belly_", "belly_leg_back_", "tail_belly_"]])
steps([
    sew("cheek_left"),
    sew("cheek_right"),
    sew("mouth_upper", note = "with the teeth toward the inside"),
    sew("mouth_lower"),
    turn(through = "belly_left"),
    stuff(through = "belly_left", filling = fluff, note = "tail and snout first, in small pieces"),
    close("belly_left"),
])

require("length from snout to tail", side.distance("tail_tip", "nose_tip"), equals = length, within = 15 * mm)
require("width of the belly", belly.distance("ba_l", "ba_r"), equals = depth, within = 3 * mm)
prefer("the jaw of the belly ends where the side's does", belly.jaw_side_r.length, equals = left.chin.length)
require("a mouth that opens", side.distance("nose_tip", "chin_tip"), at_least = 4 * cm)
