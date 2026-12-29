# A neckband that is shorter than the neckline, of a fabric that does not stretch. In rib it is right.
# expect: warning cannot-sew "band.bottom has to stretch by 18 percent to fit, and gives 3 percent"
# expect: warning cannot-sew "band.top has to stretch by 18 percent to fit, and gives 3 percent"

load("@blocks/shapes.star", "rectangle")

design("neckband")
jersey = material("jersey", construction = "knit", usable_width = 150 * cm, thickness = 0.6 * mm, stretch = 40 * pct)
cotton = material("cotton", construction = "woven", usable_width = 110 * cm, thickness = 0.2 * mm)
front, back = [piece(n, rectangle(n, jersey, 25 * cm, 60 * cm)) for n in ["front", "back"]]
band = piece("band", rectangle("band", cotton, 25 * cm * 85 * pct, 4 * cm))
seam("neck", front.top, layer(band.bottom, face = "down", ease = -15 * pct), layer(band.top, face = "up", ease = -15 * pct), allowance = 7 * mm)
seam("side", front.right, back.left, allowance = 7 * mm)
finish([front.left, front.bottom] + edges(back, but = "left") + [band.left, band.right], "raw")
steps([sew("neck"), sew("side")])
