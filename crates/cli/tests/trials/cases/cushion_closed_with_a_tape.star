# The filling is held by a hook and loop tape, and no seam closes the edge.
# expect: ok

load("@blocks/shapes.star", "rectangle")

design("cushion with a tape")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.6 * mm)
sa = 1 * cm
front = piece("front", rectangle("front", canvas, 30 * cm, 30 * cm))
back = piece("back", rectangle("back", canvas, 30 * cm, 30 * cm))
seam("around", front, back, but = "top", allowance = sa)
hem(rim_of(front.top), depth = 3 * cm)
tape = closure("tape", "hook and loop tape", from_edge(front.top, 1.5 * cm), from_edge(back.top, 1.5 * cm), meet = (front.top, back.top), size = (26 * cm, 2 * cm))
steps([sew("around"), work(rim_of(front.top)), attach(tape), turn(through = rim_of(front.top)), stuff(rim_of(front.top), "beads")])
