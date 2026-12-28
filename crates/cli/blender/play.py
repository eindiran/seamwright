"""
Moves the work and collects frames: how parts come to the table, lie on each other, and stand up.
"""

import math
from collections.abc import Callable
from dataclasses import replace
from itertools import combinations

import numpy as np
from mathutils import Vector
from mathutils.bvhtree import BVHTree

from cloth import Cloth, neighbors
from form import FLAT
from poses import Indices, Mask, Points, about, carry, ease_in_out, fit, fold_between
from stage import Frame, Line
from work import MM, Rows, Work

FLAT_LOOK = (0.98, 0.12)
# Work on the table that is so many times as long as wide is seen from its long side, until it is
# shorter than the second number says.
LONG, SHORT = 3.0, 2.0
# From where a body is seen, when nothing asks for another side.
SOLID_RISE, SOLID_TURN = 0.32, -0.55
# How far pressure moves a free point in one frame, as a share of the size of the work.
PUSH = 0.0008
# Seam lines that are closer than this share of the work's size lie on each other.
CLOSE = 0.03
# A piece lies with its right side up when it is off by less than this. Eased seams bend it a bit,
# and one that is turned over is off by more than half of its size.
LIES = 0.15
# Cloth that is stretched or squeezed by more than this did not settle.
STRAINED = 0.3
# A body has hardly any sharp folds. In crumpled cloth, more triangles than this lie on each other.
CRUMPLED = 0.006
# One piece can have more where it is eased, such as the head of a sleeve. So few triangles are no
# sign of that yet, however small the piece is.
PIECE_CRUMPLED = 0.02
FEW = 5
# A band stands up where its free edge is this far from the seam, as a share of its width, and lies
# down below the other share. It is twisted when more than a few places lie down while others stand.
STANDS, LIES_DOWN, PLACES = 0.5, 0.2, 0.05

# A seam is open when a tenth of it is apart by more than this share of the work's size. Cloth goes
# through other cloth when so many triangles of a piece do, and more than the other share.
OPEN, CUT_FACES, CUT = 0.045, 20, 0.08

# The number of the view after the last step.
FINISHED = -1

Way = Callable[[float], Points]
Flaps = dict[tuple[int, int], float]


class InOnePlace(str):
    """
    A doubt about one place of the work, while the rest of it may be right.
    """

    __slots__ = ()


