# A flap has one snap at its left. It hangs down with its other side out, so the half on the pocket belongs at the right.
# expect: warning trim-place "the halves of "snap" lie 170 mm apart along the edges that meet"
# expect: says "move the one on "pocket" to (205 mm, 125 mm)"

load("@blocks/shapes.star", "rectangle")
load("@blocks/pocket.star", "flap", "patch_pocket")
design("snap")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.9 * mm)
body = piece("body", rectangle("body", canvas, 40 * cm, 40 * cm))
hem(edges(body), depth = 1 * cm)
pocket = patch_pocket(canvas, body, from_edge(body.top, 12 * cm), 24 * cm, 16 * cm)
lid = flap(canvas, body, from_edge(body.top, 10 * cm), 25 * cm, 7 * cm)
snap = closure("snap", "snap", (lid.under, (4 * cm, 1.5 * cm)), (pocket.pocket, (3.5 * cm, 12.5 * cm)), meet = (lid.under.top, pocket.pocket.top), apart = 2 * cm)
steps([work(edges(body))] + pocket.steps + lid.steps + [attach(snap)])
