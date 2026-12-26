# A sleeve whose cap height is solved so that the cap fits the armhole.

design("sleeve")

armhole = measured("armhole", 46 * cm, source = "bodice pattern")
bicep = measured("bicep", 30 * cm, source = "user message")
length = given("underarm length", 42 * cm, source = "user message")
ease = assumed("cap ease", 4 * pct, reason = "usual for a set-in woven sleeve")

poplin = material(
    "poplin",
    construction = "woven",
    mass = 115 * gsm,
    thickness = 0.2 * mm,
    usable_width = 145 * cm,
    origin = assumed_from("typical shirt poplin"),
)

half = bicep / 2 + 2 * cm
wrist = half * 0.7

# An unknown. The solver finds the value nearest to the start that meets every require().
cap = free("cap height", start = 11 * cm, between = (6 * cm, 20 * cm))

sleeve = panel(
    "sleeve",
    fabric = poplin,
    points = {
        "wrist_back": (-wrist, 0 * mm),
        "wrist_front": (wrist, 0 * mm),
        "arm_front": (half, length),
        "crown": (0 * mm, length + cap),
        "arm_back": (-half, length),
    },
    edges = {
        "hem": line("wrist_back", "wrist_front"),
        "under_front": line("wrist_front", "arm_front"),
        "cap_front": curve("arm_front", (half / 2, length), (half / 2, length + cap), "crown"),
        "cap_back": curve("crown", (-half / 2, length + cap), (-half / 2, length), "arm_back"),
        "under_back": line("arm_back", "wrist_back"),
    },
)

# The front of the arm is at +x, which makes the drawn shape the right sleeve.
right = piece("sleeve_right", sleeve)
left = piece("sleeve_left", sleeve, mirrored = True)
hem([left.hem, right.hem], depth = 10 * mm)
for s in [left, right]:
    seam(s.name + "_under", s.under_front, s.under_back, allowance = 10 * mm)

require(
    "cap fits armhole",
    sleeve.cap_front.length + sleeve.cap_back.length,
    equals = armhole * (1 + ease),
)
