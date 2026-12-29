# A skirt whose pleats go to its hem with `to`, which holds them there. Its hem is worked first, as hems of skirts are.
# expect: error step-order "the other end of pleat "skirt.tuck" is still open when the edge that it runs into is worked"

design("skirt")
wool = material("wool", construction = "woven", usable_width = 150 * cm, thickness = 0.6 * mm)
shape = panel(
    "skirt",
    fabric = wool,
    points = {"a": (0 * cm, 0 * cm), "b": (60 * cm, 0 * cm), "c": (60 * cm, 50 * cm), "d": (0 * cm, 50 * cm)},
    edges = {"hem": line("a", "b"), "right": line("b", "c"), "waist": line("c", "d"), "left": line("d", "a")},
    pleats = {"tuck": pleat("waist", at = 30 * cm, depth = 3 * cm, to = "hem", toward = "left")},
)
skirt = piece("skirt", shape)
hem(skirt.hem, depth = 2 * cm)
finish([skirt.left, skirt.right, skirt.waist], "raw")
steps([work(skirt.hem), sew(skirt.pleats)])
