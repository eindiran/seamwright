# A lined skirt with a zip in its back. Its band ends at both sides of the zip, so it is as long as the waist without it.
# expect: ok
# expect: says "band.bottom (right side down), 10 mm allowance."

load("@blocks/shapes.star", "rectangle")

design("lined skirt")
cotton = material("cotton", construction = "woven", usable_width = 150 * cm, thickness = 0.3 * mm)
quarter, half = rectangle("quarter", cotton, 20 * cm, 50 * cm), rectangle("half", cotton, 40 * cm, 50 * cm)
back_r, front, back_l = piece("back_r", quarter), piece("front", half), piece("back_l", quarter)
inner_r, inner_front, inner_l = piece("inner_r", quarter), piece("inner_front", half), piece("inner_l", quarter)
band = piece("band", rectangle("band", cotton, 80 * cm, 4 * cm))
closure = zipper("closure")

seam("side_r", back_r.right, front.left, allowance = 1 * cm)
seam("side_l", front.right, back_l.left, allowance = 1 * cm)
seam("inner_side_r", inner_r.left, inner_front.right, allowance = 1 * cm)
seam("inner_side_l", inner_front.left, inner_l.right, allowance = 1 * cm)
seam("zip_r", back_r.left, closure.right, inner_r.right)
seam("zip_l", back_l.right, closure.left, inner_l.left)
seam("waist", layer([inner_l.top, inner_front.top, inner_r.top], face = "down"), layer([back_l.top, front.top, back_r.top], face = "up"), layer(band.bottom, face = "down"), allowance = 1 * cm)
low = [p.bottom for p in [back_r, front, back_l, inner_r, inner_front, inner_l]]
hem(low, depth = 1 * cm)
hem([band.left, band.top, band.right], depth = 1 * cm)
steps([sew(s) for s in ["side_r", "side_l", "inner_side_r", "inner_side_l", "zip_r", "zip_l", "waist"]] + [work(low), work([band.left, band.top, band.right])])
