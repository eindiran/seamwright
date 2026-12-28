# Two squares, a strip around them in four parts, and a zip in the back one.
# expect: ok
# expect: says "strip: cut 3 from canvas (440 mm across the grain, 80 mm along it)"

load("@blocks/shapes.star", "rectangle")
load("parts/cloth.star", "canvas")

design("box cushion")
cloth = canvas()
wide, thick = 42 * cm, 6 * cm
square = rectangle("square", cloth, wide, wide)
top, bottom = piece("top", square), piece("bottom", square)
strip = rectangle("strip", cloth, wide, thick)
front, right, left = [piece("strip_" + name, strip) for name in ["front", "right", "left"]]
half = rectangle("zip strip", cloth, wide, thick / 2)
low, high = piece("zip_low", half), piece("zip_high", half)
seam("zip", low.top, high.bottom, allowance = 15 * mm, opening = (5 * pct, 95 * pct))
seam("corner_1", front.right, right.left, allowance = 10 * mm)
seam("corner_2", right.right, [low.left, high.left], allowance = 10 * mm)
seam("corner_3", [low.right, high.right], left.left, allowance = 10 * mm)
seam("corner_4", left.right, front.left, allowance = 10 * mm)
seam("upper", [front.top, left.top, high.top, right.top], [top.bottom, top.left, top.top, top.right], allowance = 10 * mm)
seam("lower", [front.bottom, right.bottom, low.bottom, left.bottom], [bottom.bottom, bottom.left, bottom.top, bottom.right], allowance = 10 * mm)
steps([sew("zip"), insert_zip("zip")] + [sew("corner_%d" % i) for i in range(1, 5)] + [sew("upper"), sew("lower"), turn(through = "zip"), insert_pad("foam 42 x 42 x 6 cm", through = "zip")])
