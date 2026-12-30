# The batting is quilted between the two fabrics, and the seam around lists it below the backing.
# expect: warning stacking "seam "around" lists its layers in the order pad, backing, top, but they lie on each other as backing, pad, top since the stack"

load("@blocks/shapes.star", "rectangle")
load("parts/cloth.star", "batting", "cotton")

design("mat")
cloth = cotton()
shape = rectangle("shape", cloth, 40 * cm, 30 * cm)
backing, pad, top = piece("backing", shape), piece("pad", shape, batting()), piece("top", shape)
cover = piece("cover", shape)
seam("around", layer(pad, face = "up"), layer(backing, face = "up"), layer(top, face = "up"), cover, allowance = 1 * cm, opening = (top.bottom.middle, 12 * cm))
steps([stack([backing, pad, top]), stitch(top, parallel(5 * cm)), sew("around"), turn(through = "around"), close("around")])
