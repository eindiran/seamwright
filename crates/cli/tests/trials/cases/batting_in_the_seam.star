# Batting that the seam holds against the wrong side of the front.
# expect: ok
# expect: says "from the bottom pad all around (right side up), front all around (right side up), back all around (right side down)"

load("@blocks/shapes.star", "rectangle")
load("parts/cloth.star", "backward", "batting", "canvas", "onward", "two_sides")

design("hot pad")
front, back = two_sides(canvas(), 20 * cm, 24 * cm)
pad = piece("pad", rectangle("pad", batting(), 20 * cm, 24 * cm))
seam("around", onward(pad), onward(front), backward(back), allowance = 10 * mm, opening = (5 * pct, 20 * pct))
steps([sew("around"), turn(through = "around"), close("around")])
