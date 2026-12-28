# A pair of quilted, lined oven mitts, one for each hand, with a canvas grip patch on the palm.
# expect: ok
# expect: says "6 of 6 requirements met"
# expect: says "mitt: cut 4 from canvas, 2 of them with the pattern turned over"
# expect: says "mitt_batting: cut 8 from cotton_batting"

load("@blocks/shapes.star", "rectangle")

design("mitts")

wrist = assumed("width of the wrist opening, laid flat", 17 * cm, reason = "an adult hand in a padded mitt")
length = assumed("length from the wrist to the fingertips", 31 * cm, reason = "covers the hand and the wrist of an adult")
patch_width = assumed("width of the grip patch", 12 * cm, reason = "covers the palm, clear of the side seams")
patch_height = assumed("height of the grip patch", 12 * cm, reason = "from the heel of the hand to the fingers")
loop_length = assumed("length of the hanging loop", 10 * cm, reason = "fits over a hook")

canvas = material(
    "canvas",
    construction = "woven",
    mass = 340 * gsm,
    thickness = 0.6 * mm,
    usable_width = 145 * cm,
    shrinkage = (3 * pct, 2 * pct),
    color = "#2f5d50",
    origin = assumed_from("typical 10 oz cotton canvas"),
)
cotton = material(
    "cotton",
    construction = "woven",
    mass = 130 * gsm,
    thickness = 0.25 * mm,
    usable_width = 110 * cm,
    shrinkage = (4 * pct, 3 * pct),
    color = "#e8dcc0",
    origin = assumed_from("typical quilting cotton"),
)
batting = material(
    "cotton_batting",
    construction = "nonwoven",
    mass = 180 * gsm,
    thickness = 3 * mm,
    usable_width = 110 * cm,
    color = "#f4f1e8",
    origin = assumed_from("typical cotton batting"),
)

def mitt(name, fabric):
    return panel(
        name,
        fabric = fabric,
        points = {
            "little": (0 * mm, 0 * mm),
            "thumb_side": (wrist, 0 * mm),
            "heel": (wrist, 8 * cm),
            "tip": (23.5 * cm, 17 * cm),
            "crotch": (17.5 * cm, 18.5 * cm),
            "top": (8.5 * cm, length),
            "shoulder": (0 * mm, 22 * cm),
        },
        edges = {
            "wrist": line("little", "thumb_side"),
            "side": line("thumb_side", "heel"),
            "thumb_out": curve("heel", (19.5 * cm, 9 * cm), (24.5 * cm, 13.5 * cm), "tip"),
            "thumb_in": curve("tip", (22.5 * cm, 20.5 * cm), (19.5 * cm, 20 * cm), "crotch"),
            "finger_in": curve("crotch", (17.5 * cm, 26 * cm), (14.5 * cm, length), "top"),
            "finger_out": curve("top", (3 * cm, length), (0 * mm, 27 * cm), "shoulder"),
            "outer": line("shoulder", "little"),
        },
    )

outer_shape = mitt("mitt", canvas)
lining_shape = mitt("mitt_lining", cotton)
pad_shape = mitt("mitt_batting", batting)
patch_shape = rectangle("grip", canvas, patch_width, patch_height)

AROUND = ["side", "thumb_out", "thumb_in", "finger_in", "finger_out", "outer"]

def edges(p):
    return [p.edge(n) for n in AROUND]

def up(edge_or_edges):
    # Batting lies the same way as the fabric beside it.
    return layer(edge_or_edges, face = "up")

def hand(side, palm_mirrored):
    palm = piece(side + "_palm", outer_shape, mirrored = palm_mirrored)
    back = piece(side + "_back", outer_shape, mirrored = not palm_mirrored)
    lpalm = piece(side + "_lining_palm", lining_shape, mirrored = not palm_mirrored)
    lback = piece(side + "_lining_back", lining_shape, mirrored = palm_mirrored)
    pads_palm = [piece(side + "_pad_palm_%d" % i, pad_shape, mirrored = palm_mirrored) for i in [1, 2]]
    pads_back = [piece(side + "_pad_back_%d" % i, pad_shape, mirrored = not palm_mirrored) for i in [1, 2]]
    grip = piece(side + "_grip", patch_shape)
    loop = strap(side + "_loop", fabric = canvas, width = 15 * mm, length = loop_length)

    grip_edges = [grip.left, grip.bottom, grip.right, grip.top]
    hem(grip_edges, depth = 1 * cm, folds = 1)

    seam(side + "_around",
         up(edges(pads_palm[1])), up(edges(pads_palm[0])), up(edges(palm)),
         edges(back), edges(pads_back[0]), edges(pads_back[1]),
         allowance = 10 * mm, title = "the two quilted halves, all around from wrist to wrist")
    seam(side + "_lining", edges(lpalm), edges(lback), allowance = 10 * mm,
         opening = (68 * pct, 88 * pct), title = "the two lining halves, all around from wrist to wrist")
    seam(side + "_wrist_palm",
         up(pads_palm[1].wrist), up(pads_palm[0].wrist), up(palm.wrist), lpalm.wrist,
         allowance = 10 * mm, caught = [(loop.start, 2 * cm), (loop.end, 2 * cm)],
         title = "the wrist on the palm side, with the loop caught")
    seam(side + "_wrist_back",
         up(pads_back[1].wrist), up(pads_back[0].wrist), up(back.wrist), lback.wrist,
         allowance = 10 * mm, title = "the wrist on the back side")

    require(side + " wrist opening all around", total_length([palm.wrist, back.wrist]), equals = 2 * wrist)
    require(side + " room for the thumb", palm.distance("tip", "crotch"), at_least = 5 * cm)
    require(side + " patch clear of the side seams", grip.bottom.length, at_most = palm.wrist.length - 4 * cm)

    return struct(
        palm = palm, back = back, lpalm = lpalm, lback = lback, grip = grip, grip_edges = grip_edges,
        pads_palm = pads_palm, pads_back = pads_back, loop = loop, side = side,
    )

left = hand("left", True)
right = hand("right", False)

for m in [left, right]:
    steps(m.loop.steps)
    steps([
        stack([m.pads_palm[1], m.pads_palm[0], m.palm], note = "quilt in diagonal lines 4 cm apart"),
        stack([m.pads_back[1], m.pads_back[0], m.back], note = "quilt in diagonal lines 4 cm apart"),
        work(m.grip_edges, note = "press only"),
        sew_on(m.grip, onto = m.palm, at = (2.5 * cm, 7 * cm), edges = m.grip_edges, note = "through all layers"),
        # Each half gets its lining at the wrist while both are flat.
        sew(m.side + "_wrist_palm"),
        sew(m.side + "_wrist_back"),
        press(m.side + "_wrist_palm", note = "toward the lining"),
        press(m.side + "_wrist_back", note = "toward the lining"),
        sew(m.side + "_around", note = "outer to outer, from wrist to wrist"),
        sew(m.side + "_lining", note = "lining to lining, leaving the opening"),
        manual("Clip the seam allowance at the thumb crotches and notch the curves. Trim the batting in the allowance close to the stitches"),
        turn(through = m.side + "_lining"),
        close(m.side + "_lining"),
        insert(m.lpalm, into = m.palm),
        topstitch(m.side + "_wrist_palm", note = "from the outside, with the lining pushed in, so that the stitches hold it"),
        topstitch(m.side + "_wrist_back"),
    ])
