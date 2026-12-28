# Batting that no seam holds, half as large again as the cover that it goes into.
# expect: warning stacking ""pad" is 670 x 480 mm"

load("parts/cloth.star", "batting", "cotton", "cover", "loose")

design("mat")
front, back = cover(cotton(), 45 * cm, 32 * cm)
pad = loose("pad", batting(), 67 * cm, 48 * cm)
steps([stack([pad, front]), sew("around"), turn(through = "around"), close("around")])
