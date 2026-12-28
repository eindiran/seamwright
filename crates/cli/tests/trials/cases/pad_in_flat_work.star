# A cushion pad goes into a front that is still flat.
# expect: error stuffing "front is still flat"

load("parts/cloth.star", "bag", "cotton")

design("cushion")
front, back = bag(cotton(), 30 * cm, 30 * cm)
hem([front.top, back.top], depth = 2 * cm, folds = 2)
steps([work([front.top, back.top]), insert_pad("cushion pad 30 x 30 cm", through = front.top), sew("bag"), turn(through = front.top)])
