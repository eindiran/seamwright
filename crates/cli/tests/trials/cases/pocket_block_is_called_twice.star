# A block that names its pieces is called twice without a name for each.
# expect: error evaluation "there already is a panel named "pocket""
# expect: says "block("left", patch_pocket, ...)"

load("@blocks/pocket.star", "patch_pocket")
load("@blocks/shapes.star", "rectangle")
load("parts/cloth.star", "canvas", "onward")

design("two pockets")
cloth = canvas()
front = piece("front", rectangle("front", cloth, 60 * cm, 70 * cm))
hem(onward(front), depth = 1 * cm, folds = 2)
one = patch_pocket(fabric = cloth, onto = front, at = (5 * cm, 20 * cm), width = 18 * cm, height = 18 * cm)
two = patch_pocket(fabric = cloth, onto = front, at = (35 * cm, 20 * cm), width = 18 * cm, height = 18 * cm)
steps(one.steps + two.steps + [work(onward(front))])
