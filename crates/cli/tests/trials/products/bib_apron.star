# A bib apron with a neck strap, waist ties, and a wide pocket divided in two.
# expect: ok
# expect: says "6 of 6 requirements met"
# expect: says "front: cut 1 on the fold from canvas (760 mm across the grain when unfolded"
# expect: says "a square of stitches through all layers, with a cross in it"

design("apron")

hem_width = assumed("width at the hem and at the waist", 72 * cm, reason = "covers the front and sides of an adult")
length = assumed("length from the bib top to the hem", 86 * cm, reason = "adult of about 170 cm, ends at the knee")
waist = assumed("height of the waist above the hem", 58 * cm, reason = "waist ties sit at the natural waist")
bib = assumed("width of the bib at the top", 28 * cm, reason = "covers the chest")
neck_length = assumed("length of the neck strap", 56 * cm, reason = "goes over the head of an adult")
tie_length = assumed("length of each waist tie", 100 * cm, reason = "wraps around the back and ties in front")
strap_width = assumed("width of the straps", 3 * cm, reason = "usual apron strap")
pocket_width = assumed("width of the pocket", 50 * cm, reason = "one wide pocket across the front")
pocket_height = assumed("height of the pocket", 20 * cm, reason = "holds a phone and a spoon")
pocket_bottom = assumed("height of the pocket's bottom above the hem", 28 * cm, reason = "mouth sits a little below the waist, within reach")

canvas = material(
    "canvas",
    construction = "woven",
    mass = 340 * gsm,
    thickness = 0.6 * mm,
    usable_width = 145 * cm,
    shrinkage = (3 * pct, 2 * pct),
    color = "#2f5d50",
    origin = assumed_from("typical 10 oz cotton canvas"),
)

require("width at the hem", 72 * cm, equals = hem_width)

shape = panel(
    "front",
    fabric = canvas,
    fold = "center",
    points = {
        "hem_c": (0 * mm, 0 * mm),
        "hem_s": (hem_width / 2, 0 * mm),
        "waist": (hem_width / 2, waist),
        "bib_corner": (bib / 2, length),
        "top_c": (0 * mm, length),
    },
    edges = {
        "hem": line("hem_c", "hem_s"),
        "side": line("hem_s", "waist"),
        "armhole": curve("waist", (22 * cm, waist), (bib / 2, 66 * cm), "bib_corner"),
        "top": line("bib_corner", "top_c"),
        "center": line("top_c", "hem_c"),
    },
    marks = {
        "neck": (bib / 2 - 2 * cm, length - 2 * cm),
        "tie": (hem_width / 2 - 2 * cm, waist - 1.5 * cm),
    },
)
front = piece("front", shape)

pocket_shape = panel(
    "pocket",
    fabric = canvas,
    points = {
        "a": (0 * mm, 0 * mm),
        "b": (pocket_width, 0 * mm),
        "c": (pocket_width, pocket_height),
        "d": (0 * mm, pocket_height),
    },
    edges = {
        "bottom": line("a", "b"),
        "right": line("b", "c"),
        "top": line("c", "d"),
        "left": line("d", "a"),
    },
    marks = {"divider": [(pocket_width / 2, 0 * mm), (pocket_width / 2, pocket_height)]},
)
pocket = piece("pocket", pocket_shape)

neck = strap("neck", fabric = canvas, width = strap_width, length = neck_length, ends = ("square", "square"))
tie_l = strap("tie_left", fabric = canvas, width = strap_width, length = tie_length, ends = ("square", "square"))
tie_r = strap("tie_right", fabric = canvas, width = strap_width, length = tie_length, ends = ("square", "square"))

# Armholes first, bound with tape: the hems at the top, sides, and bottom then cover their ends.
finish([front.armhole_r, front.armhole_l], "bound", allowance = 0 * mm)
hem(front.top, depth = 25 * mm, folds = 2)
hem([front.side_r, front.side_l], depth = 1 * cm, folds = 2)
hem(front.hem, depth = 2 * cm, folds = 2)
hem(pocket.top, depth = 2 * cm, folds = 2)
pocket_edges = [pocket.left, pocket.bottom, pocket.right]
hem(pocket_edges, depth = 1 * cm, folds = 1)

steps([
    work([front.armhole_r]),
    work([front.armhole_l]),
    work(front.top),
    work([front.side_r]),
    work([front.side_l]),
    work(front.hem),
    work(pocket.top),
    work(pocket_edges, note = "press only, the stitches come later"),
    sew_on(pocket, onto = front, at = (-pocket_width / 2, pocket_bottom), edges = pocket_edges,
           note = "sew a small triangle at both ends of the mouth"),
    manual("Stitch down the marked line in the middle of the pocket, through pocket and apron, to make two pockets. Stitch back and forth at the mouth"),
])
steps(neck.steps + tie_l.steps + tie_r.steps + [
    attach(neck.start, to = front, at = "neck_l"),
    attach(neck.end, to = front, at = "neck_r"),
    attach(tie_l.start, to = front, at = "tie_l"),
    attach(tie_r.start, to = front, at = "tie_r"),
])

require("length from bib to hem", front.distance("top_c", "hem_c"), equals = length)
require("width of the bib", front.top.length, equals = bib)
require("width at the hem, as drawn", front.hem.length, equals = hem_width)
require("pocket fits on the apron", pocket.bottom.length, at_most = front.hem.length - 6 * cm)
require("pocket divided in halves", pocket.distance("a", "b") / 2, equals = pocket_width / 2)
