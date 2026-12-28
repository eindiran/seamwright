# A pair of oven mitts, with 45 degrees between the thumb and the palm.
# expect: ok
# expect: says "Sew D (right_outer): right_palm (all but cuff) to right_top (all but cuff)"

design("oven mitts")
cotton = material("cotton", construction = "woven", usable_width = 106 * cm, thickness = 0.25 * mm)
batting = material("batting", construction = "nonwoven", usable_width = 110 * cm, thickness = 3 * mm)

def mitt(name, fabric):
    return panel(
        name, fabric = fabric,
        points = {"cuff_a": (0 * cm, 0 * cm), "cuff_b": (16 * cm, 0 * cm), "base": (16 * cm, 9 * cm), "thumb": (22 * cm, 17 * cm), "thumb_in": (19 * cm, 20 * cm), "crotch": (15 * cm, 15 * cm), "tip_b": (15 * cm, 24 * cm), "tip_a": (1 * cm, 24 * cm)},
        edges = {
            "cuff": line("cuff_a", "cuff_b"),
            "wrist": line("cuff_b", "base"),
            "thumb_out": curve("base", (18 * cm, 11 * cm), (21 * cm, 14 * cm), "thumb"),
            "thumb_top": curve("thumb", (23 * cm, 19.5 * cm), (21 * cm, 21.5 * cm), "thumb_in"),
            "thumb_back": curve("thumb_in", (18 * cm, 19 * cm), (16 * cm, 16 * cm), "crotch"),
            "palm": line("crotch", "tip_b"),
            "tip": curve("tip_b", (15 * cm, 32 * cm), (1 * cm, 32 * cm), "tip_a"),
            "side": line("tip_a", "cuff_a"),
        },
    )

shell, wadding = mitt("mitt", cotton), mitt("wadding", batting)
work_list = []
for hand in ["left", "right"]:
    flip = hand == "right"
    palm, top = piece(hand + "_palm", shell, mirrored = flip), piece(hand + "_top", shell, mirrored = not flip)
    in_palm, in_top = piece(hand + "_lining_palm", shell, mirrored = flip), piece(hand + "_lining_top", shell, mirrored = not flip)
    pad_palm, pad_top = piece(hand + "_pad_palm", wadding, mirrored = flip), piece(hand + "_pad_top", wadding, mirrored = not flip)
    for p in [pad_palm, pad_top]:
        finish(edges(p), "raw")
    seam(hand + "_outer", edges(palm, but = "cuff", backward = flip), edges(top, but = "cuff", backward = flip), allowance = 7 * mm)
    seam(hand + "_lining", edges(in_palm, but = "cuff", backward = flip), edges(in_top, but = "cuff", backward = flip), allowance = 7 * mm)
    seam(hand + "_cuff", [palm.cuff, top.cuff], [in_palm.cuff, in_top.cuff], kind = "bound", allowance = 0 * mm)
    work_list += [
        stack([pad_palm, palm]), stack([pad_top, top]),
        sew(hand + "_outer"), sew(hand + "_lining"),
        turn(through = [palm.cuff, top.cuff]),
        insert(in_palm, into = palm),
        sew(hand + "_cuff"),
    ]
steps(work_list)
