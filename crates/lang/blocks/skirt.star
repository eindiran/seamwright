"""A fitted woven skirt with darts, a zip in the center back, and a waistband."""

def skirt(fabric, waist, hip, length, hip_depth = 20 * cm, zip = 18 * cm, front_shift = 1 * cm, allowance = 15 * mm):
    """A front on a fold and two backs. `waist` and `hip` are finished widths all around, with ease.

    `length` is from the waist to the hem in the center, `hip_depth` from the waist to the hip, and
    `front_shift` how much more of the waist each half of the front takes than of the back. The
    side seams take up half of the difference between hip and waist, and the solver makes the darts
    as wide as the rest needs: one in each half of the front, and two in each back.

    Returns `front`, `right`, `left`, `waist` (the upper edges, from the right back to the left),
    `hems`, and `steps`, up to the side seams. The waist is left to the design, or to `waistband()`.
    """
    waist_quarter, hip_quarter = waist / 4, hip / 4
    side_shaping = (hip_quarter - waist_quarter) / 2
    side = hip_quarter - side_shaping
    top = length + 1.2 * cm  # the waist is higher at the side than in the center
    hip_line = length - hip_depth

    # The side seam leans in at the waist. The waist starts square to it.
    lean, reach = side_shaping / hip_depth, side / 3

    # Half of the front or back, with the center at x = 0.
    def half(name, dip, darts, fold = None):
        return panel(
            name,
            fabric = fabric,
            points = {
                "hem_center": (0 * mm, 0 * mm),
                "hem_side": (hip_quarter, 0 * mm),
                "hip_side": (hip_quarter, hip_line),
                "waist_side": (side, top),
                "waist_center": (0 * mm, length - dip),
            },
            edges = {
                "hem": line("hem_center", "hem_side"),
                "side_lower": line("hem_side", "hip_side"),
                "side_upper": curve(
                    "hip_side",
                    (hip_quarter, hip_line + hip_depth / 3),
                    (side + lean * hip_depth / 3, top - hip_depth / 3),
                    "waist_side",
                ),
                "waist": curve("waist_side", (side - reach, top - reach * lean), (reach, length - dip), "waist_center"),
                "center": line("waist_center", "hem_center"),
            },
            darts = darts,
            fold = fold,
        )

    front_width = free("front dart width", start = 2 * cm, between = (0.5 * cm, 4 * cm))
    back_width = free("back dart width", start = 2 * cm, between = (0.5 * cm, 4 * cm))
    front = piece("front", half("front", 0 * cm, {
        "dart": dart("waist", at = 45 * pct, width = front_width, depth = 9 * cm),
    }, fold = "center"))
    back = half("back", 1 * cm, {
        "dart_side": dart("waist", at = 33 * pct, width = back_width, depth = 11 * cm),
        "dart_center": dart("waist", at = 67 * pct, width = back_width, depth = 13 * cm),
    })
    right, left = piece("back_right", back), piece("back_left", back, mirrored = True)
    require("front waist", front.waist.length, equals = 2 * (waist_quarter + front_shift))
    require("back waist", right.waist.length, equals = waist_quarter - front_shift)
    require("smooth at the center front", front.corner("waist_center"), equals = 180 * deg)
    require("smooth at the side seam", front.corner("waist_side_r") + right.corner("waist_side"), equals = 180 * deg, within = 3 * deg)

    center = seam("center_back", right.center, left.center, allowance = allowance, opening = (0, zip / right.center.length))
    sides = [
        seam("side_right", [front.side_upper_l, front.side_lower_l], [right.side_upper, right.side_lower], allowance = allowance),
        seam("side_left", [front.side_lower_r, front.side_upper_r], [left.side_lower, left.side_upper], allowance = allowance),
    ]
    return struct(
        front = front,
        right = right,
        left = left,
        waist = [right.waist, front.waist, left.waist],
        hems = [front.hem, right.hem, left.hem],
        steps = [sew(d) for d in front.darts + right.darts + left.darts] +
                [sew(center), insert_zip(center, what = "invisible zip")] + [sew(s) for s in sides],
    )

def waistband(fabric, waist, height = 3 * cm, overlap = 3 * cm, allowance = 10 * mm):
    """A straight band that is folded along its middle, for the upper edges of a `skirt()`.

    `waist` lists those edges from the right back to the left one, as `skirt().waist` does.
    `overlap` is the end that takes a button. Returns `band` and `steps`.
    """
    around = total_length(waist)
    long = around + overlap
    band = piece("waistband", panel(
        "waistband",
        fabric = fabric,
        points = {"a": (0 * mm, 0 * mm), "b": (2 * height, 0 * mm), "c": (2 * height, long), "d": (0 * mm, long)},
        edges = {"start": line("a", "b"), "skirt": line("b", "c"), "finish": line("c", "d"), "inside": line("d", "a")},
        marks = {"fold": [(height, 0 * mm), (height, long)]},
    ))
    finish([band.skirt, band.start, band.finish, band.inside], "raw", allowance = allowance)
    joined = seam("waist", band.skirt.part(0, around / band.skirt.length), waist, allowance = allowance)
    return struct(band = band, steps = [
        sew(joined),
        manual("Fold the waistband along its line with right sides together, sew both ends shut, and turn it"),
        manual("Fold the inner edge of the waistband under, and stitch it down along the waist"),
        manual("Sew a hook or a button and buttonhole to the overlap"),
    ])
