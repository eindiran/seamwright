# A lined cover for a stand mixer with its bowl on: two shaped sides, and one long strip that runs from the back hem over
# the head to the front hem. The solver finds how round the corners of the sides have to be for the length of the strip.
# expect: ok
# expect: says "9 of 9 requirements met"
# expect: says "Sew A (shell_right): shell_strip (back_r, back_corner_r, top_r, front_corner_r, front_r) to shell_right (all but hem), right sides together, 10 mm allowance. Clip the allowance of shell_strip every centimeter around the curves of shell_right."
# expect: says "Sew B (shell_left): shell_strip (front_l, front_corner_l, top_l, back_corner_l, back_l) to shell_left (all but hem)"

design("mixer cover")

over_length = assumed("front to back over the mixer, from counter to counter", 975 * mm, reason = "measured on a model of a 5 quart mixer")
over_width = assumed("side to side over the mixer at the bowl, from counter to counter", 800 * mm, reason = "measured on the model")
mixer_length = assumed("length of the mixer with the handle of the bowl", 365 * mm, reason = "measured on the model")
mixer_width = assumed("width of the mixer", 236 * mm, reason = "the makers give 8.7 to 9.3 inches")
ease = assumed("ease over the mixer", 5 * mm, reason = "so that the cover hangs and is not stretched")
room = assumed("room around the mixer", 14 * mm, reason = "for a cover that slips on")
gap = assumed("hem above the counter", 8 * mm, reason = "so that the hem hangs free, and the cord fits under it")

canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.6 * mm, color = "#6f8fa8", assumed = "typical 10 oz canvas")
cotton = material("cotton", construction = "woven", usable_width = 110 * cm, thickness = 0.25 * mm, color = "#e9e2d0", assumed = "typical quilting cotton")

length = mixer_length + 20 * mm
bottom = mixer_width + room
crown = assumed("width of the strip over the head", 12 * cm, reason = "the head is 112 mm wide and round")
upright = 205 * mm                          # up to the rim of the bowl the sides are straight
height = (over_width + ease - crown) / 2 - gap
top_back, top_front = 85 * mm, 245 * mm     # where the top of the sides begins and ends
slope = assumed("fall of the top toward the front", 4 * mm, reason = "makes the hem hang level on the model")

round = free("roundness of the corners", start = 0.6, between = (0.3, 0.95))
rise = free("strip along the back corner", start = 180 * mm, between = (120 * mm, 280 * mm))
fall = free("strip along the front corner", start = 210 * mm, between = (120 * mm, 280 * mm))

def layer_of_cover(fabric, opening = None):
    side = panel(
        "side",
        fabric = fabric,
        points = {
            "hem_back": (0 * mm, 0 * mm),
            "hem_front": (length, 0 * mm),
            "rim_front": (length, upright),
            "top_front": (top_front, height - slope),
            "top_back": (top_back, height),
            "rim_back": (0 * mm, upright),
        },
        edges = {
            "hem": line("hem_back", "hem_front"),
            "front": line("hem_front", "rim_front"),
            "front_corner": curve("rim_front", (length, upright + round * (height - slope - upright)), (top_front + round * (length - top_front), height - slope), "top_front"),
            "top": line("top_front", "top_back"),
            "back_corner": curve("top_back", (top_back * (1 - round), height), (0 * mm, upright + round * (height - upright)), "rim_back"),
            "back": line("rim_back", "hem_back"),
        },
        marks = {"FRONT": (length - 40 * mm, 60 * mm), "BACK": (40 * mm, 60 * mm)},
    )
    wide, narrow = bottom / 2, crown / 2
    y1 = upright + rise
    y2 = y1 + hypot(top_front - top_back, slope)
    y3 = y2 + fall
    y4 = y3 + upright
    strip = panel(
        "strip",
        fabric = fabric,
        points = {
            "hem_back": (0 * mm, 0 * mm),
            "back": (wide, 0 * mm),
            "rim_back": (wide, upright),
            "top_back": (narrow, y1),
            "top_front": (narrow, y2),
            "rim_front": (wide, y3),
            "front": (wide, y4),
            "hem_front": (0 * mm, y4),
        },
        edges = {
            "back_hem": line("hem_back", "back"),
            "back": line("back", "rim_back"),
            "back_corner": curve("rim_back", (wide, upright + 0.4 * rise), (narrow, y1 - 0.4 * rise), "top_back"),
            "top": line("top_back", "top_front"),
            "front_corner": curve("top_front", (narrow, y2 + 0.4 * fall), (wide, y3 - 0.4 * fall), "rim_front"),
            "front": line("rim_front", "front"),
            "front_hem": line("front", "hem_front"),
            "middle": line("hem_front", "hem_back"),
        },
        fold = "middle",
        marks = {"FRONT": (0 * mm, y4 - 60 * mm), "BACK": (0 * mm, 60 * mm)},
    )
    over = piece("strip", strip)
    # As drawn, the side has the front at the right: that is the mixer's right side, where the strip has its right edge.
    right, left = piece("right", side), piece("left", side, mirrored = True)
    parts = ["back", "back_corner", "top", "front_corner", "front"]
    seams = [
        seam("right", [over.edge(p + "_r") for p in parts], [right.edge(p) for p in parts], allowance = 1 * cm, opening = opening),
        seam("left", [over.edge(p + "_l") for p in parts], [left.edge(p) for p in parts], allowance = 1 * cm),
    ]
    require("the back corners meet", over.back_corner_r.length, equals = right.back_corner.length)
    require("the front corners meet", over.front_corner_r.length, equals = right.front_corner.length)
    return struct(strip = over, right = right, left = left, seams = seams, steps = [sew(s) for s in seams])

shell = block("shell", layer_of_cover, canvas)
lining = block("lining", layer_of_cover, cotton, opening = (4 * pct, 20 * pct))

# The hem is one ring. The lining faces the other way, so its right side meets the left side of the shell.
hem_ring = seam(
    "hem",
    [shell.strip.back_hem, shell.right.hem, shell.strip.front_hem, shell.left.hem],
    [lining.strip.back_hem, lining.left.hem, lining.strip.front_hem, lining.right.hem],
    allowance = 1 * cm,
)

steps(shell.steps + lining.steps + [
    sew(hem_ring),
    turn(through = lining.seams[0]),
    close(lining.seams[0]),
    insert(lining.strip, into = shell.strip),
    press(hem_ring),
    topstitch(hem_ring),
])

require("front to back over the head", shell.strip.distance("hem_back", "hem_front"), equals = over_length + ease - 2 * gap)
require("side to side over the head", 2 * shell.right.back.length + 2 * (height - upright) + shell.strip.distance("top_back_l", "top_back_r"), equals = over_width + ease - 2 * gap)
require("room along the mixer", shell.right.hem.length, at_least = mixer_length + room)
require("room across the mixer", shell.strip.back_hem.length, at_least = mixer_width + room)
require("the opening goes around the mixer", 2 * shell.right.hem.length + shell.strip.back_hem.length + shell.strip.front_hem.length, at_least = 975 * mm)
