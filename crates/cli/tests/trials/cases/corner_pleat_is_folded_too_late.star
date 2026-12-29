# The waistband crosses the side seam, where the front has a pleat that is folded later.
# expect: error step-order "seam "waist" crosses from front.top_2 to back.top before "front.side" joins them"

load("@blocks/shapes.star", "rectangle")
load("parts/cloth.star", "cotton")

design("skirt with a pleat at the side")
fabric = cotton()
pleated = panel("front", fabric = fabric,
    points = {"a": (0 * cm, 0 * cm), "b": (40 * cm, 0 * cm), "c": (40 * cm, 30 * cm), "d": (0 * cm, 30 * cm)},
    edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")},
    pleats = {"side": pleat("top", at = 5 * cm, depth = 5 * cm, toward = "right")})
front, back = piece("front", pleated), piece("back", rectangle("back", fabric, 30 * cm, 30 * cm))
band = piece("band", rectangle("band", fabric, 60 * cm, 6 * cm))
seam("side", front.right, back.left, allowance = 1 * cm)
seam("waist", band.bottom, [front.top, back.top], allowance = 1 * cm)
finish(edges(band, but = "bottom") + [front.left, front.bottom, back.right, back.bottom], "raw", allowance = 1 * cm)
steps([sew("side"), sew("waist"), sew(front.pleats[0])])
