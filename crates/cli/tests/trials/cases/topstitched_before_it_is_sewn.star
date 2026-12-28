# A seam is topstitched before there is a seam.
# expect: error step-order "seam "right" is worked before it is sewn"

load("parts/cloth.star", "canvas", "two_sides")

design("cushion")
front, back = two_sides(canvas(), 20 * cm, 30 * cm)
seam("top", front.top, back.top, allowance = 10 * mm, opening = (30 * pct, 70 * pct))
seam("right", front.right, back.left, allowance = 10 * mm)
seam("left", front.left, back.right, allowance = 10 * mm)
seam("bottom", front.bottom, back.bottom, allowance = 10 * mm)
steps([topstitch("right"), sew("top"), sew("right"), sew("left"), sew("bottom"), turn(through = "top"), close("top")])
