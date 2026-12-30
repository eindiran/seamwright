# A webbing goes up a bag along a line, leaves it as a handle, and comes down along another line. It is as long as the
# two lines, with nothing left for the handle.
# expect: warning trim-place ""handle" is 600 mm long, but 600 mm of it lie along lines on "body", and it leaves them 300 mm apart"
# expect: says "Stitch handle from its start on onto body along "left", close to both edges."

load("@blocks/shapes.star", "rectangle")
load("parts/cloth.star", "canvas")

design("webbing")
lines = {name: [(x, 0 * cm), (x, 30 * cm)] for name, x in [("left", 10 * cm), ("right", 40 * cm)]}
body = piece("body", rectangle("body", canvas(), 50 * cm, 40 * cm, marks = lines))
hem(edges(body), depth = 1 * cm)
handle = strap("handle", bought = "webbing", width = 4 * cm, length = 60 * cm)
steps([work(edges(body)), attach(handle.start, to = body, at = "left"), attach(handle.end, to = body, at = "right")])
