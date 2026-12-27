"""
A small cloth solver: points that keep their distances, bend a little, and are pushed by pressure.

Points that a seam holds together are one point here, so a seam never opens or snaps.
"""

import numpy as np

from poses import Indices, Points


class Cloth:
    """
    Pieces of cloth with their flat shapes, sewn at some pairs of points.
    """

    def __init__(self, rest: Points, faces: Indices, pairs: Indices) -> None:
        """
        `rest` has the pieces flat, and `pairs` are held together.
        """
        self.count = len(rest)
        self.faces = faces
        sides = np.concatenate([faces[:, [0, 1]], faces[:, [1, 2]], faces[:, [2, 0]]])
        edges = np.unique(np.sort(sides, axis=1), axis=0)
        self.edges = edges
        self.length = np.linalg.norm(rest[edges[:, 0]] - rest[edges[:, 1]], axis=1)
        across = _across(faces)
        self.across = across
        self.span = np.linalg.norm(rest[across[:, 0]] - rest[across[:, 1]], axis=1)
        self.point = merged(self.count, pairs)
        self.merged = int(self.point.max()) + 1
        a, b, c = (rest[faces[:, i]] for i in range(3))
        size = np.abs((b - a)[:, 0] * (c - a)[:, 1] - (b - a)[:, 1] * (c - a)[:, 0]) / 2
        mass = np.zeros(self.merged)
        for i in range(3):
            np.add.at(mass, self.point[faces[:, i]], size / 3)
        self.weight = 1.0 / np.maximum(mass, 1e-9) * float(np.median(mass))

    def run(
        self,
        start: Points,
        *,
        frames: int,
        push: float,
        bend: float = 0.02,
        pull: Indices | None = None,
        firm: Indices | None = None,
        rounds: int = 30,
        is_flat: bool = False,
    ) -> list[Points]:
        """
        The points after each frame. `push` is how far pressure moves a free point in a frame.

        The pairs in `pull` come together over the first two thirds of the frames. Flat work stays
        in the plane.
        """
        members = np.bincount(self.point, minlength=self.merged)[:, None]
        at = np.zeros((self.merged, 3))
        np.add.at(at, self.point, start)
        at /= members
        speed = np.zeros_like(at)
        edges, across = self.point[self.edges], self.point[self.across]
        faces = self.point[self.faces]
        walls = np.ones(len(faces), dtype=bool)
        if firm is not None:
            walls = ~np.isin(self.faces, firm).any(axis=1)
        pulled = None if pull is None else self.point[pull]
        apart = (
            None if pulled is None else np.linalg.norm(at[pulled[:, 0]] - at[pulled[:, 1]], axis=1)
        )
        out = []
        for frame in range(1, frames + 1):
            before = at.copy()
            at = at + 0.86 * speed + push * vertex_normals(at, faces[walls])
            share = min(1.0, frame / (0.67 * frames))
            for _ in range(rounds):
                self._keep(at, edges, self.length, 1.0)
                if len(across):
                    self._keep(at, across, self.span, bend)
                if pulled is not None and apart is not None:
                    self._keep(at, pulled, apart * (1 - share), 1.0)
            if is_flat:
                at[:, 2] = before[:, 2]
            speed = at - before
            limit = 6 * max(push, 0.1 * float(np.median(self.length)))
            fast = np.linalg.norm(speed, axis=1)[:, None]
            speed = speed * np.minimum(1.0, limit / np.maximum(fast, 1e-12))
            out.append(at[self.point])
        return out

    def _keep(self, at: Points, pairs: Indices, length: Points, stiff: float) -> None:
        """
        Move each pair toward its distance. Every point takes the mean of what its pairs ask for.
        """
        a, b = pairs[:, 0], pairs[:, 1]
        way = at[b] - at[a]
        now = np.linalg.norm(way, axis=1)
        off = now - length
        weight = self.weight[a] + self.weight[b]
        step = (stiff * off / np.maximum(now, 1e-9) / weight)[:, None] * way
        change = np.zeros_like(at)
        for i in range(3):
            change[:, i] = np.bincount(a, step[:, i] * self.weight[a], len(at)) - np.bincount(
                b, step[:, i] * self.weight[b], len(at)
            )
        count = np.bincount(a, minlength=len(at)) + np.bincount(b, minlength=len(at))
        at += 1.6 * change / np.maximum(count, 1)[:, None]


def vertex_normals(at: Points, faces: Indices) -> Points:
    """
    The direction in which each point looks, from the triangles around it.
    """
    a, b, c = (at[faces[:, i]] for i in range(3))
    normal = np.cross(b - a, c - a)
    whole = np.zeros_like(at)
    for i in range(3):
        for j in range(3):
            whole[:, j] += np.bincount(faces[:, i], normal[:, j], len(at))
    return whole / np.maximum(np.linalg.norm(whole, axis=1), 1e-15)[:, None]


def neighbors(faces: Indices) -> Indices:
    """
    Every two triangles that share a side, by their places in the list.
    """
    sides = np.concatenate([faces[:, [0, 1]], faces[:, [1, 2]], faces[:, [2, 0]]])
    own = np.tile(np.arange(len(faces)), 3)
    key = np.sort(sides, axis=1)
    order = np.lexsort((key[:, 1], key[:, 0]))
    key, own = key[order], own[order]
    same = (key[1:] == key[:-1]).all(axis=1)
    return np.column_stack([own[:-1][same], own[1:][same]])


def _across(faces: Indices) -> Indices:
    """
    The two outer corners of every two triangles that share a side.
    """
    pairs = faces[neighbors(faces)]
    first, second = pairs[:, 0], pairs[:, 1]
    is_shared = (first[:, :, None] == second[:, None, :]).any(axis=2)
    other = (second[:, :, None] == first[:, None, :]).any(axis=2)
    rows = np.arange(len(pairs))
    return np.column_stack(
        [first[rows, np.argmin(is_shared, axis=1)], second[rows, np.argmin(other, axis=1)]]
    )


def merged(count: int, pairs: Indices) -> Indices:
    """
    A number for each point, the same for all that are held together.
    """
    name = np.arange(count)
    while len(pairs):
        low = np.minimum(name[pairs[:, 0]], name[pairs[:, 1]])
        after = name.copy()
        np.minimum.at(after, pairs[:, 0], low)
        np.minimum.at(after, pairs[:, 1], low)
        after = after[after]
        if (after == name).all():
            break
        name = after
    return np.unique(name, return_inverse=True)[1]
