# A shell and a lining in one hem, which is the tunnel for the cord.
# expect: ok
# expect: says "Put lining_front + lining_back into shell_front + shell_back, wrong sides together"

load("@blocks/shapes.star", "rectangle")
load("parts/cloth.star", "cotton")

design("lined drawstring bag")
def pocket(name, fabric):
    side = rectangle(name, fabric, 20 * cm, 25 * cm)
    front, back = piece(name + "_front", side), piece(name + "_back", side)
    seam(name, [front.left.part(0.2, 1), front.bottom, front.right], [back.right.part(0, 0.8), back.bottom, back.left], allowance = 10 * mm)
    seam(name + "_gap", front.left.part(0, 0.2), back.right.part(0.8, 1), allowance = 10 * mm, opening = (0, 0.9), open_for = "the cord")
    return front, back
shell, shell_back = pocket("shell", cotton())
lining, lining_back = pocket("lining", cotton("lawn", thickness = 0.2 * mm))
rim = [shell.top, shell_back.top, lining.top, lining_back.top]
hem(rim, depth = 2 * cm, folds = 2)
string = cord("string", "cotton cord", diameter = 4 * mm, length = 60 * cm)
steps([
    sew("shell"), sew("shell_gap"), sew("lining"), sew("lining_gap"), turn(through = shell.top), insert(lining, into = shell),
    work(rim, note = "both are folded toward the lining"), thread(string, through = rim),
])
