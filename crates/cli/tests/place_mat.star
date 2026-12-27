# Flat work of two fabrics with batting, a label, and a loop in its seam, turned right side out.
load("@blocks/shapes.star", "rectangle")
design("place mat")
red = material("red cotton", construction = "woven", usable_width = 110 * cm, thickness = 0.25 * mm, color = "#b5473c", origin = given_by("test"))
blue = material("blue cotton", construction = "woven", usable_width = 110 * cm, thickness = 0.25 * mm, color = "#3f6ea8", origin = given_by("test"))
batting = material("batting", construction = "nonwoven", usable_width = 110 * cm, thickness = 3 * mm, color = "#f3ead6", origin = given_by("test"))

def around(p):
    return [p.bottom, p.right, p.top, p.left]

w, h = 45 * cm, 32 * cm
top = piece("top", rectangle("top_shape", red, w, h))
back = piece("back", rectangle("back_shape", blue, w, h), mirrored = True)
pad = piece("pad", rectangle("pad_shape", batting, w, h))
label = piece("label", rectangle("label_shape", blue, 5 * cm, 3 * cm))
finish(around(pad) + around(label), "raw", allowance = 0 * mm)
loop = strap("loop", fabric = blue, width = 10 * mm, length = 12 * cm)
seam("around", around(top), around(back), allowance = 8 * mm, opening = (5 * pct, 15 * pct),
     caught = [(loop.start, 119 * cm), (loop.end, 121 * cm)])
steps(loop.steps + [
    sew_on(label, onto = top, at = (35 * cm, 3 * cm), edges = around(label)),
    stack([pad, top]),
    sew("around"),
    turn(through = "around"),
    press("around"),
    close("around"),
    topstitch("around"),
])
