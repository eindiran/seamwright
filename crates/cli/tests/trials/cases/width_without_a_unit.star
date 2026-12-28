# A width of 30, without a unit.
# expect: error evaluation "give it a unit, such as 10 * mm"

load("parts/cloth.star", "cotton", "cover")

design("cushion")
cover(cotton(), 30, 30 * cm)
steps([sew("around"), turn(through = "around"), close("around")])
