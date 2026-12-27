# The top of top.star from built-in blocks, in five sizes and with longer sleeves.

load("@blocks/top.star", "body", "sleeves")

design("shirt")

size = sizes(
    ["XS", "S", "M", "L", "XL"],
    base = "M",
    origin = given_by("user message"),
    chest = [80, 88, 96, 104, 112] * cm,
    bicep = grade(30 * cm, by = 1.5 * cm),
    shoulders = grade(40 * cm, by = 1.2 * cm),
)
chest_ease = assumed("ease around the chest", 14 * cm, reason = "a boxy fit in a fabric that does not stretch")
head = assumed("head opening", 60 * cm, reason = "most heads pass through 60 cm")

linen = material(
    "linen",
    construction = "woven",
    usable_width = 140 * cm,
    mass = 160 * gsm,
    origin = assumed_from("typical light linen"),
)

neck_depth = free("front neck depth", start = 10 * cm, between = (6 * cm, 20 * cm))
shirt = body(
    fabric = linen,
    chest = size.chest + chest_ease,
    shoulders = size.shoulders,
    length = assumed("length from the neck", 62 * cm, reason = "ends at the hip"),
    armhole = size.chest / 8 + 9 * cm,
    front_neck = neck_depth,
)
arms = sleeves(shirt, fabric = linen, bicep = size.bicep, under = 20 * cm)

require("the head fits through", total_length([shirt.front.neck, shirt.back.neck]), at_least = head)
prefer("a neckline that is not deep", neck_depth, equals = 10 * cm)

necks, hems, cuffs = [shirt.front.neck, shirt.back.neck], [shirt.front.hem, shirt.back.hem], [arms.right.cuff, arms.left.cuff]
finish(necks, "bound")
hem(hems, depth = 2 * cm)
hem(cuffs, depth = 1.5 * cm)
steps(shirt.steps + [work(necks)] + arms.steps + [turn(through = shirt.front.hem), work(cuffs[0]), work(cuffs[1]), work(hems)])
