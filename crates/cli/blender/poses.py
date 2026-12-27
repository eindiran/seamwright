"""
Rigid placements of flat pieces: next to each other, on each other, and folded over a line.

Lengths are in meters. A piece lies with its right side up when its points run counterclockwise.
"""

import math
from collections.abc import Callable
from dataclasses import dataclass

import numpy as np
from numpy.typing import NDArray

Points = NDArray[np.float64]
Indices = NDArray[np.int64]
Mask = NDArray[np.bool_]


@dataclass(frozen=True)
class Placement:
    """
    A rotation and a shift in space.
    """

    turn: Points
    shift: Points

    def of(self, points: Points) -> Points:
        """
        Where some points go.
        """
        return points @ self.turn.T + self.shift


def fit(src: Points, dst: Points, *, flip: bool) -> tuple[Placement, float]:
    """
    Lay some points on others within the plane, turned over or not. Also returns the largest miss.
    """
    a, b = src[:, :2].mean(axis=0), dst[:, :2].mean(axis=0)
    p, q = src[:, :2] - a, dst[:, :2] - b
    if flip:
        p = p * (-1.0, 1.0)
    angle = math.atan2(float((p[:, 0] * q[:, 1] - p[:, 1] * q[:, 0]).sum()), float((p * q).sum()))
    cos, sin = math.cos(angle), math.sin(angle)
    turn = np.array([[cos, -sin, 0.0], [sin, cos, 0.0], [0.0, 0.0, 1.0]])
    if flip:
        turn = turn @ np.diag([-1.0, 1.0, -1.0])
    shift = np.append(b, 0.0) - turn @ np.append(a, 0.0)
    shift[2] = 0.0
    placed = Placement(turn, shift)
    miss = np.linalg.norm(placed.of(src)[:, :2] - dst[:, :2], axis=1).max()
    return placed, float(miss)


def carry(start: Points, end: Points, hinge: Points | None = None) -> Callable[[float], Points]:
    """
    A stiff piece on its way from one place to another. The hinge, in both places, moves straight.
    """
    placed = fit_space(start, end)
    axis, angle = axis_of(placed.turn)
    first = start.mean(axis=0) if hinge is None else hinge
    last = placed.of(first[None])[0]

    def at(share: float) -> Points:
        turned = (start - first) @ about(axis, angle * share).T
        return turned + first + (last - first) * share

    # A half turn can go over the table or under it.
    if (
        angle > math.pi / 2
        and at(0.5)[:, 2].mean() < (start[:, 2].mean() + end[:, 2].mean()) / 2 - 1e-6
    ):
        angle -= 2 * math.pi
    return at


def fit_space(src: Points, dst: Points) -> Placement:
    """
    The rotation and shift in space that lay some points closest to others.
    """
    a, b = src.mean(axis=0), dst.mean(axis=0)
    u, _, v = np.linalg.svd((src - a).T @ (dst - b))
    turn = v.T @ np.diag([1.0, 1.0, float(np.sign(np.linalg.det(v.T @ u.T)))]) @ u.T
    return Placement(turn, b - turn @ a)


def axis_of(turn: Points) -> tuple[Points, float]:
    """
    The axis and the angle of a rotation.
    """
    angle = math.acos(max(-1.0, min(1.0, (float(np.trace(turn)) - 1.0) / 2.0)))
    if angle < 1e-6:
        return np.array([0.0, 0.0, 1.0]), 0.0
    if angle > math.pi - 1e-4:
        # The columns of turn + 1 all lie along the axis of a half turn.
        whole = turn + np.eye(3)
        column = whole[:, int(np.argmax(np.linalg.norm(whole, axis=0)))]
        return column / np.linalg.norm(column), angle
    skew = np.array([turn[2, 1] - turn[1, 2], turn[0, 2] - turn[2, 0], turn[1, 0] - turn[0, 1]])
    return skew / np.linalg.norm(skew), angle


def about(axis: Points, angle: float) -> Points:
    """
    The rotation by an angle about a unit axis.
    """
    x, y, z = axis
    cross = np.array([[0.0, -z, y], [z, 0.0, -x], [-y, x, 0.0]])
    return np.eye(3) + math.sin(angle) * cross + (1 - math.cos(angle)) * (cross @ cross)


@dataclass(frozen=True)
class Fold:
    """
    A line in the plane, and the side of it that is folded over.
    """

    origin: Points
    normal: Points

    def apply(self, points: Points, share: float, lift: float, snap: float = 0.0) -> Points:
        """
        The side that the normal points to, turned over the line by a share of a half turn.

        Points that are closer to the line than `snap` move onto it, so that the edge is straight.
        """
        away = (points[:, :2] - self.origin) @ self.normal
        near = np.abs(away) < snap
        points = points.copy()
        points[near, :2] -= np.outer(away[near] * min(1.0, 3 * share), self.normal)
        away = (points[:, :2] - self.origin) @ self.normal
        angle = math.pi * share
        out = points.copy()
        over = away > 0
        height = points[over, 2]
        reach = away[over] * math.cos(angle) - height * math.sin(angle)
        out[over, :2] += np.outer(reach - away[over], self.normal)
        out[over, 2] = away[over] * math.sin(angle) + height * math.cos(angle) + lift * share
        return out


