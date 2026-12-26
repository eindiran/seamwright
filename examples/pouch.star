# A lined pouch with a flat base, turned through a gap in the lining.

design("pouch")

width = given("finished width", 22 * cm, source = "user message")
height = given("finished height", 15 * cm, source = "user message")
depth = assumed("base depth", 6 * cm, reason = "no depth was given")

canvas = material(
    "canvas",
    construction = "woven",
    mass = 340 * gsm,
    thickness = 0.6 * mm,
    usable_width = 145 * cm,
    shrinkage = (3 * pct, 2 * pct),
    origin = assumed_from("typical 10 oz cotton canvas"),
)
cotton = material(
    "cotton",
    construction = "woven",
    mass = 120 * gsm,
    thickness = 0.25 * mm,
    usable_width = 110 * cm,
    shrinkage = (4 * pct, 3 * pct),
    origin = assumed_from("typical quilting cotton"),
)

# One side of the bag. The square cut from each lower corner becomes half the base depth.
def side(name, fabric):
    w = width + depth
    h = height + depth / 2
    n = depth / 2
    return panel(
        name,
        fabric = fabric,
        points = {
            "base_l": (n, 0 * mm),
            "base_r": (w - n, 0 * mm),
            "notch_r": (w - n, n),
            "side_r": (w, n),
            "top_r": (w, h),
            "top_l": (0 * mm, h),
            "side_l": (0 * mm, n),
            "notch_l": (n, n),
        },
        edges = {
            "base": line("base_l", "base_r"),
            "box_r_base": line("base_r", "notch_r"),
            "box_r_side": line("notch_r", "side_r"),
            "right": line("side_r", "top_r"),
            "top": line("top_r", "top_l"),
            "left": line("top_l", "side_l"),
            "box_l_side": line("side_l", "notch_l"),
            "box_l_base": line("notch_l", "base_l"),
        },
    )

# A panel is a part. A piece is one cut copy of it.
def bag(prefix, fabric, base_opening = None):
    shape = side(prefix, fabric)
    front = piece(prefix + "_front", shape)
    back = piece(prefix + "_back", shape)
    seam(prefix + "_base", front.base, back.base, allowance = 10 * mm, opening = base_opening)
    seam(prefix + "_right", front.right, back.left, allowance = 10 * mm)
    seam(prefix + "_left", front.left, back.right, allowance = 10 * mm)

    # Folding a corner flat brings the base seam onto the side seam. Both layers are listed
    # from the same end of the seam.
    seam(
        prefix + "_corner_r",
        [back.box_l_base, front.box_r_base],
        [back.box_l_side, front.box_r_side],
        allowance = 10 * mm,
    )
    seam(
        prefix + "_corner_l",
        [front.box_l_base, back.box_r_base],
        [front.box_l_side, back.box_r_side],
        allowance = 10 * mm,
    )
    return front, back

shell_front, shell_back = bag("shell", canvas)
lining_front, lining_back = bag("lining", cotton, base_opening = (30 * pct, 70 * pct))
seam("top_front", shell_front.top, lining_front.top, allowance = 10 * mm)
seam("top_back", shell_back.top, lining_back.top, allowance = 10 * mm)

steps([sew(p + s) for p in ["shell", "lining"] for s in ["_base", "_right", "_left", "_corner_r", "_corner_l"]])
steps([
    sew("top_front"),
    sew("top_back"),
    turn(through = "lining_base"),
    close("lining_base"),
    manual("Push the lining into the shell"),
    press("top_front"),
    press("top_back"),
])

# Measured on the drawn pieces, so a slip in the drafting above shows up here.
require("finished width", shell_front.base.length, equals = width)
require("finished height", shell_front.right.length, equals = height)
require("finished depth", total_length([shell_front.box_r_base, shell_front.box_r_side]), equals = depth)
