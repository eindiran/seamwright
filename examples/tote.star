# A lined tote bag. Its two handles and the ties that close it are caught in the top seams.

design("tote")

width = given("width", 36 * cm, source = "user message")
height = given("height", 40 * cm, source = "user message")
drop = assumed("handle, from end to end", 62 * cm, reason = "goes over a shoulder")

canvas = material("canvas", construction = "woven", usable_width = 145 * cm, mass = 340 * gsm, origin = assumed_from("typical 10 oz canvas"))
cotton = material("cotton", construction = "woven", usable_width = 110 * cm, mass = 130 * gsm, origin = assumed_from("typical quilting cotton"))

def body(name, fabric):
    return panel(
        name,
        fabric = fabric,
        points = {"a": (0 * mm, 0 * mm), "b": (width, 0 * mm), "c": (width, height), "d": (0 * mm, height)},
        edges = {"base": line("a", "b"), "right": line("b", "c"), "top": line("c", "d"), "left": line("d", "a")},
    )

outer = body("outer", canvas)
lining = body("lining", cotton)
front, back = piece("outer_front", outer), piece("outer_back", outer)
inner_front, inner_back = piece("lining_front", lining), piece("lining_back", lining)

handles = [strap("handle_%s" % side, fabric = canvas, width = 3 * cm, length = drop) for side in ["front", "back"]]
tie = strap("tie", fabric = cotton, width = 2 * cm, length = 40 * cm, ends = ("open", "pointed"))
closing_tie = strap("tie_back", fabric = cotton, width = 2 * cm, length = 40 * cm, ends = ("open", "pointed"))

seam("sides", front.right, back.left, allowance = 10 * mm)
seam("sides_2", front.left, back.right, allowance = 10 * mm)
seam("base", front.base, back.base, allowance = 10 * mm)
seam("lining_side", inner_front.right, inner_back.left, allowance = 10 * mm)
seam("lining_side_2", inner_front.left, inner_back.right, allowance = 10 * mm)
seam("lining_base", inner_front.base, inner_back.base, allowance = 10 * mm, opening = (30 * pct, 70 * pct))

# The handles and the ties hang between the outer bag and the lining while the top is sewn.
for outside, inside, handle, end in [(front, inner_front, handles[0], tie), (back, inner_back, handles[1], closing_tie)]:
    seam(
        "top_" + outside.name,
        outside.top,
        inside.top,
        allowance = 10 * mm,
        caught = [
            (handle.start, 10 * cm),
            (end.start, 50 * pct),
            (handle.end, width - 10 * cm),
        ],
    )

buy("matching thread", count = 1)

steps(handles[0].steps + handles[1].steps + tie.steps + closing_tie.steps + [
    sew("top_outer_front"),
    sew("top_outer_back"),
    sew("sides", note = "from the outer base over the top to the lining base"),
    sew("sides_2"),
    sew("lining_side"),
    sew("lining_side_2"),
    sew("base"),
    sew("lining_base"),
    turn(through = "lining_base"),
    close("lining_base"),
    manual("Push the lining into the outer bag"),
    topstitch("top_outer_front"),
    topstitch("top_outer_back"),
])

require("finished width", front.top.length, equals = width)
require("finished height", front.right.length, equals = height)
