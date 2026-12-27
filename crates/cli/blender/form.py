"""
The shape of a closed form, such as a toy, from its flat pieces and the seams that will join them.

It is found in one go. Distances along the cloth say roughly where every point is in space, and
then the cloth is blown up until its triangles have their sizes.
"""

import numpy as np

from cloth import Cloth, merged
from poses import Indices, Points
from work import Work

# So many places say how far everything is from everything else.
LANDMARKS = 90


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
    sewn = np.concatenate([outer(work, seam).ravel() for seam in work.scene["seams"]])
    return all(np.isin(work.parts[part].ring, sewn).all() for part in parts)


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
