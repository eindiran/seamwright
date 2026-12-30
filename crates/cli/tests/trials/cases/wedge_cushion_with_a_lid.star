# A cushion in the shape of a wedge: a base and a lid that is its mirror image, and a wall in three parts between them.
# expect: ok
# expect: says "wedge: 2 of canvas, 420 x 374 mm, for base, lid; lid with the pattern turned over"
# expect: says "Turn the work right side out through"

load("@blocks/solids.star", "box")

design("wedge cushion")
canvas = material("canvas", construction = "woven", usable_width = 60 * cm, thickness = 0.5 * mm)
wedge = outline("wedge", [
    go("low", right = 40 * cm, round = 5 * cm),
    go("side", up = 20 * cm),
    go("slope", to = (0 * cm, 35 * cm)),
    go("back"),
])
cushion = box(canvas, wedge, 8 * cm, lid = True, parts = 3, opening = 15 * cm)
steps(cushion.steps + [turn(through = cushion.last), stuff(cushion.last, "fiberfill"), close(cushion.last)])
