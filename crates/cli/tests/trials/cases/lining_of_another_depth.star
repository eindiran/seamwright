# A round basket, whose lining is 6 cm less deep than the shell.
# expect: warning corners-apart "the lining with "lining_base" is 120 mm deep from the seam that joins it to "shell_base", and the shell 180 mm: it does not reach down"

load("@blocks/shapes.star", "circle")
load("@blocks/solids.star", "box")
load("parts/cloth.star", "canvas")

design("basket")
cloth = canvas()
base = circle("base", cloth, 10 * cm)
shell = block("shell", box, cloth, base, 18 * cm)
lining = block("lining", box, cloth, base, 12 * cm, opening = 10 * cm)
seam("rim", shell.rim, lining.rim, allowance = 1 * cm)
steps(shell.steps + lining.steps + [sew("rim"), turn(through = lining.last), close(lining.last), insert(lining.base, into = shell.base)])
