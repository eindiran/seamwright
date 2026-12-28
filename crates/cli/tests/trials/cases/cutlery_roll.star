# A lined strip with a row of pockets, whose sides are caught in the seams.
# expect: ok
# expect: says "Once turned, pocket lies on the outside of lining"

load("@blocks/shapes.star", "rectangle")
load("parts/cloth.star", "canvas", "cotton")

design("cutlery roll")
cloth, ticking = canvas(), cotton("ticking")
wide, high = 40 * cm, 28 * cm
outer, lining = piece("outer", rectangle("outer", cloth, wide, high)), piece("lining", rectangle("lining", ticking, wide, high))
dividers = {"divider_%d" % i: [(i * 8 * cm, 0 * cm), (i * 8 * cm, high / 2)] for i in range(1, 5)}
pocket = piece("pocket", rectangle("pocket", cloth, wide, high / 2, marks = dividers))
hem(pocket.top, depth = 1 * cm, folds = 2)
tie = strap("tie", fabric = ticking, width = 15 * mm, length = 70 * cm, ends = ("open", "square"))
seam("bottom", lining.bottom, layer(pocket.bottom, face = "up"), outer.bottom, allowance = 10 * mm)
seam("right_low", lining.right.part(0, 0.5), layer(pocket.right, face = "up"), outer.left.part(0.5, 1), allowance = 10 * mm, caught = [(tie.start, 10 * cm)])
seam("left_low", lining.left.part(0.5, 1), layer(pocket.left, face = "up"), outer.right.part(0, 0.5), allowance = 10 * mm)
seam("high",
    [lining.right.part(0.5, 1), lining.top, lining.left.part(0, 0.5)],
    [outer.left.part(0, 0.5), outer.top, outer.right.part(0.5, 1)],
    allowance = 10 * mm, opening = (40 * pct, 60 * pct))
steps([work(pocket.top)] + tie.steps + [
    stack([lining, pocket], note = "baste the pocket at its edges"),
    manual("Stitch the pocket to the lining along the dividers"),
    sew("bottom"), sew("right_low"), sew("left_low"), sew("high"), turn(through = "high"), close("high"), topstitch("high"),
])
