# A small sitting stuffed fox, about 20 cm high, for a four-year-old child.
# Made from orange and white fleece with embroidered black thread eyes and nose.
# expect: ok
# expect: says "5 of 5 requirements met"
# expect: says "is stuffed, and lies beside the needle in seam "tail_join""

load("@blocks/toy.star", "gusset", "limbs")

design("fox", for_age = 4)

height = given("sitting height", 20 * cm, source = "user message")
sa = assumed("seam allowance", 7 * mm, reason = "narrow allowance for curved fleece toy seams")

orange = material(
    "orange fleece",
    construction = "knit",
    usable_width = 150 * cm,
    mass = 220 * gsm,
    thickness = 1.6 * mm,
    stretch = (10 * pct, 25 * pct),
    color = "#d96b27",
    origin = assumed_from("typical medium-weight anti-pill polyester fleece"),
)
white = material(
    "white fleece",
    construction = "knit",
    usable_width = 150 * cm,
    mass = 220 * gsm,
    thickness = 1.6 * mm,
    stretch = (10 * pct, 25 * pct),
    color = "#f4f1ea",
    origin = assumed_from("matching medium-weight anti-pill polyester fleece"),
)
fluff = filling("polyester fiberfill", firmness = "medium")

# Base scale: 200 units = target sitting height (16.4 cm to crown + ~3.8 cm upright ears).
s = height / 200

# Left side profile of the sitting fox, facing toward smaller x with a flat sitting base at y = 0.
side = panel(
    "side",
    fabric = orange,
    points = {
        "nose": (0 * s, 128 * s),
        "chin": (46 * s, 110 * s),
        "chest": (32 * s, 70 * s),
        "paw_top": (32 * s, 32 * s),
        "base_front": (44 * s, 0 * s),
        "base_back": (114 * s, 0 * s),
        "tail_bot": (136 * s, 36 * s),
        "tail_top": (130 * s, 78 * s),
        "neck_back": (102 * s, 118 * s),
        "crown": (68 * s, 164 * s),
    },
    edges = {
        "under_snout": curve("nose", (14 * s, 116 * s), (32 * s, 112 * s), "chin"),
        "chest": curve("chin", (40 * s, 98 * s), (30 * s, 86 * s), "chest"),
        "upper_belly": curve("chest", (28 * s, 56 * s), (28 * s, 44 * s), "paw_top"),
        "paw_slot": line("paw_top", "base_front"),
        "base": line("base_front", "base_back"),
        "rump": curve("base_back", (130 * s, 2 * s), (138 * s, 16 * s), "tail_bot"),
        "tail_slot": line("tail_bot", "tail_top"),
        "back": curve("tail_top", (126 * s, 96 * s), (112 * s, 108 * s), "neck_back"),
        "back_head": curve("neck_back", (102 * s, 140 * s), (90 * s, 160 * s), "crown"),
        "forehead": curve("crown", (40 * s, 166 * s), (20 * s, 140 * s), "nose"),
    },
    marks = {
        "eye": (38 * s, 138 * s),
        "nose_tip": (6 * s, 129 * s),
    },
)
left = piece("side_left", side)
right = piece("side_right", side, mirrored = True)

# White chin, cheek-underside, chest, and wide flat sitting base gusset.
belly_edges = ["under_snout", "chest", "upper_belly", "paw_slot", "base", "rump"]
belly_titles = {
    "under_snout": "under the snout",
    "chest": "the upper chest",
    "upper_belly": "the lower chest",
    "paw_slot": "the chest with the front paw caught inside",
    "base": "the sitting base",
    "rump": "the lower rump",
}
belly = block(
    "belly",
    gusset,
    fabric = white,
    along = [left.edge(name) for name in belly_edges],
    widths = [w * s for w in [0, 38, 56, 66, 74, 62, 0]],
)

# Split orange head gusset: a side-to-side crown seam lets both ears stand upright facing forward.
crown_w = assumed("crown gusset width", 72 * s, reason = "fits two 30 mm ears with a 12 mm gap between them")
ear_w = assumed("ear base width", 30 * s, reason = "wide enough to turn cleanly in fleece while staying fox-like")
ear_h = assumed("ear height", 40 * s, reason = "upright pointed fox ears bringing total sitting height to about 20 cm")
ear_gap = crown_w - 2 * ear_w

