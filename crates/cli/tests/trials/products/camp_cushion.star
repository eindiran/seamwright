# A cover for a bought pad of 16 x 12 inches. The back is two hemmed pieces that overlap, so it comes off.
# expect: ok
# expect: says "3 of 3 requirements met"
# expect: says "Once turned, back_upper lies on the outside of back_lower"

design("camp cushion")

width = assumed("cushion width", 16 * inch, reason = "pads of 12 x 16 inches are a common size")
height = assumed("cushion height", 12 * inch, reason = "pads of 12 x 16 inches are a common size")
overlap = assumed("overlap of the back", 11 * cm, reason = "holds the pad without a closure")
sa = assumed("seam allowance", 12 * mm, reason = "room to zigzag the canvas, which frays")

canvas = material(
    "cotton canvas",
    construction = "woven",
    mass = 340 * gsm,
    thickness = 0.6 * mm,
    usable_width = 145 * cm,
    shrinkage = (3 * pct, 2 * pct),
    color = "#4f6b4a",
    origin = assumed_from("typical 10 oz cotton canvas"),
)

load("@blocks/shapes.star", "rectangle")

back_height = (height + overlap) / 2
front = piece("front", rectangle("front", canvas, width, height))
back = rectangle("back", canvas, width, back_height)
upper = piece("back_upper", back)
lower = piece("back_lower", back)

hem(upper.bottom, depth = 2 * cm, folds = 2)
hem(lower.top, depth = 2 * cm, folds = 2)
seam("top", front.top, upper.top, allowance = sa)
seam("bottom", front.bottom, lower.bottom, allowance = sa)

low = 1 - back_height / height
high = back_height / height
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
    sew("top"), sew("bottom"),
    sew("right_middle"), sew("right_high"), sew("right_low"),
    sew("left_middle"), sew("left_high"), sew("left_low"),
    manual("Zigzag the allowances together, and clip the corners"),
    turn(through = upper.bottom, note = "between the two backs"),
    insert_pad("cushion pad 12 x 16 inches", through = upper.bottom),
])

require("cover width", front.bottom.length, equals = width)
require("cover height", front.right.length, equals = height)
require("overlap", upper.left.length + lower.left.length - front.right.length, equals = overlap)
