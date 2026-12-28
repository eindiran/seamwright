# The age is in months, and for_age takes years.
# expect: error evaluation "24 months are for_age = 2"

load("parts/cloth.star", "cotton", "cover")

design("toy", for_age = 24)
cover(cotton(), 20 * cm, 20 * cm)
steps([sew("around"), turn(through = "around"), stuff(through = "around", filling = filling("polyester fiberfill")), close("around")])
