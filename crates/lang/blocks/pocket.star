"""Patch pockets and flaps that are sewn onto a panel. Use each in a block of its own."""

load("@blocks/shapes.star", "rectangle")

def patch_pocket(fabric, onto, at, width, height, mouth = 2 * cm, turn_in = 1 * cm, marks = {}):
    """A pocket that is stitched onto a piece along its sides and its bottom.

    The sizes are finished ones. `onto` is the piece, and `at` the place of the pocket's lower left
    corner on it. `mouth` is the depth of the hem at the opening, which is folded twice, and
    `turn_in` what is folded in once on the other sides. `marks` are those of the panel, such as a divider to
    `stitch()` along. For a second pocket, make each in a block of its
    own: `block("left", patch_pocket, ...)`.

    Returns `pocket` and `steps`. The steps come before the piece is lined, or sewn to a tube.
    """
    pocket = piece("pocket", rectangle("pocket", fabric, width, height, marks = marks))
    sewn = [pocket.left, pocket.bottom, pocket.right]
    hem(pocket.top, depth = mouth, folds = 2)
    hem(sewn, depth = turn_in, folds = 1)
    return struct(pocket = pocket, steps = [
        work(pocket.top),
        work(sewn),
        sew_on(pocket, onto = onto, at = at, edges = sewn, note = "sew a small triangle at both ends of the mouth"),
    ])

def flap(fabric, onto, at, width, height, allowance = 1 * cm):
    """A flap of two layers that is stitched onto a piece along its upper edge.

    `at` is the place of the flap's lower left corner when it hangs down closed. For a
    `patch_pocket()`, make it a few millimeters wider than the pocket, and let it start 1 cm above it.

    Returns `outer`, `under`, and `steps`.
    """
    shape = rectangle("flap", fabric, width, height)
    outer, under = piece("flap", shape), piece("flap_under", shape)
    around = seam("around", [outer.left, outer.bottom, outer.right], [under.right, under.bottom, under.left], allowance = allowance)
    finish([outer.top, under.top], "raw", allowance = allowance)
    return struct(outer = outer, under = under, steps = [
        sew(around),
        turn(through = outer.top),
        press(around),
        manual("Turn the allowances of both layers in at the upper edge, against each other, and press"),
        sew_on(outer, onto = onto, at = at, edges = outer.top, note = "through both layers of the flap"),
    ])
