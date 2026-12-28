"""
The steps of a body, once it cannot lie flat any more, such as a toy, or a shell with its lining.

Each step shows the body in its finished form: inside out until it is turned, and limp until it is
stuffed. What a seam only catches, such as a limb or a strip of spikes, points into the body until
then, and out of it afterward.
"""

import math
from dataclasses import dataclass, field

import numpy as np

from cloth import merged, vertex_normals
from covers import Covers, covers
from form import (
    Flat,
    blown_up,
    flat_form,
    is_closed,
    is_pleated,
    outer,
    shared_rim,
    surface,
)
from play import Play, Way
from poses import Indices, Points, about, carry, ease_in_out, fit, fit_space, loop, through
from work import Rows, Work

# Work that is shown in its finished form: only what is stuffed, or also what has no open edge in
# the end, or everything that cannot lie flat.
STUFFED, CLOSED, ALL = "stuffed", "closed", "all"
# How thick a body is before it is stuffed, as a share.
LIMP = 0.45
# Where the side that a step is about is turned to: toward the camera and up.
SEEN = np.array([0.0, 0.42, 0.91])
# How much of its width a lining loses on its way into the shell, and by how much it is smaller than
# the shell in the end.
NARROWED, SMALLER = 0.5, 0.03
# How far the edge of a lining stays away from that of the shell, as a share of a triangle.
INWARD = 0.25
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
    # The covers of one of its pieces, and its form before it is turned, where they lie in another
    # order.
    over: Covers | None = None
    into: Points | None = None
    hung: list[Hung] = field(default_factory=list)
    # The pieces that are sewn to it and stand in its form.
    here: set[int] = field(default_factory=set)
    is_out: bool = False
    fill: float = LIMP
    # Which way straps point from the rim, once a lining was pushed into its shell.
    mouth: Points | None = None
    # What is wrong with its form.
    doubt: str | None = None
    # Two sheets on each other, which lie on the table.
    is_flat: bool = False
    # Its halves are folded along a curved seam, and cannot be opened out.
    is_folded: bool = False

    def whole(self) -> list[int]:
        """
        Its pieces that stand, and what hangs on them.
        """
        return sorted(self.here | {part for hung in self.hung for part in hung.parts})


