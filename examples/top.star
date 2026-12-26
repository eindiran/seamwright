# A boxy woven top with short set-in sleeves, pulled on over the head.
#
# The solver finds a sleeve that fits the front and the back of the armhole, and a neckline that
# is wide enough for the head.

design("top")

chest = measured("chest", 96 * cm, source = "user message")
bicep = measured("bicep", 30 * cm, source = "user message")
shoulders = measured("shoulder to shoulder", 40 * cm, source = "user message")
head = assumed("head opening", 60 * cm, reason = "most heads pass through 60 cm")
length = assumed("length from the neck", 62 * cm, reason = "ends at the hip")
chest_ease = assumed("ease around the chest", 14 * cm, reason = "a boxy fit in a fabric that does not stretch")
cap_ease = assumed("ease in the sleeve cap", 3 * pct, reason = "usual for a set-in sleeve in a light fabric")

linen = material(
    "linen",
    construction = "woven",
    usable_width = 140 * cm,
    mass = 160 * gsm,
    origin = assumed_from("typical light linen"),
)

half = (chest + chest_ease) / 4      # center to side seam
tip = shoulders / 2                  # center to the end of the shoulder
neck = 10 * cm                       # center to the neck end of the shoulder
drop = 4 * cm                        # slope of the shoulder
armhole = chest / 8 + 9 * cm         # height of the armhole

# A step from the shoulder line into the panel, square to the seam, so that the neckline and the
# armhole run on smoothly from front to back.
slope = hypot(tip - neck, drop)
def below_shoulder(x, y, reach, side):
    return (side * (x - reach * drop / slope), y - reach * (tip - neck) / slope)

def body(name, neck_depth, scoop):
    shoulder = length - drop
    under = shoulder - armhole
    bend = 0.55 * armhole
    reach = neck_depth / 0.75 * slope / (tip - neck)
    return panel(
        name,
        fabric = linen,
        points = {
            "hem_l": (-half, 0 * mm),
            "hem_r": (half, 0 * mm),
            "under_r": (half, under),
            "tip_r": (tip, shoulder),
            "neck_r": (neck, length),
            "neck_l": (-neck, length),
            "tip_l": (-tip, shoulder),
            "under_l": (-half, under),
        },
        edges = {
            "hem": line("hem_l", "hem_r"),
            "side_r": line("hem_r", "under_r"),
            "armhole_r": curve("under_r", (tip - scoop, under), below_shoulder(tip, shoulder, bend, 1), "tip_r"),
            "shoulder_r": line("tip_r", "neck_r"),
            "neck": curve("neck_r", below_shoulder(neck, length, reach, 1), below_shoulder(neck, length, reach, -1), "neck_l"),
            "shoulder_l": line("neck_l", "tip_l"),
            "armhole_l": curve("tip_l", below_shoulder(tip, shoulder, bend, -1), (-(tip - scoop), under), "under_l"),
            "side_l": line("under_l", "hem_l"),
        },
    )

neck_depth = free("front neck depth", start = 10 * cm, between = (6 * cm, 20 * cm))
front = piece("front", body("front", neck_depth, 2 * cm))
back = piece("back", body("back", 3 * cm, 0 * cm))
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
    # The cap leaves the underarm square to the seam there, like the armhole does.
    rise = (arm - cuff) / under
    step = 0.45 * arm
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
            "cap_front": curve("arm_front", (arm - step, under + step * rise), (peak + 0.5 * arm, under + cap), "peak"),
            "cap_back": curve("peak", (peak - 0.5 * arm, under + cap), (-arm + step, under + step * rise), "arm_back"),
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
    work(front.neck),
    work(back.neck),
    sew("armhole_right", note = "ease the sleeve in between the notches"),
    sew("armhole_left", note = "ease the sleeve in between the notches"),
    sew("side_right"),
    sew("side_left"),
    turn(through = front.hem),
    work(right.cuff),
    work(left.cuff),
    work(front.hem),
    work(back.hem),
])

require("chest", 2 * total_length([front.hem]), equals = chest + chest_ease)
require("arm", 2 * shape.under_front.length, at_least = 20 * cm)
for point in ["tip_r", "neck_r", "under_r"]:
    require("smooth at " + point, front.corner(point) + back.corner(point), equals = 180 * deg)
require("smooth under the arm", shape.corner("arm_front") + shape.corner("arm_back"), equals = 180 * deg)
