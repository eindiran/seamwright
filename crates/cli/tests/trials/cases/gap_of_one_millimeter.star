# A cushion that is turned and stuffed through a gap of 1 mm.
# expect: warning cannot-sew "the work is turned through"
# expect: warning cannot-sew "the stuffing"

load("parts/cloth.star", "cover", "fleece")

design("cushion")
cover(fleece(), 20 * cm, 20 * cm, gap = (5 * pct, 5.13 * pct))
steps([sew("around"), turn(through = "around"), stuff(through = "around", filling = filling("polyester fiberfill")), close("around")])
