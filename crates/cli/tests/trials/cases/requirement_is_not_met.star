# The cushion was asked for in 35 cm, and is drawn in 30 cm.
# expect: error unmet-requirement ""finished width" is 300 mm, but has to be 350 mm"

load("parts/cloth.star", "cotton", "cover")

design("cushion")
front, back = cover(cotton(), 30 * cm, 30 * cm)
steps([sew("around"), turn(through = "around"), close("around")])
require("finished width", front.bottom.length, equals = 35 * cm)
