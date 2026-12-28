# Allowances of 6 cm on pieces of 3 cm.
# expect: warning too-small "only 30.0 mm wide between its sewing lines, and has 60 mm of allowance"

load("parts/cloth.star", "canvas", "two_sides")

design("tab")
front, back = two_sides(canvas(), 3 * cm, 3 * cm)
seam("side", front.right, back.left, allowance = 6 * cm)
finish([front.top, front.bottom, front.left, back.top, back.bottom, back.right], "raw", allowance = 5 * mm)
steps([sew("side")])
