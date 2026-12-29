# Pull-on shorts: a crotch seam that crosses the inseams, and an elastic in the waist.
# expect: ok
# expect: says "Put back_left and back_right into each other, right sides together"
# expect: says "waist elastic: 825 mm of elastic, 25 mm wide, 25 mm of it to lap its ends"

load("parts/cloth.star", "cotton")

design("shorts")
cloth = cotton("poplin")
def leg(name, reach):
    inner = 30 * cm + reach
    return panel(name, fabric = cloth,
        points = {"hem_a": (0 * cm, 0 * cm), "hem_b": (inner, 0 * cm), "fork": (inner, 8 * cm), "waist_b": (28 * cm, 35 * cm), "waist_a": (0 * cm, 35 * cm)},
        edges = {
            "hem": line("hem_a", "hem_b"),
            "inseam": line("hem_b", "fork"),
            "crotch": curve("fork", (29 * cm, 9 * cm), (28 * cm, 13 * cm), "waist_b"),
            "waist": line("waist_b", "waist_a"),
            "side": line("waist_a", "hem_a"),
        })
front, back = leg("front", 4 * cm), leg("back", 8 * cm)
front_l, front_r = piece("front_left", front), piece("front_right", front, mirrored = True)
back_l, back_r = piece("back_left", back, mirrored = True), piece("back_right", back)
for name, f, b in [("left", front_l, back_l), ("right", front_r, back_r)]:
    seam("side_" + name, f.side, b.side, allowance = 10 * mm)
    seam("inseam_" + name, f.inseam, b.inseam, allowance = 10 * mm)
    hem([f.hem, b.hem], depth = 2 * cm, folds = 2)
seam("crotch", [back_l.crotch, front_l.crotch], [back_r.crotch, front_r.crotch], allowance = 10 * mm)
waist = [front_l.waist, front_r.waist, back_r.waist, back_l.waist]
hem(waist, depth = 3 * cm, folds = 2)
band = elastic("waist elastic", width = 25 * mm, length = 80 * cm)
steps([
    sew("side_left"), sew("side_right"), sew("inseam_left"), sew("inseam_right"),
    turn(through = front_l.hem), sew("crotch"), turn(through = front_l.waist),
    work(waist), thread(band, through = waist, note = "through a gap in the hem"),
    work([front_l.hem, back_l.hem]), work([front_r.hem, back_r.hem]),
])
