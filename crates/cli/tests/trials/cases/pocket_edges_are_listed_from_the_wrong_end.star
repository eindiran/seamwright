# The layers differ in length because an edge is taken from its wrong end. No dart or pleat has to do with it.
# expect: error loose-joint "seam "around" goes from back.left on to back.bottom, but the two do not meet"
# expect: error seam-length "layer 2 (pocket.left + pocket.bottom + pocket.right) is 600.0 mm"
# expect: says "help: change a panel by 100.0 mm"

load("@blocks/shapes.star", "rectangle")
load("parts/cloth.star", "cotton")

design("pocket")
fabric = cotton()
back, pocket = piece("back", rectangle("back", fabric, 30 * cm, 40 * cm)), piece("pocket", rectangle("pocket", fabric, 30 * cm, 15 * cm))
seam("around",
    layer([back.left.part(0, 0.5), back.bottom, back.right.part(0, 0.5)], face = "down"),
    layer([pocket.left, pocket.bottom, pocket.right], face = "up"), allowance = 1 * cm)
finish([back.left, back.right, back.top, pocket.top], "raw", allowance = 1 * cm)
steps([sew("around")])
