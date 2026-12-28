# What the covers of one bed share: the fabrics, the padding, and a wrap for a straight rail.

def fabrics():
    """Returns cotton and batting, as the customer has them."""
    cotton = material(
        "quilting cotton",
        construction = "woven",
        usable_width = given("cotton width", 110 * cm, source = "user message") - 3 * cm,
        mass = 145 * gsm,
        thickness = 0.25 * mm,
        shrinkage = (3 * pct, 2 * pct),
        color = "#6f8f7a",
        origin = assumed_from("typical quilting cotton, less 15 mm of selvage at each side"),
    )
    batting = material(
        "cotton batting",
        construction = "nonwoven",
        usable_width = 2.28 * m,
        mass = 160 * gsm,
        thickness = 3 * mm,
        shrinkage = (3 * pct, 3 * pct),
        color = "#efe7d2",
        origin = assumed_from("typical needled cotton batting, 90 inch wide"),
    )
    return cotton, batting

# Two layers of batting between two of cotton, pressed a little flat by the quilting.
def padding():
    return assumed("thickness of the finished padding", 6 * mm, reason = "two layers of 3 mm batting, quilted")

def corner(thick):
    """What the middle of a padding needs to turn one square corner of a rail."""
    return 3.1416 / 2 * thick / 2

def straight_cover(cotton, batting, high, deep, length, thick, support = None, support_gap = 8 * mm):
    """A padded wrap for a straight rail that closes with hook and loop on the rail's outside.

    Across, from x = 0: up the outside, over the top, down the child's side, below, and up the outside
    again as a flap. `support` is the width of a post behind the middle of the rail."""
    c = corner(thick)
    under = high - 4 * mm
    flap = 52 * mm
    hook_wide, loop_wide = 19 * mm, 51 * mm
    w = under + c + deep + c + high + c + deep + thick + c + flap
    top_back = under + c + 8 * mm
    flap_back = w - (flap + c + thick + 8 * mm)
    mid = length / 2

    if support == None:
        points = {"a": (0 * mm, 0 * mm), "b": (w, 0 * mm), "c": (w, length), "d": (0 * mm, length)}
        edges = {"end_1": line("a", "b"), "flap": line("b", "c"), "end_2": line("c", "d"), "tuck": line("d", "a")}
        around = ["end_1", "flap", "end_2", "tuck"]
        tapes = [("", 10 * mm, length - 10 * mm)]
    else:
        n = support / 2 + support_gap
        points = {
            "a": (0 * mm, 0 * mm), "b": (w, 0 * mm),
            "f1": (w, mid - n), "f2": (flap_back, mid - n), "f3": (flap_back, mid + n), "f4": (w, mid + n),
            "c": (w, length), "d": (0 * mm, length),
            "t4": (0 * mm, mid + n), "t3": (top_back, mid + n), "t2": (top_back, mid - n), "t1": (0 * mm, mid - n),
        }
        edges = {
            "end_1": line("a", "b"),
            "flap_1": line("b", "f1"), "flap_in_1": line("f1", "f2"), "flap_in": line("f2", "f3"), "flap_in_2": line("f3", "f4"), "flap_2": line("f4", "c"),
            "end_2": line("c", "d"),
            "tuck_2": line("d", "t4"), "tuck_in_2": line("t4", "t3"), "tuck_in": line("t3", "t2"), "tuck_in_1": line("t2", "t1"), "tuck_1": line("t1", "a"),
        }
        around = ["end_1", "flap_1", "flap_in_1", "flap_in", "flap_in_2", "flap_2", "end_2", "tuck_2", "tuck_in_2", "tuck_in", "tuck_in_1", "tuck_1"]
        tapes = [("_1", 10 * mm, mid - n - 10 * mm), ("_2", mid + n + 10 * mm, length - 10 * mm)]

    hook_x = 18 * mm
    loop_x = w - 5 * mm - loop_wide / 2
    hook_marks = {"hook" + t: [(hook_x, y0), (hook_x, y1)] for t, y0, y1 in tapes}
    loop_marks = {"loop" + t: [(loop_x, y0), (loop_x, y1)] for t, y0, y1 in tapes}
    outer = piece("outer", panel("outer", fabric = cotton, points = points, edges = edges, marks = hook_marks))
    lining = piece("lining", panel("lining", fabric = cotton, points = points, edges = edges, marks = loop_marks), mirrored = True)
    pad = panel("padding", fabric = batting, points = points, edges = edges)
    pads = [piece("padding_1", pad), piece("padding_2", pad)]
    for p in pads:
        finish([p.edge(e) for e in around], "raw", allowance = 0 * mm)

    total = total_length([outer.edge(e) for e in around])
    last = outer.edge(around[-1]).length
    start = total - last + 10 * cm
    seam(
        "around",
        [outer.edge(e) for e in around],
        [lining.edge(e) for e in around],
        allowance = 10 * mm,
        opening = (start / total, (start + 20 * cm) / total),
        title = "all around the cover",
    )

    straps = []
    for t, y0, y1 in tapes:
        h = strap("hook tape" + t, bought = "hook tape, sew-on, 19 mm (3/4 in)", width = hook_wide, length = y1 - y0)
        l = strap("loop tape" + t, bought = "loop tape, sew-on, 51 mm (2 in)", width = loop_wide, length = y1 - y0)
        straps += [attach(h, to = outer, at = "hook" + t), attach(l, to = lining, at = "loop" + t)]

    steps([stack(pads + [outer], note = "Cut the three 2 cm larger all around, quilt across in lines 10 cm apart, and then cut them to the pattern, the padding without the seam allowance")])
    steps(straps)
    steps([sew("around")])
    if support != None:
        steps([manual("Clip into the four inner corners of the two cut-outs, to 2 mm from the stitching, and cut the outer corners off")])
    else:
        steps([manual("Cut the corners off to 3 mm from the stitching")])
    steps([turn(through = "around"), close("around"), press("around"), topstitch("around", note = "3 mm from the edge"),
        manual("On the bed: the hook tape goes on the outside of the rail, at its lower edge. Wrap the cover over the top, down the child's side, and below the rail, and press the flap onto the hook tape")])

    require("goes around the rail with an overlap for the tape", outer.end_1.length, at_least = 2 * (high + deep) + 3.1416 * thick + 45 * mm)
    return struct(outer = outer, lining = lining, pads = pads, width = w)
