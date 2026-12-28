# Lined canvas tote bag for a 36 x 25 cm laptop with an interior key pocket.
# expect: ok
# expect: says "12 of 12 requirements met"
# expect: says "shell_side: cut 2 from canvas (520 mm across the grain, 390 mm along it)"
# expect: says "Push lining_front + lining_back into shell_front + shell_back, wrong sides together"

load("@blocks/bag.star", "bag")
load("@blocks/pocket.star", "patch_pocket")

design("laptop tote")

# User-specified laptop dimensions.
laptop_width = given("laptop width", 36 * cm, source = "user message")
laptop_height = given("laptop height", 25 * cm, source = "user message")

# Assumed bag dimensions and clearances.
width_ease = assumed("horizontal laptop clearance", 4 * cm, reason = "gives 2 cm per side so a 36 cm laptop slides in cleanly")
height_ease = assumed("height above laptop", 7 * cm, reason = "keeps a 25 cm laptop below the rim and clear of the top seam")
bag_width = laptop_width + width_ease
bag_height = laptop_height + height_ease
bag_depth = assumed("base depth", 10 * cm, reason = "accommodates laptop thickness plus charger and notebook and lets the bag stand")
seam_allowance = assumed("seam allowance", 10 * mm, reason = "standard seam allowance for woven canvas bags")

# Assumed handle dimensions.
handle_length = assumed("handle length", 62 * cm, reason = "standard shoulder carry length, comfortable over a coat")
handle_width = assumed("handle width", 35 * mm, reason = "distributes laptop weight comfortably on the shoulder")
handle_spacing = assumed("handle center spacing", 18 * cm, reason = "balanced handle placement across a 40 cm bag face")

# Assumed interior key pocket dimensions.
pocket_width = assumed("key pocket width", 14 * cm, reason = "wide enough for a set of keys and comfortable hand access")
pocket_height = assumed("key pocket height", 12 * cm, reason = "deep enough to hold keys securely while easy to reach")
pocket_drop = assumed("key pocket drop from top edge", 5 * cm, reason = "keeps keys near the top opening and clear of the top seam and topstitching")

# Assumed fabric properties.
canvas = material(
    "canvas",
    construction = "woven",
    mass = 340 * gsm,
    thickness = 0.6 * mm,
    usable_width = 145 * cm,
    color = "#3b5978",
    shrinkage = (3 * pct, 2 * pct),
    origin = assumed_from("typical 10 oz cotton canvas; weight, thickness, and width were not specified"),
)
lining_fabric = material(
    "cotton lining",
    construction = "woven",
    mass = 135 * gsm,
    thickness = 0.25 * mm,
    usable_width = 110 * cm,
    color = "#e6dcc8",
    shrinkage = (4 * pct, 3 * pct),
    origin = assumed_from("typical midweight cotton lining; lining fabric was not specified"),
)

# Outer shell and inner lining with boxed base corners.
shell = block("shell", bag, fabric = canvas, width = bag_width, height = bag_height, depth = bag_depth, allowance = seam_allowance)
lining = block(
    "lining",
    bag,
    fabric = lining_fabric,
    width = bag_width,
    height = bag_height,
    depth = bag_depth,
    opening = (25 * pct, 75 * pct),
    allowance = seam_allowance,
)

# Interior patch pocket for keys, sewn onto the flat lining back before the lining is assembled.
# Panel width is bag_width + bag_depth; panel height is bag_height + bag_depth / 2.
flat_width = bag_width + bag_depth
flat_height = bag_height + bag_depth / 2
pocket_at = ((flat_width - pocket_width) / 2, flat_height - pocket_drop - pocket_height)
key_pocket = block(
    "key",
    patch_pocket,
    fabric = canvas,
    onto = lining.back,
    at = pocket_at,
    width = pocket_width,
    height = pocket_height,
)

# Two canvas shoulder handles caught in the top rim seam.
handle_front = strap("handle_front", fabric = canvas, width = handle_width, length = handle_length)
handle_back = strap("handle_back", fabric = canvas, width = handle_width, length = handle_length)

handle_inset = (flat_width - handle_spacing) / 2
seam(
    "rim",
    [shell.front.top, shell.back.top],
    [lining.front.top, lining.back.top],
    allowance = seam_allowance,
    title = "the top rim",
    caught = [
        (handle_front.start, handle_inset),
        (handle_front.end, flat_width - handle_inset),
        (handle_back.start, flat_width + handle_inset),
        (handle_back.end, 2 * flat_width - handle_inset),
    ],
)

buy("all-purpose polyester thread", count = 1)

steps(
    handle_front.steps
    + handle_back.steps
    + key_pocket.steps
    + shell.steps
    + lining.steps
    + [
        manual("Turn the shell right side out and slip it inside the lining, right sides together, matching the side seams with the handles tucked down between the layers"),
        sew("rim"),
        turn(through = lining.base),
        close(lining.base),
        insert(lining.front, into = shell.front),
        press("rim"),
        topstitch("rim", note = "3 mm from the top edge, securing the lining and handles"),
    ]
)

# Requirements verified against the drafted pieces.
require("bag width fits laptop with clearance", shell.front.base.length, at_least = laptop_width + 3 * cm)
require("bag height covers laptop", shell.front.right.length, at_least = laptop_height + 5 * cm)
require("bag depth holds laptop and items", total_length([shell.front.box_r_base, shell.front.box_r_side]), at_least = 8 * cm)
require("lining matches shell height", lining.front.right.length, equals = shell.front.right.length)
require("key pocket mouth fits keys and hand", key_pocket.pocket.top.length, at_least = 12 * cm)
require("key pocket depth holds keys", key_pocket.pocket.left.length, at_least = 10 * cm)
