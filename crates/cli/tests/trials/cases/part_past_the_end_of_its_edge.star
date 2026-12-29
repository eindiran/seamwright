# A part of an edge that ends past the edge, in a design with an unknown. Its length would meet the requirement.
# expect: error bad-edge-run "but this one goes from 0.5 to 1.4"

load("@blocks/shapes.star", "rectangle")

design("cloth")
canvas = material("canvas", construction = "woven", usable_width = 150 * cm, thickness = 0.5 * mm)
wide = free("wide", start = 20 * cm)
cloth = piece("cloth", rectangle("cloth", canvas, wide, 20 * cm))
hem(edges(cloth), depth = 1 * cm)
require("width", cloth.top.length, equals = 25 * cm)
require("room for the label", cloth.top.part(0.5, 1.4).length, at_least = 20 * cm)
steps([work(edges(cloth))])
