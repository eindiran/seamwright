# An arm that is stuffed before a side seam catches it. The body is sewn afterwards, and is not stuffed yet.
# expect: ok
# expect: says "leave the last 2 cm of it empty, baste its end flat, and use a zipper foot"

load("@blocks/shapes.star", "rectangle")
load("parts/cloth.star", "fleece", "two_sides")

design("toy with an arm")
cloth = fleece()
fluff = filling("polyester fiberfill", firmness = "medium")
arm = rectangle("arm", cloth, 4 * cm, 8 * cm)
upper, under = piece("arm_upper", arm), piece("arm_under", arm)
seam("arm", [upper.left, upper.bottom, upper.right], [under.right, under.bottom, under.left], allowance = 7 * mm)
front, back = two_sides(cloth, 20 * cm, 20 * cm)
seam("low", front.right.part(0, 0.4), back.left.part(0.6, 1), allowance = 7 * mm)
seam("shoulder", front.right.part(0.4, 0.6), upper.top, layer(under.top, face = "up"), back.left.part(0.4, 0.6), allowance = 7 * mm)
seam("high", front.right.part(0.6, 1), back.left.part(0, 0.4), allowance = 7 * mm)
seam("rest", [front.top, front.left, front.bottom], [back.top, back.right, back.bottom], allowance = 7 * mm, opening = (40 * pct, 55 * pct))
body = [sew("low"), sew("shoulder"), sew("high"), sew("rest"), turn(through = "rest"), stuff(through = "rest", filling = fluff), close("rest")]
steps([sew("arm"), turn(through = upper.top), stuff(through = upper.top, filling = fluff)] + body)
