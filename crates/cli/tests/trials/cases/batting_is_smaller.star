# Batting that covers a small part of the mat.
# expect: warning stacking "leaves 250 mm at the right and 170 mm at the top"

load("parts/cloth.star", "batting", "cotton", "cover", "loose")

design("mat")
front, back = cover(cotton(), 45 * cm, 32 * cm)
pad = loose("pad", batting(), 20 * cm, 15 * cm)
steps([stack([pad, front]), sew("around"), turn(through = "around"), close("around")])
