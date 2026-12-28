# Both layers of felt are listed like layers that lie right side down, so the batting is outside in the end.
# expect: error loose-joint "from front.bottom on to front.left"

load("@blocks/shapes.star", "rectangle")
load("parts/cloth.star", "backward", "batting", "felt", "onward", "two_sides")

design("felt cushion")
front, back = two_sides(felt(), 40 * cm, 30 * cm)
pad = piece("pad", rectangle("pad", batting(), 40 * cm, 30 * cm))
seam("around", onward(pad), backward(front), backward(back), allowance = 10 * mm, opening = (5 * pct, 20 * pct))
steps([sew("around"), turn(through = "around"), close("around")])
