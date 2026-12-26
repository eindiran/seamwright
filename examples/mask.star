# A pleated face mask for an adult. The layers are sewn at the top and base, turned, and pleated
# together. A band at each side holds the pleats and an elastic for the ear.

design("face mask")

width = given("finished width", 18 * cm, source = "user message")
height = given("finished height", 9.5 * cm, source = "user message")
depth = assumed("depth of each pleat", 12 * mm, reason = "opens to about 17 cm over the chin")
loop = assumed("elastic between its ends", 17 * cm, reason = "reaches around the ear of most adults")

cotton = material(
    "cotton",
    construction = "woven",
    usable_width = 110 * cm,
    mass = 140 * gsm,
    shrinkage = (4 * pct, 3 * pct),
    origin = assumed_from("typical quilting cotton"),
)

flat = height + 6 * depth     # each of three pleats takes up twice its depth

def layer_shape(name):
    return panel(
        name,
        fabric = cotton,
        points = {"a": (0 * mm, 0 * mm), "b": (width, 0 * mm), "c": (width, flat), "d": (0 * mm, flat)},
        edges = {"base": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")},
        pleats = {"pleat_%d" % i: pleat("right", at = flat / 2 + (i - 2) * 36 * mm, depth = depth, to = "left") for i in [1, 2, 3]},
        marks = {"wire": [(4 * cm, flat - 1 * cm), (width - 4 * cm, flat - 1 * cm)]} if name == "outer" else {},
    )

outer = piece("outer", layer_shape("outer"))
lining = piece("lining", layer_shape("lining"))
seam("top", outer.top, lining.top, allowance = 10 * mm)
seam("base", outer.base, lining.base, allowance = 10 * mm)

# Folded lengthwise, a band goes around the cut edges of both layers.
band_shape = panel(
    "band",
    fabric = cotton,
    points = {"a": (0 * mm, 0 * mm), "b": (20 * mm, 0 * mm), "c": (20 * mm, height), "d": (0 * mm, height)},
    edges = {"low": line("a", "b"), "inner": line("b", "c"), "high": line("c", "d"), "sewn": line("d", "a")},
    marks = {"fold": [(10 * mm, 0 * mm), (10 * mm, height)]},
)
bands = [piece("band_right", band_shape), piece("band_left", band_shape)]
elastics = [elastic("elastic_right", width = 6 * mm, length = loop), elastic("elastic_left", width = 6 * mm, length = loop)]
places = [(6 * mm, height - 6 * mm), (6 * mm, height - 6 * mm)]
for i, (side, mask_edge, lining_edge) in enumerate([("right", outer.right, lining.left), ("left", outer.left, lining.right)]):
    seam(
        "side_" + side,
        layer(lining_edge, face = "down"),
        layer(mask_edge, face = "up"),
        layer(bands[i].sewn, face = "down"),
        allowance = 8 * mm,
        caught = [(elastics[i].start, places[i][0]), (elastics[i].end, places[i][1])],
    )
finish([b.low for b in bands] + [b.high for b in bands] + [b.inner for b in bands], "raw", allowance = 8 * mm)

buy("nose wire, 10 cm", count = 1)

steps([sew("top"), sew("base"), turn(through = outer.right), topstitch("top")])
steps([manual("Stitch along both sides of the wire mark, and push the wire in from one end")])
for of_outer, of_lining in zip(outer.pleats, lining.pleats):
    steps([sew(of_outer), sew(of_lining, note = "in one go with the outer layer")])
for side in ["right", "left"]:
    steps([
        sew("side_" + side),
        manual("Fold the ends of band_%s in, fold the band around the edge, and stitch it down" % side),
    ])

require("height with its pleats", outer.right.length, equals = height)
require("elastics lie beside the band", bands[0].sewn.length, equals = height)