def half_head_gusset(name, edge, widest_at_top):
    """One half of the split head gusset, cut on the fold, with explicit ear-seat edges."""
    half_w = crown_w / 2
    half_gap = ear_gap / 2
    # Slight 3 mm crown arch tilts the ears naturally outward and keeps the ear seats distinct.
    arch = 3 * s
    chord = half_w / edge.length
    if widest_at_top:
        h = rise(half_w, length = edge.length, lean = (chord, chord))
        t = h / 3
        p = panel(
            name,
            fabric = orange,
            points = {
                "tip": (0 * mm, 0 * mm),
                "side": (half_w, h),
                "gap": (half_gap, h + arch),
                "mid": (0 * mm, h + arch),
            },
            edges = {
                "side_edge": curve("tip", (chord * t, t), (half_w - chord * t, h - t), "side"),
                "ear_seat": line("side", "gap"),
                "crown_mid": line("gap", "mid"),
                "center": line("mid", "tip"),
            },
            fold = "center",
        )
    else:
        h = rise(-half_w, length = edge.length, lean = (-chord, -chord))
        t = h / 3
        p = panel(
            name,
            fabric = orange,
            points = {
                "mid": (0 * mm, 0 * mm),
                "gap": (half_gap, 0 * mm),
                "side": (half_w, arch),
                "tip": (0 * mm, h + arch),
            },
            edges = {
                "crown_mid": line("mid", "gap"),
                "ear_seat": line("gap", "side"),
                "side_edge": curve("side", (half_w - chord * t, arch + t), (chord * t, arch + h - t), "tip"),
                "center": line("tip", "mid"),
            },
            fold = "center",
        )
    return piece(name, p)

crown_back = half_head_gusset("crown_back", left.back_head, widest_at_top = True)
forehead = half_head_gusset("forehead", left.forehead, widest_at_top = False)
ear_seat_len = forehead.ear_seat_r.length

# Front paws caught along the angled lower chest seam, resting forward.
paws = block(
    "paw",
    limbs,
    fabric = orange,
    top = left.paw_slot.length,
    length = 44 * s,
    toe = 0 * s,
    allowance = sa,
    filling = fluff,
)

# Pointed fox ears: orange back (outer) and white front (inner), caught in the crown seam.
def ear_panel(name, fabric):
    return panel(
        name,
        fabric = fabric,
        points = {
            "base_l": (0 * mm, 0 * mm),
            "base_r": (ear_seat_len, 0 * mm),
            "tip": (ear_seat_len * 0.5, ear_h),
        },
        edges = {
            "base": line("base_l", "base_r"),
            "right": curve("base_r", (ear_seat_len * 1.02, ear_h * 0.42), (ear_seat_len * 0.66, ear_h * 0.86), "tip"),
            "left": curve("tip", (ear_seat_len * 0.34, ear_h * 0.86), (-ear_seat_len * 0.02, ear_h * 0.42), "base_l"),
        },
    )

ear_outer_shape = ear_panel("ear_outer", orange)
ear_inner_shape = ear_panel("ear_inner", white)

def make_ear(tag):
    outer = piece("ear_%s_outer" % tag, ear_outer_shape)
    inner = piece("ear_%s_inner" % tag, ear_inner_shape)
    sew_name = "ear_%s" % tag
    seam(
        sew_name,
        [outer.right, outer.left],
        [inner.left, inner.right],
        allowance = sa,
        title = "the %s ear" % tag,
    )
    return struct(outer = outer, inner = inner, steps = [sew(sew_name), turn(through = outer.base)])

ear_l = make_ear("left")
ear_r = make_ear("right")

# Join forehead to back of crown with both ears caught facing forward (white front toward forehead).
seam(
    "crown_ear_left",
    forehead.ear_seat_l,
    ear_l.inner.base,
    layer(ear_l.outer.base, face = "up"),
    crown_back.ear_seat_l,
    allowance = sa,
    title = "the left crown with the left ear caught inside (white side toward the forehead)",
)
seam(
    "crown_center",
    forehead.crown_mid,
    crown_back.crown_mid,
    allowance = sa,
    title = "the center of the crown between the ears",
)
seam(
    "crown_ear_right",
    forehead.ear_seat_r,
    ear_r.inner.base,
    layer(ear_r.outer.base, face = "up"),
    crown_back.ear_seat_r,
    allowance = sa,
    title = "the right crown with the right ear caught inside (white side toward the forehead)",
)

# Bushy two-tone tail: orange base joined cleanly at 90 degrees to a plump white tip.
tail_h = left.tail_slot.length
# Split line leans back at angle so its normal points along the sweeping curve of the tail (45 deg up-right).
split_bot = (68 * s, 18 * s)
split_top = (34 * s, 68 * s)
# Vector along split: (-34, 50); outward perpendicular toward tip: (50, 34), unit ~ (0.827, 0.562).
nx, ny = 0.827, 0.562

tail_base_shape = panel(
    "tail_base",
    fabric = orange,
    points = {
        "root_top": (0 * mm, tail_h),
        "root_bot": (0 * mm, 0 * mm),
        "split_bot": split_bot,
        "split_top": split_top,
    },
    edges = {
        "root": line("root_top", "root_bot"),
        "lower": curve(
            "root_bot",
            (24 * s, -4 * s),
            (split_bot[0] - 24 * s * nx, split_bot[1] - 24 * s * ny),
            "split_bot",
        ),
        "split": line("split_bot", "split_top"),
        "upper": curve(
            "split_top",
            (split_top[0] - 16 * s * nx, split_top[1] - 16 * s * ny),
            (14 * s, tail_h + 10 * s),
            "root_top",
        ),
    },
)

