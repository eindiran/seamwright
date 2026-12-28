# Ten layers of batting under the needle.
# expect: warning cannot-sew "lie on each other in what is quilted"

load("parts/cloth.star", "batting", "cotton", "cover", "loose")

design("mat")
front, back = cover(cotton(), 45 * cm, 32 * cm)
soft = batting()
pads = [loose("pad_%d" % i, soft, 45 * cm, 32 * cm) for i in range(10)]
steps([stack(pads + [front], note = "quilt in lines 10 cm apart"), sew("around"), turn(through = "around"), close("around")])
