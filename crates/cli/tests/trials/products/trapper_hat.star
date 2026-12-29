# A trapper hat: a wool shell of four gores with ear flaps, lined with fur, and tied under the chin.
# expect: ok
# expect: says "tie_0 + tie_1: 2 of satin"
load("@blocks/shapes.star", "rectangle")
design("trapper hat")

wool = material("wool coating", construction = "woven", usable_width = 145 * cm, thickness = 1.6 * mm, one_way = True, color = "#4a4238", assumed = "melton")
fur = material("sherpa", construction = "knit", usable_width = 150 * cm, thickness = 6 * mm, stretch = (5 * pct, 20 * pct), one_way = True, color = "#efe7d6", assumed = "sherpa fleece")
satin = material("satin", construction = "woven", usable_width = 140 * cm, thickness = 0.3 * mm, color = "#6b1f2a", assumed = "lining satin")

size = sizes(["S", "M", "L"], base = "M", head = [55, 57, 59] * cm, assumed = "a common hat chart")
sa = 1 * cm
ease = assumed("ease around the head", 3 * cm, reason = "the lining is thick")
around = size.head + ease
n = 4
wide = around / n
high = assumed("height of the crown", 17 * cm, reason = "covers the forehead")

def crown(name, fabric):
    return panel(
        name,
        fabric = fabric,
        points = {"top": (0 * cm, high), "low": (wide / 2, 0 * cm), "mid": (0 * cm, 0 * cm)},
        edges = {
            "rim": line("mid", "low"),
            "side": curve("low", (wide / 2, high * 0.45), (wide * 0.38, high * 0.82), "top"),
            "center": line("top", "mid"),
        },
        fold = "center",
    )

def band(name, fabric):
    """The band around the head, which gets deeper over the ears and the neck."""
    half = around / 2
    return panel(
        name,
        fabric = fabric,
        points = {
            "front_top": (-half, 0 * cm), "front_low": (-half, -5 * cm), "flap_a": (-half + 9 * cm, -5 * cm),
            "ear": (-half + 15 * cm, -16 * cm), "neck": (0 * cm, -9 * cm), "back_top": (0 * cm, 0 * cm),
        },
        edges = {
            "front": line("front_top", "front_low"),
            "brow": line("front_low", "flap_a"),
            "flap_front": curve("flap_a", (-half + 10 * cm, -9 * cm), (-half + 11 * cm, -16 * cm), "ear"),
            "flap_back": curve("ear", (-half + 20 * cm, -16 * cm), (-8 * cm, -9 * cm), "neck"),
            "center": line("neck", "back_top"),
            "top": line("back_top", "front_top"),
        },
        fold = "center",
    )

order = []
def make(which, fabric, opening = None):
    gores = [piece("%s_gore_%d" % (which, i), g) for g in [crown(which + "_gore", fabric)] for i in range(n)]
    for i in range(n):
        name = "%s_rib_%d" % (which, i)
        seam(name, gores[i].side_r, gores[(i + 1) % n].side_l, allowance = sa)
        order.append(sew(name))
    b = piece(which + "_band", band(which + "_band", fabric))
    seam(which + "_front", b.front_r, b.front_l, allowance = sa)
    order.append(sew(which + "_front"))
    seam(which + "_crown", b.top, [g.rim for g in reversed(gores)], allowance = sa, opening = opening)
    order.append(sew(which + "_crown"))
    return struct(gores = gores, band = b)

shell = make("shell", wool)
lining = make("lining", fur, opening = (30 * pct, 45 * pct))

ties = [strap("tie_%d" % i, fabric = satin, width = 15 * mm, length = 30 * cm, fold = "tube", ends = ("open", "closed"), allowance = 6 * mm) for i in range(2)]

s, l = shell.band, lining.band
low_s = [s.brow_l, s.flap_front_l, s.flap_back_l, s.flap_back_r, s.flap_front_r, s.brow_r]
low_l = [l.brow_r, l.flap_front_r, l.flap_back_r, l.flap_back_l, l.flap_front_l, l.brow_l]
at = s.brow_l.length + s.flap_front_l.length
whole = total_length(low_s)
seam("rim", low_s, low_l, allowance = sa, caught = [(ties[0].start, at), (ties[1].start, whole - at)])

require("around the head", s.top.length, at_least = size.head)
steps(order + [
    sew("rim"),
    turn(through = "lining_crown"),
    close("lining_crown"),
    insert(lining.band, into = shell.band),
])
