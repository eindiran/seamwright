# A mitt whose curves are drawn by their directions, and a lining whose curve is as long as that of the mitt.
# expect: ok
# expect: says "1 of 1 requirements met"
# expect: says "mitt: 2 of wool, 257 x 360 mm, for front, back; back with the pattern turned over"

design("mitt")
wool = material("wool", construction = "woven", usable_width = 140 * cm, thickness = 1 * mm)
wrist = 17 * cm

mitt = panel(
    "mitt",
    fabric = wool,
    points = {
        "little": (0 * cm, 0 * cm), "thumb": (wrist, 0 * cm), "heel": (wrist, 8 * cm), "tip": (23.5 * cm, 17 * cm),
        "crotch": (17.5 * cm, 18.5 * cm), "top": (8.5 * cm, 31 * cm), "knuckle": (0 * cm, 20 * cm),
    },
    edges = {
        "wrist": line("little", "thumb"),
        "side": line("thumb", "heel"),
        "thumb_out": bend("heel", "tip", leave = 25 * deg, arrive = 105 * deg, full = 0.35),
        "thumb_in": bend("tip", "crotch", leave = 105 * deg, arrive = 215 * deg, full = (0.5, 0.4)),
        "finger_in": bend("crotch", "top", leave = "up", arrive = "left"),
        "finger_out": bend("top", "knuckle", leave = "left", arrive = "smooth"),
        "outer": line("knuckle", "little"),
    },
)
front, back = piece("front", mitt), piece("back", mitt, mirrored = True)
seam("around", front, back, but = "wrist", allowance = 1 * cm)
hem([front.wrist, back.wrist], depth = 2 * cm)
steps([sew("around", note = "clip into the corner at the thumb"), turn(through = front.wrist), work([front.wrist, back.wrist])])

require("room for the hand", front.finger_in.length + front.finger_out.length, at_least = 32 * cm)
