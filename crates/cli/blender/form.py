"""
The shape of a closed form, such as a toy, from its flat pieces and the seams that will join them.

It is found in one go. Distances along the cloth say roughly where every point is in space, and
then the cloth is blown up until its triangles have their sizes.
"""

from dataclasses import dataclass

import numpy as np

from cloth import Cloth, merged
from poses import Indices, Points, fit, fold_between
from work import Work

# So many places say how far everything is from everything else.
LANDMARKS = 90
# Pieces lie flat together when their seams are apart by less than this share of their size. From
# the second one on, they are better folded along their seam.
FLAT, CURVED = 0.1, 0.03
# The two halves of flat work have outlines that are off by less than this, and twice so much room
# between them. At their seams they keep so much of it, so that each sheet covers the one below.
SAME, ROOM, EDGE = 0.08, 0.004, 0.12


@dataclass
class Flat:
    """
    Where the points of flat work are, and its pieces on top. Work whose halves are each joined by a
    curve is folded along it.
    """

    at: Points
    above: list[int]
    is_folded: bool = False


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


def shared_rim(pairs: Indices, mine: Indices) -> Indices:
    """
    The points where some pieces are sewn to others, with all that the seams bring to one place.
    """
    points = np.unique(pairs)
    whole = merged(len(points), np.searchsorted(points, pairs))
    is_mine = np.isin(points, mine)
    both = np.bincount(whole, is_mine).astype(int) % np.bincount(whole) != 0
    return points[both[whole]]


def is_closed(work: Work, parts: list[int]) -> bool:
    """
    Whether some pieces have no open edge left when all their seams are sewn.
    """
    if not work.scene["seams"]:
        return False
    sewn = _pairs(work)
    return all(np.isin(work.parts[part].ring, sewn).all() for part in parts)


def flat_form(work: Work, parts: list[int]) -> Flat | None:
    """
    Flat work when it is sewn, such as a place mat or a scarf: one half on the other with the right
    sides out, and a little room between them. `None` for work that does not lie flat, or that is
    closed with a zip to hold something.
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
        return None if at is None else Flat(_with_room(work, parts, at), parts)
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


def _on_each_other(work: Work, parts: list[int], halves: list[set[int]]) -> Flat | None:
    """
    Two halves of one outline that each lie flat, one on the other.
    """
    at = np.zeros_like(work.at)
    above, below = (work.points_of(sorted(half)) for half in halves)
    for half, points in zip(halves, (above, below), strict=True):
        flat, apart = _laid_out(work, sorted(half))
        share = apart / float(np.linalg.norm(np.ptp(flat[points], axis=0)))
        if share > FLAT:
            return None
        folded = _folded_halves(work, parts, halves) if share > CURVED else None
        if folded:
            return folded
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
    return Flat(_with_room(work, parts, at), sorted(halves[0]))


def _folded_halves(work: Work, parts: list[int], halves: list[set[int]]) -> Flat | None:
    """
    Two halves of two pieces each, both folded along the curve that joins the two, one in the other.
    """
    if [len(half) for half in halves] != [2, 2]:
        return None
    pairs = _pairs(work)
    at = np.column_stack([work.rest, np.zeros(len(work.rest))])
    first = min(halves[0])
    lies = {first: True}
    while len(lies) < len(parts):
        found = None
        for part in sorted(set(parts) - set(lies)):
            for other, is_up in lies.items():
                both = _between(work, pairs, part, other)
                if len(both) > 1:
                    lay, miss = fit(at[both[:, 0]], at[both[:, 1]], flip=is_up)
                    if found is None or miss < found[0]:
                        found = miss, part, lay, not is_up
        if found is None:
            return None
        _, part, lay, is_up = found
        points = work.parts[part].points
        at[points] = lay.of(at[points])
        lies[part] = is_up
    size = float(np.linalg.norm(np.ptp(at[work.points_of(parts)], axis=0)))
    if np.linalg.norm(at[pairs[:, 0], :2] - at[pairs[:, 1], :2], axis=1).max() > SAME * size:
        return None
    # From above: a piece, what is sewn to it all around, and the same two turned over.
    for part in parts:
        height = 2.0 if part in halves[0] else 1.0
        is_above = part == first
        if part in halves[1]:
            is_above = len(_between(work, pairs, part, first)) > 1
        at[work.parts[part].points, 2] = height if is_above else -height
    out = _with_room(work, parts, at, is_layered=True)
    whole = np.zeros_like(at)
    whole[work.points_of(parts)] = out
    # The fold of what is inside is a little smaller than the one around it.
    inside = np.isin(work.owner[pairs], sorted(halves[1])).all(axis=1)
    for part in halves[1]:
        ring = work.parts[part].ring
        along = whole[np.roll(ring, -1), :2] - whole[np.roll(ring, 1), :2]
        along /= np.maximum(np.linalg.norm(along, axis=1), 1e-12)[:, None]
        inward = np.column_stack([-along[:, 1], along[:, 0]]) * (1.0 if lies[part] else -1.0)
        folded = np.isin(ring, pairs[inside])
        whole[ring[folded], :2] += ROOM * size * inward[folded]
    return Flat(whole[work.points_of(parts)], [first], is_folded=True)


def _between(work: Work, pairs: Indices, part: int, other: int) -> Indices:
    """
    The pairs that join two pieces, with the points of the first one first.
    """
    owner = work.owner[pairs]
    ahead = (owner == (part, other)).all(axis=1)
    behind = (owner == (other, part)).all(axis=1)
    return np.concatenate([pairs[ahead], pairs[behind][:, ::-1]])


def _with_room(work: Work, parts: list[int], at: Points, *, is_layered: bool = False) -> Points:
    """
    Flat work with its seams on each other, and what is above and below them a little apart. With
    layers, the heights say how many sheets lie between a point and the middle.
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
    levels = height if is_layered else np.sign(height)
    whole = merged(len(points), pairs)
    count = np.bincount(whole)
    level = (np.bincount(whole, levels) / np.maximum(count, 1))[whole]
    level += np.where(count[whole] > 1, EDGE, 0.0) * (levels - level)
    out[:, 2] = level * ROOM * float(np.linalg.norm(np.ptp(out[:, :2], axis=0)))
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
