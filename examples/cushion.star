# A cushion cover without a closure: the back is two hemmed pieces that overlap.

load("@blocks/shapes.star", "rectangle")

design("cushion cover")

side = 45 * cm
overlap = 12 * cm
sa = assumed("seam allowance", 1.5 * cm, reason = "not given")
cotton = material("cotton", construction = "woven", usable_width = 110 * cm)

# Each back reaches from its outer seam to the fold of its hem.
back_height = (side + overlap) / 2

front = piece("front", rectangle("front", cotton, side, side))
back = rectangle("back", cotton, side, back_height)
upper = piece("back_upper", back)
lower = piece("back_lower", back)

hem(upper.bottom, depth = 2 * cm)
hem(lower.top, depth = 2 * cm)
seam("top", front.top, upper.top, allowance = sa)
seam("bottom", front.bottom, lower.bottom, allowance = sa)

# Each side is sewn in three parts: one back, both backs, the other back. Fractions count from
# the first point of each edge. Right edges run up, and left edges run down.
low = 1 - back_height / side
high = back_height / side
both = overlap / back_height
seam("right_low", front.right.part(0, low), lower.left.part(both, 1), allowance = sa)
seam("right_middle", front.right.part(low, high), upper.left.part(1 - both, 1), lower.left.part(0, both), allowance = sa)
seam("right_high", front.right.part(high, 1), upper.left.part(0, 1 - both), allowance = sa)
seam("left_high", front.left.part(0, low), upper.right.part(both, 1), allowance = sa)
seam("left_middle", front.left.part(low, high), upper.right.part(0, both), lower.right.part(1 - both, 1), allowance = sa)
seam("left_low", front.left.part(high, 1), lower.right.part(0, 1 - both), allowance = sa)

steps([
    work(upper.bottom),
    work(lower.top),
    sew("top"),
    sew("right_high"),
    sew("right_middle"),
    sew("right_low"),
    sew("bottom"),
    sew("left_low"),
    sew("left_middle"),
    sew("left_high"),
    manual("Clip the corners"),
    turn(through = upper.bottom, note = "between the two backs"),
])

require("cover width", front.bottom.length, equals = side)
require("cover height", front.right.length, equals = side)
require("overlap", upper.left.length + lower.left.length - front.right.length, equals = overlap)
