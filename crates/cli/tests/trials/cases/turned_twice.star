# The work is turned right side out, and then back again.
# expect: error no-way-to-turn "nothing is open, and the right sides are still inside at seam "around""

load("parts/cloth.star", "cover", "fleece")

design("cushion")
cover(fleece(), 20 * cm, 20 * cm)
steps([sew("around"), turn(through = "around"), turn(through = "around"), close("around")])
