# A pair of quilted, lined oven mitts, one left and one right. Each has a shell of canvas,
# a lining of thin cotton, cotton batting between them, and a loop to hang it by.
# expect: warning corners-apart "their outlines are up to 37 mm apart, and turned around 0 mm"

design("oven_mitts")

canvas = material(
    "canvas",
    construction = "woven",
    mass = 340 * gsm,
    thickness = 0.6 * mm,
    usable_width = 145 * cm,
    shrinkage = (3 * pct, 2 * pct),
    origin = assumed_from("typical 10 oz canvas"),
)
cotton = material(
    "cotton",
    construction = "woven",
    mass = 120 * gsm,
    thickness = 0.25 * mm,
    usable_width = 110 * cm,
    shrinkage = (4 * pct, 3 * pct),
    origin = assumed_from("typical quilting cotton"),
)
batting = material(
    "cotton batting",
    construction = "nonwoven",
    mass = 200 * gsm,
    thickness = 2 * mm,
    usable_width = 90 * cm,
    origin = assumed_from("typical cotton batting"),
)

# One hand, drawn as a left mitt with its thumb on the right. Its sewing line has no allowance.
def mitt(name, fabric):
    return panel(
        name,
        fabric = fabric,
        points = {
            "wrist_l": (0 * cm, 0 * cm),
            "wrist_r": (16 * cm, 0 * cm),
            "thumb_low": (16 * cm, 10 * cm),
            "thumb_top": (16 * cm, 24 * cm),
            "top_l": (0 * cm, 24 * cm),
        },
        edges = {
            "wrist": line("wrist_l", "wrist_r"),
            "palm": line("wrist_r", "thumb_low"),
            "thumb": curve("thumb_low", (21 * cm, 10 * cm), (21 * cm, 20 * cm), "thumb_top"),
            "dome": curve("thumb_top", (16 * cm, 34 * cm), (0 * cm, 34 * cm), "top_l"),
            "back": line("top_l", "wrist_l"),
        },
    )

shell_panel = mitt("shell", canvas)
lining_panel = mitt("lining", cotton)
batting_panel = mitt("batting", batting)

# The back of a mitt is the mirror image of its front, so the two lie right sides together.
def hand(side, mirror):
    sf = piece(side + "_shell_front", shell_panel, mirrored = mirror)
    sb = piece(side + "_shell_back", shell_panel, mirrored = not mirror)
    lf = piece(side + "_lining_front", lining_panel, mirrored = mirror)
    lb = piece(side + "_lining_back", lining_panel, mirrored = not mirror)
    pf = piece(side + "_batting_front", batting_panel, mirrored = mirror)
    pb = piece(side + "_batting_back", batting_panel, mirrored = not mirror)
    loop = strap(side + "_loop", fabric = canvas, width = 25 * mm, length = 8 * cm)
    finish([pf.wrist, pf.palm, pf.thumb, pf.dome, pf.back], "raw", allowance = 0 * mm)
    finish([pb.wrist, pb.palm, pb.thumb, pb.dome, pb.back], "raw", allowance = 0 * mm)

    seam(side + "_shell", [sf.palm, sf.thumb, sf.dome, sf.back], [sb.palm, sb.thumb, sb.dome, sb.back], allowance = 10 * mm)
    seam(
        side + "_lining",
        [lf.palm, lf.thumb, lf.dome, lf.back],
        [lb.palm, lb.thumb, lb.dome, lb.back],
        allowance = 10 * mm,
        opening = (70 * pct, 90 * pct),
    )
    seam(side + "_rim_front", sf.wrist, lf.wrist, allowance = 10 * mm)
    seam(
        side + "_rim_back",
        sb.wrist,
        lb.wrist,
        allowance = 10 * mm,
        caught = [(loop.start, 4 * cm), (loop.end, 4 * cm)],
    )

    return struct(
        steps = loop.steps + [
            stack([pf, lf, sf], note = "quilt the front in lines 3 cm apart"),
            stack([pb, lb, sb], note = "quilt the back in lines 3 cm apart"),
            sew(side + "_shell"),
            sew(side + "_lining"),
            sew(side + "_rim_front"),
            sew(side + "_rim_back"),
            turn(through = side + "_lining"),
            close(side + "_lining"),
            manual("Push the lining into the shell and press the wrist"),
        ],
    )

left = hand("left", False)
right = hand("right", True)

buy("matching thread", count = 1)

steps(left.steps + right.steps)

require("wrist width", shell_panel.distance("wrist_l", "wrist_r"), at_least = 16 * cm)
