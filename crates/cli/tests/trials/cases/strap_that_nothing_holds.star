# One strap is forgotten, and another one hooks into rings.
# expect: warning trim-place ""loop" is made, but nothing holds it"

load("@blocks/shapes.star", "rectangle")
load("parts/cloth.star", "canvas")

design("two straps")
cloth = canvas()
mat = piece("mat", rectangle("mat", cloth, 30 * cm, 30 * cm))
hem(edges(mat), depth = 1 * cm)
loop = strap("loop", fabric = cloth, width = 2 * cm, length = 10 * cm, ends = "closed")
shoulder = strap("shoulder", bought = "webbing", width = 4 * cm, length = 120 * cm, held_by = "the two rings")
steps([work(edges(mat)), attach("D ring", to = mat, at = (5 * cm, 25 * cm)), attach("D ring", to = mat, at = (25 * cm, 25 * cm))])
