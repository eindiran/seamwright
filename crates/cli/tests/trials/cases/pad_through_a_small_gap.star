# A pad of 40 cm goes through a gap of 5 cm.
# expect: warning cannot-sew "a pad 400 mm wide goes through 48 mm"

load("parts/cloth.star", "cotton", "cover")

design("cushion")
cover(cotton(), 40 * cm, 40 * cm, gap = (10 * pct, 13 * pct))
steps([sew("around"), turn(through = "around"), stuff(through = "around", what = "cushion pad", size = (40 * cm, 40 * cm)), close("around")])
