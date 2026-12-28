# One side of a seam is 8 mm longer than the other.
# expect: error seam-length "is 308.0 mm, but layer 1 is 300.0 mm"

load("@blocks/shapes.star", "rectangle")
load("parts/cloth.star", "canvas")

design("two strips")
cloth = canvas()
a, b = piece("a", rectangle("a", cloth, 10 * cm, 30 * cm)), piece("b", rectangle("b", cloth, 10 * cm, 30.8 * cm))
seam("join", a.right, b.left, allowance = 10 * mm)
raw = [a.top, a.bottom, a.left, b.top, b.bottom, b.right]
finish(raw, "serged")
steps([sew("join"), work(raw)])
