# A padded cover for the top rail of the short guard in front.
# expect: ok
# expect: says "3 of 3 requirements met"
# expect: says "lining + outer: 2 of quilting cotton, 240 x 1119 mm, lining with the pattern turned over"

load("parts/rail.star", "fabrics", "padding", "straight_cover")

design("guard rail cover")

clear = 1111.2 * mm
high = 55.9 * mm
deep = 17.8 * mm
play = assumed("play between the posts", 12 * mm, reason = "6 mm at each end, to get the cover on")
thick = padding()

cotton, batting = fabrics()
cover = straight_cover(cotton, batting, high = high, deep = deep, length = clear - play, thick = thick)

require("fits between the posts", cover.outer.flap.length, at_most = clear - 8 * mm)
require("leaves no bare wood at the ends", cover.outer.flap.length, at_least = clear - 20 * mm)
