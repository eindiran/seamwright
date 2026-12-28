# Tape of 20 mm along a line that is 5 mm from the edge.
# expect: error trim-place "hangs over the edge of "front" by 5 mm"

load("parts/cloth.star", "cotton", "cover")

design("flap with tape")
line_at = 5 * mm
front, back = cover(cotton(), 30 * cm, 20 * cm, marks = {"tape": [(2 * cm, line_at), (28 * cm, line_at)]})
tape = strap("tape", bought = "hook tape", width = 20 * mm, length = 26 * cm)
steps([attach(tape, to = front, at = "tape"), sew("around"), turn(through = "around"), close("around")])
