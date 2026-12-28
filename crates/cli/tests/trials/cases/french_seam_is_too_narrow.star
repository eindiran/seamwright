# An allowance of 3 mm for the two rows of a French seam.
# expect: warning no-allowance "too little for the two rows of stitches"

load("@blocks/shapes.star", "circle", "rectangle")
load("parts/cloth.star", "cotton")

design("round bag")
cloth = cotton()
radius = 12 * cm
wall = piece("wall", rectangle("wall", cloth, 2 * 3.14159265 * radius, 20 * cm))
base = piece("base", circle("base", cloth, radius))
seam("side", wall.right, wall.left, allowance = 10 * mm)
seam("round", wall.bottom, [base.se, base.sw, base.nw, base.ne], allowance = 3 * mm, kind = "french")
hem(wall.top, depth = 1 * cm, folds = 2)
steps([sew("side"), sew("round"), work(wall.top), turn(through = wall.top)])
