# One binding for the upper edges of two pieces is worked before the seam that joins them.
# expect: note step-order "the binding of b.top + a.top ends at seam "joint", which is sewn later"

load("@blocks/shapes.star", "rectangle")
design("binding over a joint that is not sewn yet")
cotton = material("cotton", construction = "woven", usable_width = 140 * cm)
a = piece("a", rectangle("a", cotton, 20 * cm, 30 * cm))
b = piece("b", rectangle("b", cotton, 20 * cm, 30 * cm))
seam("joint", a.right, b.left, allowance = 1 * cm)
finish([b.top, a.top], "bound")
finish([a.left, a.bottom, b.bottom, b.right], "raw")
steps([work([b.top, a.top]), sew("joint")])
