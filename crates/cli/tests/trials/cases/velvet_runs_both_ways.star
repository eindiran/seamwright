# The top of the front meets the bottom of the back, so the pile of the back runs the other way.
# expect: warning corners-apart "so their pile or print runs opposite ways"
# expect: says "measured on the fabric with the second length along the grain and the top edge marked"
# expect: says "velvet: lay all pieces with their tops the same way"

load("parts/cloth.star", "cotton", "two_sides")

design("velvet cushion")
front, back = two_sides(cotton("velvet", thickness = 0.9 * mm, one_way = True), 30 * cm, 40 * cm)
seam("top", front.top, back.bottom, allowance = 10 * mm)
seam("right", front.right, back.right, allowance = 10 * mm)
seam("bottom", front.bottom, back.top, allowance = 10 * mm, opening = (20 * pct, 80 * pct))
seam("left", front.left, back.left, allowance = 10 * mm)
steps([sew("top"), sew("right"), sew("bottom"), sew("left"), turn(through = "bottom"), close("bottom")])
