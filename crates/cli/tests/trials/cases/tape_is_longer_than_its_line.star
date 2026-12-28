# Tape of 32 cm along a line of 26 cm.
# expect: warning trim-place ""tape" is 320 mm long"

load("parts/cloth.star", "cotton", "cover")

design("flap with tape")
line_at = 5 * cm
front, back = cover(cotton(), 30 * cm, 20 * cm, marks = {"tape": [(2 * cm, line_at), (28 * cm, line_at)]})
tape = strap("tape", bought = "hook tape", width = 20 * mm, length = 32 * cm)
steps([attach(tape, to = front, at = "tape"), sew("around"), turn(through = "around"), close("around")])
