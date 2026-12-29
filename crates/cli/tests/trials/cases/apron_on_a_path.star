# A half apron drawn as a path, with round corners at the hem, a waistband, and a pocket below the waist.
# expect: ok
# expect: says "apron: 1 of canvas, 600 x 510 mm"

design("half apron")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.5 * mm)
waist, length = 60 * cm, 47 * cm

apron = piece("apron", outline(
    "apron",
    [
        go("hem", right = waist / 2, round = 9 * cm),
        go("side", up = length),
        go("waist", x = 0 * cm),
        go("center"),
    ],
    fabric = canvas,
    fold = "center",
))
pocket = piece("pocket", outline(
    "pocket",
    [go("base", right = 18 * cm, round = 3 * cm), go("right", up = 16 * cm), go("mouth", left = 18 * cm), go("left", round = 3 * cm)],
    fabric = canvas,
))
around = edges(apron, but = "waist")
finish(around, "bound")
finish(edges(pocket), "bound")
band = strap("band", bought = "cotton twill tape", width = 3 * cm, length = 160 * cm)
hem(apron.waist, depth = 4 * cm, folds = 1)

steps([
    work(edges(pocket)),
    sew_on(pocket, onto = apron, at = from_edge(apron.waist, 9 * cm), edges = edges(pocket, but = "mouth")),
    work(around),
    work(apron.waist),
    thread(band, through = apron.waist),
])
