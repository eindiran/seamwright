# A place mat whose top is quilted before the batting lies under it, and the same in the right order with diamonds.
# expect: warning step-order ""top" is stitched before step 2 lays it on other layers, so the stitching goes through "top" alone"
# expect: says "Quilt through all layers at second_top in rows 50 mm apart, rising to the right at 60 degrees, and in rows 50 mm apart, rising to the left at 60 degrees, from the middle outward."

design("place mats")
cotton = material("cotton", construction = "woven", usable_width = 110 * cm, thickness = 0.25 * mm)
wadding = material("batting", construction = "nonwoven", usable_width = 150 * cm, thickness = 3 * mm)
mat = outline("mat", [go("low", right = 40 * cm, round = 5 * cm), go("right", up = 30 * cm, round = 5 * cm), go("high", left = 40 * cm, round = 5 * cm), go("left", round = 5 * cm)], fabric = cotton)

def layers():
    back, pad, top = piece("back", mat), piece("pad", mat, wadding), piece("top", mat)
    return struct(top = top, laid = stack([back, pad, top]), edge = seam("edge", back, pad, top, kind = "bound", allowance = 0 * mm))

first, second = layers(), block("second", layers)
steps([stitch(first.top, parallel(5 * cm)), first.laid, sew(first.edge)])
steps([second.laid, stitch(second.top, [parallel(5 * cm, 60 * deg), parallel(5 * cm, -60 * deg)]), sew(second.edge)])