tail_tip_shape = panel(
    "tail_tip",
    fabric = white,
    points = {
        "split_top": split_top,
        "split_bot": split_bot,
        "tip": (118 * s, 114 * s),
    },
    edges = {
        "split": line("split_top", "split_bot"),
        "lower": curve(
            "split_bot",
            (split_bot[0] + 28 * s * nx, split_bot[1] + 28 * s * ny),
            (114 * s, 68 * s),
            "tip",
        ),
        "upper": curve(
            "tip",
            (84 * s, 110 * s),
            (split_top[0] + 24 * s * nx, split_top[1] + 24 * s * ny),
            "split_top",
        ),
    },
)

tail_base_l = piece("tail_base_left", tail_base_shape)
tail_base_r = piece("tail_base_right", tail_base_shape, mirrored = True)
tail_tip_l = piece("tail_tip_left", tail_tip_shape)
tail_tip_r = piece("tail_tip_right", tail_tip_shape, mirrored = True)

seam("tail_split_left", tail_base_l.split, tail_tip_l.split, allowance = sa, title = "the white tip onto the left tail")
seam("tail_split_right", tail_base_r.split, tail_tip_r.split, allowance = sa, title = "the white tip onto the right tail")
seam(
    "tail_around",
    [tail_base_l.lower, tail_tip_l.lower, tail_tip_l.upper, tail_base_l.upper],
    [tail_base_r.lower, tail_tip_r.lower, tail_tip_r.upper, tail_base_r.upper],
    allowance = sa,
    title = "the bushy tail",
)

# Join the center back, catching the stuffed tail in the lower back seam.
seam("back", left.back, right.back, allowance = sa, title = "the upper back")
seam(
    "tail_join",
    left.tail_slot,
    tail_base_l.root,
    layer(tail_base_r.root, face = "up"),
    right.tail_slot,
    allowance = sa,
    title = "the lower back with the tail caught inside",
)

# Join each side to the assembled head gusset (back of head + forehead).
seam("head_back_left", left.back_head, crown_back.side_edge_l, allowance = sa, title = "the left back of the head")
seam("head_forehead_left", left.forehead, forehead.side_edge_l, allowance = sa, title = "the left forehead and snout")
seam("head_back_right", right.back_head, crown_back.side_edge_r, allowance = sa, title = "the right back of the head")
seam("head_forehead_right", right.forehead, forehead.side_edge_r, allowance = sa, title = "the right forehead and snout")

# Join each side to the white belly/base gusset, catching the front paws along the lower chest.
def join_belly(tag, body, strip, paw, gap = None):
    names = []
    for i, name in enumerate(belly_edges):
        caught = [paw.outer.top, layer(paw.inner.top, face = "up")] if name == "paw_slot" else []
        seam_name = "belly_%s_%s" % (name, tag)
        names.append(seam_name)
        layers = [body.edge(name)] + caught + [strip[i]]
        seam(
            seam_name,
            allowance = sa,
            opening = gap if name == "base" else None,
            title = "the %s side along %s" % (tag, belly_titles[name]),
            *layers
        )
    return [sew(name) for name in names]

belly_seams_l = join_belly("left", left, belly.left, paws.left, gap = (6 * pct, 94 * pct))
belly_seams_r = join_belly("right", right, belly.right, paws.right)

steps(
    [
        embroider("an eye in black satin stitch", on = body, at = "eye", thread = "black thread")
        for body in [left, right]
    ]
    + [
        embroider("half of the nose at the snout tip", on = body, at = "nose_tip", thread = "black thread")
        for body in [left, right]
    ]
    + ear_l.steps
    + ear_r.steps
    + [
        sew("crown_ear_left"),
        sew("crown_center"),
        sew("crown_ear_right"),
    ]
    + paws.left.steps
    + paws.right.steps
    + [
        sew("tail_split_left"),
        sew("tail_split_right"),
        press("tail_split_left", note = "press open to reduce bulk at the tail edge"),
        press("tail_split_right", note = "press open to reduce bulk at the tail edge"),
        sew("tail_around"),
        turn(through = tail_base_l.root),
        stuff(through = tail_base_l.root, filling = fluff, note = "stuff the white tip firmly, leave the last 2 cm flat"),
        sew("back"),
        sew("tail_join"),
        sew("head_back_left"),
        sew("head_forehead_left"),
        sew("head_back_right"),
        sew("head_forehead_right"),
    ]
    + belly_seams_l
    + belly_seams_r
    + [
        turn(through = "belly_base_left"),
        stuff(through = "belly_base_left", filling = fluff, note = "snout and head firmly first, then pack the sitting base evenly"),
        close("belly_base_left"),
    ]
)

on_top(forehead.crown_mid)

require("sitting height with upright ears", side.distance("base_front", "crown") + ear_h, equals = height, within = 10 * mm)
require("flat sitting base length", left.base.length, at_least = 65 * mm)
require("wide sitting base for stability", 74 * s, at_least = 65 * mm)
require("smooth upper tail across color join", tail_base_l.corner("split_top") + tail_tip_l.corner("split_top"), equals = 180 * deg, within = 2 * deg)
require("smooth lower tail across color join", tail_base_l.corner("split_bot") + tail_tip_l.corner("split_bot"), equals = 180 * deg, within = 2 * deg)
