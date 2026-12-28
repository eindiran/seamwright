# A bib with a curved neck, bound all around.
# expect: ok
# expect: says "Bind all layers together in one go"

load("parts/cloth.star", "cotton")

design("bib", for_age = 1)
def shape(name, fabric):
    return panel(name, fabric = fabric, fold = "center",
        points = {"low": (0 * cm, 0 * cm), "low_r": (9 * cm, 0 * cm), "side_r": (12 * cm, 3 * cm), "shoulder": (11 * cm, 30 * cm), "tip": (6 * cm, 34 * cm), "neck": (0 * cm, 20 * cm)},
        edges = {
            "bottom": line("low", "low_r"),
            "round": arc("low_r", "side_r", radius = 3 * cm),
            "side": curve("side_r", (12 * cm, 14 * cm), (12 * cm, 24 * cm), "shoulder"),
            "end": curve("shoulder", (10.5 * cm, 33 * cm), (9 * cm, 35 * cm), "tip"),
            "throat": curve("tip", (5 * cm, 28 * cm), (7 * cm, 20 * cm), "neck"),
            "center": line("neck", "low"),
        })
front = piece("front", shape("front", cotton("terry", thickness = 1.5 * mm)))
back = piece("back", shape("back", cotton()))
seam("edge",
    [back.bottom, back.round_l, back.side_l, back.end_l, back.throat, back.end_r, back.side_r, back.round_r],
    [front.bottom, front.round_r, front.side_r, front.end_r, front.throat, front.end_l, front.side_l, front.round_l],
    allowance = 0 * mm, kind = "bound")
buy("hook and loop tape, 20 mm wide", length = 4 * cm)
steps([stack([back, front]), sew("edge"), manual("Stitch a square of hook tape onto one end, and one of loop tape onto the other")])
