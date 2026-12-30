# A boxy woven top with short set-in sleeves, pulled on over the head.
#
# The solver finds a sleeve that fits the front and the back of the armhole, and a neckline that
# is wide enough for the head.

design("top")

chest = 96 * cm
bicep = 30 * cm
shoulders = 40 * cm
head = assumed("head opening", 60 * cm, reason = "most heads pass through 60 cm")
length = assumed("length from the neck", 62 * cm, reason = "ends at the hip")
chest_ease = assumed("ease around the chest", 14 * cm, reason = "a boxy fit in a fabric that does not stretch")
cap_ease = assumed("ease in the sleeve cap", 3 * pct, reason = "usual for a set-in sleeve in a light fabric")

linen = material(
    "linen",
    construction = "woven",
    usable_width = 140 * cm,
    assumed = "typical light linen",
)

half = (chest + chest_ease) / 4      # center to side seam
tip = shoulders / 2                  # center to the end of the shoulder
neck = 10 * cm                       # center to the neck end of the shoulder
drop = 4 * cm                        # slope of the shoulder
armhole = chest / 8 + 9 * cm         # height of the armhole

# Curves that start and end square to the seams run on smoothly from front to back. A larger
# `scoop` cuts the armhole deeper into the panel, for the arm that moves forward.
def body(name, neck_depth, scoop):
    shoulder = length - drop
    return panel(
        name,
        fabric = linen,
        points = {
            "hem_center": (0 * mm, 0 * mm),
            "hem": (half, 0 * mm),
            "under": (half, shoulder - armhole),
            "tip": (tip, shoulder),
            "neck": (neck, length),
            "neck_center": (0 * mm, length - neck_depth),
        },
        edges = {
            "hem": line("hem_center", "hem"),
            "side": line("hem", "under"),
            "armhole": bend("under", "tip", leave = "square", arrive = "square", full = (scoop, 0.5)),
            "shoulder": line("tip", "neck"),
            "neck": bend("neck", "neck_center", leave = "square", arrive = "left"),
            "center": line("neck_center", "hem_center"),
        },
        fold = "center",
    )

neck_depth = free("front neck depth", start = 10 * cm, between = (6 * cm, 20 * cm))
front = piece("front", body("front", neck_depth, scoop = 0.42))
back = piece("back", body("back", 3 * cm, scoop = 0.34))
require("the head fits through", total_length([front.neck, back.neck]), at_least = head)
prefer("a neckline that is not deep", neck_depth, equals = 10 * cm)

# A higher cap makes a narrower sleeve. Low and wide is easier to move in.
cap = free("sleeve cap height", start = 14 * cm, between = (8 * cm, 20 * cm))
sleeve_ease = free("ease around the arm", start = 10 * cm, between = (4 * cm, 24 * cm))
prefer("an easy sleeve", cap, equals = 14 * cm)
peak = free("sleeve cap peak, toward the front", start = 0 * cm, between = (-4 * cm, 4 * cm))

def sleeve_shape():
    arm = (bicep + sleeve_ease) / 2
    cuff = arm - 1.5 * cm
    under = 12 * cm
    return panel(
        "sleeve",
        fabric = linen,
        points = {
            "cuff_back": (-cuff, 0 * mm),
            "cuff_front": (cuff, 0 * mm),
            "arm_front": (arm, under),
            "peak": (peak, under + cap),
            "arm_back": (-arm, under),
        },
        edges = {
            "cuff": line("cuff_back", "cuff_front"),
            "under_front": line("cuff_front", "arm_front"),
            "cap_front": bend("arm_front", "peak", leave = "square", arrive = "left"),
            "cap_back": bend("peak", "arm_back", leave = "left", arrive = "square"),
            "under_back": line("arm_back", "cuff_back"),
        },
    )

# Drawn with the front of the arm at +x, which makes it the right sleeve. The wearer's right is at
# -x on the front, and at +x on the back.
shape = sleeve_shape()
right = piece("sleeve_right", shape)
left = piece("sleeve_left", shape, mirrored = True)

seam("shoulder_right", front.shoulder_l, back.shoulder_r, allowance = 10 * mm)
seam("shoulder_left", front.shoulder_r, back.shoulder_l, allowance = 10 * mm)
seam(
    "armhole_right",
    [back.armhole_r, front.armhole_l],
    layer([right.cap_back, right.cap_front], ease = cap_ease),
    allowance = 10 * mm,
)
seam(
    "armhole_left",
    [front.armhole_r, back.armhole_l],
    layer([left.cap_front, left.cap_back], ease = cap_ease),
    allowance = 10 * mm,
)
seam("side_right", [right.under_front, front.side_l], [right.under_back, back.side_r], allowance = 10 * mm)
seam("side_left", [front.side_r, left.under_front], [back.side_l, left.under_back], allowance = 10 * mm)
require("the cap's peak meets the shoulder", shape.cap_back.length, equals = back.armhole_r.length * (1 + cap_ease))

hem([front.hem, back.hem], depth = 2 * cm)
hem([right.cuff, left.cuff], depth = 1.5 * cm)
finish([front.neck, back.neck], "bound")

steps([
    sew("shoulder_right"),
    sew("shoulder_left"),
    work([front.neck, back.neck]),
    sew("armhole_right", note = "ease the sleeve in between the notches"),
    sew("armhole_left", note = "ease the sleeve in between the notches"),
    sew("side_right"),
    sew("side_left"),
    turn(through = front.hem),
    work(right.cuff),
    work(left.cuff),
    work([front.hem, back.hem]),
])

require("chest", 2 * total_length([front.hem]), equals = chest + chest_ease)
require("arm", 2 * shape.under_front.length, at_least = 20 * cm)
for point in ["tip_r", "neck_r", "under_r"]:
    require("smooth at " + point, front.corner(point) + back.corner(point), equals = 180 * deg)
require("smooth under the arm", shape.corner("arm_front") + shape.corner("arm_back"), equals = 180 * deg)
