# A fitted T-shirt in cotton jersey with a rib neckband, in three sizes.
# expect: ok
# expect: says "jersey: sew it with a stretch stitch"
# expect: says "Fold band in half along its length, wrong sides together."
# expect: says "band.bottom and band.top are 15 percent shorter: stretch them to fit while you sew."

load("@blocks/shapes.star", "rectangle")

design("jersey T-shirt")

jersey = material("jersey", construction = "knit", usable_width = 165 * cm, thickness = 0.6 * mm, stretch = (15 * pct, 40 * pct), color = "#5f86a8", assumed = "cotton jersey with 5 percent elastane")
rib = material("rib", construction = "knit", usable_width = 70 * cm, thickness = 0.8 * mm, stretch = (20 * pct, 80 * pct), color = "#33506b", assumed = "2 x 1 cotton rib")

size = sizes(["S", "M", "L"], base = "M", chest = [84, 92, 100] * cm, length = [62, 64, 66] * cm, sleeve = [18, 19, 20] * cm, bicep = [27, 29, 31] * cm, assumed = "a common size chart")
sa = 7 * mm

# The shirt is smaller than the body, and the jersey stretches over it.
smaller = assumed("negative ease", 4 * pct, reason = "close, without pulling")
quarter = size.chest * (1 - smaller) / 4
neck, drop_front, drop_back = 8.5 * cm, 9 * cm, 2.5 * cm
arm = 20 * cm + (size.chest - 92 * cm) / 8
shoulder = neck + 10 * cm + (size.chest - 92 * cm) / 16
fall = 3.6 * cm

def body(name, drop):
    top = size.length
    return panel(
        name,
        fabric = jersey,
        points = {
            "neck": (0 * cm, top - drop),
            "collar": (neck, top),
            "tip": (shoulder, top - fall),
            "arm": (quarter, top - fall - arm),
            "low": (quarter, 0 * cm),
            "mid": (0 * cm, 0 * cm),
        },
        edges = {
            "hem": line("mid", "low"),
            "side": line("low", "arm"),
            "armhole": curve("arm", (shoulder - 0.5 * cm, top - fall - arm + 1 * cm), (shoulder - 1.5 * cm, top - fall - 8 * cm), "tip"),
            "shoulder": line("tip", "collar"),
            "neckline": curve("collar", (neck, top - drop * 0.6), (neck * 0.6, top - drop), "neck"),
            "center": line("neck", "mid"),
        },
        fold = "center",
    )

front, back = piece("front", body("front", drop_front)), piece("back", body("back", drop_back))

cap = free("cap height", start = 13 * cm, between = (8 * cm, 18 * cm))
bicep = size.bicep / 2 * (1 - smaller) + 1 * cm
sleeve_shape = panel(
    "sleeve",
    fabric = jersey,
    points = {"top": (0 * cm, size.sleeve), "arm": (bicep, size.sleeve - cap), "low": (bicep - 1.5 * cm, 0 * cm), "mid": (0 * cm, 0 * cm)},
    edges = {
        "hem": line("mid", "low"),
        "under": line("low", "arm"),
        "cap": curve("arm", (bicep * 0.55, size.sleeve - cap + 1.5 * cm), (bicep * 0.55, size.sleeve), "top"),
        "center": line("top", "mid"),
    },
    fold = "center",
)
sleeves = [piece("sleeve_r", sleeve_shape), piece("sleeve_l", sleeve_shape)]

neckline = front.neckline.length + back.neckline.length
stretched = assumed("length of the neckband", 85 * pct, reason = "of the neckline, for rib")
band = piece("band", rectangle("band", rib, neckline * stretched, 4 * cm))

seam("shoulder_r", front.shoulder_r, back.shoulder_l, allowance = sa)
seam("shoulder_l", front.shoulder_l, back.shoulder_r, allowance = sa)
seam("band_ring", band.left, band.right, allowance = sa)
seam("neck", [front.neckline, back.neckline], layer(band.bottom, face = "down", ease = stretched - 1), layer(band.top, face = "up", ease = stretched - 1), allowance = sa)
seam("armhole_r", [front.armhole_r, back.armhole_l], sleeves[0].cap, allowance = sa)
seam("armhole_l", [back.armhole_r, front.armhole_l], sleeves[1].cap, allowance = sa)
seam("side_r", [front.side_r, sleeves[0].under_l], [back.side_l, sleeves[0].under_r], allowance = sa)
seam("side_l", [sleeves[1].under_r, front.side_l], [sleeves[1].under_l, back.side_r], allowance = sa)
hem([front.hem, back.hem], depth = 2 * cm, folds = 1)
for s in sleeves:
    hem(s.hem, depth = 2 * cm, folds = 1)

require("chest", front.hem.length + back.hem.length, equals = size.chest * (1 - smaller))
require("the head fits through", neckline * (1 + 40 * pct), at_least = 58 * cm)

steps([
    sew("shoulder_r"), sew("shoulder_l"), sew("band_ring"),
    sew("neck"),
    sew("armhole_r"), sew("armhole_l"),
    sew("side_r"), sew("side_l"),
    work([front.hem, back.hem]),
    work(sleeves[0].hem), work(sleeves[1].hem),
    turn(through = [front.hem, back.hem]),
])
