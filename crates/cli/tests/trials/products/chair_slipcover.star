# A slipcover for an upholstered dining chair. It goes on from above and hangs to the floor, with an inverted pleat at each
# front corner of the skirt. Left and right are as seen from the front.
# expect: ok
# expect: says "chair slipcover: 0 errors, 0 warnings, 3 of 3 requirements met"
# expect: says "Fold pleat C (skirt_front.left) along its fold line, lay the fold 5 in to the left, seen from the right side"
# expect: says "the top edge at 5 1/2 in from the left for the fold line of C, and at 1/2 in for its placement line"
# expect: says "to skirt_left.top (0 to 84 percent) + skirt_front.top + skirt_right.top (0 to 84 percent), right sides together"

load("@blocks/shapes.star", "rectangle")

design("chair slipcover")

ease = assumed("ease in each direction", 0.5 * inch, reason = "snug, and still slips on")
width = assumed("width of the chair", 18 * inch, reason = "a common dining chair") + ease
seat_depth = assumed("seat, from the front to the backrest", 17 * inch, reason = "a common dining chair") + ease / 2
back_depth = assumed("thickness of the backrest", 3 * inch, reason = "a common dining chair") + ease / 2
back_height = assumed("backrest above the seat", 20 * inch, reason = "a common dining chair")
floor = assumed("hem above the floor", 0.5 * inch, reason = "so that nobody steps on it")
skirt_height = assumed("height of the seat", 19 * inch, reason = "a common dining chair") - floor
pleat_depth = assumed("depth of the pleats", 2.5 * inch, reason = "opens wide enough for a leg")
sa = assumed("seam allowance", 0.5 * inch, reason = "usual for home furnishing")
hem_depth = assumed("depth of the hem", 1 * inch, reason = "gives the skirt some weight")

velvet = material("cotton velvet", construction = "woven", usable_width = 54 * inch, thickness = 1 * mm, one_way = True, color = "#5a6f5c", assumed = "typical cotton upholstery velvet, whose pile runs down")

inside_back = piece("inside_back", rectangle("inside back", velvet, width, back_height))
seat = piece("seat", rectangle("seat", velvet, width, seat_depth))
top = piece("top", rectangle("top", velvet, width, back_depth))
side = rectangle("side", velvet, back_depth, back_height)
side_left, side_right = piece("side_left", side), piece("side_right", side, mirrored = True)
outside_back = piece("outside_back", rectangle("outside back", velvet, width, back_height + skirt_height))

def skirt(name, visible, pleats_at):
    """A part of the skirt, with a pleat at its right end, and at its left end too for the front."""
    take = 2 * pleat_depth
    wide = visible + take * len(pleats_at)
    folds = {
        "right": pleat("top", at = pleat_depth, depth = pleat_depth, toward = "right"),
        "left": pleat("top", at = wide - pleat_depth, depth = pleat_depth, toward = "left"),
    }
    return panel(
        name,
        fabric = velvet,
        points = {"a": (0 * mm, 0 * mm), "b": (wide, 0 * mm), "c": (wide, skirt_height), "d": (0 * mm, skirt_height)},
        edges = {"bottom": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")},
        pleats = {p: folds[p] for p in pleats_at},
    )

skirt_front = piece("skirt_front", skirt("skirt front", width, ["right", "left"]))
skirt_side = skirt("skirt side", seat_depth + back_depth, ["right"])
skirt_left, skirt_right = piece("skirt_left", skirt_side), piece("skirt_right", skirt_side, mirrored = True)

# The seams of the skirt lie behind the pleats.
corner_left = seam("corner_left", skirt_front.left, skirt_left.right, allowance = sa)
corner_right = seam("corner_right", skirt_front.right, skirt_right.right, allowance = sa)

# The strip around the backrest.
strip_left = seam("strip_left", side_left.top, top.left, allowance = sa)
strip_right = seam("strip_right", top.right, side_right.top, allowance = sa)
back_front = seam("back_front", [inside_back.right, inside_back.top, inside_back.left], [side_right.right, top.bottom, side_left.right], allowance = sa)
crease = seam("crease", inside_back.bottom, seat.top, allowance = sa)

# The skirt goes around the seat, and on along the sides of the backrest.
share = seat_depth / (seat_depth + back_depth)
seat_edge = seam("seat_edge", [seat.left, seat.bottom, seat.right], [skirt_left.top.part(0, share), skirt_front.top, skirt_right.top.part(0, share)], allowance = sa)
under_left = seam("under_left", side_left.bottom, skirt_left.top.part(share, 1), allowance = sa)
under_right = seam("under_right", side_right.bottom, skirt_right.top.part(share, 1), allowance = sa)
back_seam = seam(
    "back_seam",
    [outside_back.right, outside_back.top, outside_back.left],
    [skirt_left.left, side_left.left, top.top, side_right.left, skirt_right.left],
    allowance = sa,
)
hem_edges = [skirt_front.bottom, skirt_right.bottom, outside_back.bottom, skirt_left.bottom]
hem(hem_edges, depth = hem_depth)

steps([sew(corner_left), sew(corner_right)] + [sew(p) for piece in [skirt_front, skirt_left, skirt_right] for p in piece.pleats] + [
    sew(strip_left),
    sew(strip_right),
    sew(back_front),
    sew(crease),
    sew(seat_edge),
    sew(under_left),
    sew(under_right),
    sew(back_seam),
    turn(through = hem_edges),
    work(hem_edges),
])

require("the skirt goes around the seat", total_length([skirt_left.top, skirt_front.top, skirt_right.top]), equals = width + 2 * (seat_depth + back_depth))
require("width over the backrest", inside_back.top.length, at_least = 18 * inch)
require("height of the back", outside_back.right.length, equals = 38.5 * inch)
