# A skirt that is smocked below its yoke, in a honeycomb. The grid is found from the width that the yoke needs.
# expect: ok
# expect: says "smocked front: grid = 20 mm"
# expect: says "Smock skirt from its wrong side: draw the points of each of the 84 lines together with a few small stitches, and knot the thread. The part of 560 x 100 mm is at most 280 x 100 mm then."
# expect: says "skirt.top is as long as it needs to be once it is smocked."

load("@blocks/shapes.star", "rectangle")

design("smocked front")
cotton = material("cotton", construction = "woven", usable_width = 140 * cm, thickness = 0.25 * mm)
grid = free("grid", start = 15 * mm)
wide, margin = 28 * grid + 2 * cm, 1 * cm

yoke = piece("yoke", rectangle("yoke", cotton, 30 * cm, 12 * cm))
skirt = piece("skirt", rectangle("skirt", cotton, wide, 60 * cm))
folds = smock(skirt, grid, (14, 3), at = (margin, 47 * cm))
require("the smocked width", folds.width + 2 * margin, equals = 30 * cm)

waist = seam("waist", yoke.bottom, layer(skirt.top, ease = (folds.flat_width - folds.width) / yoke.bottom.length), allowance = 1 * cm)
around = edges(yoke, but = "bottom") + edges(skirt, but = "top")
hem(around, depth = 1 * cm)
steps([folds, sew(waist), work(around)])
