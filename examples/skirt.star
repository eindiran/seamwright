# A fitted knee-length skirt with a waistband and a zip in the center back.
#
# The front is drawn as a half and cut on a fold. The side seams take up part of the difference
# between hip and waist, and the solver makes the darts as wide as the rest needs.

design("skirt")

waist = measured("waist", 72 * cm, source = "user message")
hip = measured("hip", 98 * cm, source = "user message")
hip_depth = assumed("waist to hip", 20 * cm, reason = "usual for an adult")
length = assumed("length from the waist", 58 * cm, reason = "ends at the knee")
waist_ease = assumed("ease at the waist", 1 * cm, reason = "room to breathe")
hip_ease = assumed("ease at the hip", 4 * cm, reason = "room to sit in a fabric that does not stretch")

twill = material(
    "twill",
    construction = "woven",
    usable_width = 145 * cm,
    mass = 240 * gsm,
    origin = assumed_from("typical cotton twill"),
)

waist_quarter = (waist + waist_ease) / 4
waist_shift = 1 * cm      # the front takes up more of the waist than the back
hip_quarter = (hip + hip_ease) / 4
rise = 1.2 * cm           # the waist is higher at the side than in the center
zip = 18 * cm
band_height = 3 * cm
overlap = 3 * cm          # for the button

# Half of the front or back, with the center at x = 0. The side seams of both are alike.
side_shaping = (hip_quarter - waist_quarter) / 2
def half(name, dip, darts, fold = None):
    side = hip_quarter - side_shaping
    top = length + rise
    hip_line = length - hip_depth
    # The side seam leans in at the waist. The waist starts square to it.
    lean = side_shaping / hip_depth
    reach = side / 3
    return panel(
        name,
        fabric = twill,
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

# The edge "waist" starts at the side seam, so places on it count from there.
front_shape = half("front", 0 * cm, {"dart": dart("waist", at = 45 * pct, width = front_width, depth = 9 * cm)}, fold = "center")
back_shape = half("back", 1 * cm, {
    "dart_side": dart("waist", at = 33 * pct, width = back_width, depth = 11 * cm),
    "dart_center": dart("waist", at = 67 * pct, width = back_width, depth = 13 * cm),
})
band_shape = panel(
    "waistband",
    fabric = twill,
    points = {
        "a": (0 * mm, 0 * mm),
        "b": (2 * band_height, 0 * mm),
        "c": (2 * band_height, waist + waist_ease + overlap),
        "d": (0 * mm, waist + waist_ease + overlap),
    },
    edges = {
        "start": line("a", "b"),
        "skirt": line("b", "c"),
        "finish": line("c", "d"),
        "inside": line("d", "a"),
    },
    marks = {"fold": [(band_height, 0 * mm), (band_height, waist + waist_ease + overlap)]},
)

front = piece("front", front_shape)
right = piece("back_right", back_shape)
left = piece("back_left", back_shape, mirrored = True)
band = piece("waistband", band_shape)

require("front waist", front.waist.length, equals = 2 * (waist_quarter + waist_shift))
require("back waist", right.waist.length, equals = waist_quarter - waist_shift)

zip_end = zip / right.center.length
sewn = (waist + waist_ease) / band.skirt.length
seam("center_back", right.center.part(zip_end, 1), left.center.part(zip_end, 1), allowance = 15 * mm)
seam("side_right", [front.side_upper_l, front.side_lower_l], [right.side_upper, right.side_lower], allowance = 15 * mm)
seam("side_left", [front.side_lower_r, front.side_upper_r], [left.side_lower, left.side_upper], allowance = 15 * mm)
seam("waist", band.skirt.part(0, sewn), [right.waist, front.waist, left.waist], allowance = 10 * mm)

hem([front.hem, right.hem, left.hem], depth = 2 * cm)
finish([right.center, left.center], "serged", allowance = 15 * mm)
finish([band.skirt, band.start, band.finish, band.inside], "raw", allowance = 10 * mm)

steps(
    [sew(dart) for dart in front.darts + right.darts + left.darts] +
    [
        work(right.center),
        work(left.center),
        sew("center_back"),
        manual("Sew an 18 cm zip into the open part of the center back"),
        sew("side_right"),
        sew("side_left"),
        sew("waist"),
        manual("Fold the waistband along its line with right sides together, sew both ends shut, and turn it"),
        manual("Fold the inner edge of the waistband under, and stitch it down along the waist"),
        manual("Sew a hook or a button and buttonhole to the 3 cm overlap"),
        work(front.hem),
        work(right.hem),
        work(left.hem),
    ],
)

require("hip", 4 * front_shape.distance("hem_center", "hem_side_r"), equals = hip + hip_ease)
require("smooth at the center front", front.corner("waist_center"), equals = 180 * deg)
require("smooth at the side seam", front.corner("waist_side_r") + right.corner("waist_side"), equals = 180 * deg, within = 3 * deg)
