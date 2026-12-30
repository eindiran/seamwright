# The buttonhole of a flap is worked before the flap has its second layer.
# expect: warning step-order "seam "cover_around" puts "cover_flap_under" behind it later, so it goes through one layer"

load("@blocks/shapes.star", "rectangle")
load("@blocks/pocket.star", "flap")

design("buttonhole too early")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.6 * mm)
front = piece("front", rectangle("front", canvas, 30 * cm, 30 * cm))
hem(edges(front), depth = 1 * cm)
cover = block("cover", flap, canvas, onto = front, at = (10 * cm, 15 * cm), width = 10 * cm, height = 8 * cm)
button = closure("button", "button", from_edge(cover.outer.bottom, 2 * cm), (front, (15 * cm, 17 * cm)))
steps([work(edges(front)), attach(button)] + cover.steps)