def fold_between(a: Points, b: Points, toward: Points) -> tuple[Fold, float]:
    """
    The fold that lays the points b on the points a, and how far they miss at most.

    `toward` decides the direction when every pair lies on the line itself.
    """
    apart = b[:, :2] - a[:, :2]
    middle = (a[:, :2] + b[:, :2]) / 2
    normal = apart.sum(axis=0)
    if np.linalg.norm(normal) < 1e-9:
        normal = toward[:2] - middle.mean(axis=0)
    normal = normal / max(float(np.linalg.norm(normal)), 1e-12)
    fold = Fold(middle.mean(axis=0), normal)
    folded = fold.apply(np.column_stack([b[:, :2], np.zeros(len(b))]), 1.0, 0.0)
    miss = np.linalg.norm(folded[:, :2] - a[:, :2], axis=1).max()
    return fold, float(miss)


def wrapped(rest: Points, seam: Points, rim: Points, away: Points) -> Points:
    """
    A flat band bent around a rim, and standing up from it in the direction `away`.

    `seam` is the straight line on the flat band that meets the points of `rim`. What reaches
    beyond its ends goes straight on.
    """
    way = seam[-1] - seam[0]
    way = way / np.linalg.norm(way)
    along, first = np.unique(((seam - seam[0]) @ way).round(9), return_index=True)
    line = rim[first]
    here = (rest - seam[0]) @ way
    out = np.column_stack([np.interp(here, along, line[:, i]) for i in range(3)])
    for end, before, over in (
        (0, 1, np.minimum(here - along[0], 0.0)),
        (-1, -2, np.maximum(here - along[-1], 0.0)),
    ):
        slope = (line[end] - line[before]) / (along[end] - along[before])
        out += np.outer(over, slope / max(float(np.linalg.norm(slope)), 1e-12))
    beside = np.abs((rest - seam[0]) @ np.array([-way[1], way[0]]))
    return out + np.outer(beside, away)


def closed(points: Points, one: Points, other: Points) -> Points:
    """
    An open bag whose rim is closed flat, as by a zip.

    `one` and `other` are the two sides of the rim, with the points that meet at the same places.
    The rim keeps its height, such as that of an arch. The bag below follows it less the deeper it
    is.
    """
    middle = (one + other) / 2
    way = middle[-1] - middle[0]
    way = way / np.linalg.norm(way)
    across = (one - other).sum(axis=0)
    across -= way * float(across @ way)
    across /= np.linalg.norm(across)
    # What a step along the rim does not climb, it goes to the side.
    steps = (np.linalg.norm(np.diff(side, axis=0), axis=1) for side in (one, other))
    climbs = np.diff(middle @ np.cross(way, across))
    aside = np.sqrt(np.maximum((sum(steps) / 2) ** 2 - climbs**2, 0.0))
    along = np.concatenate([[0.0], np.cumsum(aside)])
    # The bag is a little narrower than its cloth, because it is filled with air.
    along *= min(1.0, float(np.ptp(points @ way)) / along[-1])
    center = middle.mean(axis=0)
    line = middle + np.outer(along - along[-1] / 2 - (middle - center) @ way, way)
    rim, shift = np.concatenate([one, other]), np.concatenate([line - one, line - other])
    shift -= np.outer(shift @ across, across)
    away = np.linalg.norm(points[:, None] - rim[None], axis=2)
    nearest = away.argmin(axis=1)
    depth = away[np.arange(len(points)), nearest]
    share = np.clip(1 - depth / (0.8 * depth.max()), 0, 1)
    share = share * share * (3 - 2 * share)
    moved = points + shift[nearest] * share[:, None]
    # Toward the middle, each point moves by a share of its own distance, so that no side passes the
    # other one.
    beside = (points - center) @ across
    return moved - np.outer(beside * share, across)


def through(
    points: Points, depth: Points, opening: Points, axis: Points, share: float, *, end: float = 1.0
) -> Points:
    """
    Work on its way right side out: what lies deepest goes first, through the opening.

    `depth` is 1 at the deepest point and 0 at the opening. The end is the mirror image of the
    start, narrower or wider by the share `end`.
    """
    late = 0.55
    begin = (1.0 - depth) * late
    done = np.clip((share - begin) / (1.0 - late), 0.0, 1.0)
    done = done * done * (3.0 - 2.0 * done)
    along = (points - opening) @ axis
    side = points - np.outer(along, axis) - opening
    # Narrower while it passes the rest of the work.
    narrow = 1.0 - 0.45 * np.sin(math.pi * done) + (end - 1.0) * done
    return opening + side * narrow[:, None] + np.outer(along * (1.0 - (1.0 + end) * done), axis)


def loop(start: Points, end: Points, inward: Points, length: float) -> Points:
    """
    A line of a given length from one place to another, that bends toward one side.
    """
    t = np.linspace(0, 1, 200)[:, None]
    low, high = 0.0, length
    line = start + (end - start) * t
    for _ in range(30):
        deep = (low + high) / 2
        line = (
            start
            + (end - start) * (t - 0.6 * np.sin(2 * math.pi * t) / (2 * math.pi))
            + inward * deep * np.sin(math.pi * t) ** 0.7
        )
        if np.linalg.norm(np.diff(line, axis=0), axis=1).sum() < length:
            low = deep
        else:
            high = deep
    return line


def ease_in_out(share: float) -> float:
    """
    Start and stop softly.
    """
    return share * share * (3.0 - 2.0 * share)
