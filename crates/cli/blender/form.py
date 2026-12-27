"""
The shape of a closed form, such as a toy, from its flat pieces and the seams that will join them.

It is found in one go. Distances along the cloth say roughly where every point is in space, and
then the cloth is blown up until its triangles have their sizes.
"""

import numpy as np

from cloth import Cloth, merged
from poses import Indices, Points, fit, fold_between
from work import Work

# So many places say how far everything is from everything else.
LANDMARKS = 90
# Pieces lie flat together when their seams are apart by less than this share of their size.
FLAT = 0.1
# The two halves of flat work have outlines that are off by less than this, and twice so much room
# between them.
SAME, ROOM = 0.08, 0.008


def surface(work: Work, part: int) -> list[int]:
    """
    The pieces that make a surface with one of them, once all seams are sewn. What a seam only
    catches between its outer layers does not belong to it.
    """
    links = set()
    for seam in work.scene["seams"]:
        rows = outer(work, seam)
        links |= {tuple(sorted(pair)) for pair in work.owner[rows].tolist()}
    found, todo = {part}, [part]
    while todo:
        here = todo.pop()
        for link in links:
            if here in link:
                todo += [other for other in link if other not in found]
                found.update(link)
    return sorted(found)


def outer(work: Work, seam: str) -> Indices:
    """
    The points of a seam on its first and on its last layer.
    """
    return work.rows(seam).points[:, [0, -1]]


def is_closed(work: Work, parts: list[int]) -> bool:
    """
    Whether some pieces have no open edge left when all their seams are sewn.
    """
    if not work.scene["seams"]:
        return False
    sewn = _pairs(work)
    return all(np.isin(work.parts[part].ring, sewn).all() for part in parts)


def flat_form(work: Work, parts: list[int]) -> tuple[Points, list[int]] | None:
    """
    Where the points of flat work are when it is sewn, such as a place mat or a scarf: one half on
    the other with the right sides out, and a little room between them. Also returns the pieces on
    top. `None` for work that does not lie flat, or that is closed with a zip to hold something.
    """
    links = {}
    operations = [step["operation"] for step in work.scene["steps"]]
    zips = {operation["seam"] for operation in operations if operation["type"] == "zip"}
    for seam, data in work.scene["seams"].items():
        owner = work.owner[outer(work, seam)]
        if set(owner.ravel().tolist()) <= set(parts):
            if data["zip"] or seam in zips or data["kind"] in ("dart", "pleat"):
                return None
            links[seam] = {tuple(pair) for pair in owner.tolist()}
    if len(parts) == 1:
        at = _folded(work, parts[0], list(links))
        return None if at is None else (_with_room(work, parts, at), parts)
    if len(parts) == 2 and all(len(set(pair)) == 2 for own in links.values() for pair in own):
        halves = [{parts[0]}, {parts[1]}]
        first = next(iter(links))
        if work.owner[outer(work, first)[0, 0]] == parts[1]:
            halves.reverse()
        return _on_each_other(work, parts, halves)
    # One seam joins the two halves, and all others are within one of them.
    for seam, own in links.items():
        others = [pair for name, pairs in links.items() if name != seam for pair in pairs]
        halves = [_joined(others, {pair[i] for pair in own}) for i in (0, 1)]
        if not halves[0] & halves[1] and halves[0] | halves[1] == set(parts):
            found = _on_each_other(work, parts, halves)
            if found:
                return found
    return None


def _folded(work: Work, part: int, seams: list[str]) -> Points | None:
    """
    One piece that is folded in half, when its seams close it that way.
    """
    points = work.parts[part].points
    at = np.zeros_like(work.at)
    at[points, :2] = work.rest[points]
    pairs = np.concatenate([outer(work, seam) for seam in seams])
    pairs = pairs[np.linalg.norm(at[pairs[:, 0]] - at[pairs[:, 1]], axis=1) > 2 * work.step]
    if len(pairs) < 2:
        return None
    size = float(np.linalg.norm(np.ptp(at[points], axis=0)))
    # Each pair may name its two places in either order.
    way = at[pairs[0, 1]] - at[pairs[0, 0]]
    turned = (at[pairs[:, 1]] - at[pairs[:, 0]]) @ way < 0
    pairs[turned] = pairs[turned][:, ::-1]
    fold, miss = fold_between(at[pairs[:, 0]], at[pairs[:, 1]], at[points].mean(axis=0))
    if miss > SAME * size:
        return None
    at[points] = fold.apply(at[points], 1.0, -2 * ROOM * size, 0.55 * work.step)
    return at


def _on_each_other(
    work: Work, parts: list[int], halves: list[set[int]]
) -> tuple[Points, list[int]] | None:
    """
    Two halves of one outline that each lie flat, one on the other.
    """
    at = np.zeros_like(work.at)
    above, below = (work.points_of(sorted(half)) for half in halves)
    for half, points in zip(halves, (above, below), strict=True):
        flat, apart = _laid_out(work, sorted(half))
        if apart > FLAT * float(np.linalg.norm(np.ptp(flat[points], axis=0))):
            return None
        at[points] = flat[points] * (1.0, 1.0, 0.0)
    around = _pairs(work)
    around = around[np.isin(around, above).any(axis=1) & np.isin(around, below).any(axis=1)]
    around = np.where(np.isin(around[:, :1], below), around[:, ::-1], around)
    lay, miss = fit(at[around[:, 1]], at[around[:, 0]], flip=True)
    if miss > SAME * float(np.linalg.norm(np.ptp(at[above], axis=0))):
        return None
    at[below] = lay.of(at[below])
    at[below, 2] = -1.0
    at[above, 2] = 1.0
    return _with_room(work, parts, at), sorted(halves[0])


