"""
The steps of a body that is stuffed later, once it cannot lie flat any more.

Each step shows the body in its finished form: inside out until it is turned, and limp until it is
stuffed. What a seam only catches, such as a limb or a strip of spikes, points into the body until
then, and out of it afterward.
"""

import math
from dataclasses import dataclass, field

import numpy as np

from cloth import vertex_normals
from form import blown_up, outer, surface
from play import Play, Way
from poses import Indices, Points, about, carry, ease_in_out, fit_space, through
from work import Rows, Work

# How thick a body is before it is stuffed, as a share.
LIMP = 0.45
# Where the side that a step is about is turned to: toward the camera and up.
SEEN = np.array([0.0, 0.42, 0.91])
# Limbs that point to all sides, such as two arms, do not say which way is down, nor does one alone.
SIDEWAYS = 0.25


@dataclass
class Hung:
    """
    A limb or a strip that a seam of a body holds: its points on the seam, and those of the body.
    """

    parts: list[int]
    mine: Indices
    seam: Indices
    # Where all its points were when it came. A limb keeps this shape.
    shape: Points


@dataclass
class Body:
    """
    A closed form with its right side out and air inside, upright as its largest piece is drawn.
    """

    parts: list[int]
    points: Indices
    full: Points
    # The direction in which it gets thinner while it is limp.
    thin: Points
    hung: list[Hung] = field(default_factory=list)
    # The pieces that are sewn to it and stand in its form.
    here: set[int] = field(default_factory=set)
    is_out: bool = False
    fill: float = LIMP
    # What is wrong with its form.
    doubt: str | None = None

    def whole(self) -> list[int]:
        """
        Its pieces that stand, and what hangs on them.
        """
        return sorted(self.here | {part for hung in self.hung for part in hung.parts})


