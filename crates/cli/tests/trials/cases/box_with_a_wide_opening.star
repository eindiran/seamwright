# The gap to turn a round box is wider than a quarter of its rim.
# expect: ok

load("@blocks/shapes.star", "circle")
load("@blocks/solids.star", "box")
design("box opening")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm)
shell = box(canvas, circle("round", canvas, 13 * cm), 50 * cm, lid = True, opening = 21 * cm)
steps(shell.steps + [turn(through = shell.last), close(shell.last)])
