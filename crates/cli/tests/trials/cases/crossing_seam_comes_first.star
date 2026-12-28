# The long seam is sewn before the short one that it crosses.
# expect: error step-order "seam "long" crosses from b.top to a.top before "short" joins them"

load("@blocks/shapes.star", "rectangle")
load("parts/cloth.star", "canvas")

design("three patches")
cloth = canvas()
small, long = rectangle("small", cloth, 10 * cm, 10 * cm), rectangle("long", cloth, 20 * cm, 10 * cm)
a, b, c = piece("a", small), piece("b", small), piece("c", long)
seam("short", a.right, b.left, allowance = 10 * mm)
seam("long", [b.top, a.top], c.bottom, allowance = 10 * mm)
raw = [a.left, a.bottom, b.bottom, b.right, c.left, c.top, c.right]
finish(raw, "serged")
steps([sew("long"), sew("short"), work(raw)])
