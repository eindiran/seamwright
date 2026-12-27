# A bear whose arms and legs are stuffed and sewn on by hand, for the test of its film.
load("@blocks/toy.star", "eyes", "limbs")
load("@blocks/shapes.star", "circle")
design("bear", for_age = 2)
fleece = material("fleece", construction = "knit", usable_width = 150 * cm, thickness = 1.6 * mm, stretch = (10 * pct, 25 * pct), color = "#9a6a42", origin = assumed_from("typical fleece"))
felt = material("felt", construction = "nonwoven", usable_width = 90 * cm, thickness = 1.2 * mm, color = "#2f2a28", origin = assumed_from("craft felt"))
fluff = filling("polyester fiberfill", firmness = "medium")
body = panel("body", fabric = fleece,
    points = {"base": (0 * cm, 0 * cm), "neck": (4 * cm, 13 * cm), "crown": (0 * cm, 24 * cm)},
    edges = {
        "side": curve("base", (9 * cm, 0 * cm), (8 * cm, 9 * cm), "neck"),
        "head": curve("neck", (10 * cm, 15 * cm), (8 * cm, 24 * cm), "crown"),
        "middle": line("crown", "base"),
    },
    fold = "middle",
    marks = {"arm": (5 * cm, 9 * cm), "leg": (4 * cm, 2.5 * cm), "eye": (2 * cm, 18 * cm), "nose": (0 * cm, 16.5 * cm)})
front, back = piece("front", body), piece("back", body)
seam("around", [front.side_r, front.head_r, front.head_l, front.side_l], [back.side_l, back.head_l, back.head_r, back.side_r], allowance = 7 * mm, opening = (2 * pct, 14 * pct), title = "all around the body")
arms = block("arm", limbs, fabric = fleece, top = 3.5 * cm, length = 8 * cm, filling = fluff)
legs = block("leg", limbs, fabric = fleece, top = 4 * cm, length = 8 * cm, toe = 1.5 * cm, filling = fluff)
eye = circle("eye", felt, 7 * mm)
patches = [piece("eye_" + s, eye) for s in "lr".elems()]
steps([sew_on(p, onto = front, at = "eye_" + s, edges = [p.ne, p.nw, p.sw, p.se]) for p, s in zip(patches, "lr".elems())])
for p in patches:
    finish([p.ne, p.nw, p.sw, p.se], "raw", allowance = 0 * mm)
steps([embroider("a nose", on = front, at = "nose", thread = "black thread"), sew("around"), turn(through = "around"), stuff(through = "around", filling = fluff), close("around")])
for kind, pair in [("arm", arms), ("leg", legs)]:
    for s, limb in [("l", pair.left), ("r", pair.right)]:
        ends = [limb.outer.top, limb.inner.top]
        finish(ends, "raw", allowance = 7 * mm)
        steps(limb.steps + [attach(ends, to = front, at = kind + "_" + s)])
