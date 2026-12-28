"""
Work with one piece on its one side and several on the other, which lie over each other in places: a
cushion whose back is two flaps, or a roll with a pocket on its lining.
"""

from dataclasses import dataclass

import numpy as np

from cloth import Cloth, vertex_normals
from form import EDGE, ROOM, SAME
from poses import Indices, Points, fit
from work import Rider, Rows, Work, inside

# So much of the base may stay bare, where the edges of the covers do not quite meet.
BARE = 0.03
# An edge that lies over another cover by less than this share of the base is only a seam.
OVERLAP = 0.02
# The seams of a cover reach over this share of its width and of its height.
HELD = 0.3
# So many places of the base say whether it is covered.
SOME = 300


@dataclass
class Covers:
    """
    The covers of a base, each with the places of its points on the base, and with the number of its
    sheet, counted from the base. They are given for the right side out and for the inside out.
    """

    base: int
    places: dict[int, Rider]
    out: dict[int, int]
    into: dict[int, int]

    @property
    def parts(self) -> list[int]:
        """
        All pieces.
        """
        return sorted([self.base, *self.places])

    def form(self, work: Work, *, is_full: bool, is_out: bool) -> Points:
        """
        Where the points of all pieces are, with their right sides out: flat, or around a filling.
        """
        mine = work.parts[self.base].points
        top, below = _pillow(work, self.base) if is_full else _sheets(work, self.base)
        faces = work.parts[self.base].faces
        size = float(np.linalg.norm(np.ptp(work.rest[mine], axis=0)))
        at = np.zeros_like(work.at)
        at[mine] = below
        normal = -vertex_normals(at, faces)
        near = np.zeros(len(at), dtype=bool)
        near[work.parts[self.base].ring] = True
        count = self.out if is_out else self.into
        done = np.zeros_like(at)
        for part, places in self.places.items():
            points = work.parts[part].points
            shares = places.shares[:, :, None]
            lies = (shares * at[places.corners]).sum(axis=1)
            # All sheets meet at the seams.
            at_edge = (places.shares * near[places.corners]).sum(axis=1) > 1 - EDGE
            room = ROOM * size * (count[part] - 1) * np.where(at_edge, EDGE, 1.0)
            away = (shares * normal[places.corners]).sum(axis=1)
            done[points] = lies + room[:, None] * away
        done[mine] = top
        return done[work.points_of(self.parts)]


def covers(work: Work, part: int) -> Covers | None:
    """
    The covers that a piece belongs to, or is the base of. `None` for other work.
    """
    found, todo, rows = {part}, [part], {}
    for seam, data in work.scene["seams"].items():
        rows[seam] = work.rows(seam)
        owner = set(work.owner[rows[seam].points].ravel().tolist())
        if part in owner and (data["zip"] or data["kind"] in ("dart", "pleat")):
            return None
    links = [set(work.owner[r.points].ravel().tolist()) for r in rows.values()]
    while todo:
        here = todo.pop()
        new = {other for link in links if here in link for other in link} - found
        todo += new
        found |= new
    if len(found) < 3 or any(work.parts[i].kind for i in found):
        return None
    area = {i: float(np.ptp(work.rest[work.parts[i].points], axis=0).prod()) for i in found}
    for base in sorted(found, key=lambda i: -area[i])[:2]:
        done = _around(work, base, sorted(found - {base}), list(rows.values()))
        if done:
            return done
    return None


