# A wrap skirt with knife pleats all around the back, in three sizes.
# expect: ok
# expect: says "Trim the allowance of left.right to a little less than half"
# expect: says "Fold pleats B to I (left.fold_0 to left.fold_7), each along its fold line"
# expect: says "for the fold lines of B, C, D, E, F, G, H, and I, and 60 mm nearer to the left than each for its placement line"

design("pleated wrap skirt")

wool = material("wool twill", construction = "woven", usable_width = 148 * cm, thickness = 0.8 * mm, color = "#3b5b47", assumed = "13 oz kilt wool")
leather = material("strap leather", construction = "leather", usable_width = 60 * cm, thickness = 1.5 * mm, color = "#5a3a22", assumed = "belt leather, split thin")

size = sizes(["S", "M", "L"], base = "M", waist = [70, 78, 86] * cm, length = [48, 50, 52] * cm, assumed = "a common size chart")

pleats_n = 16
depth = 3 * cm          # from the visible fold to the hidden one
apron = size.waist / 2  # flat in front, and once more below
back = size.waist / 2
show = back / pleats_n
flat = 2 * apron + back + pleats_n * 2 * depth
hem_depth = 3 * cm
sa = 1 * cm

# Drawn with the length of the skirt along the grain. The cloth is 148 cm wide, so the back is two panels.
half = flat / 2
n = pleats_n // 2

def body(name, first):
    """Half of the skirt. `first` is where its pleats begin, from the left."""
    pleats = {}
    for i in range(n):
        middle = first + show + depth + i * (show + 2 * depth)
        pleats["fold_%d" % i] = pleat("waist", at = half - middle, depth = depth, toward = "left")
    return panel(
        name,
        fabric = wool,
        points = {"a": (0 * cm, 0 * cm), "b": (half, 0 * cm), "c": (half, size.length), "d": (0 * cm, size.length)},
        edges = {"hem": line("a", "b"), "right": line("b", "c"), "waist": line("c", "d"), "left": line("d", "a")},
        pleats = pleats,
    )

left = piece("left", body("left", apron))
right = piece("right", body("right", 0 * cm))

band_shape = panel(
    "band",
    fabric = wool,
    points = {"a": (0 * cm, 0 * cm), "b": (6 * cm, 0 * cm), "c": (6 * cm, 2 * apron + back), "d": (0 * cm, 2 * apron + back)},
    edges = {"end_a": line("a", "b"), "outer": line("b", "c"), "end_b": line("c", "d"), "inner": line("d", "a")},
    marks = {"fold": [(3 * cm, 0 * cm), (3 * cm, 2 * apron + back)], "buckle": (4.5 * cm, 6 * cm)},
)
band = piece("band", band_shape)

seam("back", left.right, right.left, allowance = 1.5 * cm, kind = "flat_felled")
seam("waist", [right.waist, left.waist], band.outer, allowance = sa)
hem([left.hem, right.hem], depth = hem_depth)
hem(left.left, depth = 1 * cm)
hem(right.right, depth = 1 * cm)
hem([band.end_a], depth = sa, folds = 1)
hem([band.end_b], depth = sa, folds = 1)
hem(band.inner, depth = sa, folds = 1)

belt = strap("belt", fabric = leather, width = 25 * mm, length = 18 * cm)

require("waist", left.waist.length + right.waist.length, equals = 2 * apron + back)
require("length", left.left.length, equals = size.length)

steps([
    sew("back"),
    work([left.hem, right.hem]),
    work(left.left),
    work(right.right),
] + [sew(p) for p in left.pleats + right.pleats] + [
    sew("waist"),
    work([band.end_a]), work([band.end_b]), work(band.inner),
    attach(belt.start, to = band, at = "buckle"),
])
