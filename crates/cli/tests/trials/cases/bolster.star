# A tube with two round ends and a zip in its side.
# expect: ok
# expect: says "Sew the zip into the opening of A (long), which is 315 mm long"
# expect: says "tube: 1 of canvas, 470 x 595 mm"

load("@blocks/shapes.star", "circle", "rectangle")
load("parts/cloth.star", "canvas")

design("bolster cover")
cloth = canvas()
radius, long = 9 * cm, 45 * cm
tube = piece("tube", rectangle("tube", cloth, long, 2 * 3.14159265 * radius))
end = circle("end", cloth, radius)
left, right = piece("end_left", end), piece("end_right", end)
seam("long", tube.bottom, tube.top, allowance = 15 * mm, opening = (15 * pct, 85 * pct))
seam("right", tube.right, [right.se, right.sw, right.nw, right.ne], allowance = 10 * mm)
seam("left", tube.left, [left.se, left.sw, left.nw, left.ne], allowance = 10 * mm)
steps([sew("long"), insert_zip("long"), sew("right"), sew("left"), turn(through = "long"), stuff(through = "long", what = "bolster pad 45 x 18 cm")])
require("length", tube.bottom.length, equals = long)
