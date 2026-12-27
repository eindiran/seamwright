# A lined bag with a round base and two handles, for the test of its film.

load("@blocks/shapes.star", "circle", "rectangle")

design("round bag")

canvas, cotton = [material(name, construction = "woven", usable_width = 140 * cm, origin = assumed_from("a test")) for name in ["canvas", "cotton"]]
radius = 8 * cm
around = 2 * 3.14159265 * radius
sa = 1 * cm

def layer_of(name, fabric, opening = None):
    wall = piece(name + "_wall", rectangle(name + "_wall", fabric, around, 18 * cm))
    base = piece(name + "_base", circle(name + "_base", fabric, radius))
    seam(name + "_side", wall.right, wall.left, allowance = sa, opening = opening)
    seam(name + "_round", wall.bottom, [base.se, base.sw, base.nw, base.ne], allowance = sa)
    return wall

shell, lining = layer_of("shell", canvas), layer_of("lining", cotton, opening = (25 * pct, 75 * pct))
handles = [strap("handle_%d" % i, fabric = canvas, width = 2 * cm, length = 25 * cm) for i in range(2)]
ends = [(handles[i].start, 0.15 + i * 0.5) for i in range(2)] + [(handles[i].end, 0.35 + i * 0.5) for i in range(2)]
seam("rim", shell.top, lining.top, allowance = sa, caught = ends)
steps([make(handle) for handle in handles] + [
    sew("shell_side"),
    sew("shell_round"),
    sew("lining_side"),
    sew("lining_round"),
    sew("rim"),
    turn(through = "lining_side"),
    close("lining_side"),
    manual("Push the lining into the shell"),
    topstitch("rim"),
])
