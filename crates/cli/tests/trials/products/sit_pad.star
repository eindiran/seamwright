# A quilted sit pad with rounded corners, bound around the edge, that rolls up and hangs from a loop.
# expect: ok
# expect: says "2 of 2 requirements met"
# expect: says "and bind the edge with 1454 mm of binding"
# expect: says "Quilt through all layers at front in rows 50 mm apart, rising to the right at 45 degrees, from the middle outward."

design("sit pad")

width = assumed("finished width", 35 * cm, reason = "wide enough to sit on, and short enough to roll for a pack")
length = assumed("finished length", 42 * cm, reason = "room to sit cross-legged is not needed: a seat, not a mat")
round = assumed("corner radius", 5 * cm, reason = "binding goes around a curve without a miter")

canvas = material(
    "cotton canvas",
    construction = "woven",
    thickness = 0.6 * mm,
    usable_width = 145 * cm,
    color = "#4f6b4a",
    assumed = "typical 10 oz cotton canvas",
)
batting = material(
    "cotton batting",
    construction = "nonwoven",
    thickness = 3 * mm,
    usable_width = 114 * cm,
    color = "#f2ead8",
    assumed = "typical cotton quilt batting",
)

def pad(name, fabric):
    w, h, r = width, length, round
    return panel(
        name,
        fabric = fabric,
        points = {
            "b_l": (r, 0 * mm), "b_r": (w - r, 0 * mm),
            "r_b": (w, r), "r_t": (w, h - r),
            "t_r": (w - r, h), "t_l": (r, h),
            "l_t": (0 * mm, h - r), "l_b": (0 * mm, r),
        },
        edges = {
            "bottom": line("b_l", "b_r"),
            "corner_br": arc("b_r", "r_b", radius = r),
            "right": line("r_b", "r_t"),
            "corner_tr": arc("r_t", "t_r", radius = r),
            "top": line("t_r", "t_l"),
            "corner_tl": arc("t_l", "l_t", radius = r),
            "left": line("l_t", "l_b"),
            "corner_bl": arc("l_b", "b_l", radius = r),
        },
    )

outer = pad("cover", canvas)
front = piece("front", outer)
back = piece("back", outer)
soft = pad("batting", batting)
soft_a = piece("batting_1", soft)
soft_b = piece("batting_2", soft)

def onward(p):
    return [p.bottom, p.corner_br, p.right, p.corner_tr, p.top, p.corner_tl, p.left, p.corner_bl]

def backward(p):
    return [p.bottom, p.corner_bl, p.left, p.corner_tl, p.top, p.corner_tr, p.right, p.corner_br]

loop = strap("hanging loop", bought = "cotton twill tape", width = 20 * mm, length = 12 * cm)
tie_a = strap("tie 1", bought = "cotton twill tape", width = 20 * mm, length = 45 * cm)
tie_b = strap("tie 2", bought = "cotton twill tape", width = 20 * mm, length = 45 * cm)

# The edge is measured from one end of the bottom.
half_way = total_length([front.bottom, front.corner_br, front.right, front.corner_tr]) + front.top.length / 2
low_middle = front.bottom.length / 2

seam(
    "edge",
    backward(back),
    onward(soft_a),
    onward(soft_b),
    onward(front),
    allowance = 0 * mm,
    kind = "bound",
    caught = [(loop.start, half_way), (loop.end, half_way), (tie_a.start, low_middle - 15 * mm), (tie_b.start, low_middle + 15 * mm)],
)

steps([
    stack([back, soft_a, soft_b, front]),
    stitch(front, parallel(5 * cm, 45 * deg)),
    sew("edge"),
    manual("Fold the free end of each tie under twice and stitch it"),
])

require("finished length", front.right.length + 2 * round, equals = length)
require("finished width", front.bottom.length + 2 * round, equals = width)