def _with_room(work: Work, parts: list[int], at: Points) -> Points:
    """
    Flat work with its seams on each other, and what is above and below them a little apart.
    """
    points = work.points_of(parts)
    index = np.full(len(work.at), -1)
    index[points] = np.arange(len(points))
    pairs = _pairs(work)
    pairs = index[pairs[np.isin(pairs, points).all(axis=1)]]
    height = at[points, 2] - (at[points, 2].min() + at[points, 2].max()) / 2
    cloth = Cloth(work.rest[points], index[work.faces_of(parts)], pairs)
    flat = at[points] * (1.0, 1.0, 0.0)
    out = cloth.run(flat, frames=12, push=0.0, bend=0.0, is_flat=True)[-1]
    # Where the two halves meet there is no room.
    height[np.unique(pairs[np.sign(height[pairs]).sum(axis=1) == 0])] = 0.0
    out[:, 2] = np.sign(height) * ROOM * float(np.linalg.norm(np.ptp(out, axis=0)))
    return out


def _pairs(work: Work) -> Indices:
    """
    What all seams hold together.
    """
    return np.concatenate([outer(work, seam) for seam in work.scene["seams"]])


def _joined(links: list[tuple[int, int]], parts: set[int]) -> set[int]:
    """
    The parts that some links join to others, with these.
    """
    found = set(parts)
    while more := {p for link in links if found & set(link) for p in link} - found:
        found |= more
    return found


def _laid_out(work: Work, parts: list[int]) -> tuple[Points, float]:
    """
    Some pieces spread out flat with all seams between them sewn, and how far these are apart then.
    """
    before = work.sewn, work.held, work.riders, work.at.copy()
    work.held, work.riders = [], []
    work.sewn = [
        seam
        for seam in work.scene["seams"]
        if set(work.owner[outer(work, seam)].ravel().tolist()) <= set(parts)
    ]
    try:
        return work.flat(parts)
    finally:
        work.sewn, work.held, work.riders, work.at = before


def is_pleated(work: Work, parts: list[int]) -> bool:
    """
    Whether some pieces have pleats. These lie flat, and the form would open them.
    """
    seams = work.scene["seams"]
    pleats = [seam for seam in seams if seams[seam]["kind"] == "pleat"]
    return any(int(work.owner[outer(work, seam)[0, 0]]) in parts for seam in pleats)


def blown_up(work: Work, parts: list[int]) -> Points:
    """
    Where the points of some pieces are when all their seams are sewn, and air is inside. The right
    sides are out.
    """
    points = work.points_of(parts)
    index = np.full(len(work.rest), -1)
    index[points] = np.arange(len(points))
    pairs = np.concatenate([outer(work, seam) for seam in work.scene["seams"]])
    pairs = index[pairs[np.isin(pairs, points).all(axis=1)]]
    pairs = pairs[pairs[:, 0] != pairs[:, 1]]
    faces, rest = index[work.faces_of(parts)], work.rest[points]
    whole = merged(len(points), pairs)
    start = _spread(rest, whole[faces], faces, int(whole.max()) + 1)[whole]
    if volume(start, faces) < 0:
        start = start * (-1.0, 1.0, 1.0)
    cloth = Cloth(rest, faces, pairs)
    size = float(np.ptp(start, axis=0).max())
    first = cloth.run(start, frames=40, push=0.0004 * size, bend=0.05)[-1]
    return cloth.run(first, frames=60, push=0.0012 * size)[-1]


def volume(at: Points, faces: Indices) -> float:
    """
    What a closed surface has inside. It is negative when the surface is inside out.
    """
    middle = at.mean(axis=0)
    a, b, c = (at[faces[:, i]] - middle for i in range(3))
    return float((np.cross(a, b) * c).sum() / 6)


def _spread(rest: Points, whole: Indices, faces: Indices, count: int) -> Points:
    """
    Places in space whose distances are about as long as the ways along the cloth.
    """
    sides = np.concatenate([whole[:, [0, 1]], whole[:, [1, 2]], whole[:, [2, 0]]])
    flat = np.concatenate([faces[:, [0, 1]], faces[:, [1, 2]], faces[:, [2, 0]]])
    long = np.linalg.norm(rest[flat[:, 0]] - rest[flat[:, 1]], axis=1)
    a, b = np.concatenate([sides, sides[:, ::-1]]).T
    long = np.concatenate([long, long])
    order = np.argsort(b, kind="stable")
    a, b, long = a[order], b[order], long[order]
    begin = np.flatnonzero(np.r_[True, b[1:] != b[:-1]])
    marks, ways = [0], []
    while True:
        # From the last landmark to all points, along the sides of the triangles.
        away = np.full(count, np.inf)
        away[marks[-1]] = 0.0
        while True:
            now = away.copy()
            now[b[begin]] = np.minimum(now[b[begin]], np.minimum.reduceat(away[a] + long, begin))
            if (now == away).all():
                break
            away = now
        ways.append(away)
        if len(marks) == min(LANDMARKS, count):
            break
        marks.append(int(np.min(ways, axis=0).argmax()))
    square = np.array(ways) ** 2
    among = square[:, marks]
    mean = among.mean(axis=0)
    inner = -0.5 * (among - mean[:, None] - mean[None] + among.mean())
    value, vector = np.linalg.eigh(inner)
    value, vector = value[::-1][:3], vector[:, ::-1][:, :3]
    return -0.5 * (square - mean[:, None]).T @ vector / np.sqrt(np.maximum(value, 1e-12))