class Bodies(Play):
    """
    Plays the steps of such bodies.
    """

    def __init__(self, work: Work, bodies: str = CLOSED) -> None:
        """
        No body stands yet. `bodies` says what is shown as one.
        """
        super().__init__(work)
        self._which = bodies
        self._bodies: dict[int, Body | None] = {}
        stuffed = [
            step["operation"]["through"]
            for step in work.scene["steps"]
            if step["operation"]["type"] in ("stuff", "insert_pad")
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
            over = None if work.parts[part].kind else covers(work, part)
            if over:
                found = self._body(over.parts, None, over)
                self._bodies.update(dict.fromkeys(over.parts, found))
                return found
            parts = surface(work, part)
            is_piece, is_plain = not work.parts[part].kind, not is_pleated(work, parts)
            is_shut = is_piece and is_plain and is_closed(work, parts)
            flat = flat_form(work, parts) if is_shut and not self.is_stuffed(parts) else None
            is_form = len(parts) > 1 and (
                (is_plain and self._which == ALL) or (is_shut and self._which == CLOSED)
            )
            is_one = self.is_stuffed(parts) or flat is not None or is_form
            found = self._body(parts, flat) if is_one and is_piece else None
            for each in parts:
                self._bodies[each] = found
        return self._bodies[part]

    def is_stuffed(self, parts: list[int]) -> bool:
        """
        Whether some pieces are around a filling in the end.
        """
        return bool(self._stuffed & set(parts))

    def present(self, body: Body) -> list[int]:
        """
        What is on the table of a body. A shell and its lining are apart until their rim is sewn.
        """
        return [part for part in body.whole() if part in self.shown]

    def _body(self, parts: list[int], flat: Flat | None, over: Covers | None = None) -> Body:
        work, into = self.work, None
        points = work.points_of(parts)
        if over:
            is_full = self.is_stuffed(parts)
            full, into = (over.form(work, is_full=is_full, is_out=i) for i in (True, False))
            flat = None if is_full else Flat(full, list(over.places))
        elif not flat:
            full = blown_up(work, parts)
        full, above = (flat.at, flat.above) if flat else (full, parts)
        index = np.full(len(work.at), -1)
        index[points] = np.arange(len(points))
        sizes = {i: np.ptp(work.rest[work.parts[i].points], axis=0).prod() for i in parts}
        large = [i for i in parts if sizes[i] > 0.8 * max(sizes.values())]
        first = max(large, key=lambda i: ("front" in work.parts[i].name, i in above, sizes[i]))
        drawn_up = full
        mine = work.parts[first].points
        if len(parts) > 1 or not flat:
            drawn = np.column_stack([work.rest[mine], np.zeros(len(mine))])
            full = fit_space(full[index[mine]], drawn).of(full)
        full -= (full.min(axis=0) + full.max(axis=0)) / 2
        normal = vertex_normals(full, index[work.faces_of(parts)])
        up = None if flat else self._up_of(parts, full, normal, index)
        if up is not None:
            # The largest piece is in front, and what is on top is up.
            ahead = normal[index[mine]].mean(axis=0)
            ahead -= up * float(ahead @ up)
            ahead /= max(float(np.linalg.norm(ahead)), 1e-12)
            full = full @ np.column_stack([np.cross(up, ahead), up, ahead])
            full -= (full.min(axis=0) + full.max(axis=0)) / 2
        thin = np.linalg.eigh(np.cov(full.T))[1][:, 0]
        if into is not None:
            into = fit_space(drawn_up, full).of(into)
        body = Body(parts, points, full, thin, over, into, is_flat=flat is not None)
        body.is_folded = flat is not None and flat.is_folded
        # Its cloth is looked at once, as it is when it is full.
        before = work.at.copy()
        work.at[points] = full
        doubts = (self.doubt_of(part, is_body=True) for part in parts)
        body.doubt = next((doubt for doubt in doubts if doubt), None)
        work.at = before
        if not self.is_stuffed(parts):
            body.fill = 1.0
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
                # Nothing stands on ears that are not stuffed.
                held = {limb for limb in held if len(limb) > 1 and self.is_stuffed(list(limb))}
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
        return body.doubt or self.doubt_of_seams() if body else super().doubt()

    def body_shown(self) -> Body | None:
        """
        The body that stands on the table in its form. A limb that hangs on it is not meant.
        """
        found = [body for part in self.shown if (body := self.body_of(part)) and body.here]
        held = {part for body in found for hung in body.hung for part in hung.parts}
        return next((body for body in found if not body.here & held), None)

    def pose(self, body: Body) -> Points:
        """
        Where the points of a body are, and those of what hangs on it, with all others as they are.
        """
        work = self.work
        at, normal = work.at.copy(), np.zeros_like(work.at)
        # Limbs that are inside do not let it get thin.
        is_wide = not body.is_out and any(len(hung.parts) > 1 for hung in body.hung)
        full = body.full if body.is_out or body.into is None else body.into
        deep = full @ body.thin
        shape = full - np.outer(deep * (0 if is_wide else 1 - body.fill), body.thin)
        whole = np.zeros_like(at)
        whole[body.points] = shape
        normal = vertex_normals(whole, work.faces_of(body.parts))
        if not body.is_out:
            whole -= 2 * np.outer(whole @ body.thin, body.thin)
            normal -= 2 * np.outer(normal @ body.thin, body.thin)
        at[body.points] = whole[body.points]
        if body.is_flat:
            normal = _outward(work, body.parts, at, normal)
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
            if work.parts[hung.parts[0]].kind:
                mean = way[hung.seam].mean(axis=0)
                at[points] = _strap(work, hung, at, mean, body.mouth)
                continue
            is_strip = len(hung.parts) == 1
            place = _strip if is_strip else _limb
            line, toward = at[hung.seam], way[hung.seam]
            if body.is_flat and len(toward) > 3:
                # At its ends the seam meets a corner, which points another way.
                toward[[0, -1]] = toward[[1, -2]]
            if not body.is_out and not is_strip:
                # There is most room for it in the middle.
                toward = whole[body.points].mean(axis=0) - line.mean(axis=0) + 0 * toward
            at[points] = place(work, hung, line, toward)
        return at

    def _seen(self, body: Body, goal: Points, points: Indices | None) -> Points:
        """
        A pose, rolled about the long way of the body until some points of it face the camera.
        """
        whole = goal[self.work.points_of([p for p in self.present(body) if p in body.parts])]
        middle = (whole.min(axis=0) + whole.max(axis=0)) / 2
        out = goal - middle
        # Into an open bag, the camera looks from above, and its handles stand up.
        if points is None or body.is_flat or body.mouth is not None:
            return out
        long = np.linalg.eigh(np.cov(whole.T))[1][:, 2]
        way = out[points].mean(axis=0)
        if body.over:
            # Not from its edge, but from the side where one cover lies over the other.
            sides = [
                self.work.points_of(parts) for parts in (list(body.over.places), [body.over.base])
            ]
            face = np.subtract(*(goal[side].mean(axis=0) for side in sides))
            way += face * np.linalg.norm(way) / max(float(np.linalg.norm(face)), 1e-12)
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
        parts = self.present(body)
        goal, mine = self._seen(body, self.pose(body), points), self.work.points_of(parts)
        off = np.abs(goal[mine] - self.work.at[mine]).max()
        stand = 0.0 if body.is_flat else 1.0
        if off > 1e-3 * self.work.size(parts) or self.stand != stand:
            self.go_as_one(parts, goal, frames, stand=stand)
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
        self.tube.update(group)
        if not body.is_flat:
            self.solid.update(group)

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
            there = np.repeat(rows.points[near, 0], 3)
            self._add(body, [ribbon], mine, there)
            work.held += list(zip(mine.tolist(), there.tolist(), strict=True))
            work.riders = [r for r in work.riders if work.owner[r.points[0]] != ribbon]

    def _add(self, body: Body, parts: list[int], mine: Indices, seam: Indices) -> None:
        shape = self.work.at[self.work.points_of(parts)].copy()
        body.hung.append(Hung(parts, mine, seam, shape))
        self.tube.update(parts)
        if not body.is_flat:
            self.solid.update(parts)

    def face(self, points: Indices, most: float = 2.4) -> None:
        """
        Roll a body until some points of it are in front, or go around other work.
        """
        part = int(self.work.owner[points[0]])
        body = self.body_of(part)
        if body and part in body.here:
            self.show(body, points, 18)
        else:
            super().face(points, most)

    def join(self, body: Body, seam: str, rows: Rows, groups: list[list[int]]) -> None:
        """
        Bring what a seam joins to a body, in the order of its layers.
        """
        base = max(groups, key=lambda group: len(set(group) & set(body.parts)))
        if not body.here & set(base):
            self.enter([base])
            self.stand_up(body, base)
        self.enter(groups)
        old = self.present(body)
        for group in groups:
            if set(group) & set(body.parts):
                self._take(body, group)
        self._hang(body, seam)
        straps = [p for hung in body.hung for p in hung.parts if self.work.parts[p].kind]
        self.shown += [strap for strap in straps if strap not in self.shown]
        goal = self._seen(body, self.pose(body), rows.points[:, 0])
        self.go_as_one(old, goal, 18)
        self.glow = self.lines_of(rows.points[:, 0])
        self.wait(6)
        done, whole = set(old), set(self.present(body))
        for strap in straps:
            if strap not in done:
                self.go_as_one([strap], goal, 20)
                done.add(strap)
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
        parts = self.present(body)
        points = work.points_of(parts)
        mine = np.intersect1d(points, body.points)
        held = np.setdiff1d(points, mine)
        start = work.at.copy()
        door, middle = start[opening].mean(axis=0), start[mine].mean(axis=0)
        axis = (door - middle) / max(float(np.linalg.norm(door - middle)), 1e-12)
        depth = np.clip((door - start) @ axis, 0, None)
        depth = np.minimum(depth / depth[mine].max(), 1.0)
        before = self.hidden_by_turning(parts)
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

    def sew_limb(self, host: int, limb: list[int], place: Points, end: Indices) -> None:
        """
        Set the open end of a stuffed limb, or a form that is closed, on a place of a body.
        """
        work, body = self.work, self.body_of(host)
        if not body or host not in body.here:
            message = "a limb is sewn on by hand before the body stands"
            raise ValueError(message)
        spot = work.on(host, place[None])
        near = work.parts[host].points[
            np.argsort(np.linalg.norm(work.rest[work.parts[host].points] - place, axis=1))[:12]
        ]
        self.face(near)
        points = work.points_of(limb)
        spot.above = 0.0
        there = spot.place(work.at)[0]
        spot.above = 1.0
        away = spot.place(work.at)[0] - there
        shape = work.at[points]
        into = shape.mean(axis=0) - work.at[end].mean(axis=0)
        # Turned the shortest way, so that what was up on the limb stays up.
        into /= max(float(np.linalg.norm(into)), 1e-12)
        axis = np.cross(into, away)
        angle = math.atan2(float(np.linalg.norm(axis)), float(into @ away))
        axis = (
            axis / np.linalg.norm(axis)
            if np.linalg.norm(axis) > 1e-9
            else np.array([0.0, 0.0, 1.0])
        )
        goal = work.at.copy()
        goal[points] = (shape - work.at[end].mean(axis=0)) @ about(axis, angle).T + there
        # Each point of the end goes to the closest one of the body.
        skin = work.points_of(sorted(body.here))
        gap = np.linalg.norm(goal[end][:, None] - work.at[skin][None], axis=2)
        seam = skin[gap.argmin(axis=1)]
        body.hung.append(Hung(sorted(limb), end, seam, goal[points].copy()))
        work.held += list(zip(end.tolist(), seam.tolist(), strict=True))
        self.go_as_one(limb, self._seen(body, self.pose(body), near), 30)
        self.show(body, near)

    def limb_seam(self, limb: list[int]) -> Indices:
        """
        The line around the end of a limb that was sewn on last.
        """
        body = self.body_shown()
        found = [hung.mine for hung in body.hung if set(hung.parts) & set(limb)] if body else []
        return found[-1] if found else self.work.points_of(limb)[:2]

    def tuck_body(self, body: Body, inner: list[int]) -> None:
        """
        Push the lining of a body into its shell, and look into the mouth.
        """
        work = self.work
        self.show(body)
        mine = work.points_of([part for part in inner if part in body.parts])
        shell = np.setdiff1d(body.points, mine)
        pairs = np.concatenate([outer(work, seam) for seam in work.scene["seams"]])
        rim = shared_rim(pairs, mine)
        start = work.at.copy()
        door = start[rim].mean(axis=0)
        axis = start[shell].mean(axis=0) - door
        axis /= max(float(np.linalg.norm(axis)), 1e-12)
        depth = np.clip((door - start[mine]) @ axis, 0, None)
        depth /= max(float(depth.max()), 1e-12)
        fixed = np.isin(mine, rim)
        # Inside, it has a little less room than the shell takes, and none is needed at the rim.
        narrow = 0.06 * np.minimum(1.0, 10 * depth)[:, None]
        inside = self._inside_shell(body, mine, depth)
        for i in range(1, 41):
            now = through(start[mine], depth, door, axis, i / 40, end=0.9)
            side = now - door
            side -= np.outer(side @ axis, axis)
            # On its way it is crumpled, so that a thumb gets through as well.
            passing = NARROWED * math.sin(math.pi * i / 40) * np.minimum(1.0, 5 * depth)[:, None]
            now -= (narrow * i / 40 + passing) * (side - side.mean(axis=0))
            if inside is not None:
                now += (inside - now) * ease_in_out(max(0.0, i / 20 - 1))
            work.at[mine] = np.where(fixed[:, None], start[mine], now)
            self.snap()
            if i == 20:
                self.picture()
        # From now on this is the form of the body.
        up = np.array([0.0, 1.0, 0.0])
        turn, angle = np.cross(-axis, up), math.acos(max(-1.0, min(1.0, float(-axis[1]))))
        if np.linalg.norm(turn) < 1e-6:
            turn = np.array([1.0, 0.0, 0.0])
        body.full = work.at[body.points] @ about(turn / np.linalg.norm(turn), angle).T
        body.full -= (body.full.min(axis=0) + body.full.max(axis=0)) / 2
        body.mouth = up
        rise = self.rise
        self.show(body)
        for i in range(1, 13):
            self.rise = rise + (0.5 - rise) * ease_in_out(i / 12)
            self.snap()

    def _inside_shell(self, body: Body, mine: Indices, depth: Points) -> Points | None:
        """
        Where the points of a lining are when each of its pieces lies on the wrong side of the piece
        of the shell that it is sewn to. `None` when a piece is not sewn to the shell, or is larger.
        """
        work = self.work
        parts = np.unique(work.owner[mine]).tolist()
        pairs = np.concatenate([outer(work, seam) for seam in work.scene["seams"]])
        index = np.full(len(work.at), -1)
        index[mine] = np.arange(len(mine))
        own_seams = index[pairs[np.isin(pairs, mine).all(axis=1)]]
        pairs = np.concatenate([pairs, pairs[:, ::-1]])
        pairs = pairs[np.isin(work.owner[pairs[:, 0]], parts)]
        pairs = pairs[np.isin(work.owner[pairs[:, 1]], sorted(set(body.parts) - set(parts)))]
        drawn = np.column_stack([work.rest, np.zeros(len(work.rest))])
        goal = np.zeros((len(mine), 3))
        room = 0.012 * work.size(body.parts) * np.minimum(1.0, 10 * depth)
        for part in parts:
            here = pairs[work.owner[pairs[:, 0]] == part]
            hosts, counts = np.unique(work.owner[here[:, 1]], return_counts=True)
            if not len(hosts) or counts.max() < 3:
                return None
            host = int(hosts[np.argmax(counts)])
            here = here[work.owner[here[:, 1]] == host]
            lay, miss = fit(drawn[here[:, 0]], drawn[here[:, 1]], flip=True)
            own = np.isin(mine, work.parts[part].points)
            places = lay.of(drawn[mine[own]])[:, :2]
            middle = work.rest[work.parts[host].points].mean(axis=0)
            places += SMALLER * np.minimum(1.0, 10 * depth[own])[:, None] * (middle - places)
            rider = work.on(host, places)
            if miss > 0.03 * work.size([host]) or rider.shares.min() < -4.0:
                return None
            # Not at the very edge, where it would show between the two sides of the shell.
            rider.shares = np.maximum(
                rider.shares, INWARD * np.minimum(1.0, 10 * depth[own])[:, None]
            )
            rider.shares /= rider.shares.sum(axis=1)[:, None]
            rider.above = -room[own][:, None]
            goal[own] = rider.place(work.at)
        # Its own seams stay closed.
        whole = merged(len(mine), own_seams)
        count = np.maximum(np.bincount(whole), 1)
        middle = np.column_stack([np.bincount(whole, goal[:, i]) / count for i in range(3)])
        return middle[whole]

    def lines_of(self, points: Indices) -> list[Indices]:
        """
        Lines of points, split where they go to another part.
        """
        cuts = np.flatnonzero(np.diff(self.work.owner[points])) + 1
        return [run for run in np.split(points, cuts) if len(run) > 1]


def _outward(work: Work, parts: list[int], at: Points, normal: Points) -> Points:
    """
    For the edges of flat work the way away from it in its plane, and for the rest the normal.
    """
    out = normal.copy()
    for part in parts:
        ring = work.parts[part].ring
        along = at[np.roll(ring, -1)] - at[np.roll(ring, 1)]
        away = np.cross(along, np.sign(normal[ring]) * (0.0, 0.0, 1.0))
        out[ring] = away / np.maximum(np.linalg.norm(away, axis=1), 1e-12)[:, None]
    return out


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


def _strap(work: Work, hung: Hung, at: Points, away: Points, mouth: Points | None) -> Points:
    """
    A strap that goes away from the seam that holds it, or a loop between two ends. On the rim of a
    bag, a loop stands up, and a strap with a free end hangs down.
    """
    ribbon = work.parts[hung.parts[0]]
    rest = work.rest[ribbon.points]
    long = float(rest[:, 0].max())
    away = away / max(float(np.linalg.norm(away)), 1e-12)
    ends = {
        name: at[hung.seam[np.isin(hung.mine, points)]].mean(axis=0)
        for name, points in ribbon.ends.items()
        if np.isin(points, hung.mine).any()
    }
    if mouth is not None:
        away = mouth
    wide = float(np.ptp(rest[:, 1]))
    ring = work.parts[int(work.owner[hung.seam[0]])].ring
    k = int(np.flatnonzero(ring == hung.seam[0])[0])
    # The way in which the seam goes on there.
    seam = at[ring[(k + 1) % len(ring)]] - at[ring[k - 1]]
    if len(ends) == 2 and np.linalg.norm(ends["end"] - ends["start"]) < wide:
        # Folded in half, with both ends in one place.
        apart = np.cross(seam, away)
        apart *= 0.12 * wide / max(float(np.linalg.norm(apart)), 1e-12)
        line = loop(ends["start"] - apart, ends["start"] + apart, away, long)
        beside = np.tile(seam, (len(line), 1))
    elif len(ends) == 2:
        line = loop(ends["start"], ends["end"], away, long)
        across = np.cross(ends["end"] - ends["start"], away)
        beside = np.cross(across, np.gradient(line, axis=0))
    else:
        place = next(iter(ends.values()))
        way = np.linspace(0, 1, 200)[:, None] * long * away
        if mouth is not None:
            # Over the rim, and down along the outside.
            aside = place - at[work.parts[int(work.owner[hung.seam[0]])].points].mean(axis=0)
            aside -= mouth * float(aside @ mouth)
            aside /= max(float(np.linalg.norm(aside)), 1e-12)
            way = -way + 0.05 * long * np.minimum(1.0, np.linspace(0, 12, 200))[:, None] * aside
        line = place + (way if "start" in ends else way[::-1])
        beside = np.tile(seam, (len(line), 1))
    beside = beside / np.maximum(np.linalg.norm(beside, axis=1), 1e-12)[:, None]
    spots, whole = rest[:, 0] / long * (len(line) - 1), np.arange(len(line))
    middle, side = (
        np.column_stack([np.interp(spots, whole, each[:, i]) for i in range(3)])
        for each in (line, beside)
    )
    return middle + side * rest[:, 1:2]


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
