# Batting between the two right sides, which is outside after turning.
# expect: warning stacking ""pad" lies between the right sides of "front" and "back""

load("@blocks/shapes.star", "rectangle")
load("parts/cloth.star", "backward", "batting", "canvas", "onward", "two_sides")

design("hot pad")
front, back = two_sides(canvas(), 20 * cm, 24 * cm)
pad = piece("pad", rectangle("pad", batting(), 20 * cm, 24 * cm))
seam("around", onward(front), onward(pad), backward(back), allowance = 10 * mm, opening = (5 * pct, 20 * pct))
steps([sew("around"), turn(through = "around"), close("around")])
