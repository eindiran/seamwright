# A lined vest that is open at the back. With its sides sewn, it goes around both armholes and cannot be turned.
# expect: warning no-way-to-turn "is sewn shut on all its sides since seam"

design("vest")
cotton = material("cotton", construction = "woven", usable_width = 140 * cm, thickness = 0.2 * mm)
sa = 1 * cm

def half(name):
    """One half of a vest, with the middle at the left."""
    return panel(
        name,
        fabric = cotton,
        points = {"low": (0 * cm, 0 * cm), "side": (24 * cm, 0 * cm), "arm": (24 * cm, 28 * cm), "tip": (18 * cm, 50 * cm), "collar": (9 * cm, 52 * cm), "neck": (0 * cm, 42 * cm)},
        edges = {
            "hem": line("low", "side"),
            "side_seam": line("side", "arm"),
            "armhole": curve("arm", (20 * cm, 29 * cm), (17 * cm, 36 * cm), "tip"),
            "shoulder": line("tip", "collar"),
            "neckline": curve("collar", (8 * cm, 46 * cm), (4 * cm, 42 * cm), "neck"),
            "middle": line("neck", "low"),
        },
    )

shape = half("half")
def layer_of(name):
    r, l = piece(name + "_front_r", shape), piece(name + "_front_l", shape, mirrored = True)
    br, bl = piece(name + "_back_r", shape), piece(name + "_back_l", shape, mirrored = True)
    seam(name + "_front", r.middle, l.middle, allowance = sa)
    seam(name + "_shoulder_1", r.shoulder, bl.shoulder, allowance = sa)
    seam(name + "_shoulder_2", l.shoulder, br.shoulder, allowance = sa)
    return struct(fr = r, fl = l, br = br, bl = bl, steps = [sew(name + s) for s in ["_front", "_shoulder_1", "_shoulder_2"]])

s, l = layer_of("shell"), layer_of("lining")
seam("neck", [s.bl.neckline, s.fr.neckline, s.fl.neckline, s.br.neckline], [l.br.neckline, l.fl.neckline, l.fr.neckline, l.bl.neckline], allowance = sa)
seam("armhole_1", [s.fr.armhole, s.bl.armhole], [l.fl.armhole, l.br.armhole], allowance = sa)
seam("armhole_2", [s.br.armhole, s.fl.armhole], [l.bl.armhole, l.fr.armhole], allowance = sa)
seam("side_1", [s.fr.side_seam, l.fl.side_seam], [s.bl.side_seam, l.br.side_seam], allowance = sa)
seam("side_2", [l.fr.side_seam, s.fl.side_seam], [l.bl.side_seam, s.br.side_seam], allowance = sa)
opened = [p.middle for p in [s.br, s.bl, l.br, l.bl]]
finish(opened + [p.hem for v in [s, l] for p in [v.fr, v.fl, v.br, v.bl]], "raw")
steps(s.steps + l.steps + [sew("neck"), sew("armhole_1"), sew("armhole_2"), sew("side_1"), sew("side_2"), turn(through = [s.br.middle, s.bl.middle])])
