# Batting that is laid on the front when the mat is already closed.
# expect: error step-order ""around" has closed the work around it"

load("parts/cloth.star", "batting", "cotton", "cover", "loose")

design("mat")
front, back = cover(cotton(), 45 * cm, 32 * cm)
pad = loose("pad", batting(), 45 * cm, 32 * cm)
steps([sew("around"), turn(through = "around"), close("around"), stack([pad, front])])
