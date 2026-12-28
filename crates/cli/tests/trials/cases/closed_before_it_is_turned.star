# The gap is sewn shut while the work is inside out.
# expect: error no-way-to-turn "turned through seam "top" after its opening is closed"
# expect: error no-way-to-turn "nothing is open, and the right sides are still inside"

load("parts/cloth.star", "canvas", "two_sides")

design("cushion")
front, back = two_sides(canvas(), 20 * cm, 30 * cm)
seam("top", front.top, back.top, allowance = 10 * mm, opening = (30 * pct, 70 * pct))
seam("right", front.right, back.left, allowance = 10 * mm)
seam("left", front.left, back.right, allowance = 10 * mm)
seam("bottom", front.bottom, back.bottom, allowance = 10 * mm)
steps([sew("top"), sew("right"), sew("left"), sew("bottom"), close("top"), turn(through = "top")])