def _around(work: Work, base: int, others: list[int], rows: list[Rows]) -> Covers | None:
    """
    The other pieces as covers of a base, when each of them lies on it and they leave nothing bare.
    """
    ring = work.parts[base].ring
    if not np.isin(ring, np.concatenate([row.points.ravel() for row in rows])).all():
        return None
    # With the right sides out, and before the work is turned.
    count = dict.fromkeys(others, 1), dict.fromkeys(others, 1)
    pairs: dict[int, list[Indices]] = {part: [] for part in others}
    for row in rows:
        owner = work.owner[row.points]
        columns = np.flatnonzero((owner == base).any(axis=0)).tolist()
        over = [c for c in range(owner.shape[1]) if c not in columns]
        if len(columns) != 1 or any(row.flips[c] == row.flips[columns[0]] for c in over):
            return None
        own = columns[0]
        # With right sides together, what is next to the base is outside once the work is turned.
        is_inside_out = all((own < c) == (not row.flips[own]) for c in over)
        for c in over:
            here = owner[:, own] == base
            near = abs(c - own)
            far = len(over) + 1 - near
            levels = (far, near) if is_inside_out else (near, far)
            for part in np.unique(owner[here, c]).tolist():
                pairs[part].append(row.points[here & (owner[:, c] == part)][:, [c, own]])
                for known, level in zip(count, levels, strict=True):
                    known[part] = max(known[part], level)
    found = {part: _place(work, base, part, pairs[part]) for part in others}
    places = {part: place for part, place in found.items() if place}
    if len(places) < len(others) or not _is_covered(work, base, places):
        return None
    return Covers(base, places, *count)


def _place(work: Work, base: int, part: int, pairs: list[Indices]) -> Rider | None:
    """
    Where the points of a cover are on the base, by the seams that hold both.
    """
    drawn = np.column_stack([work.rest, np.zeros(len(work.rest))])
    both = np.concatenate([np.zeros((0, 2), dtype=np.int64), *pairs])
    if len(both) < 3:
        return None
    # What hangs on one edge, such as spikes, stands out of the work.
    held, own = (np.ptp(work.rest[of], axis=0) for of in (both[:, 0], work.parts[part].points))
    if (held < HELD * own).any():
        return None
    lay, miss = fit(drawn[both[:, 0]], drawn[both[:, 1]], flip=True)
    size = float(np.linalg.norm(np.ptp(work.rest[work.parts[base].points], axis=0)))
    place = work.on(base, lay.of(drawn[work.parts[part].points])[:, :2])
    return place if miss < SAME * size and place.shares.min() > -1.0 else None


def _is_covered(work: Work, base: int, places: dict[int, Rider]) -> bool:
    """
    Whether the covers leave nothing bare, and lie over each other somewhere.
    """
    points = work.parts[base].points
    some = np.unique(np.linspace(0, len(points) - 1, min(len(points), SOME)).astype(int))
    middle = work.rest[points].mean(axis=0)
    looked = middle + 0.98 * (work.rest[points[some]] - middle)
    seen = np.zeros(len(some))
    for part, place in places.items():
        where = (place.shares[:, :, None] * work.rest[place.corners]).sum(axis=1)
        ring = where[np.searchsorted(work.parts[part].points, work.parts[part].ring)]
        seen += [inside(p, ring) for p in looked]
    return bool((seen == 0).mean() < BARE and (seen > 1).mean() > OVERLAP)


def _sheets(work: Work, base: int) -> tuple[Points, Points]:
    """
    A piece, and a copy of it turned over below it, both flat and at one place along the edges.
    """
    points = work.parts[base].points
    size = float(np.linalg.norm(np.ptp(work.rest[points], axis=0)))
    high = np.where(np.isin(points, work.parts[base].ring), EDGE, 1.0) * ROOM * size
    return tuple(np.column_stack([work.rest[points], side * high]) for side in (1.0, -1.0))


def _pillow(work: Work, base: int) -> tuple[Points, Points]:
    """
    The same two with air between them.
    """
    points = work.parts[base].points
    count = len(points)
    index = np.full(len(work.rest), -1)
    index[points] = np.arange(count)
    faces, ring = index[work.parts[base].faces], index[work.parts[base].ring]
    rest = work.rest[points]
    size = float(np.linalg.norm(np.ptp(rest, axis=0)))
    both = np.concatenate([faces, faces[:, ::-1] + count])
    cloth = Cloth(np.concatenate([rest, rest]), both, np.column_stack([ring, ring + count]))
    start = np.concatenate(_sheets(work, base))
    first = cloth.run(start, frames=40, push=0.0004 * size, bend=0.05)[-1]
    done = cloth.run(first, frames=60, push=0.0012 * size)[-1]
    return done[:count], done[count:]
