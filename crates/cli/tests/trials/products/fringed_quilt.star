# A patchwork quilt of 16 x 16 squares in five colors that go outward from the middle in diamonds, with a cotton fringe
# all around. The top and the backing are sewn right sides together with the fringe between them, and turned.
# expect: ok
# expect: says "square rust cotton: 52 of rust cotton, 3 1/2 x 3 1/2 in, as in the layout"
# expect: says "back_right: 1 of backing flannel, 24 3/4 x 48 1/2 in, measured on the fabric with the second length along the grain"
# expect: says "the bottom edge at 24, 72, 120, and 168 in from the left to match IW"
# expect: says "1 to 15. Sew A to O (row1_1 to row1_15): s1_1, s1_2, s1_3,"
# expect: says "The right edge of each goes to the left edge of the next, right sides together, 1/4 in allowance."
# expect: says "241. Sew IG (rows1): the top edges of 16 pieces from s1_16 to s1_1 to the bottom edges of 16 pieces from s2_16 to s2_1"
# expect: says "Lay on each other, from the bottom: batting, s1_1 with all that is sewn to it (right side up)."
# expect: says "Clip the allowance of fringe at the corners of"

load("@blocks/shapes.star", "rectangle")

design("fringed quilt")

size = 48 * inch
count = 16
square = size / count
sa = assumed("seam allowance", 0.25 * inch, reason = "usual for patchwork")
fringe_width = assumed("fringe, with its heading", 2.5 * inch, reason = "a common size of cotton fringe by the yard")
heading = assumed("heading of the fringe that the seam catches", 0.5 * inch, reason = "the woven band that holds the strands")

def quilting_cotton(name, color):
    return material(name, construction = "woven", usable_width = 42 * inch, thickness = 0.25 * mm, color = color, assumed = "typical quilting cotton")

colors = [
    quilting_cotton("navy cotton", "#24415e"),
    quilting_cotton("blue cotton", "#5b86ad"),
    quilting_cotton("cream cotton", "#f1e8d3"),
    quilting_cotton("ochre cotton", "#d9a441"),
    quilting_cotton("rust cotton", "#a8482f"),
]
flannel = material("backing flannel", construction = "woven", usable_width = 42 * inch, thickness = 0.5 * mm, color = "#dcd3c1", assumed = "typical cotton flannel")
batting = material("cotton batting", construction = "nonwoven", usable_width = 90 * inch, thickness = 2.5 * mm, assumed = "typical low-loft cotton batting")
fringe = material("cotton fringe", construction = "nonwoven", usable_width = 50 * m, thickness = 1.5 * mm, color = "#f1e8d3", assumed = "typical cotton fringe by the yard")

# The top. Square (r, c) is in row r from the bottom and column c from the left.
shapes = [rectangle("square " + m.name, m, square, square) for m in colors]
def color_of(r, c):
    away = (abs(2 * r - count + 1) + abs(2 * c - count + 1)) // 2
    return away % len(colors)
top = [[piece("s%d_%d" % (r + 1, c + 1), shapes[color_of(r, c)]) for c in range(count)] for r in range(count)]
columns = [
    seam("row%d_%d" % (r + 1, c + 1), top[r][c].right, top[r][c + 1].left, allowance = sa)
    for r in range(count)
    for c in range(count - 1)
]
rows = [
    seam("rows%d" % (r + 1), [p.top for p in reversed(top[r])], [p.bottom for p in reversed(top[r + 1])], allowance = sa)
    for r in range(count - 1)
]

# The backing is wider than its fabric.
half = rectangle("backing half", flannel, size / 2, size)
back_left, back_right = piece("back_left", half), piece("back_right", half)
middle = seam("backing", back_left.right, back_right.left, allowance = 0.5 * inch)

wadding = piece("batting", rectangle("batting", batting, size, size))
finish(edges(wadding), "raw", allowance = 0 * mm)

# One length of fringe that goes around the corners. Its ends meet in the middle of the bottom edge.
band = piece("fringe", rectangle("fringe", fringe, 4 * size, fringe_width - heading))
finish([band.right, band.top, band.left], "raw", allowance = 0 * mm)

bottom, right = [p.bottom for p in top[0]], [row[-1].right for row in top]
upper, left = [p.top for p in reversed(top[-1])], [row[0].left for row in reversed(top)]
edge = seam(
    "edge",
    bottom[count // 2:] + right + upper + left + bottom[:count // 2],
    layer(band.bottom, face = "up"),
    layer([back_left.bottom, back_left.left, back_left.top, back_right.top, back_right.right, back_right.bottom], face = "down"),
    allowance = sa,
    opening = (2 * pct, 10 * pct),
)

steps(
    [sew(s) for s in columns] + [sew(s) for s in rows] + [sew(middle)] +
    [stack([wadding, top[0][0]]), sew(edge), turn(through = edge), close(edge), topstitch(edge)] +
    [manual("Quilt by hand or machine in the seams between every second row and column")],
)

require("finished width", total_length(bottom), equals = 4 * 12 * inch)
require("finished height", total_length(right), equals = 4 * 12 * inch)
require("squares", top[0][0].bottom.length, equals = 3 * inch)
