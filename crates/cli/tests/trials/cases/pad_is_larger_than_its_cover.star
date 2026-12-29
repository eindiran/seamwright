# A pad of 60 cm in a cover of 40 cm.
# expect: warning cannot-sew "a pad of 600 x 600 mm has 3600 cm2 on each side, and its cover 1600 cm2"

load("parts/cloth.star", "cotton", "cover")

design("cushion")
cover(cotton(), 40 * cm, 40 * cm, gap = (2 * pct, 23 * pct))
steps([sew("around"), turn(through = "around"), stuff(through = "around", what = "cushion pad", size = (60 * cm, 60 * cm)), close("around")])
