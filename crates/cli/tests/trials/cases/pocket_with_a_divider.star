# A tool pocket that is stitched down along two dividers, once it lies on its apron.
# expect: ok
# expect: says "Stitch through pocket and apron along the lines "divider_1" and "divider_2", and back and forth at the ends."

load("@blocks/shapes.star", "rectangle")

design("tool apron")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.6 * mm)
wide, high = 36 * cm, 18 * cm

apron = piece("apron", rectangle("apron", canvas, 60 * cm, 45 * cm))
dividers = {"divider_%d" % i: [(wide * i / 3, 0 * cm), (wide * i / 3, high)] for i in [1, 2]}
pocket = piece("pocket", rectangle("pocket", canvas, wide, high, marks = dividers))
sides = edges(pocket, but = "top")
hem(pocket.top, depth = 2 * cm)
hem(sides, depth = 1 * cm, folds = 1)
hem(edges(apron), depth = 1 * cm)

steps([
    work(pocket.top),
    work(sides),
    sew_on(pocket, onto = apron, at = from_edge(apron.bottom, 10 * cm), edges = sides),
    stitch(pocket, ["divider_1", "divider_2"]),
    work(edges(apron)),
])
