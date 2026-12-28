# The end of a strap of 5 cm is stitched down 2 mm from the edge.
# expect: warning trim-place "2 mm from the edge of "front", which leaves no room for the stitches"

load("parts/cloth.star", "cotton", "cover")

design("cover with a handle")
front, back = cover(cotton(), 40 * cm, 30 * cm, marks = {"handle": (20 * cm, 29.8 * cm)})
handle = strap("handle", bought = "webbing", width = 5 * cm, length = 20 * cm)
steps([attach(handle.start, to = front, at = "handle"), sew("around"), turn(through = "around"), close("around")])
