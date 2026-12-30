# A sleeveless top. The front has a yoke of another fabric, and a facing goes around the neckline. All of them are made from
# one shape. The hem is wider than the chest.
# expect: ok
# expect: says "yoke: 1 of linen"
# expect: says "yoke.neckline + yoke_back.neckline to facing.neckline + facing_back.neckline"
# expect: says "Serge: facing.inner + facing_back.inner."

design("top")
cotton = material("cotton", construction = "woven", usable_width = 140 * cm, thickness = 0.3 * mm)
linen = material("linen", construction = "woven", usable_width = 140 * cm, thickness = 0.4 * mm)
sa = 1 * cm

shape = panel(
    "top",
    fabric = cotton,
    points = {
        "low": (0 * cm, 0 * cm), "side": (25 * cm, 0 * cm), "arm": (25 * cm, 36 * cm),
        "tip": (17 * cm, 56 * cm), "collar": (10 * cm, 58 * cm), "neck": (0 * cm, 46 * cm),
    },
    edges = {
        "hem": line("low", "side"),
        "side": line("side", "arm"),
        "armhole": bend("arm", "tip", leave = "left", arrive = 100 * deg),
        "shoulder": line("tip", "collar"),
        "neckline": bend("collar", "neck", leave = "square", arrive = "left"),
        "center": line("neck", "low"),
    },
    fold = "center",
)
upper, lower = split(("yoke", "body"), shape.armhole_r.at(10 * cm), shape.armhole_l.at(-10 * cm))
flared = spread("flared", lower.hem, lower.cut, by = 12 * cm)
band = facing_of("facing", shape.neckline, 6 * cm)

front, back = [struct(yoke = piece("yoke" + n, upper, m), body = piece("body" + n, flared), facing = piece("facing" + n, band)) for n, m in [("", linen), ("_back", None)]]
order = []
for n, half in [("front", front), ("back", back)]:
    order.append(sew(seam(n + "_yoke", half.yoke.cut, half.body.cut, allowance = sa)))
for n, (a, b) in {"1": ("r", "l"), "2": ("l", "r")}.items():
    for what, one, other in [("shoulder", front.yoke, back.yoke), ("facing", front.facing, back.facing)]:
        order.append(sew(seam(what + "_" + n, one.edge("shoulder_" + a), other.edge("shoulder_" + b), allowance = sa)))
neck = seam("neck", rim_of(front.yoke.neckline_r), rim_of(front.facing.neckline_r), allowance = sa)
order.append(sew(neck))
for n, (a, b) in {"1": ("r", "l"), "2": ("l", "r")}.items():
    order.append(sew(seam("side_" + n, front.body.edge("side_" + a), back.body.edge("side_" + b), allowance = sa)))

bottom, armholes = rim_of(front.body.hem), [rim_of(front.yoke.armhole_r), rim_of(front.yoke.armhole_l)]
finish(rim_of(front.facing.inner_neckline_r), "serged", allowance = 5 * mm)
hem(bottom, depth = 1 * cm)
finish(armholes, "bound")
steps(order + [work(rim_of(front.facing.inner_neckline_r)), work(armholes), work(bottom), turn(through = bottom), press(neck, note = "with the facing inside")])
require("around the hem", bottom.length, equals = 124 * cm)
