# A pair of unlined deerskin gloves with fourchettes between the fingers.
# expect: ok
# expect: says "Clip the allowance of left_back every 3 mm where it curves inward."
# expect: says "3 mm allowance. Clip the allowance at the inner corners."

design("deerskin gloves")

deer = material("deerskin", construction = "leather", usable_width = 90 * cm, thickness = 0.9 * mm, stretch = 15 * pct, color = "#c79a5b", assumed = "2 oz glove deerskin")
sa = assumed("seam allowance", 3 * mm, reason = "usual inside a glove")

gap = 8 * mm           # between the sewing lines of two fingers
wall = assumed("width of a fourchette", 14 * mm, reason = "the thickness of a finger")
widths = [22, 23, 22, 19] * mm         # index to little finger
lengths = [70, 78, 73, 56] * mm        # from the crotch to where the tip gets round
hand = 100 * mm        # from the wrist to the crotches
total = sum(widths) + 3 * gap
bow = gap / 2

points = {"wrist_l": (0 * mm, 0 * mm), "wrist_r": (total, 0 * mm)}
outline = {"wrist": line("wrist_l", "wrist_r")}
# The thumb leaves the hand on the right, beside the index finger.
points["thumb_low"] = (total + 4 * mm, 25 * mm)
points["thumb_r"] = (total + 48 * mm, 78 * mm)
points["thumb_l"] = (total + 31 * mm, 94 * mm)
points["thumb_crotch"] = (total, 62 * mm)
outline["heel"] = line("wrist_r", "thumb_low")
outline["thumb_out"] = curve("thumb_low", (total + 20 * mm, 38 * mm), (total + 36 * mm, 60 * mm), "thumb_r")
outline["thumb_tip"] = curve("thumb_r", (total + 58 * mm, 91 * mm), (total + 44 * mm, 105 * mm), "thumb_l")
outline["thumb_in"] = line("thumb_l", "thumb_crotch")

def fingers():
    x, last = total, "thumb_crotch"
    for i in range(4):
        r = widths[i] / 2
        top = hand + lengths[i]
        points["tip_r_%d" % i] = (x, top)
        points["tip_%d" % i] = (x - r, top + r)
        points["tip_l_%d" % i] = (x - 2 * r, top)
        outline["out_%d" % i] = line(last, "tip_r_%d" % i)
        outline["round_a_%d" % i] = arc("tip_r_%d" % i, "tip_%d" % i, radius = r)
        outline["round_b_%d" % i] = arc("tip_%d" % i, "tip_l_%d" % i, radius = r)
        x -= 2 * r
        if i < 3:
            points["in_%d" % i] = (x, hand + bow)
            points["crotch_%d" % i] = (x - bow, hand)
            points["next_%d" % i] = (x - gap, hand + bow)
            outline["in_%d" % i] = line("tip_l_%d" % i, "in_%d" % i)
            outline["bow_a_%d" % i] = arc("in_%d" % i, "crotch_%d" % i, radius = -bow)
            outline["bow_b_%d" % i] = arc("crotch_%d" % i, "next_%d" % i, radius = -bow)
            last = "next_%d" % i
            x -= gap
    outline["small"] = line("tip_l_3", "wrist_l")
fingers()

shape = panel("hand", fabric = deer, points = points, edges = outline)

def fourchette(i):
    """A leaf as long as the way from one fingertip over the crotch to the next one."""
    a = lengths[i] - bow
    b = lengths[i + 1] - bow
    way = a + pi * bow + b
    middle = a + pi * bow / 2
    rise = wall / 2
    ax = sqrt(middle * middle - rise * rise)
    bx = sqrt((way - middle) * (way - middle) - rise * rise)
    return panel(
        "fourchette_%d" % i,
        fabric = deer,
        points = {"a": (0 * mm, -ax), "right": (rise, 0 * mm), "b": (0 * mm, bx), "left": (-rise, 0 * mm)},
        edges = {"r1": line("a", "right"), "r2": line("right", "b"), "l2": line("b", "left"), "l1": line("left", "a")},
    )
leaves = [fourchette(i) for i in range(3)]

order = []
def glove(side, turned):
    back = piece(side + "_back", shape, mirrored = turned)
    palm = piece(side + "_palm", shape, mirrored = not turned)
    for i in range(3):
        leaf = piece("%s_leaf_%d" % (side, i), leaves[i], mirrored = turned)
        way = ["in_%d" % i, "bow_a_%d" % i, "bow_b_%d" % i, "out_%d" % (i + 1)]
        for which, hand_side, half in [("back", back, ["l1", "l2"]), ("palm", palm, ["r1", "r2"])]:
            name = "%s_%s_%d" % (side, which, i)
            seam(name, [hand_side.edge(e) for e in way], [leaf.edge(e) for e in half], allowance = sa)
            order.append(sew(name))
    for i in range(4):
        around = ["round_a_%d" % i, "round_b_%d" % i]
        if i == 0:
            around = ["heel", "thumb_out", "thumb_tip", "thumb_in", "out_0"] + around
        if i == 3:
            around = around + ["small"]
        name = "%s_tip_%d" % (side, i)
        seam(name, [back.edge(e) for e in around], [palm.edge(e) for e in around], allowance = sa)
        order.append(sew(name))
    finish(back.wrist, "raw")
    finish(palm.wrist, "raw")
    require(side + " hand, around", back.wrist.length + palm.wrist.length, at_least = 21 * cm)
    order.append(turn(through = [back.wrist, palm.wrist]))

glove("left", False)
glove("right", True)
steps(order)
