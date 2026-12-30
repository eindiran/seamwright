# A lined tote bag. Its two handles are caught in the top seams.

load("@blocks/shapes.star", "rectangle")

design("tote")

width, height = 36 * cm, 40 * cm
drop = assumed("handle, from end to end", 62 * cm, reason = "goes over a shoulder")

canvas = material("canvas", construction = "woven", usable_width = 145 * cm, assumed = "typical 10 oz canvas")
cotton = material("cotton", construction = "woven", usable_width = 110 * cm, assumed = "typical quilting cotton")

side = rectangle("side", canvas, width, height)
front, back = piece("front", side), piece("back", side)
inner_front, inner_back = piece("inner_front", side, cotton), piece("inner_back", side, cotton)
handle = strap("handle", fabric = canvas, width = 3 * cm, length = drop)
other = strap("other_handle", fabric = canvas, width = 3 * cm, length = drop)

# The handles hang between the outer bag and the lining while the top is sewn.
places = (10 * cm, width - 10 * cm)
seam("top_front", front.top, inner_front.top, allowance = 1 * cm, caught = [(handle.start, places[0]), (handle.end, places[1])])
seam("top_back", back.top, inner_back.top, allowance = 1 * cm, caught = [(other.start, places[0]), (other.end, places[1])])

seam("around", front, back, but = "top", allowance = 1 * cm)
seam("lining", inner_front, inner_back, but = "top", allowance = 1 * cm, opening = (inner_front.bottom.middle, 20 * cm))

steps([
    sew("top_front"),
    sew("top_back"),
    sew("around"),
    sew("lining"),
    turn(through = "lining"),
    close("lining"),
    insert(inner_front, into = front),
    topstitch("top_front"),
    topstitch("top_back"),
])

require("finished width", front.top.length, equals = width)
require("room for a laptop", front.right.length, at_least = 35 * cm)
