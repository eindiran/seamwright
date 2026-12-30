# The lower edge of a pocket is stitched down 3 cm below the mouth of another one, and a webbing goes over that mouth.
# expect: warning trim-place "the stitching of "high_pocket" goes over "low_pocket" for 192 mm and holds it down, although low_pocket.top is to stay open"
# expect: warning trim-place "the stitching of "webbing" goes over "low_pocket"
# expect: warning trim-place "the stitching of "webbing" goes over "high_pocket"

load("@blocks/pocket.star", "patch_pocket")
load("@blocks/shapes.star", "rectangle")
load("parts/cloth.star", "canvas")

design("two pockets")
cloth = canvas()
front = piece("front", rectangle("front", cloth, 30 * cm, 50 * cm, marks = {"middle": [(15 * cm, 2 * cm), (15 * cm, 48 * cm)]}))
hem(edges(front), depth = 1 * cm)
low = block("low", patch_pocket, cloth, onto = front, at = (5 * cm, 5 * cm), width = 20 * cm, height = 15 * cm)
high = block("high", patch_pocket, cloth, onto = front, at = (5 * cm, 17 * cm), width = 20 * cm, height = 15 * cm)
webbing = strap("webbing", bought = "webbing", width = 3 * cm, length = 46 * cm)
steps(low.steps + high.steps + [attach(webbing, to = front, at = "middle"), work(edges(front))])
