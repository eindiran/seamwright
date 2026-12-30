# A juggling ball of six gores, and a felt hat from one piece.
# expect: warning separate-parts "the design ends as 2 separate things"
# expect: says "Sew A to E (side_1 to side_5): gore_1, gore_2, gore_3, gore_4, gore_5, gore_6 in a row."

load("@blocks/solids.star", "ball", "cone")

design("juggler")
cotton = material("cotton", construction = "woven", usable_width = 110 * cm, thickness = 0.25 * mm)
felt = material("felt", construction = "nonwoven", usable_width = 90 * cm, thickness = 2 * mm)

toy = ball(cotton, 12 * cm, opening = 5 * cm)
hat = block("hat", cone, felt, 18 * cm, 30 * cm)
finish(hat.rim, "raw")

steps(toy.steps + [turn(through = toy.last), stuff(toy.last, "fiberfill"), close(toy.last)])
steps(hat.steps + [turn(through = hat.rim)])
