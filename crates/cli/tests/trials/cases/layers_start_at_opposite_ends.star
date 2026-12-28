# The seam goes around a corner, and its layers are listed from opposite ends.
# expect: error loose-joint "from back.left on to back.bottom"

load("parts/cloth.star", "cotton", "two_sides")

design("cushion")
front, back = two_sides(cotton(), 30 * cm, 30 * cm)
seam("corner", [front.bottom, front.right], [back.left, back.bottom], allowance = 10 * mm)
seam("rest", [front.top, front.left], [back.top, back.right], allowance = 10 * mm, opening = (10 * pct, 30 * pct))
steps([sew("corner"), sew("rest"), turn(through = "rest"), close("rest")])
