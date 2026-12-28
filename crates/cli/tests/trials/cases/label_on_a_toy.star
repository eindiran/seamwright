# A woven label is no small part.
# expect: ok

load("parts/cloth.star", "cotton", "cover")

design("toy", for_age = 1)
cover(cotton(), 20 * cm, 20 * cm)
buy("woven label", count = 1)
steps([sew("around"), turn(through = "around"), stuff(through = "around", filling = filling("polyester fiberfill")), close("around")])
