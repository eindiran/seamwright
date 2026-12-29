# A ring cushion from four half rings, sewn closed around the hole and around the outside, and turned through a gap.
# expect: warning no-way-to-turn "is sewn shut on all its sides since seam "outside""

design("ring cushion")
canvas = material("canvas", construction = "woven", usable_width = 145 * cm, thickness = 0.5 * mm)
r, R = 8 * cm, 20 * cm
half = panel(
    "half", fabric = canvas,
    points = {"i1": (r, 0 * cm), "o1": (R, 0 * cm), "om": (0 * cm, R), "o2": (-R, 0 * cm), "i2": (-r, 0 * cm), "im": (0 * cm, r)},
    edges = {
        "end_a": line("i1", "o1"), "out_a": arc("o1", "om", radius = R), "out_b": arc("om", "o2", radius = R),
        "end_b": line("o2", "i2"), "in_b": arc("i2", "im", radius = -r), "in_a": arc("im", "i1", radius = -r),
    },
)
t1, t2, b1, b2 = [piece(n, half) for n in ["top_1", "top_2", "base_1", "base_2"]]
seam("top_a", t1.end_a, t2.end_b, allowance = 1 * cm)
seam("top_b", t1.end_b, t2.end_a, allowance = 1 * cm)
seam("base_a", b1.end_a, b2.end_b, allowance = 1 * cm)
seam("base_b", b1.end_b, b2.end_a, allowance = 1 * cm)
seam("hole", [t1.in_b, t1.in_a, t2.in_b, t2.in_a], [b1.in_a, b1.in_b, b2.in_a, b2.in_b], allowance = 1 * cm)
seam("outside", [t1.out_a, t1.out_b, t2.out_a, t2.out_b], [b1.out_b, b1.out_a, b2.out_b, b2.out_a], allowance = 1 * cm, opening = (2 * pct, 20 * pct))
steps([sew("top_a"), sew("top_b"), sew("base_a"), sew("base_b"), sew("hole"), sew("outside"), turn(through = "outside"), stuff("outside", "fiberfill"), close("outside")])
