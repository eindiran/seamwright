# Round batting in a square cover leaves its corners flat.
# expect: warning stacking "has another outline, and leaves up to 62 mm at the edge of "front" bare"

load("@blocks/shapes.star", "circle")
load("parts/cloth.star", "batting", "cotton", "cover")

design("mat")
front, back = cover(cotton(), 30 * cm, 30 * cm)
pad = piece("pad", circle("pad", batting(), 15 * cm))
finish([pad.ne, pad.nw, pad.sw, pad.se], "raw", allowance = 0 * mm)
steps([stack([pad, front]), sew("around"), turn(through = "around"), close("around")])
