# A padded cover for the long top rail at the back of the bed. It has two notches for the support behind the rail.
# expect: ok
# expect: says "5 of 5 requirements met"
# expect: says "outer: cut 1 from quilting cotton (245 mm across the grain, 1926 mm along it)"

load("parts/rail.star", "fabrics", "padding", "straight_cover")

design("back rail cover", for_age = 2, in_bed = True)

clear = given("back top rail between the posts", 1917.7 * mm, source = "label on a drawing, 75.5 in")
high = measured("back top rail, height", 58.4 * mm, source = "photo, good to 5 mm")
deep = measured("back top rail, thickness", 17.8 * mm, source = "photo, 0.6 to 0.8 in")
support = measured("support behind the rail, width", 38.1 * mm, source = "photo, good to 5 mm")
play = assumed("play between the posts", 12 * mm, reason = "6 mm at each end, to get the cover on")
thick = padding()

cotton, batting = fabrics()
cover = straight_cover(cotton, batting, high = high, deep = deep, length = clear - play, thick = thick, support = support)

require("fits between the posts", cover.outer.distance("b", "c"), at_most = clear - 8 * mm)
require("leaves no bare wood at the ends", cover.outer.distance("b", "c"), at_least = clear - 20 * mm)
require("room for the support in the flap", cover.outer.flap_in.length, at_least = support + 10 * mm)
require("room for the support above", cover.outer.tuck_in.length, at_least = support + 10 * mm)
