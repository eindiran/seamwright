# A cord that is as long as the way around its hem leaves nothing to pull and tie.
# expect: warning trim-place "600 mm long, and its hem 600 mm around, which leaves 0 mm to pull and to tie"

load("parts/cloth.star", "canvas", "two_sides")

design("sack")
front, back = two_sides(canvas(), 30 * cm, 40 * cm)
seam("bottom", front.bottom, back.bottom, allowance = 10 * mm)
seam("right", front.right, back.left, allowance = 10 * mm, opening = (88 * pct, 97 * pct), open_for = "the cord")
seam("left", front.left, back.right, allowance = 10 * mm)
string = cord("drawstring", "cotton cord", diameter = 5 * mm, length = 60 * cm)
hem([front.top, back.top], depth = 2 * cm, folds = 1)
steps([
    sew("bottom"), sew("right"), sew("left"), turn(through = front.top),
    work([front.top, back.top]), thread(string, through = [front.top, back.top]),
])
