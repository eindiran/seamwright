# A fabric tray: a square whose corners are cut out, and whose cut edges are sewn to each other. A tab sticks out of one side.
# expect: ok
# expect: says "Sew A (base_right): tray.base_right_1 to tray.base_right_2"

design("tray")
felt = material("felt", construction = "nonwoven", usable_width = 90 * cm, thickness = 3 * mm)
wide, high = 20 * cm, 5 * cm
whole = wide + 2 * high

shape = outline("tray", [
    go("base", right = whole, cut = high),
    go("right", up = whole, cut = high, notch = (50 * pct, 4 * cm, -3 * cm)),
    go("top", left = whole, cut = high),
    go("left", cut = high),
], fabric = felt)
tray = piece("tray", shape)
names = ["base_right", "right_top", "top_left", "left_base"]
for n in names:
    seam(n, tray.edge(n + "_1"), tray.edge(n + "_2"), allowance = 5 * mm)
rim = [tray.base, tray.right_1, tray.right_in_1, tray.right_end_1, tray.right_out_1, tray.right_2, tray.top, tray.left]
finish(rim, "raw")
steps([sew(n) for n in names] + [turn(through = rim)])

require("height", tray.right_top_1.length, equals = high)