class Bodies(Play):
    """
    Plays the steps of such bodies.
    """

    def __init__(self, work: Work) -> None:
        """
        No body stands yet.
        """
        super().__init__(work)
        self._bodies: dict[int, Body | None] = {}
        stuffed = [
            step["operation"]["through"]
            for step in work.scene["steps"]
            if step["operation"]["type"] == "stuff"
        ]
        self._stuffed = {self._owner_at(target) for target in stuffed}

    def _owner_at(self, target: dict) -> int:
        work = self.work
        if "seam" in target:
            return int(work.owner[work.rows(target["seam"]).points[0, 0]])
        return work.number[target["piece"] if "piece" in target else target["edges"][0]["piece"]]

    def body_of(self, part: int) -> Body | None:
        """
        The body that a piece belongs to. `None` for work that is never stuffed.
        """
        if part not in self._bodies:
            work = self.work
            parts = surface(work, part)
            found = self._body(parts) if self._stuffed & set(parts) else None
            if work.parts[part].kind:
                found = None
            for each in parts:
                self._bodies[each] = found
        return self._bodies[part]

    def _body(self, parts: list[int]) -> Body:
        work = self.work
        points = work.points_of(parts)
        full = blown_up(work, parts)
        index = np.full(len(work.at), -1)
        index[points] = np.arange(len(points))
        sizes = {i: np.ptp(work.rest[work.parts[i].points], axis=0).prod() for i in parts}
        large = [i for i in parts if sizes[i] > 0.8 * max(sizes.values())]
        first = max(large, key=lambda i: ("front" in work.parts[i].name, sizes[i]))
        mine = work.parts[first].points
        flat = np.column_stack([work.rest[mine], np.zeros(len(mine))])
        full = fit_space(full[index[mine]], flat).of(full)
        full -= (full.min(axis=0) + full.max(axis=0)) / 2
        normal = vertex_normals(full, index[work.faces_of(parts)])
        up = self._up_of(parts, full, normal, index)
        if up is not None:
            # The largest piece is in front, and what is on top is up.
            ahead = normal[index[mine]].mean(axis=0)
            ahead -= up * float(ahead @ up)
            ahead /= max(float(np.linalg.norm(ahead)), 1e-12)
            full = full @ np.column_stack([np.cross(up, ahead), up, ahead])
            full -= (full.min(axis=0) + full.max(axis=0)) / 2
        thin = np.linalg.eigh(np.cov(full.T))[1][:, 0]
        body = Body(parts, points, full, thin)
        # Its cloth is looked at once, as it is when it is full.
        before = work.at.copy()
        work.at[points] = full
        doubts = (self.doubt_of(part, is_body=True) for part in parts)
        body.doubt = next((doubt for doubt in doubts if doubt), None)
        work.at = before
        return body

    def _up_of(
        self, parts: list[int], full: Points, normal: Points, index: Indices
    ) -> Points | None:
        """
        Which way is up: where the author says, or away from the limbs. `None` leaves it as drawn.
        """
        work = self.work
        top = [
            index[work.parts[part].ring[i]]
            for edge in work.scene["on_top"]
            if (part := work.number[edge["piece"]]) in parts
            for i, name in enumerate(work.scene["pieces"][part]["edges"])
            if name == edge["edge"]
        ]
        if top:
            way = full[top].mean(axis=0)
            return way / max(float(np.linalg.norm(way)), 1e-12)
        limbs, known = [np.zeros((0, 3))], set()
        for seam in work.scene["seams"]:
            rows = work.rows(seam).points
            owner = work.owner[rows]
            if owner[0, 0] in parts and rows.shape[1] > 2:
                held = {tuple(surface(work, i)) for i in np.unique(owner[:, 1:-1]).tolist()}
                held = {limb for limb in held if len(limb) > 1}
                if held:
                    limbs.append((normal[index[rows[:, 0]]] + normal[index[rows[:, -1]]]) / 2)
                    known |= held
        mean = np.concatenate(limbs).sum(axis=0) / max(sum(len(limb) for limb in limbs), 1)
        long = float(np.linalg.norm(mean))
        return -mean / long if long > SIDEWAYS and len(known) > 1 else None

    def doubt(self) -> str | None:
        """
        What is wrong with the work as it is there. A body is judged by its form.
        """
        body = self.body_shown()
        return body.doubt if body else super().doubt()

    def body_shown(self) -> Body | None:
        """
        The body on the table, when one stands there in its form.
        """
        found = (self.body_of(part) for part in self.shown)
        return next((body for body in found if body and body.here), None)

    def pose(self, body: Body) -> Points:
        """
        Where the points of a body are, and those of what hangs on it, with all others as they are.
        """
        work = self.work
        at, normal = work.at.copy(), np.zeros_like(work.at)
        # Limbs that are inside do not let it get thin.
        is_wide = not body.is_out and any(len(hung.parts) > 1 for hung in body.hung)
        deep = body.full @ body.thin
        shape = body.full - np.outer(deep * (0 if is_wide else 1 - body.fill), body.thin)
        whole = np.zeros_like(at)
        whole[body.points] = shape
        normal = vertex_normals(whole, work.faces_of(body.parts))
        if not body.is_out:
            whole -= 2 * np.outer(whole @ body.thin, body.thin)
            normal -= 2 * np.outer(normal @ body.thin, body.thin)
        at[body.points] = whole[body.points]
        # Seen from outside, the two sides of a seam have one direction.
        both = np.concatenate([outer(work, seam) for seam in work.scene["seams"]])
        both = both[np.isin(both, body.points).all(axis=1)]
        mean = normal[both].sum(axis=1)
        for column in both.T:
            normal[column] = mean
        normal /= np.maximum(np.linalg.norm(normal, axis=1), 1e-12)[:, None]
        way = normal if body.is_out else -normal
        for hung in body.hung:
            points = work.points_of(hung.parts)
            is_strip = len(hung.parts) == 1 and not work.parts[hung.parts[0]].kind
            place = _strip if is_strip else _limb
            line, toward = at[hung.seam], way[hung.seam]
            if not body.is_out and not is_strip:
                # There is most room for it in the middle.
                toward = whole[body.points].mean(axis=0) - line.mean(axis=0) + 0 * toward
            at[points] = place(work, hung, line, toward)
        return at

    def _seen(self, body: Body, goal: Points, points: Indices | None) -> Points:
        """
        A pose, rolled about the long way of the body until some points of it face the camera.
        """
        whole = goal[body.points]
        middle = (whole.min(axis=0) + whole.max(axis=0)) / 2
        out = goal - middle
        if points is None:
            return out
        long = np.linalg.eigh(np.cov(whole.T))[1][:, 2]
        way = out[points].mean(axis=0)
        way -= long * float(way @ long)
        toward = SEEN - long * float(SEEN @ long)
        if np.linalg.norm(way) < 0.02 * np.ptp(whole, axis=0).max():
            return out
        angle = math.atan2(float(np.cross(way, toward) @ long), float(way @ toward))
        return out @ about(long, angle).T

    def go_as_one(
        self, parts: list[int], goal: Points, frames: int, *, stand: float | None = None
    ) -> None:
        """
        Turn some parts together to where another set of positions has them, and change their shape
        on the way.
        """
        work = self.work
        points = work.points_of(parts)
        start, end = work.at[points].copy(), goal[points]
        way = carry(start, end)
        rest = end - way(1.0)

        def part_way(part: int) -> Way:
            here = np.isin(points, work.parts[part].points)
            return lambda share: way(share)[here] + rest[here] * share

        self.move({part: part_way(part) for part in parts}, frames, stand=stand)

    def show(self, body: Body, points: Indices | None = None, frames: int = 26) -> None:
        """
        Bring a body into the form that it has now, with some points of it in front.
        """
        parts = body.whole()
        goal, mine = self._seen(body, self.pose(body), points), self.work.points_of(parts)
        off = np.abs(goal[mine] - self.work.at[mine]).max()
        if off > 1e-3 * self.work.size(parts) or self.stand < 1.0:
            self.go_as_one(parts, goal, frames, stand=1.0)
        if abs(self.turn - self.home) > 1e-6:
            self.move({}, 8, turn=self.home)

    def stand_up(self, body: Body, group: list[int]) -> None:
        """
        Let what is sewn of a body so far stand up from the table.
        """
        self._take(body, group)
        for seam in list(self.work.sewn):
            self._hang(body, seam)
        self.show(body)

    def _take(self, body: Body, group: list[int]) -> None:
        body.here.update(set(group) & set(body.parts))
        self.solid.update(group)
        self.tube.update(group)

    def _hang(self, body: Body, seam: str) -> None:
        """
        Let a body hold what lies between the outer layers of one of its seams.
        """
        work = self.work
        rows = work.rows(seam)
        owner = work.owner[rows.points]
        if int(owner[0, 0]) not in body.parts:
            return
        known = {part for hung in body.hung for part in hung.parts}
        for part in dict.fromkeys(owner[:, 1:-1].T.ravel().tolist()):
            if part in known or part in body.parts:
                continue
            parts = surface(work, part)
            here = np.isin(owner[:, 1:-1], parts)
            row, column = np.nonzero(here.T)[::-1]
            self._add(body, parts, rows.points[row, column + 1], rows.points[row, 0])
            known.update(parts)
        data = work.scene["seams"][seam]
        for name in dict.fromkeys(c["trim"] for c in data["caught"]):
            ribbon = work.ribbon[name]
            if ribbon in known:
                continue
            ends = [c for c in data["caught"] if c["trim"] == name]
            near = [int(np.abs(np.array(data["at"]) - c["at"]).argmin()) for c in ends]
            mine = np.concatenate([work.parts[ribbon].ends[c["end"]] for c in ends])
            self._add(body, [ribbon], mine, np.repeat(rows.points[near, 0], 3))
            work.riders = [r for r in work.riders if work.owner[r.points[0]] != ribbon]

    def _add(self, body: Body, parts: list[int], mine: Indices, seam: Indices) -> None:
        shape = self.work.at[self.work.points_of(parts)].copy()
        body.hung.append(Hung(parts, mine, seam, shape))
        self.solid.update(parts)
        self.tube.update(parts)

    def face(self, points: Indices) -> None:
        """
        Roll a body until some points of it are in front, or go around other work.
        """
        body = self.body_of(int(self.work.owner[points[0]]))
        if body and body.here:
            self.show(body, points, 18)
        else:
            super().face(points)

    def join(self, body: Body, seam: str, rows: Rows, groups: list[list[int]]) -> None:
        """
        Bring what a seam joins to a body, in the order of its layers.
        """
        if not body.here:
            base = max(groups, key=lambda group: len(set(group) & set(body.parts)))
            self.enter([base])
            self.stand_up(body, base)
        self.enter(groups)
        old = body.whole()
        for group in groups:
            if set(group) & set(body.parts):
                self._take(body, group)
        self._hang(body, seam)
        goal = self._seen(body, self.pose(body), rows.points[:, 0])
        self.go_as_one(old, goal, 18)
        self.glow = self.lines_of(rows.points[:, 0])
        self.wait(6)
        done, whole = set(old), set(body.whole())
        for part in dict.fromkeys(self.work.owner[rows.points.T.ravel()].tolist()):
            group = next(group for group in groups if part in group)
            come = [p for p in group if p in whole and p not in done]
            if come:
                self.go_as_one(come, goal, 26)
                done.update(come)
        self.glow = []

    def turn_body(self, body: Body, opening: Indices) -> None:
        """
        Pull a body right side out. What hangs in it comes along, and points outward in the end.
        """
        work = self.work
        self.show(body, opening)
        parts = body.whole()
        points = work.points_of(parts)
        mine = np.intersect1d(points, body.points)
        held = np.setdiff1d(points, mine)
        start = work.at.copy()
        door, middle = start[opening].mean(axis=0), start[mine].mean(axis=0)
        axis = (door - middle) / max(float(np.linalg.norm(door - middle)), 1e-12)
        depth = np.clip((door - start) @ axis, 0, None)
        depth = np.minimum(depth / depth[mine].max(), 1.0)
        before = self.pressed(parts)
        body.is_out = True
        self.outside.update(body.here)
        end = self._seen(body, self.pose(body), None)
        # The way out ends in the form with its right side out, seen from another side.
        out = through(start, depth, door, axis, 1.0)
        last = fit_space(end[mine], out[mine]).of(end)
        for i in range(1, 49):
            share = i / 48
            now = through(start, depth, door, axis, share)
            late = ease_in_out(min(1.0, max(0.0, (share - 0.45) / 0.5)))
            work.at[mine] = now[mine]
            work.at[held] = now[held] + (last[held] - out[held]) * late
            if i == 8:
                # The allowances are inside from now on.
                self.folded.update(dict.fromkeys(before, 2.0))
            self.snap()
            if i == 25:
                self.picture()
        self.go_as_one(parts, end, 22)

    def fill_body(self, body: Body) -> None:
        """
        Let a body get as thick as its filling makes it.
        """
        body.fill = 1.0
        self.show(body, None, 34)
        self.picture()

    def lines_of(self, points: Indices) -> list[Indices]:
        """
        Lines of points, split where they go to another part.
        """
        cuts = np.flatnonzero(np.diff(self.work.owner[points])) + 1
        return [run for run in np.split(points, cuts) if len(run) > 1]


