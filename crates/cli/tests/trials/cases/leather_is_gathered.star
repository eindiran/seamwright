# A strip that is longer than its panel. Cotton is gathered, and leather is not.
# expect: warning cannot-sew "strip.top is 50 percent longer, and leather is neither eased in nor gathered"
# expect: says "frill.top is 50 percent longer: gather it to fit first."

load("@blocks/shapes.star", "rectangle")

design("two frills")
leather = material("leather", construction = "leather", usable_width = 60 * cm, thickness = 0.8 * mm)
cotton = material("cotton", construction = "woven", usable_width = 110 * cm, thickness = 0.2 * mm)
panel_1, panel_2 = piece("panel_1", rectangle("small", leather, 20 * cm, 20 * cm)), piece("panel_2", rectangle("plain", cotton, 20 * cm, 20 * cm))
strip, frill = piece("strip", rectangle("strip", leather, 30 * cm, 6 * cm)), piece("frill", rectangle("frill", cotton, 30 * cm, 6 * cm))
seam("wrong", panel_1.bottom, layer(strip.top, face = "down", ease = 50 * pct), allowance = 6 * mm)
seam("right", panel_2.bottom, layer(frill.top, face = "down", ease = 50 * pct), allowance = 1 * cm)
seam("both", panel_1.top, panel_2.top, allowance = 1 * cm)
finish(edges(strip, but = "top") + edges(frill, but = "top") + [p.edge(e) for p in [panel_1, panel_2] for e in ["left", "right"]], "raw")
steps([sew("wrong"), sew("right"), sew("both")])