class Play:
    """
    The work on the table, and everything that was seen of it.
    """

    def __init__(self, work: Work) -> None:
        """
        Nothing is on the table yet.
        """
        self.work = work
        self.frames: list[Frame] = []
        self.pictures: dict[int, int] = {}
        # Frames that the film shows for so many more, so that the text can be read.
        self.holds: dict[int, int] = {}
        self.step = 0
        self.shown: list[int] = []
        self.lines: dict[int, list[Line]] = {}
        self.bands: dict[int, list[tuple[Indices, float, str]]] = {}
        self.folded: Flaps = {}
        self.glow: list[Indices] = []
        # What cannot be spread flat any more, what of it stands up as a body, and what stays as it
        # is folded.
        self.tube: set[int] = set()
        self.solid: set[int] = set()
        self.fixed: set[int] = set()
        # Which way pressure pushes a form open: -1 while it is inside out.
        self.outward: dict[int, float] = {}
        # What was turned right side out, so that its seams are not seen.
        self.outside: set[int] = set()
        # Where the parts lay before they stood up.
        self.lying: dict[int, Points] = {}
        # Other views, of the finished work and of what a seam covers, which are not in the film.
        self.views: dict[str, Frame] = {}
        self.is_long = False
        self.stand, self.rise, self.turn = 0.0, SOLID_RISE, SOLID_TURN
        self.home = SOLID_TURN

    # What the camera sees.

    def snap(self, extra: list[Line] | None = None) -> None:
        """
        Add a frame of the work as it is.
        """
        self.work.follow()
        if not self.shown:
            return
        # Batting is inside, once the work is closed or turned.
        is_inside = self.stand > 0.5 or self.outside & set(self.shown)
        hidden = self.fillings() if is_inside else set()
        seen = [i for i in self.shown if i not in hidden] or list(self.shown)
        lines = [
            line
            for part in seen
            for line in self.lines.get(part, [])
            if part not in self.outside or not line.is_hidden
        ]
        solid = self.rise, self.turn
        flat = FLAT_LOOK[0], FLAT_LOOK[1] + (math.pi / 2 if self._lies_long(seen) else 0.0)
        rise, turn = (a + (b - a) * self.stand for a, b in zip(flat, solid, strict=True))
        at = self.work.at @ about(np.array([1.0, 0.0, 0.0]), math.pi / 2 * self.stand).T
        self.frames.append(
            Frame(
                at,
                seen,
                lines + (extra or []),
                dict(self.folded),
                self.step,
                (rise, turn),
                list(self.glow),
                [band for part in seen for band in self.bands.get(part, [])],
            )
        )

    def _lies_long(self, seen: list[int]) -> bool:
        """
        Whether what lies on the table is long and upright, and would be small in the picture.
        """
        work = self.work
        pieces = [i for i in seen if not work.parts[i].kind]
        if pieces and self.stand < 0.5:
            wide, high = np.ptp(work.at[work.points_of(pieces)][:, :2], axis=0)
            self.is_long = bool(high > (SHORT if self.is_long else LONG) * wide)
        return self.is_long

    def fillings(self) -> set[int]:
        """
        Batting and the like, which nobody sees in the end.
        """
        pieces = self.work.scene["pieces"]
        return {i for i, piece in enumerate(pieces) if piece["is_filling"]}

    def wait(self, frames: int) -> None:
        """
        Hold still.
        """
        for _ in range(frames):
            self.snap()

    def picture(self) -> None:
        """
        The last frame is the one that shows the step best.
        """
        self.pictures[self.step] = len(self.frames) - 1

    def move(
        self,
        ways: dict[int, Way],
        frames: int,
        *,
        stand: float | None = None,
        flaps: Flaps | None = None,
        turn: float | None = None,
        best: float | None = None,
    ) -> None:
        """
        Move some parts along their ways, and the camera and the allowances along with them.

        `best` is the share of the way at which the picture of the step is taken.
        """
        first, begin, before = self.stand, self._flaps_now(flaps), self.turn
        for i in range(1, frames + 1):
            share = ease_in_out(i / frames)
            for part, way in ways.items():
                self.work.at[self.work.parts[part].points] = way(share)
            if stand is not None:
                self.stand = first + (stand - first) * share
            if turn is not None:
                self.turn = before + (turn - before) * share
            for key, goal in (flaps or {}).items():
                self.folded[key] = begin[key] + (goal - begin[key]) * share
            self.snap()
            if best is not None and i == round(best * frames):
                self.picture()

    def _flaps_now(self, flaps: Flaps | None) -> Flaps:
        return {key: min(1.0, self.folded.get(key, 0.0)) for key in flaps or {}}

    def go(
        self,
        parts: list[int],
        goal: Points,
        frames: int,
        *,
        flaps: Flaps | None = None,
        best: float | None = None,
    ) -> None:
        """
        Move some parts to where another set of positions has them. Each turns on its hinge.
        """
        work, ways = self.work, {}
        pairs = work.pairs()
        for part in parts:
            points = work.parts[part].points
            here = pairs[(work.owner[pairs] == part).any(axis=1)]
            held = np.unique(here[work.owner[here] == part]) if len(here) else points
            ways[part] = carry(work.at[points].copy(), goal[points], work.at[held].mean(axis=0))
        self.move(ways, frames, flaps=flaps, best=best)
        # What is not stiff, such as an eased sleeve, takes its last shape now.
        points = work.points_of(parts)
        work.at[points] = goal[points]

    # Poses.

    def laid(self, group: list[int], *, right_side_up: bool = True) -> tuple[Points, float]:
        """
        Some parts spread flat and upright, where they are now, and the widest gap in their seams.
        """
        work = self.work
        flat, apart = work.flat(group, self._resting(group) if right_side_up else None)
        points = work.points_of(group)
        if not right_side_up:
            flat[points] = flat[points] * (-1.0, 1.0, -1.0)
        now, then = _middle(work.at[points]), _middle(flat[points])
        flat[points] += (now - then) * (1.0, 1.0, 0.0)
        flat[points, 2] -= flat[points, 2].min()
        return flat, apart

    def _resting(self, group: list[int]) -> int | None:
        """
        The largest piece that lies upright with its right side up already. It can stay there.
        """
        work = self.work
        found: list[int] = []
        for part in group:
            points = work.parts[part].points
            rest = np.column_stack([work.rest[points], np.zeros(len(points))])
            lay, miss = fit(rest, work.at[points], flip=False)
            if (
                not work.parts[part].kind
                and miss < LIES * work.size([part])
                and lay.turn[1, 1] > 0.9
            ):
                found.append(part)
        return max(found, key=lambda part: work.size([part]), default=None)

    def is_flat(self, group: list[int]) -> bool:
        """
        True when some parts can be spread flat.
        """
        if set(group) & (self.tube | self.fixed):
            return False
        return self.laid(group)[1] < FLAT * self.work.size(group)

    def gap(self) -> float:
        """
        The distance between layers that lie on each other.
        """
        return max(0.0012, 0.005 * self.work.size(self.shown))

    def enter(self, groups: list[list[int]]) -> None:
        """
        Bring what a step needs to the table, side by side, and put the rest away.
        """
        work = self.work
        parts = [part for group in groups for part in group]
        new = [group for group in groups if not set(group) & set(self.shown)]
        is_solid = any(part in self.solid for part in parts)
        self.shown = [part for part in self.shown if part in parts]
        self.shown += [
            part for part in parts if part not in self.shown and not any(part in g for g in new)
        ]
        size = max(work.size(group) for group in groups)
        ways = {}
        for group in sorted(new, key=lambda g: -work.size(g)):
            points = work.points_of(group)
            low, high = work.at[points].min(axis=0), work.at[points].max(axis=0)
            goal = -(low + high) / 2
            if self.shown:
                there = work.at[work.points_of(self.shown)]
                goal[0] = there[:, 0].max() + 0.08 * size - low[0]
                goal[1] += (there[:, 1].min() + there[:, 1].max()) / 2
            goal[2] = -low[2] if not is_solid else goal[2]
            for part in group:
                here = work.parts[part].points
                ways[part] = slide(work.at[here] + goal, np.array([0.25, 0.0, 0.12]) * size)
            work.at[points] += goal
            self.shown += group
        stand = 1.0 if is_solid else 0.0
        if ways or stand != self.stand:
            self.move(ways, 12, stand=stand)
        self.wait(5)

    def fold(self, group: list[int], a: Indices, b: Indices) -> None:
        """
        Fold flat work so that the points b lie on the points a. The upright half stays there.
        """
        work = self.work
        points = work.points_of(group)
        middle = work.at[points].mean(axis=0)
        fold, _ = fold_between(work.at[a], work.at[b], middle)
        if self._upright(group, fold.origin, fold.normal) > 0:
            fold, _ = fold_between(work.at[b], work.at[a], middle)
        start = work.at[points].copy()
        # What is sewn onto a layer has its place between the two.
        riding = {int(work.owner[rider.points[0]]) for rider in work.riders}
        is_thick = any(work.parts[i].kind or i in riding for i in group)
        gap = self.gap() * (2.5 if is_thick else 1.0)
        for i in range(1, 29):
            work.at[points] = fold.apply(start, ease_in_out(i / 28), gap, 0.55 * work.step)
            self.snap()

    def _upright(self, group: list[int], origin: Points, normal: Points) -> float:
        """
        How much more of the upright pieces lies on the side that a normal points to.
        """
        work, more = self.work, 0.0
        for part in group:
            points = work.parts[part].points
            rest = np.column_stack([work.rest[points], np.zeros(len(points))])
            lay, _ = fit(rest, work.at[points], flip=False)
            up = float(lay.turn[1, 1])
            side = np.sign((work.at[points][:, :2] - origin) @ normal).sum()
            more += up * float(side)
        return more

    def simulate(
        self,
        group: list[int],
        frames: int,
        *,
        extra: Indices | None = None,
        pressure: float = 0.0,
        stand: float | None = None,
        flaps: Flaps | None = None,
        is_flat: bool = False,
    ) -> None:
        """
        Run the cloth for some frames, with the seams that are sewn. It pulls `extra` pairs shut.
        """
        work = self.work
        riding = {int(work.owner[r.points[0]]) for r in work.riders}
        group = [part for part in group if part not in riding]
        points = work.points_of(group)
        index = np.full(len(work.at), -1)
        index[points] = np.arange(len(points))
        pairs = work.pairs()
        pairs = index[pairs[np.isin(pairs, points).all(axis=1)]]
        firm = [index[work.parts[i].points] for i in group if work.parts[i].kind]
        cloth = Cloth(work.rest[points], index[work.faces_of(group)], pairs)
        sign = self.outward.get(next(p for p in group if not work.parts[p].kind), -1.0)
        states = cloth.run(
            work.at[points],
            frames=frames,
            push=sign * pressure * PUSH * work.size(group),
            pull=None if extra is None else index[extra],
            firm=np.concatenate(firm) if firm else None,
            is_flat=is_flat,
        )
        first, begin = self.stand, self._flaps_now(flaps)
        for i, state in enumerate(states, 1):
            share = ease_in_out(i / frames)
            work.at[points] = state
            if stand is not None:
                self.stand = first + (stand - first) * share
            for key, goal in (flaps or {}).items():
                self.folded[key] = begin[key] + (goal - begin[key]) * share
            self.snap()

    def inflate(self, group: list[int]) -> None:
        """
        Let a closed form stand up, so that it can be seen as a body.
        """
        for part in group:
            self.lying[part] = self.work.at[self.work.parts[part].points].copy()
        self.simulate(group, 26, pressure=1.0, stand=1.0, flaps=self.pressed(group))
        self.solid.update(group)
        self.tube.update(group)

    def lie_down(self, group: list[int]) -> None:
        """
        Flatten a body that was turned, to go on with it on the table.
        """
        work = self.work
        ways = {}
        for part in group:
            if part in self.lying:
                goal = self.lying[part] * (1.0, 1.0, -1.0)
                ways[part] = blend(work.at[work.parts[part].points].copy(), goal)
        low = min(way(1.0)[:, 2].min() for way in ways.values())
        ways = {part: blend(way(0.0), way(1.0) - (0.0, 0.0, low)) for part, way in ways.items()}
        self.move(ways, 24, stand=0.0)
        self.solid -= set(group)
        self.fixed.update(group)

    def face(self, points: Indices, most: float = 2.4) -> None:
        """
        Go around a body until some points of it are in front, but not further than to an angle.
        """
        if self.stand < 0.5:
            return
        work = self.work
        upright = work.at @ about(np.array([1.0, 0.0, 0.0]), math.pi / 2).T
        whole = upright[work.points_of(self.shown)]
        way = upright[points].mean(axis=0) - _middle(whole)
        turn = self.home
        if math.hypot(way[0], way[1]) > 0.035 * work.size(self.shown):
            turn = math.atan2(way[0], -way[1])
            turn = max(-most, min(most, 0.85 * turn))
        if abs(turn - self.turn) > 0.15:
            self.move({}, 14, turn=turn)

    def show_front(self) -> None:
        """
        Go around a body to its front, when a piece is named so.
        """
        front = [
            i
            for i in self.shown
            if "front" in self.work.parts[i].name and not self.work.parts[i].kind
        ]
        if front:
            self.face(self.work.points_of(front))
            self.home = self.turn

    def go_around(self, frames: int) -> None:
        """
        Show the finished work from all sides.
        """
        self.step = FINISHED
        if self.stand < 0.5:
            self.wait(frames // 2)
            self.picture()
            return
        last = self.frames[-1]
        self.views["side"] = replace(last, step=FINISHED, look=(0.22, 0.0))
        self.views["above"] = replace(last, step=FINISHED, look=(1.4, 0.0))
        begin = self.turn
        for i in range(1, frames + 1):
            self.turn = begin + 2 * math.pi * ease_in_out(i / frames)
            self.snap()
            if i == 1:
                self.picture()

    def sides_seen(self) -> dict[int, tuple[float, float]]:
        """
        How much of the right side and of the wrong side of each part is seen from around the work,
        or from above when it lies on the table. The inside of open work, which is seen through its
        opening, does not count.
        """
        work = self.work
        parts = [i for i in self.shown if i not in self.fillings()]
        faces, owner = (
            work.faces_of(parts),
            np.repeat(parts, [len(work.parts[i].faces) for i in parts]),
        )
        a, b, c = (work.at[faces[:, i]] for i in range(3))
        cross, middle = np.cross(b - a, c - a), (a + b + c) / 3
        cloth = BVHTree.FromPolygons(work.at.tolist(), faces.tolist())
        size, seen = work.size(parts), {part: np.zeros(2) for part in parts}
        some = np.unique(np.linspace(0, len(faces) - 1, min(len(faces), 1500)).astype(int))
        turns = np.linspace(0, 2 * math.pi, 12, endpoint=False)
        ways = [np.array([math.sin(turn), 0.25, math.cos(turn)]) for turn in turns]
        for way in ways if self.stand > 0.5 else [np.array([0.0, 0.0, 1.0])]:
            facing = cross[some] @ way
            for face, much in zip(some.tolist(), facing.tolist(), strict=True):
                away = 1e-3 * size * way
                if cloth.ray_cast(Vector(middle[face] + away), Vector(way))[0] is not None:
                    continue
                if much < 0 and self.stand > 0.5:
                    # Across from the inside of open work lies its other wall.
                    out = -cross[face] / max(float(np.linalg.norm(cross[face])), 1e-12)
                    start = Vector(middle[face] + 1e-3 * size * out)
                    if cloth.ray_cast(start, Vector(out))[0] is not None:
                        continue
                seen[int(owner[face])][0 if much > 0 else 1] += abs(much)
        return {part: (float(sides[0]), float(sides[1])) for part, sides in seen.items()}

    def doubt(self) -> str | None:
        """
        What is wrong with the work as it lies there, when the cloth did not settle.
        """
        work = self.work
        parts = [i for i in self.shown if not work.parts[i].kind]
        if not parts:
            return None
        # Each piece for itself: in a large work, a small one that is ruined hardly counts.
        for part in parts:
            found = self.doubt_of(part, is_body=self.stand > 0.5)
            if found:
                return found
        if self.stand > 0.5:
            if self.sharp_folds(work.faces_of(parts)).mean() > CRUMPLED:
                return "the cloth is crumpled"
            for seam in work.sewn:
                for part in parts:
                    if self.is_twisted(part, work.rows(seam)):
                        return f'"{work.parts[part].name}" is twisted'
        return self.doubt_of_seams()

    def doubt_of_seams(self) -> str | None:
        """
        What is wrong with the pieces that are shown together: a seam that is open, or cloth that
        goes through other cloth.
        """
        work = self.work
        hidden = self.fillings()
        parts = [i for i in self.shown if not work.parts[i].kind and i not in hidden]
        if len(parts) < 2:
            return None
        gap, seam = self.widest_gap(parts)
        if gap > OPEN * work.size(parts):
            return InOnePlace(f'seam "{seam}" is open by {gap / MM:.0f} mm')
        count, share, names = self.most_cut(parts)
        if count >= CUT_FACES and share > CUT:
            return InOnePlace(f'"{names[0]}" goes through "{names[1]}"')
        return None

    def widest_gap(self, parts: list[int]) -> tuple[float, str]:
        """
        How far the seam that is open most is open along a tenth of its length, and its name. On the
        table, layers may lie on each other.
        """
        work, found = self.work, (0.0, "")
        for seam in work.sewn:
            pairs = work.pairs([seam])
            pairs = pairs[np.isin(work.owner[pairs], parts).all(axis=1)]
            if len(pairs):
                apart = work.at[pairs[:, 0]] - work.at[pairs[:, 1]]
                if self.stand < 0.5:
                    apart = apart[:, :2]
                gap = float(np.percentile(np.linalg.norm(apart, axis=1), 90))
                found = max(found, (gap, seam))
        return found

    def most_cut(self, parts: list[int]) -> tuple[int, float, tuple[str, str]]:
        """
        The two pieces of which most triangles go through each other: how many of the smaller one,
        as a count and as a share, and their names. Triangles at a seam touch and do not count.
        """
        work = self.work
        at_seam = np.zeros(len(work.at), dtype=bool)
        at_seam[work.pairs().ravel()] = True
        places, trees = work.at.tolist(), {}
        for part in parts:
            faces = work.parts[part].faces
            faces = faces[~at_seam[faces].any(axis=1)]
            if len(faces):
                trees[part] = BVHTree.FromPolygons(places, faces.tolist()), len(faces)
        found = (0, 0.0, ("", ""))
        for a, b in combinations(trees, 2):
            hits = trees[a][0].overlap(trees[b][0])
            count = min(len({hit[i] for hit in hits}) for i in (0, 1))
            share = count / min(trees[a][1], trees[b][1])
            found = max(found, (count, share, (work.parts[a].name, work.parts[b].name)))
        return found

    def doubt_of(self, part: int, *, is_body: bool) -> str | None:
        """
        What is wrong with the cloth of one piece, which has more folds when it lies on the table.
        """
        work = self.work
        name, faces = work.parts[part].name, work.parts[part].faces
        sides = np.concatenate([faces[:, [0, 1]], faces[:, [1, 2]]])
        flat = np.linalg.norm(work.rest[sides[:, 0]] - work.rest[sides[:, 1]], axis=1)
        now = np.linalg.norm(work.at[sides[:, 0]] - work.at[sides[:, 1]], axis=1)
        strain = float(np.percentile(np.abs(now / flat - 1), 90))
        if strain > STRAINED:
            return f'"{name}" is stretched or squeezed by {100 * strain:.0f} percent'
        if is_body:
            folds = self.sharp_folds(faces)
            if folds.sum() >= FEW and folds.mean() > PIECE_CRUMPLED:
                return f'"{name}" is crumpled'
        return None

    def is_twisted(self, part: int, rows: Rows) -> bool:
        """
        True when a band stands up from its seam in some places, and is folded back in others.
        """
        work = self.work
        is_mine = work.owner[rows.points] == part
        both = is_mine.any(axis=1) & ~is_mine.all(axis=1)
        if both.sum() < FEW:
            return False
        mine = rows.points[both, np.argmax(is_mine[both], axis=1)]
        other = rows.points[both, np.argmin(is_mine[both], axis=1)]
        if not self._is_strip(mine):
            return False
        points, line = work.parts[part].points, work.rest[mine]
        way = (line[-1] - line[0]) / np.linalg.norm(line[-1] - line[0])
        along, places = (work.rest[points] - line[0]) @ way, (line - line[0]) @ way
        beside = np.abs((work.rest[points] - line[0]) @ np.array([-way[1], way[0]]))
        wide = float(beside.max())
        if wide > 0.35 * np.ptp(places):
            return False
        edge = np.flatnonzero(beside > 0.99 * wide)
        if np.ptp(along[edge]) < 0.9 * np.ptp(places):
            return False
        across = points[edge[np.argmin(np.abs(along[edge] - places[:, None]), axis=1)]]
        # An edge that is sewn as well does not stand up, such as that of the side of a box.
        if np.isin(across, work.pairs(list(work.sewn))).mean() > 0.1:
            return False
        form = work.at[work.points_of(np.unique(work.owner[other]).tolist())].mean(axis=0)
        away = work.at[other].mean(axis=0) - form
        away /= max(float(np.linalg.norm(away)), 1e-12)
        height = (work.at[across] - work.at[mine]) @ away / wide
        return bool((height < LIES_DOWN).mean() > PLACES and (height > STANDS).mean() > PLACES)

    def _is_strip(self, points: Indices) -> bool:
        """
        True when a seam runs straight along each of its pieces, such as the side of a box.
        """
        work = self.work
        for part in set(work.owner[points].tolist()):
            line = work.rest[points[work.owner[points] == part]]
            chord = line[-1] - line[0]
            long = float(np.linalg.norm(chord))
            away = np.abs(chord[0] * (line - line[0])[:, 1] - chord[1] * (line - line[0])[:, 0])
            # The seam around a whole piece ends where it begins.
            if long < work.step or away.max() > 0.04 * long * long:
                return False
        return True

    def sharp_folds(self, faces: Indices) -> Mask:
        """
        Which neighboring triangles lie almost on each other.
        """
        at = self.work.at
        a, b, c = (at[faces[:, i]] for i in range(3))
        normal = np.cross(b - a, c - a)
        normal /= np.maximum(np.linalg.norm(normal, axis=1), 1e-15)[:, None]
        pairs = neighbors(faces)
        return (normal[pairs[:, 0]] * normal[pairs[:, 1]]).sum(axis=1) < -0.2

    # Allowances.

    def pressed(self, group: list[int]) -> Flaps:
        """
        The allowances of the seams that are sewn, folded back.
        """
        out: Flaps = {}
        for seam in self.work.sewn:
            for column in self.work.rows(seam).points.T:
                out |= dict.fromkeys(self.strips_at(column), 0.97)
        return {
            key: goal
            for key, goal in out.items()
            if key[0] in group and self.folded.get(key, 0.0) < 1.5
        }

    def hidden_by_turning(self, group: list[int]) -> Flaps:
        """
        The allowances that are inside once the work is turned: those of its seams, and bits at
        corners between two of them.
        """
        sewn = np.unique(self.work.pairs())
        out = self.pressed(group)
        for part in group:
            is_sewn = np.isin(self.work.parts[part].ring, sewn)
            between = np.flatnonzero(is_sewn & np.roll(is_sewn, -1))
            out |= {(part, i): 2.0 for i in between.tolist()}
        return out

    def strips_at(self, points: Indices) -> list[tuple[int, int]]:
        """
        The strips of allowance along some points of a ring.
        """
        out = []
        for a, b in zip(points[:-1].tolist(), points[1:].tolist(), strict=True):
            part = int(self.work.owner[a])
            if part != self.work.owner[b]:
                continue
            ring = self.work.parts[part].ring
            i, j, count = a - ring[0], b - ring[0], len(ring)
            if (j - i) % count > (i - j) % count:
                i, j = j, i
            out += [(part, (i + k) % count) for k in range((j - i) % count)]
        return out

    def along(self, strips: list[tuple[int, int]]) -> list[Indices]:
        """
        Lines of points along some strips, with the piece to their left.
        """
        out: list[list[int]] = []
        for part in dict.fromkeys(p for p, _ in strips):
            ring = self.work.parts[part].ring
            here = sorted({i for p, i in strips if p == part})
            runs: list[list[int]] = []
            for i in here:
                if runs and runs[-1][-1] == i:
                    runs[-1].append(i + 1)
                else:
                    runs.append([i, i + 1])
            if len(runs) > 1 and runs[0][0] == 0 and runs[-1][-1] == len(ring):
                runs[0] = runs.pop() + runs[0][1:]
            out += [[int(ring[i % len(ring)]) for i in run] for run in runs]
        return [np.array(run) for run in out]

    def rows_now(self, rows: Rows) -> float:
        """
        How far the layers of a seam are apart at most, as a share of the work's size.
        """
        at = self.work.at[rows.points]
        apart = np.linalg.norm(at[:, 1:] - at[:, :-1], axis=2).max()
        return float(apart) / self.work.size(
            self.work.group(int(self.work.owner[rows.points[0, 0]]))
        )


def slide(end: Points, offset: Points) -> Way:
    """
    The way to a place from beside it.
    """
    return lambda share: end + offset * (1 - share)


def blend(start: Points, end: Points) -> Way:
    """
    The straight way of each point.
    """
    return lambda share: start + (end - start) * share


def _middle(points: Points) -> Points:
    return (points.min(axis=0) + points.max(axis=0)) / 2
