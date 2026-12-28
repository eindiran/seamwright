# A cord of 12 mm in a hem of 6 mm.
# expect: error trim-place "and there is one of 6 mm"
# expect: warning trim-place "nothing lets "drawstring" into its hem"

load("parts/cloth.star", "canvas", "two_sides")

design("sack")
front, back = two_sides(canvas(), 30 * cm, 40 * cm)
seam("bottom", front.bottom, back.bottom, allowance = 10 * mm)
seam("right", front.right, back.left, allowance = 10 * mm, opening = (88 * pct, 97 * pct), open_for = "the cord")
seam("left", front.left, back.right, allowance = 10 * mm)
string = cord("drawstring", "cotton cord", diameter = 12 * mm, length = 90 * cm)
hem([front.top, back.top], depth = 6 * mm, folds = 1)
steps([
    sew("bottom"), sew("right"), sew("left"), turn(through = front.top),
    work([front.top, back.top]), thread(string, through = [front.top, back.top]),
])
