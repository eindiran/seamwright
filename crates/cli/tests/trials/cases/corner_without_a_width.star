# The armhole leaves the lower edge of a yoke in the direction of that edge, so that the piece runs out to nothing.
# expect: warning too-small ""yoke" runs out to a tip of 0 degrees at "low_armhole_r", which cannot be cut or sewn"

load("parts/cloth.star", "cotton")

design("yoke")
cloth = cotton()
yoke = piece("yoke", outline("yoke", [
    go("low", right = 17 * cm),
    go("armhole", to = (12 * cm, 13 * cm), leave = "left", arrive = "up"),
    go("shoulder", x = 0 * cm),
    go("middle"),
], fold = "middle", fabric = cloth))
lower = piece("lower", outline("lower", [go("hem", right = 34 * cm), go("r", up = 10 * cm), go("top", x = 0 * cm), go("l")], fabric = cloth))
seam("low", yoke.low, lower.top, allowance = 1 * cm)
finish([yoke.armhole_l, yoke.armhole_r], "bound")
finish([yoke.shoulder, lower.r, lower.l, lower.hem], "raw", allowance = 1 * cm)
steps([sew("low"), work(yoke.armhole_l), work(yoke.armhole_r)])
