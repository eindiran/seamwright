# An apron for an adult of about 170 cm: a neck strap, waist ties, and one wide
# patch pocket in front, divided in two. One layer of canvas, hemmed on every edge.
# expect: ok
# expect: says "2 of 2 requirements met"
# expect: says "tie_left + tie_right: 2 of canvas, 120 x 920 mm. Turn each closed end in"

design("apron")

load("@blocks/shapes.star", "rectangle")

wearer = 170 * cm
drop = assumed("neck to hem", 70 * cm, reason = "reaches about the knee of an adult of this height")
bib = assumed("neck to waist", 40 * cm, reason = "usual bib length for an adult")
top_w = assumed("width at the neck", 36 * cm, reason = "chest width with ease")
waist_w = assumed("width at the waist", 50 * cm, reason = "covers the front of the body with ease")
hem_w = assumed("width at the hem", 60 * cm, reason = "flares over the skirt")
neck_len = assumed("neck strap length", 75 * cm, reason = "goes round the neck and is tied behind")
tie_len = assumed("waist tie length", 90 * cm, reason = "wraps the waist and is tied in front")

canvas = material(
    "canvas",
    construction = "woven",
    thickness = 0.6 * mm,
    usable_width = 145 * cm,
    assumed = "typical 10 oz canvas",
)

cx = hem_w / 2
apron_shape = panel(
    "apron",
    fabric = canvas,
    points = {
        "hem_l": (0 * mm, 0 * mm),
        "hem_r": (hem_w, 0 * mm),
        "waist_r": (cx + waist_w / 2, drop - bib),
        "neck_r": (cx + top_w / 2, drop),
        "neck_l": (cx - top_w / 2, drop),
        "waist_l": (cx - waist_w / 2, drop - bib),
    },
    edges = {
        "hem": line("hem_l", "hem_r"),
        "right_hem": line("hem_r", "waist_r"),
        "right": line("waist_r", "neck_r"),
        "top": line("neck_r", "neck_l"),
        "left": line("neck_l", "waist_l"),
        "left_hem": line("waist_l", "hem_l"),
    },
    marks = {
        "strap_neck_l": (14 * cm, drop - 2 * cm),
        "strap_neck_r": (cx + top_w / 2 - 2 * cm, drop - 2 * cm),
        "tie_l": (cx - waist_w / 2 + 2 * cm, drop - bib),
        "tie_r": (cx + waist_w / 2 - 2 * cm, drop - bib),
    },
)
apron = piece("apron", apron_shape)

def pocket_at(name, at, width, height):
    pocket = piece(name, rectangle(name, canvas, width, height))
    sewn = [pocket.left, pocket.bottom, pocket.right]
    hem(pocket.top, depth = 2 * cm, folds = 2)
    hem(sewn, depth = 1 * cm, folds = 1)
    return struct(steps = [
        work(pocket.top),
        work(sewn, note = "press only, the stitches come later"),
        sew_on(pocket, onto = apron, at = at, edges = sewn, note = "sew a small triangle at both ends of the mouth"),
    ])

# Two pockets side by side make one pocket that is divided in two.
pocket_l = pocket_at("pocket_left", (10 * cm, 6 * cm), 20 * cm, 16 * cm)
pocket_r = pocket_at("pocket_right", (30 * cm, 6 * cm), 20 * cm, 16 * cm)

neck = strap("neck_strap", fabric = canvas, width = 3 * cm, length = neck_len, ends = "closed")
tie_l = strap("tie_left", fabric = canvas, width = 3 * cm, length = tie_len, ends = "closed")
tie_r = strap("tie_right", fabric = canvas, width = 3 * cm, length = tie_len, ends = "closed")

hem([apron.hem, apron.right_hem, apron.right, apron.top, apron.left, apron.left_hem], depth = 15 * mm, folds = 2)


steps(
    pocket_l.steps + pocket_r.steps + [
        work([apron.hem, apron.right_hem, apron.right, apron.top, apron.left, apron.left_hem]),
        attach(neck.start, to = apron, at = "strap_neck_l"),
        attach(neck.end, to = apron, at = "strap_neck_r"),
        attach(tie_l.start, to = apron, at = "tie_l"),
        attach(tie_r.start, to = apron, at = "tie_r"),
    ]
)

require("width at the waist", apron.distance("waist_l", "waist_r"), equals = waist_w)
require("neck to hem along the side", total_length([apron.left, apron.left_hem]), at_least = drop)
