# A lined tote whose base and upper edge are sewn by their rims: no list of edges, and no order to keep.
# expect: ok
# expect: says "shell_front.bottom + shell_right.bottom + shell_back.bottom + shell_left.bottom to shell_base all around"
# expect: says "shell_front.top + shell_left.top + shell_back.top + shell_right.top to lining_front.top + lining_right.top + lining_back.top + lining_left.top"

load("@blocks/shapes.star", "rectangle")
design("tote")
canvas = material("canvas", construction = "woven", usable_width = 140 * cm, thickness = 0.6*mm)
cotton = material("cotton", construction = "woven", usable_width = 140 * cm, thickness = 0.2*mm)
def tube(name, fabric, opening = None):
    walls = [piece(name + "_" + n, rectangle(name + "_" + n, fabric, w * cm, 25 * cm)) for n, w in [("front", 30), ("right", 12), ("back", 30), ("left", 12)]]
    order = [sew(seam("%s_side_%d" % (name, i), walls[i].right, walls[(i + 1) % 4].left, allowance = 1 * cm)) for i in range(4)]
    base = piece(name + "_base", rectangle(name + "_base", fabric, 30 * cm, 12 * cm))
    foot = seam(name + "_foot", rim_of(walls[0].bottom), base, allowance = 1 * cm, opening = opening)
    return struct(front = walls[0], foot = foot, rim = rim_of(walls[0].top), steps = order + [sew(foot)])
shell, lining = tube("shell", canvas), tube("lining", cotton, opening = (3 * pct, 30 * pct))
top = seam("top", shell.rim, lining.rim, allowance = 1 * cm)
steps(shell.steps + lining.steps + [sew(top), turn(through = lining.foot), close(lining.foot), insert(lining.front, into = shell.front), topstitch(top)])