def _limb(work: Work, hung: Hung, line: Points, way: Points) -> Points:
    """
    A limb that keeps its shape, with its open end pressed flat onto the line of a seam.
    """
    points = work.points_of(hung.parts)
    index = np.full(len(work.at), -1)
    index[points] = np.arange(len(points))
    mine, shape = hung.shape[index[hung.mine]], hung.shape
    into = shape.mean(axis=0) - mine.mean(axis=0)
    long = float(np.linalg.norm(into))
    away = way.mean(axis=0)
    away /= max(float(np.linalg.norm(away)), 1e-12)
    lay = fit_space(np.concatenate([mine, mine + into]), np.concatenate([line, line + long * away]))
    out, miss = lay.of(shape), line - lay.of(mine)
    apart = np.linalg.norm(shape[:, None] - mine[None], axis=2)
    near = apart.argmin(axis=1)
    share = np.clip(1 - apart[np.arange(len(shape)), near] / (0.9 * long), 0, 1) ** 2
    return out + miss[near] * share[:, None]


def _strip(work: Work, hung: Hung, line: Points, way: Points) -> Points:
    """
    A flat strip that stands on the line of a seam.
    """
    rest, seam = work.rest[work.points_of(hung.parts)], work.rest[hung.mine]
    a, b = seam[:-1], seam[1:]
    along = b - a
    share = ((rest[:, None] - a) * along).sum(axis=2) / np.maximum((along**2).sum(axis=1), 1e-15)
    share = np.clip(share, 0, 1)
    away = np.linalg.norm(rest[:, None] - (a + share[:, :, None] * along), axis=2)
    best = np.argmin(away, axis=1)
    rows = np.arange(len(rest))
    part, away = share[rows, best][:, None], away[rows, best][:, None]
    foot = line[best] * (1 - part) + line[best + 1] * part
    up = way[best] * (1 - part) + way[best + 1] * part
    return foot + away * up / np.maximum(np.linalg.norm(up, axis=1), 1e-12)[:, None]
