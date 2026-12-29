# A sleeveless, lined bodice with bust and waist darts, a zip in the back, and a bound hem, in five sizes.
# expect: ok
# expect: says "Turn the work right side out through back_left.center + back_right.center."

design("fitted bodice")

satin = material("duchess satin", construction = "woven", usable_width = 140 * cm, thickness = 0.35 * mm, color = "#7d2f4b", assumed = "polyester duchess satin")
voile = material("cotton voile", construction = "woven", usable_width = 135 * cm, thickness = 0.15 * mm, color = "#f3e9dc", assumed = "light lining cotton")

size = sizes(
    ["34", "36", "38", "40", "42"],
    base = "38",
    bust = [80, 84, 88, 92, 96] * cm,
    waist = [62, 66, 70, 74, 78] * cm,
    back_length = [40, 40.5, 41, 41.5, 42] * cm,
    shoulder = [11.7, 12, 12.3, 12.6, 12.9] * cm,
    armhole_depth = [19.3, 19.9, 20.5, 21.1, 21.7] * cm,
    bust_point = [8.6, 8.9, 9.2, 9.5, 9.8] * cm,
    assumed = "a common European size chart",
)
sa = assumed("seam allowance", 1.2 * cm, reason = "usual for a fitted garment")
bust_dart = 3 * cm
slope = 21 * deg
back_slope = 19 * deg

bust_ease, waist_ease = 5 * cm, 3 * cm
bust = (size.bust + bust_ease) / 4
waist = (size.waist + waist_ease) / 4
neck = size.bust / 20 + 3.2 * cm
strap_width = 5 * cm

front_dart = 3 * cm
back_dart = 2.6 * cm

length = size.back_length + 1 * cm
under = length - size.armhole_depth

armhole_in = free("how far the front armhole runs in", start = 3 * cm, between = (1 * cm, 8 * cm))
drop = free("how much longer the front is", start = 3 * cm)
prefer("a smooth front armhole", armhole_in, equals = 4 * cm)

def front_panel(name, fabric):
    tip = (neck + strap_width * cos(slope), length - strap_width * sin(slope))
    side_low = (waist + front_dart, -drop)
    return panel(
        name,
        fabric = fabric,
        points = {
            "neck": (0 * cm, length - 10 * cm),
            "collar": (neck, length),
            "tip": tip,
            "arm": (bust, under),
            "low": side_low,
            "mid": (0 * cm, -drop),
        },
        edges = {
            "waist": line("mid", "low"),
            "side": line("low", "arm"),
            "armhole": curve("arm", (bust - armhole_in, under), (tip[0] - 1 * cm, under + 6 * cm), "tip"),
            "shoulder": line("tip", "collar"),
            "neckline": curve("collar", (neck - 1 * cm, length - 5 * cm), (neck - 3 * cm, length - 10 * cm), "neck"),
            "center": line("neck", "mid"),
        },
        darts = {
            "bust": dart("side", at = 0.72, width = bust_dart, tip = (size.bust_point + 2 * cm, under - 5 * cm), straight = True),
            "waist_dart": dart("waist", at = size.bust_point, width = front_dart, tip = (size.bust_point, under - 8 * cm)),
        },
        fold = "center",
    )

def back_panel(name, fabric):
    tip = (neck + strap_width * cos(back_slope), length - strap_width * sin(back_slope))
    return panel(
        name,
        fabric = fabric,
        points = {
            "nape": (0 * cm, length - 4 * cm),
            "collar": (neck, length),
            "tip": tip,
            "arm": (bust, under),
            "low": (waist + back_dart, 0 * cm),
            "mid": (0 * cm, 0 * cm),
        },
        edges = {
            "waist": line("mid", "low"),
            "side": line("low", "arm"),
            "armhole": curve("arm", (bust - 3 * cm, under), (tip[0] - 0.5 * cm, under + 6 * cm), "tip"),
            "shoulder": line("tip", "collar"),
            "neckline": curve("collar", (neck - 0.7 * cm, length - 2 * cm), (neck - 3 * cm, length - 4 * cm), "nape"),
            "center": line("nape", "mid"),
        },
        darts = {"waist_dart": dart("waist", at = 0.45, width = back_dart, depth = 13 * cm)},
    )

def layer_of(prefix, fabric):
    front = piece(prefix + "front", front_panel(prefix + "front", fabric))
    shape = back_panel(prefix + "back", fabric)
    # Seen from the right side, the panel is the right half of the back.
    return struct(front = front, right = piece(prefix + "back_right", shape), left = piece(prefix + "back_left", shape, mirrored = True))

shell = layer_of("", satin)
lining = layer_of("lining_", voile)

order = []
for name, l in [("shell", shell), ("lining", lining)]:
    order += [sew(d) for d in l.front.darts + l.right.darts + l.left.darts]
    seam(name + "_shoulder_r", l.front.shoulder_r, l.left.shoulder, allowance = sa)
    seam(name + "_shoulder_l", l.front.shoulder_l, l.right.shoulder, allowance = sa)
    order += [sew(name + "_shoulder_r"), sew(name + "_shoulder_l")]

s, l = shell, lining

# The lining faces the body, so its right half lies on the left half of the shell.
seam("neckline", [s.left.neckline, s.front.neckline, s.right.neckline], [l.right.neckline, l.front.neckline, l.left.neckline], allowance = sa)
seam("armhole_r", [s.front.armhole_r, s.left.armhole], [l.front.armhole_l, l.right.armhole], allowance = sa)
seam("armhole_l", [s.right.armhole, s.front.armhole_l], [l.left.armhole, l.front.armhole_r], allowance = sa)
seam("side_r", [s.front.side_r, l.front.side_l], [s.left.side, l.right.side], allowance = sa)
seam("side_l", [l.front.side_r, s.front.side_l], [l.left.side, s.right.side], allowance = sa)
seam("center_back", s.right.center, s.left.center, allowance = 2 * cm, opening = (0, 80 * pct))
seam("lining_center", l.right.center, l.left.center, allowance = 2 * cm, opening = (0, 80 * pct), open_for = "the zip")
seam("waist", [s.right.waist, s.front.waist_l, s.front.waist_r, s.left.waist], [l.left.waist, l.front.waist_r, l.front.waist_l, l.right.waist], allowance = 0 * cm, kind = "bound")

require("bust", 2 * (shell.front.distance("arm_l", "arm_r") / 2 + shell.left.distance("arm", "nape")), at_least = size.bust)
require("waist", shell.front.waist_l.length + shell.front.waist_r.length + shell.left.waist.length + shell.right.waist.length, equals = size.waist + waist_ease)
require("neckline runs on", shell.front.corner("collar_r") + shell.left.corner("collar"), equals = 180 * deg, within = 15 * deg)
require("shoulder slope", atan2(shell.front.distance("collar_r", "tip_r") * sin(slope), shell.front.distance("collar_r", "tip_r") * cos(slope)), equals = slope)


order += [
    press("shell_shoulder_r"),
    sew("neckline"), sew("armhole_r"), sew("armhole_l"),
    turn(through = [s.left.center, s.right.center]),
    sew("side_r"), sew("side_l"),
    sew("center_back"), insert_zip("center_back"),
    sew("lining_center"),
    sew("waist"),
]
steps(order)
