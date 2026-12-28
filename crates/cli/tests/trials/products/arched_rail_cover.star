# A padded cover for an arched rail at an end of the bed. It is pulled over the arch from above and
# closes below the rail with hook and loop on the outside of the bed. Both ends take the same cover.
# expect: ok
# expect: says "4 of 4 requirements met"
# expect: says "padding_inside: cut 4 from cotton batting, 2 for each"
# expect: says "Sew both, each like this"

load("parts/rail.star", "corner", "fabrics", "padding")

design("arched rail cover", make = 2, for_age = 2, in_bed = True)

clear = given("arched rail between the posts", 977.9 * mm, source = "label on a drawing, 38.5 in")
at_posts = measured("arched rail, height at the posts", 61 * mm, source = "photo, good to 5 mm")
in_middle = measured("arched rail, height in the middle", 107.9 * mm, source = "photo, good to 5 mm")
deep = measured("arched rail, thickness", 15.2 * mm, source = "photo, 0.5 to 0.6 in")
play = assumed("play between the posts", 12 * mm, reason = "6 mm at each end, to get the cover on")
thick = padding()

cotton, batting = fabrics()
sa = 10 * mm
hook_wide, loop_wide = 19 * mm, 51 * mm
c = corner(thick)
flap = 52 * mm
under = 4 * mm
long = clear - play

# How high the rail is at a distance from its middle: a flat curve from post to post.
def rail_height(off):
    u = off / (clear / 2)
    return at_posts + (in_middle - at_posts) * (1 - u * u)

# A side of the cover, whose top edge has the curve of the arch. `extra` is what it is higher than the rail.
def side(name, fabric, extra, marks = {}):
    end = rail_height(long / 2) + extra
    rise = rail_height(0 * mm) - rail_height(long / 2)
    return panel(
        name,
        fabric = fabric,
        points = {
            "bottom_l": (0 * mm, 0 * mm),
            "bottom_r": (long, 0 * mm),
            "top_r": (long, end),
            "top_l": (0 * mm, end),
        },
        edges = {
            "bottom": line("bottom_l", "bottom_r"),
            "right": line("bottom_r", "top_r"),
            "top": curve("top_r", (long * 2 / 3, end + rise * 4 / 3), (long / 3, end + rise * 4 / 3), "top_l"),
            "left": line("top_l", "bottom_l"),
        },
        marks = marks,
    )

# The outside ends just above the lower edge of the rail. The child's side goes on below the rail,
# and up the outside as a flap. Both end in the middle of the rail's upper edge.
out_extra = c + deep / 2 - under
in_extra = flap + c + thick + deep + c + c + deep / 2
hook_mark = {"hook": [(10 * mm, 18 * mm), (long - 10 * mm, 18 * mm)]}
loop_mark = {"loop": [(10 * mm, 5 * mm + loop_wide / 2), (long - 10 * mm, 5 * mm + loop_wide / 2)]}

outside = piece("outside", side("outside", cotton, out_extra, hook_mark))
inside = piece("inside", side("inside", cotton, in_extra))
lining_out = piece("lining_outside", side("lining_outside", cotton, out_extra))
lining_in = piece("lining_inside", side("lining_inside", cotton, in_extra, loop_mark))
pad_out = side("padding_outside", batting, out_extra)
pad_in = side("padding_inside", batting, in_extra)
pads_out = [piece("padding_outside_1", pad_out), piece("padding_outside_2", pad_out)]
pads_in = [piece("padding_inside_1", pad_in), piece("padding_inside_2", pad_in)]
for p in pads_out + pads_in:
    finish([p.bottom, p.right, p.top, p.left], "raw", allowance = 0 * mm)

seam("arch", inside.top, outside.top, allowance = sa, title = "the arch of the cover")
seam("lining_arch", lining_in.top, lining_out.top, allowance = sa, title = "the arch of the lining")

# Around the open work: the flap, one end, the outside's lower edge, the other end.
total = total_length([inside.bottom, inside.right, outside.left, outside.bottom, outside.right, inside.left])
start = inside.bottom.length + inside.right.length + outside.left.length + 40 * cm
seam(
    "around",
    [inside.bottom, inside.right, outside.left, outside.bottom, outside.right, inside.left],
    [lining_in.bottom, lining_in.left, lining_out.right, lining_out.bottom, lining_out.left, lining_in.right],
    allowance = sa,
    opening = (start / total, (start + 20 * cm) / total),
    title = "all around the cover",
)

hook = strap("hook tape", bought = "hook tape, sew-on, 19 mm (3/4 in)", width = hook_wide, length = long - 20 * mm)
loop = strap("loop tape", bought = "loop tape, sew-on, 51 mm (2 in)", width = loop_wide, length = long - 20 * mm)

steps([
    stack(pads_out + [outside], note = "Cut the three 2 cm larger all around, quilt up and down in lines 10 cm apart, and then cut them to the pattern, the padding without the seam allowance"),
    stack(pads_in + [inside], note = "Cut the three 2 cm larger all around, quilt up and down in lines 10 cm apart, and then cut them to the pattern, the padding without the seam allowance"),
    attach(hook, to = outside, at = "hook"),
    attach(loop, to = lining_in, at = "loop"),
    sew("arch"),
    sew("lining_arch"),
    press("arch", note = "open"),
    press("lining_arch", note = "open"),
    sew("around"),
    manual("Cut the corners off to 3 mm from the stitching"),
    turn(through = "around"),
    close("around"),
    press("around"),
    topstitch("around", note = "3 mm from the edge"),
    manual("On the bed: pull the cover over the arch from above, with the hook tape on the outside of the bed. Bring the flap below the rail to the outside, and press it onto the hook tape"),
])

middle_way = inside.distance("bottom_l", "top_l") + outside.distance("bottom_l", "top_l")
require("goes around the rail at the posts with an overlap for the tape", middle_way, at_least = 2 * (rail_height(long / 2) + deep) + 3.1416 * thick + 45 * mm)
require("fits between the posts", outside.bottom.length, at_most = clear - 8 * mm)
require("leaves no bare wood at the ends", outside.bottom.length, at_least = clear - 20 * mm)
require("both sides have the same arch", inside.top.length - outside.top.length, equals = 0 * mm)
