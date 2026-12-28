# Beads on a toy for a child who still puts everything into the mouth.
# expect: warning toy-safety "can swallow "glass beads""

load("parts/cloth.star", "cotton", "cover")

design("toy", for_age = 2)
cover(cotton(), 20 * cm, 20 * cm)
buy("glass beads", count = 6)
steps([sew("around"), turn(through = "around"), stuff(through = "around", filling = filling("polyester fiberfill")), close("around")])
