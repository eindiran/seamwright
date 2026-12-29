# A scarf of two layers of wool flannel in two colors, sewn right sides together and turned through a gap in one long side.
# Nothing has to be printed for it.
# expect: ok
# expect: says "length is 72 in: "
# expect: says "back: 1 of moss flannel, 11 x 73 in, measured on the fabric with the second length along the grain. Notches, seen from the right side: the right edge at 31 11/16 and 36 9/16 in from the bottom where A stays open"
# expect: says "front all around to back all around, right sides together, 1/2 in allowance"

load("@blocks/shapes.star", "rectangle")

design("scarf")

length = assumed("length", 72 * inch, reason = "goes once around the neck, and both ends hang to the waist")
width = assumed("width", 10 * inch, reason = "usual for a scarf that is worn gathered")
sa = assumed("seam allowance", 0.5 * inch, reason = "wool flannel frays a little")

def flannel(name, color):
    return material(name, construction = "woven", usable_width = 56 * inch, thickness = 0.7 * mm, color = color, assumed = "typical wool flannel, 200 g per square meter")

charcoal, moss = flannel("charcoal flannel", "#3d4348"), flannel("moss flannel", "#7d8b5a")
front = piece("front", rectangle("front", charcoal, width, length))
back = piece("back", rectangle("back", moss, width, length))

around = seam("around", edges(front, but = "left") + [front.left], edges(back, but = "right", backward = True) + [back.right], allowance = sa, opening = (78 * pct, 81 * pct))

steps([
    sew(around),
    turn(through = around, note = "Trim the allowances at the corners first"),
    close(around),
    press(around),
    topstitch(around),
])

require("finished length", front.right.length, equals = length)
require("finished width", front.top.length, equals = width)
