# A pouch whose flap closes with two snaps. One is set where the flap covers it, and the other one too low.
# expect: warning trim-place "closed, the halves of "snap_right" lie 25 mm apart: one is 90 mm from flap_lining.hinge, and the other one 115 mm from front.top"
# expect: says "snap_left + snap_right: 2 x 15 mm snap"
# expect: says "Put on the 15 mm snap "snap_left": one half on flap_lining, and the other half on front, each at its mark."

load("@blocks/shapes.star", "rectangle")

design("pouch with snaps")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.5 * mm)
wide = 24 * cm

front, back = [piece(n, rectangle(n, canvas, wide, 16 * cm)) for n in ["front", "back"]]
shape = outline("flap", [
    go("tip", right = wide, round = 3 * cm),
    go("side", up = 11 * cm),
    go("hinge", left = wide),
    go("left", round = 3 * cm),
], fabric = canvas)
flap, flap_lining = piece("flap", shape), piece("flap_lining", shape, mirrored = True)

seam("around_flap", flap, flap_lining, but = "hinge", allowance = 1 * cm)
seam("hinge", back.top, layer(flap.hinge, face = "down"), layer(flap_lining.hinge, face = "up"), allowance = 1 * cm)
seam("sides", front, back, but = "top", allowance = 1 * cm)
hem(front.top, depth = 1 * cm)

snaps = [
    closure("snap_" + n, "15 mm snap", (flap_lining, (x, 2 * cm)), (front, (x, 16 * cm - down)), meet = (flap_lining.hinge, front.top))
    for n, x, down in [("left", 6 * cm, 9 * cm), ("right", 18 * cm, 11.5 * cm)]
]

steps([
    [attach(snap) for snap in snaps],
    sew("around_flap"),
    turn(through = flap.hinge),
    sew("hinge"),
    work(front.top),
    sew("sides"),
    turn(through = front.top),
])
