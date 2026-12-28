# A padded cover for the top rail of the short guard in front.
# expect: ok
# expect: says "3 of 3 requirements met"
# expect: says "outer: cut 1 from quilting cotton (240 mm across the grain, 1119 mm along it)"

load("parts/rail.star", "fabrics", "padding", "straight_cover")

design("guard rail cover", for_age = 2, in_bed = True)

clear = measured("guard top rail between its posts", 1111.2 * mm, source = "photo, good to 5 mm")
high = measured("guard top rail, height", 55.9 * mm, source = "photo, good to 5 mm")
deep = measured("guard top rail, thickness", 17.8 * mm, source = "photo, 0.6 to 0.8 in")
play = assumed("play between the posts", 12 * mm, reason = "6 mm at each end, to get the cover on")
thick = padding()

cotton, batting = fabrics()
cover = straight_cover(cotton, batting, high = high, deep = deep, length = clear - play, thick = thick)

require("fits between the posts", cover.outer.flap.length, at_most = clear - 8 * mm)
require("leaves no bare wood at the ends", cover.outer.flap.length, at_least = clear - 20 * mm)
