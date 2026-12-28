"""What the cases share: typical fabrics, and two layers that are sewn together all around."""

load("@blocks/shapes.star", "rectangle")

def cotton(name = "cotton", thickness = 0.3 * mm, one_way = False):
    return material(name, construction = "woven", mass = 150 * gsm, thickness = thickness, usable_width = 140 * cm, one_way = one_way, origin = assumed_from("typical cotton"))

def canvas():
    return material("canvas", construction = "woven", mass = 340 * gsm, thickness = 0.6 * mm, usable_width = 145 * cm, origin = assumed_from("typical 10 oz canvas"))

def fleece():
    return material("fleece", construction = "knit", mass = 220 * gsm, thickness = 1.8 * mm, usable_width = 150 * cm, stretch = (10 * pct, 25 * pct), origin = assumed_from("typical fleece"))

def batting():
    return material("batting", construction = "nonwoven", mass = 160 * gsm, thickness = 3 * mm, usable_width = 110 * cm, origin = assumed_from("typical cotton batting"))

def felt():
    return material("wool felt", construction = "nonwoven", mass = 400 * gsm, thickness = 2 * mm, usable_width = 90 * cm, origin = assumed_from("typical wool felt"))

def onward(p):
    """The edges of a rectangle, for a layer that lies right side up."""
    return [p.bottom, p.right, p.top, p.left]

def backward(p):
    """The same way around for a layer that lies right side down."""
    return [p.bottom, p.left, p.top, p.right]

def loose(name, fabric, width, height):
    """A rectangle that no seam holds."""
    p = piece(name, rectangle(name, fabric, width, height))
    finish(onward(p), "raw", allowance = 0 * mm)
    return p

def two_sides(fabric, width, height, marks = {}):
    shape = rectangle("side", fabric, width, height, marks = marks)
    return piece("front", shape), piece("back", shape)

def cover(fabric, width, height, gap = (5 * pct, 20 * pct), marks = {}, allowance = 10 * mm):
    """A front and a back with the seam "around", which has a gap in its lower edge."""
    front, back = two_sides(fabric, width, height, marks)
    seam("around", onward(front), backward(back), allowance = allowance, opening = gap)
    return front, back

def bag(fabric, width, height):
    """A front and a back that are open at the top, with the seam "bag"."""
    front, back = two_sides(fabric, width, height)
    seam("bag", [front.left, front.bottom, front.right], [back.right, back.bottom, back.left], allowance = 10 * mm)
    return front, back
