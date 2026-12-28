# A cuff of two rings, whose open edges go into one seam with the bag.
# expect: ok
# expect: says "Put cuff_outer and cuff_inner into each other, right sides together"

load("@blocks/shapes.star", "rectangle")
load("parts/cloth.star", "bag", "cotton")

design("pillowcase")
front, back = bag(cotton(), 50 * cm, 60 * cm)
ring = rectangle("cuff", cotton("print"), 100 * cm, 20 * cm)
outer, inner = piece("cuff_outer", ring), piece("cuff_inner", ring)
seam("outer", outer.left, outer.right, allowance = 10 * mm)
seam("inner", inner.left, inner.right, allowance = 10 * mm)
seam("rim", outer.top, inner.top, allowance = 10 * mm)
seam("join", [front.top, back.top], outer.bottom, layer(inner.bottom, face = "up"), allowance = 10 * mm)
steps([
    sew("bag"), turn(through = front.top),
    sew("outer"), sew("inner"), sew("rim"), turn(through = outer.bottom),
    sew("join"), press("join"),
])
