"""A woven top without darts: a body with a front and a back, and set-in sleeves that the solver fits.

The wearer's right is at smaller x on the front, and at larger x on the back.
"""

def body(fabric, chest, shoulders, length, armhole, front_neck, back_neck = 3 * cm, neck = 10 * cm, drop = 4 * cm, allowance = 10 * mm):
    """The front and the back, with their shoulder seams.

    `chest` is the finished width all around. `shoulders` is measured from tip to tip, `length` from
    the neck end of the shoulder to the hem, `armhole` from the tip straight down, and `neck` from
    the center to the neck end. `drop` is how much lower the tip is.

    Returns `front`, `back`, and `steps`. Hems, the neckline, the sides, and the armholes are left to
    the design, or to `sleeves()`.
    """
    half, tip = chest / 4, shoulders / 2
    slope = hypot(tip - neck, drop)

    # A step from the shoulder line into the panel, square to the seam, so that the neckline and the
    # armhole run on smoothly from front to back.
    def below_shoulder(x, y, reach, side):
        return (side * (x - reach * drop / slope), y - reach * (tip - neck) / slope)

    def half_body(name, neck_depth, scoop):
        shoulder = length - drop
        under = shoulder - armhole
        bend = 0.55 * armhole
        reach = neck_depth / 0.75 * slope / (tip - neck)
        return panel(
            name,
            fabric = fabric,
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

    # The front of the armhole is hollower than the back.
    front = piece("front", half_body("front", front_neck, 2 * cm))
    back = piece("back", half_body("back", back_neck, 0 * cm))
    right = seam("shoulder_right", front.shoulder_l, back.shoulder_r, allowance = allowance)
    left = seam("shoulder_left", front.shoulder_r, back.shoulder_l, allowance = allowance)
    for point in ["tip_r", "neck_r", "under_r"]:
        require("smooth at " + point, front.corner(point) + back.corner(point), equals = 180 * deg)
    return struct(front = front, back = back, steps = [sew(right), sew(left)])

def sleeves(body, fabric, bicep, under = 12 * cm, taper = 1.5 * cm, cap = 14 * cm, cap_ease = 3 * pct, allowance = 10 * mm):
    """Two sleeves for a `body()`, sewn in flat, and the seams that close the sides.

    `under` is the length below the arm, `taper` is how much each side narrows to the cuff, and `cap`
    the height of the cap that is preferred. A higher cap makes a narrower sleeve. The solver finds
    the cap, its peak, and the ease around the arm that fit both sides of the armhole.

    Returns `right`, `left`, `ease`, and `steps`. The cuffs are left to the design.
    """
    front, back = body.front, body.back
    height = free("sleeve cap height", start = cap, between = (8 * cm, 20 * cm))
    ease = free("ease around the arm", start = 10 * cm, between = (4 * cm, 24 * cm))
    prefer("height of the sleeve cap", height, equals = cap)
    peak = free("sleeve cap peak, toward the front", start = 0 * cm, between = (-4 * cm, 4 * cm))
    arm = (bicep + ease) / 2
    cuff = arm - taper

    # The cap leaves the underarm square to the seam there, like the armhole does.
    rise = (arm - cuff) / under
    step = 0.45 * arm
    shape = panel(
        "sleeve",
        fabric = fabric,
        points = {
            "cuff_back": (-cuff, 0 * mm),
            "cuff_front": (cuff, 0 * mm),
            "arm_front": (arm, under),
            "peak": (peak, under + height),
            "arm_back": (-arm, under),
        },
        edges = {
            "cuff": line("cuff_back", "cuff_front"),
            "under_front": line("cuff_front", "arm_front"),
            "cap_front": curve("arm_front", (arm - step, under + step * rise), (peak + 0.5 * arm, under + height), "peak"),
            "cap_back": curve("peak", (peak - 0.5 * arm, under + height), (-arm + step, under + step * rise), "arm_back"),
            "under_back": line("arm_back", "cuff_back"),
        },
    )

    # Drawn with the front of the arm at larger x, which makes it the right sleeve.
    right = piece("sleeve_right", shape)
    left = piece("sleeve_left", shape, mirrored = True)
    seams = [
        seam("armhole_right", [back.armhole_r, front.armhole_l], layer([right.cap_back, right.cap_front], ease = cap_ease), allowance = allowance),
        seam("armhole_left", [front.armhole_r, back.armhole_l], layer([left.cap_front, left.cap_back], ease = cap_ease), allowance = allowance),
    ]
    sides = [
        seam("side_right", [right.under_front, front.side_l], [right.under_back, back.side_r], allowance = allowance),
        seam("side_left", [front.side_r, left.under_front], [back.side_l, left.under_back], allowance = allowance),
    ]
    require("the cap's peak meets the shoulder", shape.cap_back.length, equals = back.armhole_r.length * (1 + cap_ease))
    require("smooth under the arm", shape.corner("arm_front") + shape.corner("arm_back"), equals = 180 * deg)
    sew_in = [sew(s, note = "ease the sleeve in between the notches") for s in seams]
    return struct(right = right, left = left, ease = ease, steps = sew_in + [sew(s) for s in sides])
