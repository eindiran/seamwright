# The waist seam catches the lower end of a facing, before the facing is sewn on along the opening and turned.
# expect: error step-order "seam "waist_edge" holds "back" and "facing" already, and not with their right sides together, as seam "opening" needs them"

load("@blocks/shapes.star", "rectangle")
design("facing after the waist")
cotton = material("cotton", construction = "woven", usable_width = 140 * cm, thickness = 0.2 * mm)
back = piece("back", rectangle("back", cotton, 20 * cm, 26 * cm))
facing = piece("facing", rectangle("facing", cotton, 3 * cm, 26 * cm), mirrored = True)
skirt = piece("skirt", rectangle("skirt", cotton, 20 * cm, 40 * cm))
seam("opening", back.right, facing.right, allowance = 1 * cm)
seam("waist_edge", layer(facing.bottom, face = "down"), layer(back.bottom.part(17 / 20, 1), face = "up"), layer(skirt.top.part(0, 3 / 20), face = "down"), allowance = 1 * cm)
seam("waist", back.bottom.part(0, 17 / 20), skirt.top.part(3 / 20, 1), allowance = 1 * cm)
finish([back.left, back.top, facing.top, facing.left, skirt.left, skirt.right, skirt.bottom], "raw")
steps([sew("waist_edge"), sew("waist"), sew("opening"), turn(through = facing.left)])
