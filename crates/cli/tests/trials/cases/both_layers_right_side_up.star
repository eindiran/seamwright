# The upper layer of the last seam lies right side up like the lower one.
# expect: warning stacking "all layers of seam "top" lie with their right side up"
# expect: warning corners-apart "two different corners"

load("parts/cloth.star", "cotton", "two_sides")

design("pillow")
front, back = two_sides(cotton(), 30 * cm, 30 * cm)
seam("bottom", front.bottom, back.bottom, allowance = 10 * mm)
seam("right", front.right, back.left, allowance = 10 * mm)
seam("left", front.left, back.right, allowance = 10 * mm)
seam("top", front.top, layer(back.top, face = "up"), allowance = 10 * mm, opening = (30 * pct, 70 * pct))
steps([sew("bottom"), sew("right"), sew("left"), sew("top"), turn(through = "top"), close("top")])
