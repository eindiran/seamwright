"""
What happens in each kind of step.
"""

import math
from collections.abc import Callable

import numpy as np

from bodies import CLOSED, Bodies
from form import FLAT, shared_rim, surface
from play import CLOSE, FINISHED, Way, blend, slide
from poses import (
    Indices,
    Points,
    about,
    closed,
    ease_in_out,
    fit,
    fit_space,
    fold_between,
    loop,
    through,
    wrapped,
)
from stage import Line
from work import MM, Rider, Rows, Work

# What is folded this far lies inside the work and is not seen.
GONE = 2.0
# From outside, finished work that was turned shows less of its wrong side than this.
WRONG_SIDE = 0.2
# On the table, one side of it is seen. A band that is folded over by hand may still lie open.
FLAT_WRONG_SIDE = 0.5
# On flat work, batting and straps keep so much of their height above it.
LOW = 0.25
# A step is seen until its text is read, at so many letters in a second. This is for so many seconds
# at most.
READ_PER_S, READ_AT_MOST = 25, 7
FRAMES_PER_S = 24


class Steps(Bodies):
    """
    Plays the steps of a design through.
    """

    def __init__(self, work: Work, bodies: str = CLOSED) -> None:
        """
        No step was played yet. `bodies` says what is shown in its finished form.
        """
        super().__init__(work, bodies)
        # Steps whose picture is missing or may be wrong, and why.
        self.missed: list[tuple[int, str]] = []
        # A lining that waits to be pushed into its shell, and all that hangs together.
        self.waiting: tuple[list[int], list[int]] | None = None
        # Work that lies in other work, with that.
        self._nested: list[set[int]] = []
        # The pieces that this step puts into others.
        self._going_in: list[int] = []

    def play(self) -> None:
        """
        All steps in their order.
        """
        failed = None
        for i, step in enumerate(self.work.scene["steps"]):
            self.step, begin = i, len(self.frames)
            operation = step["operation"]
            act: Callable[[dict], None] = getattr(self, "_" + operation["type"], self._manual)
            self._going_in = [self.work.number[name] for name in step.get("inner", [])]
            wrong = self._attempt(lambda act=act, operation=operation: act(operation))
            if wrong:
                # One step that cannot be shown does not spoil the others.
                self.missed.append((i, wrong))
                failed = i if failed is None else failed
            else:
                doubt = self.doubt()
                if failed is not None and not doubt:
                    doubt = f"it goes on from step {failed + 1}, which could not be drawn"
                if doubt:
                    self.missed.append((i, doubt))
            if not self.shown:
                self.shown = [0]
            self.wait(10)
            self.pictures.setdefault(i, len(self.frames) - 1)
            seconds = min(READ_AT_MOST, 1 + len(step.get("text", "")) / READ_PER_S)
            more = round(seconds * FRAMES_PER_S) - (len(self.frames) - begin)
            self.holds[len(self.frames) - 1] = max(0, more)
        wrong = self._attempt(self._show_finished)
        self.pictures.setdefault(FINISHED, len(self.frames) - 1)
        doubt = wrong or self._doubt_of_finished()
        doubt = doubt or (failed is not None and "a step could not be drawn")
        if doubt:
            self.missed.append((FINISHED, doubt))

    def _show_finished(self) -> None:
        self._close_zips()
        body = self.body_shown()
        if body:
            self.step = FINISHED
            self.show(body)
        self._side_by_side()
        self.go_around(96)

    def _side_by_side(self) -> None:
        """
        Show all that the design makes, such as both mitts of a pair.
        """
        work = self.work
        inside = self.fillings()
        groups: list[list[int]] = []
        for part in range(len(work.scene["pieces"])):
            is_seen = not work.parts[part].kind and part not in inside
            if is_seen and not any(part in group for group in groups):
                whole = set(work.group(part))
                for nested in self._nested:
                    whole |= nested if nested & whole else set()
                groups.append(sorted(whole))
        # A piece that no step touches was never on the table.
        done = {part for frame in self.frames for part in frame.shown}
        groups = [group for group in groups if set(group) <= done | inside]
        if len(groups) < 2:
            return
        self.step = FINISHED
        room = 0.15 * max(work.size(group) for group in groups)
        right = 0.0
        for group in groups:
            body = self.body_of(group[0])
            if body and body.here:
                self.shown = body.whole()
                self.show(body, frames=1)
            points = work.points_of(group)
            low, high = work.at[points].min(axis=0), work.at[points].max(axis=0)
            floor = low[2] if self.stand < 0.5 else (low[2] + high[2]) / 2
            level = low[1] if self.stand > 0.5 else (low[1] + high[1]) / 2
            work.at[points] += (right - low[0], -level, -floor)
            right += float(high[0] - low[0]) + room
        self.shown = [part for group in groups for part in group if part not in inside]
        # The camera needs some time to get there.
        self.wait(30)

    def _attempt(self, act: Callable[[], None]) -> str | None:
        """
        Show something, and say why that did not work. Where the cloth has no place any more, the
        work goes back to where it was before, and the frames without it are dropped.
        """
        before, count, wrong = self.work.at.copy(), len(self.frames), None
        try:
            act()
        except (
            ArithmeticError,
            LookupError,
            StopIteration,
            ValueError,
            np.linalg.LinAlgError,
        ) as error:
            wrong = f"{type(error).__name__}: {error}"
            self.glow = []
        if not np.isfinite(self.work.at).all():
            wrong = wrong or "the cloth flew apart"
            self.work.at = before
        is_whole = [bool(np.isfinite(frame.at).all()) for frame in self.frames[count:]]
        if not all(is_whole):
            wrong = wrong or "the cloth flew apart"
            del self.frames[count + is_whole.index(False) :]
            last = len(self.frames)
            self.pictures = {step: at for step, at in self.pictures.items() if at < last}
            self.views = {}
        return wrong

    def _doubt_of_finished(self) -> str | None:
        """
        What is wrong with the finished work, also when it shows its wrong side.
        """
        found = self.doubt()
        kinds = {step["operation"]["type"] for step in self.work.scene["steps"]}
        if found or "turn" not in kinds:
            return found
        seen = self.sides_seen()
        right, wrong = (sum(sides[i] for sides in seen.values()) for i in (0, 1))
        most = WRONG_SIDE if self.stand > 0.5 else FLAT_WRONG_SIDE
        if wrong > most * (right + wrong):
            return f"{100 * wrong / (right + wrong):.0f} percent of what is seen is a wrong side"
        body = self.body_shown()
        for part, sides in seen.items():
            if body and self.is_stuffed(body.parts) and sum(sides) == 0:
                return f'"{self.work.parts[part].name}" cannot be seen'
        return None

    # Seams.

    def _sew(self, operation: dict) -> None:
        seam = operation["seam"]
        data = self.work.scene["seams"][seam]
        riding = {int(self.work.owner[rider.points[0]]) for rider in self.work.riders}
        batting = self.work.batting - riding
        rows = self.work.rows(seam, batting)
        self._sew_layers(seam, data, rows)
        self._keep_batting(rows, batting)

    def _keep_batting(self, rows: Rows, batting: set[int]) -> None:
        """
        Let batting that a seam has just caught move along with the fabric beside it.
        """
        work = self.work
        owner = work.owner[rows.points]
        is_batting = np.isin(owner, sorted(batting)).any(axis=0)
        fabrics = np.flatnonzero(~is_batting)
        for part in np.unique(owner[np.isin(owner, sorted(batting))]).tolist():
            column = int(np.argmax((owner == part).any(axis=0)))
            beside = int(fabrics[np.argmin(np.abs(fabrics - column))])
            here = owner[:, column] == part
            names, counts = np.unique(owner[here, beside], return_counts=True)
            host = int(names[np.argmax(counts)])
            here &= owner[:, beside] == host
            drawn = np.column_stack([work.rest, np.zeros(len(work.rest))])
            lay, _ = fit(
                drawn[rows.points[here, column]],
                drawn[rows.points[here, beside]],
                flip=rows.flips[column] != rows.flips[beside],
            )
            points = work.parts[part].points
            rider = work.on(host, lay.of(drawn[points])[:, :2])
            # The height goes with the right side of the fabric.
            is_over = (column > beside) != rows.flips[beside]
            rider.points, rider.above = points, self.gap() * (1.0 if is_over else -1.0)
            rider.on_flat = LOW
            work.riders.append(rider)

    def _sew_layers(self, seam: str, data: dict, rows: Rows) -> None:
        groups = self._groups(rows)
        self.enter(groups)
        if data["kind"] == "pleat":
            self._pleat(seam, rows)
            return
        body = self.body_of(int(self.work.owner[rows.points[0, 0]]))
        on_table = {part for group in groups for part in group}
        # With a stuffed limb between them, flat pieces do not lie on the table.
        stands = (body.here | self.solid) & on_table if body else set()
        is_folded = body is not None and body.is_folded and len(groups) > 1
        # The first seams join the halves, and the next one closes the form.
        is_closing = is_folded and all(len(set(g) & set(body.parts)) > 1 for g in groups)
        if body and (stands or is_closing or not self._can_lie(rows, groups)):
            self.join(body, seam, rows, groups)
            self._stitch(seam, rows)
            return
        # The ends of straps go inside, but for those under a binding, which stand out.
        is_bound = data["kind"] == "bound" and not any(
            layer["allowance_mm"] for layer in data["layers"]
        )
        caught = [] if is_bound else data["caught"]
        if len(groups) == 1:
            self._bring_together(rows)
            self._catch(caught, seam, rows)
        else:
            self._lay_on(rows, groups, caught, seam)
        self.face(rows.points[:, 0])
        if is_bound:
            self._catch(data["caught"], seam, rows, self._on_top(rows.points), is_out=True)
            for column in (rows.points[:, 0], rows.points[:, -1]):
                for run in self.along(self.strips_at(column)):
                    bands = self.bands.setdefault(int(self.work.owner[run[0]]), [])
                    bands.append((run, 0.0, "binding"))
        self._stitch(seam, rows, inset=0.012 * self.work.size(groups[0]) if is_bound else 0.0)
        if data["zip"]:
            for run in self.along(self.strips_at(rows.points[:, 0])):
                self.bands.setdefault(int(self.work.owner[run[0]]), []).append((run, 0.0, "zip"))
        if not is_bound:
            self._open_out(rows)

    def _can_lie(self, rows: Rows, groups: list[list[int]]) -> bool:
        """
        True when a seam can be sewn while everything lies flat on the table.
        """
        work = self.work
        if any(set(group) & self.tube for group in groups[:1]):
            return False
        if len(groups) == 1:
            if self.rows_now(rows) < 2 * CLOSE:
                return True
            # Two flaps are not folded over in one go.
            if rows.points.shape[1] > 2 or not self.is_flat(groups[0]):
                return False
            a, b = rows.points[:, 0], rows.points[:, 1]
            flat, _ = self.laid(groups[0], right_side_up=not rows.flips[0])
            middle = flat[work.points_of(groups[0])].mean(axis=0)
            return fold_between(flat[a], flat[b], middle)[1] < 0.12 * work.size(groups[0])
        base, columns = groups[0], work.owner[rows.points]
        for group in groups[1:]:
            a, b = _facing(rows.points, np.isin(columns, base), np.isin(columns, group))
            # A strip gives way to a curve.
            limit = FLAT if set(group) <= work.between else CLOSE
            if self._best(base, group, a, b, rows)[1] > limit * work.size(base):
                return False
            base = base + group
        return True

    def _close_zips(self) -> None:
        """
        Close the zips that two seams hold, once nothing has to pass through them any more.
        """
        work = self.work
        sides: dict[str, list[Indices]] = {}
        zips = {s: work.scene["seams"][s]["zip"] for s in work.sewn}
        plain = work.pairs([seam for seam, held in zips.items() if not held])
        for seam, held in zips.items():
            if held:
                sides.setdefault(held["zipper"], []).append(work.rows(seam).points)
        for rows in sides.values():
            lines = [points[:, 0] for points in rows]
            if len(lines) != 2 or self.stand < 0.5:
                continue
            a, b = lines
            straight = work.at[a[[0, -1]]] - work.at[b[[0, -1]]]
            crossed = work.at[a[[0, -1]]] - work.at[b[[-1, 0]]]
            if np.linalg.norm(crossed, axis=1).sum() < np.linalg.norm(straight, axis=1).sum():
                b = b[::-1]
            b = b[np.linspace(0, len(b) - 1, len(a)).round().astype(int)]
            self.step = FINISHED
            group = work.group(int(work.owner[a[0]]))
            points = work.points_of(group)
            goal = closed(work.at[points], work.at[a], work.at[b])
            start = work.at[points].copy()
            for i in range(1, 31):
                work.at[points] = start + (goal - start) * ease_in_out(i / 30)
                self.snap()
            work.held += [(int(i), int(j)) for i, j in np.column_stack([a, b])]
            # The lining is behind the zip, and nothing of it is seen any more.
            outer, inner = (
                _linked(plain, work.owner, int(work.owner[r[0, i]]))
                for r in rows[:1]
                for i in (0, 1)
            )
            if not outer & inner:
                self.shown = [part for part in self.shown if part not in inner]
                self.snap()

    def _groups(self, rows: Rows) -> list[list[int]]:
        groups: list[list[int]] = []
        for part in dict.fromkeys(self.work.owner[rows.points.T.ravel()].tolist()):
            if not any(part in group for group in groups):
                groups.append(self.work.group(part))
        # The largest of the outer layers stays where it is, and the others come in the order of the
        # seam.
        owner = self.work.owner[rows.points]
        layers = {
            i: min(k for k in range(owner.shape[1]) if np.isin(owner[:, k], group).any())
            for i, group in enumerate(groups)
        }
        outside = [i for i, group in enumerate(groups) if np.isin(owner[:, [0, -1]], group).any()]
        first = max(outside, key=lambda i: self.work.size(groups[i]))
        order = sorted(layers, key=lambda i: (i != first, abs(layers[i] - layers[first])))
        return [groups[i] for i in order]

    def _bring_together(self, rows: Rows) -> None:
        """
        Bring both sides of a seam within one part of the work together.
        """
        work = self.work
        a, b = rows.points[:, 0], rows.points[:, 1]
        group = work.group(int(work.owner[a[0]]))
        if self.rows_now(rows) < CLOSE:
            return
        lit = self.lines_of(a) + self.lines_of(b)
        if self.is_flat(group):
            # Right sides together means that they face each other when one half is folded over.
            flat, _ = self.laid(group, right_side_up=not rows.flips[0])
            _, miss = fold_between(flat[a], flat[b], flat[work.points_of(group)].mean(axis=0))
            if miss < 0.12 * work.size(group):
                self.go(group, flat, 16, flaps=self.pressed(group))
                self.glow = lit
                self.wait(6)
                self.fold(group, a, b)
                self.glow = []
                if self.rows_now(rows) > CLOSE:
                    self._pull(group, rows, is_flat=True)
                return
        if not set(group) & self.solid:
            self.inflate(group)
        self.glow = lit
        self.face(a)
        self.wait(6)
        self._pull(group, rows)
        self.glow = []

    def _pull(self, group: list[int], rows: Rows, *, is_flat: bool = False) -> None:
        """
        Let the cloth close a seam.
        """
        held = rows.points[~rows.gap]
        new = np.concatenate([held[:, i : i + 2] for i in range(held.shape[1] - 1)])
        self.simulate(group, 30, extra=new, pressure=0.0 if is_flat else 0.4, is_flat=is_flat)

    def _lay_on(self, rows: Rows, groups: list[list[int]], caught: list[dict], seam: str) -> None:
        """
        Lay the other parts of the work on the first one, along their seam.
        """
        work = self.work
        if self.rows_now(rows) < 2 * CLOSE:
            return
        base = groups[0]
        columns = work.owner[rows.points]
        for group in groups[1:]:
            self._fold_double(rows, group)
            a, b = _facing(rows.points, np.isin(columns, base), np.isin(columns, group))
            goal, miss = self._best(base, group, a, b, rows)
            if miss > FLAT * work.size(base):
                if set(base) & self.tube:
                    self._meet(base, group, a, b)
                    base = base + group
                    continue
                if self._is_strip(b):
                    self._wall(base, group, a, b, is_inside=rows.flips[0] != rows.flips[1])
                    base = base + group
                    continue
            if np.abs(goal[work.points_of(base)] - work.at[work.points_of(base)]).max() > 1e-4:
                self.go(base, goal, 18, flaps=self.pressed(base))
            if caught and group is groups[1]:
                heights = [
                    work.at[rows.points[:, i], 2].mean() if columns[0, i] in base else -1.0
                    for i in range(columns.shape[1])
                ]
                self._catch(caught, seam, rows, int(np.argmax(heights)))
                base = work.group(base[0])
                goal[work.points_of(base)] = work.at[work.points_of(base)]
                goal[work.points_of(group), 2] += 2 * self.gap()
            self.glow = self.lines_of(a) + self.lines_of(b)
            self.wait(8)
            # What lies between the layers is seen before the second one covers it.
            is_outside = bool(np.isin(columns[:, [0, -1]], group).any())
            is_last = is_outside and group is groups[-1] and len(rows.flips) > 2
            is_covering = bool(caught) or is_last
            self.go(group, goal, 26, best=(0.42 if caught else 0.2) if is_covering else None)
            if is_covering:
                view = self.frames[self.pictures.pop(self.step)]
                self.views[f"{self.step + 1:02}-between"] = view
            if set(base) & self.tube and miss > CLOSE * work.size(base):
                # Nothing opens out after this one, so a band is stretched to its place now.
                self.simulate(base + group, 14, extra=np.column_stack([a, b]), is_flat=True)
            self.glow = []
            base = base + group

    def _best(
        self, base: list[int], group: list[int], a: Indices, b: Indices, rows: Rows
    ) -> tuple[Points, float]:
        """
        Where both parts are when their seam lines meet: as they lie, or spread flat first.
        """
        work = self.work
        are_bodies = bool(set(base) & self.tube) and bool(set(group) & self.tube)
        layer = {
            int(p): rows.flips[i] for i in range(rows.points.shape[1]) for p in rows.points[:, i]
        }
        is_turned = layer[int(a[0])] != layer[int(b[0])]
        size, points, below = work.size(base), work.points_of(group), work.points_of(base)
        options = []
        for first, first_cost in self._poses(base):
            for second, second_cost in self._poses(group):
                for flip in (True, False):
                    lay, miss = fit(second[b], first[a], flip=flip)
                    goal = first.copy()
                    goal[points] = lay.of(second[points])
                    cost = miss / size + first_cost + second_cost
                    seam = goal[a].mean(axis=0)
                    if are_bodies:
                        # Mouth to mouth, with the same layer on top.
                        ways = [goal[p].mean(axis=0) - seam for p in (below, points)]
                        heights = goal[a, 2] - goal[a, 2].mean(), goal[b, 2] - goal[b, 2].mean()
                        cost += 0.5 * (float(ways[0][:2] @ ways[1][:2]) > 0)
                        cost += 0.2 * (float(heights[0] @ heights[1]) < 0)
                    else:
                        faces = self._up(goal, int(a[len(a) // 2])) != self._up(
                            goal, int(b[len(b) // 2])
                        )
                        cost += 0.5 * (faces != is_turned)
                        goal[points, 2] += (
                            goal[below][:, 2].max() - goal[points, 2].min() + self.gap()
                        )
                    options.append((cost, goal, miss))
        best = min(options, key=lambda option: option[0])
        return best[1], best[2]

    def _poses(self, group: list[int]) -> list[tuple[Points, float]]:
        out = [(self.work.at.copy(), 0.0)]
        if len(group) > 1 and self.is_flat(group):
            flat, apart = self.laid(group)
            out.append((flat, 0.01 + apart / self.work.size(group)))
        return out

    def _up(self, at: Points, point: int) -> bool:
        """
        True where the right side of a piece faces up.
        """
        faces = self.work.faces[(self.work.faces == point).any(axis=1)]
        a, b, c = (at[faces[:, i]] for i in range(3))
        return float(np.cross(b - a, c - a)[:, 2].sum()) > 0

    def _fold_double(self, rows: Rows, group: list[int]) -> None:
        """
        Fold a band whose two edges are in the same seam.
        """
        work = self.work
        own = [i for i in range(rows.points.shape[1]) if work.owner[rows.points[0, i]] in group]
        if len(own) != 2 or not self.is_flat(group):
            return
        a, b = rows.points[:, own[0]], rows.points[:, own[1]]
        if np.linalg.norm(work.at[a] - work.at[b], axis=1).max() < CLOSE * work.size(group):
            return
        flat, _ = self.laid(group, right_side_up=not rows.flips[own[0]])
        self.go(group, flat, 10)
        self.fold(group, a, b)
        self.fixed.update(group)

    def _meet(self, base: list[int], group: list[int], a: Indices, b: Indices) -> None:
        """
        Bring something to a closed form: another body or a lid at its rim, or a band around it.
        """
        work = self.work
        for part in (base, group):
            if set(part) & self.tube and not set(part) & self.solid:
                self.inflate(part)
        points = work.points_of(group)
        goal = work.at.copy()
        lay = fit_space(work.at[b], work.at[a])
        miss = np.linalg.norm(lay.of(work.at[b]) - work.at[a], axis=1).max()
        if miss > 0.12 * work.size(base):
            # A band goes on from the rim, away from the form.
            wide = 0.2 * work.size(group)
            away = _unit(work.at[a].mean(axis=0) - work.at[work.points_of(base)].mean(axis=0))
            if len(group) == 1 and self._is_strip(b):
                # A straight band would crumple if the cloth had to bend it around the form.
                around = wrapped(work.rest[points], work.rest[b], work.at[a], away)
                self.move({group[0]: blend(work.at[points].copy(), around)}, 30)
                if np.linalg.norm(work.at[a[0]] - work.at[a[-1]]) < 0.5 * work.step:
                    self._overlap(group[0], b)
                self._settle(base + group, a, b)
                return
            into = _unit(work.at[points].mean(axis=0) - work.at[b].mean(axis=0))
            src = np.concatenate([work.at[b], work.at[b] + wide * into])
            dst = np.concatenate([work.at[a], work.at[a] + wide * away])
            lay = fit_space(src, dst)
        goal[points] = lay.of(work.at[points])
        self.go(group, goal, 20)
        self._settle(base + group, a, b)

    def _overlap(self, part: int, seam: Indices) -> None:
        """
        Close a band that goes all the way around: its end lies on its beginning.
        """
        work = self.work
        points, line = work.parts[part].points, work.rest[seam]
        way = _unit(line[-1] - line[0])
        along = (work.rest[points] - line[0]) @ way
        around = float((line[-1] - line[0]) @ way)
        places = work.rest[points]
        ends = (along < along.min() + 1e-6, around), (along > along.max() - 1e-6, -around)
        for is_end, shift in ends:
            for mine in np.flatnonzero(is_end):
                away = np.linalg.norm(places - places[mine] - shift * way, axis=1)
                other = int(np.argmin(away))
                if away[other] < work.step:
                    work.held.append((int(points[mine]), int(points[other])))

    def _wall(
        self, base: list[int], group: list[int], a: Indices, b: Indices, *, is_inside: bool
    ) -> None:
        """
        Set a strip up along the edge of a flat piece, such as the side of a box cushion.
        """
        work = self.work
        up = 1.0 if self._up(work.at, int(a[0])) == is_inside else -1.0
        ways: dict[int, Way] = {}
        for part in group:
            points = work.parts[part].points
            here = work.owner[b] == part
            if here.sum() < 2:
                start = work.at[points].copy()
                ways[part] = blend(start, start)
                continue
            foot, away = _nearest(work.rest[points], work.rest[b[here]], work.at[a[here]])
            goal = foot + np.outer(away, (0.0, 0.0, up))
            start = work.at[points].copy()
            ways[part] = blend(start, goal)
        self.glow = self.lines_of(a) + self.lines_of(b)
        self.wait(6)
        self.move(ways, 30)
        self._settle(base + group, a, b)

    def _settle(self, group: list[int], a: Indices, b: Indices) -> None:
        """
        Let the cloth close a seam between two parts that are where they belong.
        """
        for part in group:
            self.lying.setdefault(part, self.work.at[self.work.parts[part].points].copy())
        self.glow = self.lines_of(a) + self.lines_of(b)
        self.simulate(group, 44, extra=np.column_stack([a, b]), pressure=0.5, stand=1.0)
        self.glow = []
        self.solid.update(group)
        self.tube.update(group)

    def _stitch(self, seam: str, rows: Rows, inset: float = 0.0) -> None:
        """
        Sew along a seam. What is sewn beside its line stays in sight, as on a binding.
        """
        work = self.work
        top = rows.points[:, 0]
        if self.stand < 0.5:
            top = rows.points[:, self._on_top(rows.points)]
        runs = [run for run in _held(top, ~rows.gap) if len(run) > 1]
        if inset:
            runs = self.along(self.strips_at(top))
        self._run(runs, 34, inset=inset, is_hidden=not inset)
        work.sewn.append(seam)
        whole = work.group(int(work.owner[top[0]]))
        if set(whole) & self.tube or not self.is_flat(whole):
            self.tube.update(whole)
        if set(whole) & self.solid:
            self.solid.update(whole)
        if len(set(rows.flips)) > 1:
            for part in whole:
                self.outward.setdefault(part, 1.0 if rows.flips[0] else -1.0)

    def _run(
        self, runs: list[Indices], frames: int, *, inset: float = 0.0, is_hidden: bool = False
    ) -> None:
        """
        Stitch along some lines one after the other. The stitches stay on their parts.
        """
        total = sum(len(run) for run in runs)
        done: list[Line] = []
        if self.stand > 0.5:
            # The one that is closest to the camera comes first.
            way = np.array([math.sin(self.turn), 0.0, math.cos(self.turn)])
            runs = sorted(runs, key=lambda run: -float((self.work.at[run] @ way).mean()))
        for k, run in enumerate(runs):
            count = max(8, round(frames * len(run) / total))
            for i in range(1, count + 1):
                self.snap([*done, Line(run, i / count, is_active=True, inset=inset)])
                # All of it is sewn in the picture, with the needle at its end.
                if k == len(runs) - 1 and i == count:
                    self.pictures.setdefault(self.step, len(self.frames) - 1)
            done.append(Line(run, inset=inset, is_hidden=is_hidden))
        for line in done:
            self.lines.setdefault(int(self.work.owner[line.points[0]]), []).append(line)

    def _open_out(self, rows: Rows) -> None:
        """
        Spread the work out after a seam, unless the next one is sewn while it lies as it is.
        """
        work = self.work
        group = work.group(int(work.owner[rows.points[0, 0]]))
        body = self.body_of(int(work.owner[rows.points[0, 0]]))
        if not self.is_flat(group) or (body and body.is_folded):
            return
        for step in work.scene["steps"][self.step + 1 :]:
            operation = step["operation"]
            if operation["type"] != "sew":
                continue
            after = work.rows(operation["seam"])
            if not np.isin(work.owner[after.points], group).any():
                continue
            if self._groups(after) == [group] and self.rows_now(after) < CLOSE:
                return
            break
        flat, _ = self.laid(group)
        self.wait(4)
        self.go(group, flat, 22, flaps=self.pressed(group))

    def _pleat(self, seam: str, rows: Rows) -> None:
        """
        Fold a pleat across a piece, and in one go the same pleat in the layer below it.
        """
        work = self.work
        if seam in work.sewn:
            self.glow = self.lines_of(rows.points[:, 0]) + self.lines_of(rows.points[:, 1])
            self.wait(14)
            self.picture()
            self.glow = []
            return
        part = int(work.owner[rows.points[0, 0]])
        seams = {part: (seam, rows)}
        for step in work.scene["steps"][self.step + 1 : self.step + 2]:
            after = step["operation"].get("seam")
            if after and work.scene["seams"][after]["kind"] == "pleat":
                below = int(work.owner[work.rows(after).points[0, 0]])
                if below != part and below in work.group(part):
                    seams[below] = after, work.rows(after)
        ways = {below: self._pleated(below, here) for below, (_, here) in seams.items()}
        self.move(ways, 26, best=0.6)
        work.sewn += [name for name, _ in seams.values()]
        self.fixed.update(work.group(part))

    def _pleated(self, part: int, rows: Rows) -> Way:
        """
        The way of a piece whose fold is laid over, while the rest follows.
        """
        work = self.work
        points = work.parts[part].points
        tip = work.rest[rows.points[-1, 0]]
        ends = work.rest[rows.points[0, 0]], work.rest[rows.points[0, 1]]
        if np.linalg.norm(ends[0] - tip) < 1e-6:
            tip = work.rest[rows.points[0, 0]]
            ends = work.rest[rows.points[-1, 0]], work.rest[rows.points[-1, 1]]
        way = _unit(ends[1] - ends[0])
        deep = float((ends[1] - tip) @ way)
        reach = (work.rest[points] - tip) @ way
        start = work.at[points].copy()
        # The part before the first pleat tells how the piece lies.
        still = reach < reach.min() + 0.25 * max(-float(reach.min()), 1e-6)
        lay = fit_space(
            np.column_stack([work.rest[points][still], np.zeros(still.sum())]), start[still]
        )
        along = lay.turn @ np.append(way, 0.0)
        up = 1.0 if lay.turn[2, 2] > 0 else -1.0
        gap = 0.5 * self.gap() * (reach > 0) * (1 + (reach > deep))
        near = np.clip(reach, 0, deep)

        def at(share: float) -> Points:
            angle = math.pi * share
            shift = near * math.cos(angle) + np.maximum(reach - deep, 0) - np.maximum(reach, 0)
            lift = near * math.sin(angle) + gap * share
            return start + np.outer(shift, along) + np.outer(lift, (0.0, 0.0, up))

        return at

    # Straps.

    def _catch(
        self, caught: list[dict], seam: str, rows: Rows, layer: int = 0, *, is_out: bool = False
    ) -> None:
        """
        Lay the ends of straps on the seam line, with the rest of them on the piece or beside it.
        """
        work = self.work
        at = np.array(work.scene["seams"][seam]["at"])
        line = rows.points[:, layer]
        for name in dict.fromkeys(c["trim"] for c in caught):
            ends = {c["end"]: c["at"] for c in caught if c["trim"] == name}
            places = {
                end: np.array([np.interp(f, at, work.at[line][:, i]) for i in range(3)])
                for end, f in ends.items()
            }
            host = work.parts[int(work.owner[line[len(line) // 2]])]
            toward = work.at[host.points].mean(axis=0) - next(iter(places.values()))
            self._lead(work.ribbon[name], places, -toward if is_out else toward)
            is_smooth = not is_out and int(work.owner[host.points[0]]) not in self.fixed
            if is_smooth and len(ends) == self._ends_fastened(name):
                self._lay_flat(work.ribbon[name], int(work.owner[host.points[0]]))
            else:
                for end in ends:
                    work.hold(work.ribbon[name], end, line)

    def _ends_fastened(self, name: str) -> int:
        """
        How many ends of a strap are fastened to something in all.
        """
        scene = self.work.scene
        caught = sum(c["trim"] == name for seam in scene["seams"].values() for c in seam["caught"])
        attached = [
            s["operation"]["what"] for s in scene["steps"] if s["operation"]["type"] == "attach"
        ]
        return caught + sum(w.get("trim") == name and w.get("end") is not None for w in attached)

    def _lay_flat(self, ribbon: int, host: int) -> None:
        """
        Let a strap lie on the right side of a piece from now on, wherever that goes.
        """
        work = self.work
        points, below = work.parts[ribbon].points, work.parts[host].points
        rest = np.column_stack([work.rest[below], np.zeros(len(below))])
        back = fit_space(work.at[below], rest).of(work.at[points])
        rider = work.on(host, back[:, :2])
        if rider.shares.min() < -0.5:
            # It reaches far beyond the piece, and hangs by its end.
            for end, mine in work.parts[ribbon].ends.items():
                near = work.at[work.parts[host].ring]
                away = np.linalg.norm(near - work.at[mine].mean(axis=0), axis=1).min()
                if away < 2 * work.step:
                    work.hold(ribbon, end, work.parts[host].ring)
            return
        rider.points, rider.above = points, self.gap()
        work.riders.append(rider)

    def _lead(self, ribbon: int, places: dict[str, Points], toward: Points) -> None:
        """
        Bring a strap to where one or both of its ends are, and lay the rest in some direction.
        """
        work = self.work
        part = work.parts[ribbon]
        rest = work.rest[part.points]
        long = float(rest[:, 0].max())
        inward = _unit(toward * (1.0, 1.0, 0.0))
        is_loop = len(places) == 2
        if is_loop and np.linalg.norm(places["end"] - places["start"]) < work.step / 2:
            # Both ends in one place, with the strap folded in half between them.
            beside = np.cross((0.0, 0.0, 1.0), inward) * float(rest[:, 1].max())
            places = {"start": places["start"] - beside, "end": places["end"] + beside}
        if is_loop:
            across = _unit(np.cross((0.0, 0.0, 1.0), places["end"] - places["start"]))
            inward = across if across @ inward > 0 else -across
            line = loop(places["start"], places["end"], inward, long)
        else:
            way = np.linspace(0, 1, 200)[:, None] * long * inward
            line = next(iter(places.values())) + (way if "start" in places else way[::-1])
        beside = np.cross((0.0, 0.0, 1.0), np.gradient(line, axis=0))
        beside /= np.maximum(np.linalg.norm(beside, axis=1), 1e-12)[:, None]
        spots, whole = rest[:, 0] / long * (len(line) - 1), np.arange(len(line))
        goal = np.column_stack([np.interp(spots, whole, line[:, i]) for i in range(3)])
        goal += (
            np.column_stack([np.interp(spots, whole, beside[:, i]) for i in range(3)])
            * rest[:, 1:2]
        )
        goal[:, 2] += self.gap()
        if ribbon in self.shown:
            self.move({ribbon: blend(work.at[part.points].copy(), goal)}, 16)
            return
        size = work.size(self.shown) if self.shown else long
        self.shown.append(ribbon)
        self.move({ribbon: slide(goal, np.array([0.0, 0.5, 0.2]) * size)}, 14)

    def _make(self, operation: dict) -> None:
        name, work = operation["trim"], self.work
        strip, ribbon = work.strip[name], work.ribbon[name]
        trim = work.scene["trims"][name]
        is_in_four = trim["made"]["fold"] == "in_four"
        part = work.parts[strip]
        rest = work.rest[part.points]
        wide = 2 * float(rest[:, 1].max())
        flat = np.column_stack([rest, np.zeros(len(rest))])
        if is_in_four:
            # Its wrong side is up, and ends up inside.
            flat = flat * (1.0, -1.0, -1.0)
        self.shown = [strip]
        work.at[part.points] = flat
        gap = 0.05 * wide
        self.move(
            {strip: slide(flat, np.array([0.0, 2.5 * wide, wide]))},
            10,
            stand=0.0,
        )
        self.wait(4)
        zero = np.zeros((1, 3))
        if is_in_four:
            quarter = np.array([[0.0, wide / 4, 0.0]])
            for side in (1.0, -1.0):
                fold, _ = fold_between(quarter * side, quarter * side, 2 * quarter[0] * side)
                self._fold_strip(
                    part.points, lambda at, share, fold=fold: fold.apply(at, share, gap), 14
                )
        fold, _ = fold_between(zero, zero, np.array([0.0, 1.0, 0.0]))
        self._fold_strip(
            part.points, lambda at, share: fold.apply(at, share, 2 * gap), 20, best=0.55
        )
        rows = part.points.reshape(-1, 9)
        if not is_in_four:
            self._run([rows[::-1, 8]], 14, inset=trim["made"]["allowance_mm"] * MM)
            self.picture()
            self.lines.pop(strip, None)
        self.wait(4)
        grid = work.parts[ribbon]
        rest = work.rest[grid.points]
        goal = np.column_stack(
            [
                rest[:, 0] - rest[:, 0].max() / 2,
                rest[:, 1] - wide / (8 if is_in_four else 4),
                0 * rest[:, 0],
            ]
        )
        work.at[grid.points] = goal
        self.shown = [ribbon]
        if is_in_four:
            rows = grid.points.reshape(-1, 3)
            self._run([rows[:, 0], rows[::-1, 2]], 22, inset=0.1 * trim["width_mm"] * MM)

    def _fold_strip(
        self,
        points: Indices,
        way: Callable[[Points, float], Points],
        frames: int,
        best: float = -1.0,
    ) -> None:
        start = self.work.at[points].copy()
        for i in range(1, frames + 1):
            self.work.at[points] = way(start, ease_in_out(i / frames))
            self.snap()
            if i == round(best * frames):
                self.picture()

    def _make_bow(self, operation: dict) -> None:
        work = self.work
        bow = work.ribbon[operation["bow"]]
        shape = work.bows[operation["bow"]]
        points = work.parts[bow].points
        work.at[points] = shape
        self.shown = [bow]
        size = work.size([bow])
        flat = shape * (1.0, 1.0, 0.02)
        begin = flat + np.array([0.0, 0.0, 0.1 * size])
        self.move({bow: blend(begin, shape)}, 20, stand=0.0)
        self.picture()

    def _attach(self, operation: dict) -> None:
        work, what = self.work, operation["what"]
        host = work.number[operation["piece"]]
        mark = work.scene["pieces"][host]["marks"][operation["mark"]]
        line = np.array([(p["x_mm"], p["y_mm"]) for p in mark]) * MM
        place = line.mean(axis=0)
        if what["what"] == "form":
            limb = work.group(work.number[what["piece"]])
            self.enter([work.group(host), limb])
            strips = self._strips_of({"edges": what["edges"]} if what["edges"] else what)
            self.sew_limb(host, limb, place, np.concatenate(self.along(strips)))
            self._run([self.limb_seam(limb)], 24)
            return
        ribbon = work.ribbon[what.get("trim") or what["bow"]]
        self.enter([work.group(host)])
        spot = work.on(host, place[None])
        if what["what"] == "bow" or what.get("end") is None:
            if "bow" in what:
                shape = work.bows[what["bow"]]
                self._ride(ribbon, host, spot, place + shape[:, :2], shape[:, 2])
                return
            rest = work.rest[work.parts[ribbon].points]
            places = along(line, rest) if len(line) > 1 else place + rest - rest.mean(axis=0)
            self._ride(ribbon, host, work.on(host, places), places, np.zeros(len(rest)))
            return
        here = spot.place(work.at)[0]
        self.face(spot.corners[0])
        near = work.parts[host].points[
            np.argsort(np.linalg.norm(work.rest[work.parts[host].points] - place, axis=1))[:6]
        ]
        end = what["end"]
        other = "end" if end == "start" else "start"
        places = {end: here}
        fixed = [b for a, b in work.held if a in work.parts[ribbon].ends[other]]
        if fixed:
            places[other] = work.at[fixed].mean(axis=0)
        self._lead(ribbon, places, self._way_off(host, place, near))
        work.hold(ribbon, end, near)
        self.wait(6)
        self.picture()

    def _way_off(self, host: int, place: Points, near: Indices) -> Points:
        """
        The way from a place of a piece over its nearest edge, which a strap takes that is stitched
        there. From the middle of a piece, it goes up.
        """
        work = self.work
        part = work.parts[host]
        ring = work.rest[part.ring]
        after = np.roll(ring, -1, axis=0) - ring
        share = np.clip(
            ((place - ring) * after).sum(axis=1) / np.maximum((after**2).sum(axis=1), 1e-15), 0, 1
        )
        away = np.linalg.norm(ring + share[:, None] * after - place, axis=1)
        best = int(np.argmin(away))
        if away[best] > 0.2 * float(np.ptp(work.rest[part.points], axis=0).min()):
            return np.array([0.0, 1.0, 0.0])
        out = _unit(np.array([after[best][1], -after[best][0], 0.0]))
        rest = np.column_stack([work.rest[near], np.zeros(len(near))])
        way = fit_space(rest, work.at[near]).turn @ out
        # On standing work it may point at the camera.
        return way if np.linalg.norm(way[:2]) > 0.5 else np.array([0.0, 1.0, 0.0])

    def _ride(self, part: int, host: int, spot: Rider, places: Points, above: Points) -> None:
        """
        Bring a part to its host, and fasten it there: all from one place, or each of its points.
        """
        work = self.work
        points = work.parts[part].points
        corners, shares = spot.corners, spot.shares
        if len(corners) == 1:
            a, b, c = (work.rest[corners[0, i]] for i in range(3))
            shares = np.linalg.solve(
                np.array([[*a, 1.0], [*b, 1.0], [*c, 1.0]]).T,
                np.column_stack([places, np.ones(len(places))]).T,
            ).T
            corners = np.repeat(corners, len(points), axis=0)
        rider = Rider(points, corners, shares, above[:, None] + self.gap(), spot.whole)
        if not above.any():
            rider.on_flat = LOW
        self.face(spot.corners[0])
        goal = rider.place(work.at)
        normal = goal.mean(axis=0) - work.at[spot.corners[0]].mean(axis=0)
        off = 0.5 * work.size(work.group(host)) * _unit(normal)
        self.shown.append(part)
        self.move({part: slide(goal, off)}, 22)
        work.riders.append(rider)
        self.wait(6)
        self.picture()

    def _sew_on(self, operation: dict) -> None:
        work = self.work
        patch, host = work.number[operation["piece"]], work.number[operation["onto"]]
        lies = self.work.scene["steps"][self.step]["lies"]
        ring = np.array([(p["x_mm"], p["y_mm"], 0.0) for p in lies]) * MM
        self.enter([work.group(host)])
        rest = np.column_stack([work.rest, np.zeros(len(work.rest))])
        lay, _ = fit(rest[work.parts[patch].ring], ring, flip=False)
        points = work.parts[patch].points
        places = lay.of(rest[points])[:, :2]
        rider = work.on(host, places)
        base = self._height_at(host, places)
        rider.points, rider.above = points, base + self.gap()
        riders = [rider]
        # A lining of the patch lies below it.
        pairs = work.pairs()
        for part in work.group(patch):
            owner = work.owner[pairs]
            a, b = _facing(pairs, owner == part, owner == patch)
            if part != patch and len(a) > 1 and not work.parts[part].kind:
                under, _ = fit(rest[a], lay.of(rest[b]), flip=True)
                points = work.parts[part].points
                rider = work.on(host, under.of(rest[points])[:, :2])
                rider.points, rider.above = points, base + 0.4 * self.gap()
                riders.append(rider)
        self.face(riders[0].corners.ravel())
        size = work.size(work.group(host))
        off = np.array([0.6 * size, 0.0, 0.15 * size])
        parts = [int(work.owner[each.points[0]]) for each in riders]
        ways = {
            part: slide(each.place(work.at), off) for part, each in zip(parts, riders, strict=True)
        }
        self.shown += parts
        self.move(ways, 18, flaps=self._hemmed(patch))
        work.riders += riders
        named = {e["edge"] for e in operation["edges"]}
        names = work.scene["pieces"][patch]["edges"]
        strips = [(patch, i) for i, name in enumerate(names) if name in named]
        self._run(self.along(strips), 26, inset=min(0.004, 0.12 * work.size([patch])))

    def _height_at(self, host: int, places: Points) -> float:
        """
        How high the patches are that lie on a piece already, where another one goes.
        """
        work, high = self.work, 0.0
        for rider in work.riders:
            if work.owner[rider.corners[0, 0]] == host and np.ndim(rider.above) == 0:
                there = sum(
                    rider.shares[:, i : i + 1] * work.rest[rider.corners[:, i]] for i in range(3)
                )
                is_apart = (there.min(axis=0) > places.max(axis=0)).any()
                if not is_apart and not (there.max(axis=0) < places.min(axis=0)).any():
                    high = max(high, float(rider.above))
        return high

    def _embroider(self, operation: dict) -> None:
        """
        Fill a place on a piece with stitches, from one side to the other.
        """
        self._go_on()
        work = self.work
        host, motif = work.number[operation["piece"]], work.motifs[self.step]
        self.enter([work.group(host)])
        points = work.parts[motif].points
        rider = work.on(host, work.rest[points])
        rider.points = points
        # The thread lies on the cloth, below what is laid on it later.
        rider.above = 0.3 * self.gap()
        self.face(rider.corners.ravel())
        self.shown.append(motif)
        work.riders.append(rider)
        rim = points[1:]
        half = len(rim) // 2
        sides = np.column_stack([rim[: half + 1], np.roll(rim[::-1], 1)[: half + 1]])
        way = sides[:, [0, 1]].copy()
        way[1::2] = way[1::2, ::-1]
        self._run([way.ravel()], 40)
        self.lines.pop(motif, None)
        self.wait(8)
        self.picture()

    def _stitch_line(self, operation: dict) -> None:
        """
        Stitch along marked lines of a piece.
        """
        self._go_on()
        work = self.work
        host = work.number[operation["piece"]]
        track, runs = work.tracks[self.step]
        self.enter([work.group(host)])
        points = work.parts[track].points
        rider = work.on(host, work.rest[points])
        rider.points = points
        self.face(rider.corners.ravel())
        self.shown.append(track)
        work.riders.append(rider)
        self._run(runs, 40)
        self.wait(8)

    def _hemmed(self, part: int) -> dict[tuple[int, int], float]:
        return {(part, i): 0.97 for i in range(len(self.work.parts[part].ring))}

    # Turning and filling.

    def _turn(self, operation: dict) -> None:
        work = self.work
        opening = self._points_at(operation["through"])
        group = work.group(int(work.owner[opening[0]]))
        self.enter([group])
        body = self.body_of(int(work.owner[opening[0]]))
        if body:
            if not body.here & set(group):
                self.stand_up(body, group)
            self.turn_body(body, opening)
            return
        if not set(group) & self.solid:
            self.inflate(group)
        self.wait(4)
        points = work.points_of(group)
        start = work.at[points].copy()
        door, middle = work.at[opening].mean(axis=0), start.mean(axis=0)
        axis = _unit(door - middle)
        depth = (door - start) @ axis
        depth = np.clip(depth / depth.max(), 0, 1)
        before = self.hidden_by_turning(group)
        for i in range(1, 49):
            work.at[points] = through(start, depth, door, axis, i / 48)
            if i == 8:
                # The allowances are inside from now on.
                self.folded.update(dict.fromkeys(before, GONE))
            self.snap()
            if i == 25:
                self.picture()
        for part in group:
            self.outward[part] = -self.outward.get(part, -1.0)
        # What was up before is up again.
        up = np.array([0.0, 1.0, 0.0])
        now_up = up - 2 * float(up @ axis) * axis
        across = np.cross(now_up, up)
        if np.linalg.norm(across) < 1e-6:
            across = (
                np.cross(axis, (0.0, 0.0, 1.0)) if abs(axis[2]) < 0.9 else np.array([1.0, 0.0, 0.0])
            )
        angle = math.acos(max(-1.0, min(1.0, float(now_up @ up))))
        now = work.at[points].copy()
        frames = 22 if angle > 0.1 else 1
        for i in range(1, frames + 1):
            turned = about(_unit(across), angle * ease_in_out(i / frames))
            work.at[points] = (now - door) @ turned.T + door
            self.snap()
        if self._is_sewn_later(group):
            self.lie_down(group)
        else:
            self.simulate(group, 12, pressure=0.7)
            self.show_front()

    def _is_sewn_later(self, group: list[int]) -> bool:
        for step in self.work.scene["steps"][self.step + 1 :]:
            operation = step["operation"]
            if (
                operation["type"] == "sew"
                and np.isin(self.work.owner[self.work.rows(operation["seam"]).points], group).any()
            ):
                return True
        return False

    def _stuff(self, operation: dict) -> None:
        part = int(self.work.owner[self._points_at(operation["through"])[0]])
        group = self.work.group(part)
        self.enter([group])
        body = self.body_of(part)
        if body:
            if not body.here:
                body.is_out = True
                self.stand_up(body, group)
            self.fill_body(body)
            return
        self.simulate(group, 34, pressure=4.0)
        self.picture()

    def _insert_pad(self, operation: dict) -> None:
        self._stuff(operation)

    def _close(self, operation: dict) -> None:
        work, seam = self.work, operation["seam"]
        before = work.rows(seam)
        work.closed.add(seam)
        gap = np.flatnonzero(before.gap)
        gap = np.arange(max(gap[0] - 1, 0), min(gap[-1] + 2, len(before.gap)))
        line = before.points[gap]
        group = work.group(int(work.owner[line[0, 0]]))
        self.enter([group])
        self.face(line[:, 0])
        body = self.body_of(int(work.owner[line[0, 0]]))
        if body:
            runs = self.along(self.strips_at(line[:, self._on_top(line)]))
            self._run(runs, 20, inset=0.004 * work.size(group))
            is_whole = body.is_flat or self.is_stuffed(body.parts)
            self.waiting = None if is_whole else self._halves(seam, group)
            return
        self.simulate(group, 12, pressure=0.6)
        self._run([line[:, 0]], 20)
        self.waiting = self._halves(seam, group)

    def _halves(self, seam: str, group: list[int]) -> tuple[list[int], list[int]] | None:
        """
        A lining that hangs out of its shell, and all that hangs together. The parts at a closed gap
        have another fabric than the rest then.
        """
        work = self.work
        first = int(work.owner[work.rows(seam).points[0, 0]])
        fabric = work.parts[first].fabric
        whole = surface(work, first)
        pieces = [part for part in group if part in whole]
        inner = [part for part in pieces if work.parts[part].fabric == fabric]
        if len(inner) == len(pieces):
            return None
        return inner, group

    def _insert(self, operation: dict) -> None:
        work = self.work
        inner, outer = (work.group(work.number[operation[k]]) for k in ("piece", "into"))
        if inner == outer:
            self.enter([inner])
            self._tuck(self._going_in, inner)
            return
        self._nested.append({*outer, *inner})
        self.enter([outer, inner])
        for group in (outer, inner):
            if not set(group) & self.solid:
                self.inflate(group)
        rows = [work.rows(seam).points for seam in work.scene["seams"]]
        facing = [
            _facing(r, np.isin(work.owner[r], outer), np.isin(work.owner[r], inner)) for r in rows
        ]
        a, b = (np.concatenate([f[i] for f in facing]) for i in (0, 1))
        goal, points = work.at.copy(), work.points_of(inner)
        shell = work.at[work.points_of(outer)]
        lay = fit_space(work.at[b], work.at[a]) if len(a) > 2 else None
        if lay is not None and np.linalg.norm(
            lay.of(work.at[b]) - work.at[a], axis=1
        ).max() < FLAT * work.size(outer):
            goal[points] = lay.of(work.at[points])
            door = work.at[a].mean(axis=0)
        else:
            door = shell.mean(axis=0) + np.array([0.0, np.ptp(shell[:, 1]) / 2, 0.0])
            goal[points] += shell.mean(axis=0) - work.at[points].mean(axis=0)
        goal[points] = door + (goal[points] - door) * 0.94
        above = work.at.copy()
        out = _unit(door - shell.mean(axis=0)) * 1.15 * np.ptp(goal[points], axis=0).max()
        above[points] = goal[points] + out
        self.go(inner, above, 24)
        start = above[points].copy()
        for i in range(1, 31):
            work.at[points] = start + (goal[points] - start) * ease_in_out(i / 30)
            self.snap()
            if i == 14:
                self.picture()

    def _tuck(self, inner: list[int], group: list[int]) -> None:
        """
        Push one half of the work into the other, such as a lining into its shell.
        """
        work = self.work
        self.waiting = None
        self.enter([group])
        body = self.body_shown()
        if body:
            self.tuck_body(body, inner)
            return
        if not set(group) & self.solid:
            self.inflate(group)
        rim = shared_rim(work.pairs(), work.points_of(inner))
        moving = np.setdiff1d(work.points_of(inner), rim)
        self.move({}, 10, turn=-0.55)
        start, door = work.at[moving].copy(), work.at[rim].mean(axis=0)
        # Into the shell. The lining can lie beside an arched rim, and does not show the way.
        outer = [part for part in group if part not in inner and not work.parts[part].kind]
        axis = _unit(work.at[work.points_of(outer)].mean(axis=0) - door)
        depth = (door - start) @ axis
        depth = np.clip(depth / depth.max(), 0, 1)
        for i in range(1, 41):
            work.at[moving] = through(start, depth, door, axis, i / 40, end=0.9)
            self.snap()
            if i == 20:
                self.picture()
        # The mouth is up then, and the camera looks into it.
        points = work.points_of(group)
        now, middle = work.at[points].copy(), work.at[points].mean(axis=0)
        angle = math.atan2(axis[0], axis[1]) - math.pi
        angle = math.atan2(math.sin(angle), math.cos(angle))
        rise = self.rise
        for i in range(1, 21):
            share = ease_in_out(i / 20)
            work.at[points] = (now - middle) @ about(
                np.array([0.0, 0.0, 1.0]), angle * share
            ).T + middle
            self.rise = rise + (0.5 - rise) * share
            self.snap()
        self._raise_handles(group)

    def _raise_handles(self, group: list[int]) -> None:
        """
        Straps that hold on to the rim with both ends stand up from it.
        """
        work = self.work
        for rider in list(work.riders):
            part = int(work.owner[rider.points[0]])
            if part not in group or work.parts[part].kind != "ribbon":
                continue
            ends = {
                end: work.at[points].mean(axis=0) for end, points in work.parts[part].ends.items()
            }
            top = work.at[work.points_of([p for p in group if not work.parts[p].kind])][:, 1]
            if any(top.max() - at[1] > 0.12 * np.ptp(top) for at in ends.values()):
                continue
            work.riders.remove(rider)
            host = work.parts[int(work.owner[rider.corners[0, 0]])]
            self._lead(part, ends, np.array([0.0, 1.0, 0.0]))
            for end in ends:
                work.hold(part, end, host.ring)

    # Edges.

    def _finish(self, operation: dict) -> None:
        work = self.work
        strips: dict[str, list[tuple[int, int]]] = {}
        depth = 0.0
        for edge in operation["edges"]:
            part = work.number[edge["piece"]]
            piece = work.scene["pieces"][part]
            finish = piece["finishes"].get(edge["edge"], {"type": "raw"})
            depth = max(depth, finish.get("depth_mm", 0.0) * MM)
            here = [(part, i) for i, name in enumerate(piece["edges"]) if name == edge["edge"]]
            strips.setdefault(finish["type"], []).extend(here)
        parts = list(dict.fromkeys(part for here in strips.values() for part, _ in here))
        groups: list[list[int]] = []
        for part in parts:
            if not any(part in group for group in groups):
                groups.append(work.group(part))
        self.enter(groups)
        lines = self.along([s for here in strips.values() for s in here])
        self.face(np.concatenate(lines))
        self.glow = lines
        self.wait(8)
        self.glow = []
        # A hem is folded on the wrong side, which has to be up.
        lying = [g for g in groups if "hem" in strips and not set(g) & self.outside]
        turned = [g for g in lying if self.stand < 0.5 and self.is_flat(g)]
        for group in turned:
            self.go(group, self.laid(group, right_side_up=False)[0], 18)
        if "hem" in strips:
            self.move({}, 18, flaps=dict.fromkeys(strips["hem"], 0.97))
        for kind, here in strips.items():
            runs = self.along(here)
            if kind == "bound":
                for run in runs:
                    self.bands.setdefault(int(work.owner[run[0]]), []).append((run, 0.0, "binding"))
            if kind == "hem" and work.scene["steps"][self.step].get("is_pressed"):
                # It is stitched when its patch is sewn on.
                self.snap()
                self.picture()
            elif kind != "raw":
                self._run(runs, 30, inset=0.85 * depth if kind == "hem" else 0.003)
        for group in turned:
            self.go(group, self.laid(group)[0], 18)

    def _topstitch(self, operation: dict) -> None:
        self._go_on()
        work, target = self.work, operation["target"]
        if "seam" in target:
            points = work.rows(target["seam"]).points
            strips = self.strips_at(points[:, self._on_top(points)])
        else:
            strips = self._strips_of(target)
        group = work.group(strips[0][0])
        self.enter([group])
        runs = self.along(strips)
        self.face(np.concatenate(runs))
        self._run(runs, 30, inset=0.012 * work.size(group))

    def _on_top(self, rows: Indices) -> int:
        """
        The layer of a seam that is seen when the work lies on the table, or the first one.
        """
        if self.stand > 0.5:
            return 0
        return int(np.argmax(self.work.at[rows][:, :, 2].mean(axis=0)))

    def _strips_of(self, target: dict) -> list[tuple[int, int]]:
        work = self.work
        if "piece" in target:
            part = work.number[target["piece"]]
            return [(part, i) for i in range(len(work.parts[part].ring))]
        out = []
        for edge in target["edges"]:
            part = work.number[edge["piece"]]
            out += [
                (part, i)
                for i, name in enumerate(work.scene["pieces"][part]["edges"])
                if name == edge["edge"]
            ]
        return out

    def _zip(self, operation: dict) -> None:
        work = self.work
        rows = work.rows(operation["seam"])
        gap = np.flatnonzero(rows.gap)
        gap = np.arange(max(gap[0] - 1, 0), min(gap[-1] + 2, len(rows.gap)))
        group = work.group(int(work.owner[rows.points[0, 0]]))
        self.enter([group])
        self.face(rows.points[gap, 0])
        for line in (rows.points[gap, 0], rows.points[gap, 1]):
            for run in self.along(self.strips_at(line)):
                self.bands.setdefault(int(work.owner[run[0]]), []).append((run, 0.0, "zip"))
        runs = [run for i in (0, 1) for run in self.along(self.strips_at(rows.points[gap, i]))]
        self._run(runs, 30, inset=0.006)
        # The zip is closed from now on.
        work.held += [(int(a), int(b)) for a, b in rows.points[gap][:, :2]]

    def _thread(self, operation: dict) -> None:
        work = self.work
        strips = self._strips_of({"edges": operation["through"]})
        group = work.group(strips[0][0])
        self.enter([group])
        runs = self.along(strips)
        self.face(np.concatenate(runs))
        finish = [
            f for f in work.scene["pieces"][strips[0][0]]["finishes"].values() if f["type"] == "hem"
        ]
        inset = 0.45 * finish[0]["depth_mm"] * MM if finish else 0.006
        for run in runs:
            whole = self.bands.setdefault(int(work.owner[run[0]]), [])
            whole.append((run[:2], inset, "cord"))
            for i in range(2, len(run) + 1):
                whole[-1] = (run[:i], inset, "cord")
                self.snap()
        if any(part not in group for part, _ in strips):
            # It joins parts that are not beside each other yet.
            self.picture()
            return
        for run in runs:
            self.bands[int(work.owner[run[0]])].pop()
        runs = self._from_gap(runs)
        self._lay_in(work.ribbon[operation["trim"]], runs, inset)
        work.follow()
        if self.stand > 0.5:
            # Its ends are what is seen of it.
            self.face(runs[0][:3], most=math.pi)
            self.home = self.turn
        self.snap()
        self.picture()

    def _from_gap(self, runs: list[Indices]) -> list[Indices]:
        """
        The lines of a hem in their order, from where something can get in.
        """
        work, left, out = self.work, list(runs), []
        gaps = [np.zeros(0, dtype=np.int64)]
        for seam in work.sewn:
            rows = work.rows(seam)
            gaps.append(rows.points[rows.gap].ravel())
        gap = np.concatenate(gaps)
        if len(gap):
            # The gap ends in a seam, where one line ends as well.
            ends = [(k, i) for k, run in enumerate(runs) for i in (0, -1)]
            away = [
                np.linalg.norm(work.at[gap] - work.at[runs[k][i]], axis=1).min() for k, i in ends
            ]
            k, i = ends[int(np.argmin(away))]
        else:
            k, i = 0, 0
        first = left.pop(k)
        out.append(first if i == 0 else first[::-1])
        while left:
            here = work.at[out[-1][-1]]
            ends = [(k, i) for k in range(len(left)) for i in (0, -1)]
            away = [float(np.linalg.norm(work.at[left[k][i]] - here)) for k, i in ends]
            k, i = ends[int(np.argmin(away))]
            following = left.pop(k)
            out.append(following if i == 0 else following[::-1])
        return out

    def _lay_in(self, ribbon: int, runs: list[Indices], inset: float) -> None:
        """
        Let a cord or an elastic lie in its hem, with what is left of it hanging out at both ends.
        """
        work = self.work
        part = work.parts[ribbon]
        rest = work.rest[part.points]
        long = float(rest[:, 0].max())
        # The way through the hem: the piece, its place there, and the way toward the middle.
        way = [self._beside(run, inset) for run in runs]
        steps = [np.linalg.norm(np.diff(line, axis=0), axis=1) for _, line, _ in way]
        tunnel = float(sum(step.sum() for step in steps))
        tail = max(0.0, (long - tunnel) / 2)
        along = rest[:, 0] if tail else rest[:, 0] * tunnel / long
        begin = tail
        for k, (host, line, into) in enumerate(way):
            here = np.r_[0.0, np.cumsum(steps[k])] + begin
            is_last = k == len(way) - 1
            mine = (along >= here[0] - 1e-9) & (along <= here[-1] + 1e-9)
            mine &= (along < here[-1]) | is_last
            if mine.any():
                place, inward = (
                    np.column_stack([np.interp(along[mine], here, of[:, i]) for i in (0, 1)])
                    for of in (line, into)
                )
                places = place + rest[mine, 1:2] * inward
                self._ride_on(host, part.points[mine], places, -0.4 * self.gap())
            begin = float(here[-1])
        for (host, line, into), i, mine in (
            (way[0], 0, along < tail - 1e-9),
            (way[-1], -1, along > long - tail + 1e-9),
        ):
            if tail < 1e-6 or not mine.any():
                continue
            out = np.abs(along[mine] - (tail if i == 0 else long - tail))
            # They hang down on the right side, a little apart, and not beyond the piece.
            room = 0.45 * float(np.ptp(work.rest[work.parts[host].points], axis=0).min())
            out *= min(1.0, room / tail)
            other = line[1] - line[0] if i == 0 else line[-2] - line[-1]
            down = into[i] + 0.25 * other / max(float(np.linalg.norm(other)), 1e-12)
            down /= np.linalg.norm(down)
            across = np.array([-down[1], down[0]])
            places = line[i] + out[:, None] * down + rest[mine, 1:2] * across
            self._ride_on(host, part.points[mine], places, self.gap())
        self.shown.append(ribbon)

    def _beside(self, run: Indices, inset: float) -> tuple[int, Points, Points]:
        """
        A line of a ring as drawn, moved into its piece, and the way inward at each place.
        """
        work = self.work
        host = int(work.owner[run[0]])
        line = work.rest[run]
        along = np.gradient(line, axis=0)
        into = np.column_stack([-along[:, 1], along[:, 0]])
        into /= np.maximum(np.linalg.norm(into, axis=1), 1e-12)[:, None]
        middle = work.rest[work.parts[host].points].mean(axis=0)
        if ((middle - line) * into).sum() < 0:
            into = -into
        return host, line + inset * into, into

    def _ride_on(self, host: int, points: Indices, places: Points, above: float) -> None:
        rider = self.work.on(host, places)
        rider.points, rider.above = points, above
        self.work.riders.append(rider)

    # Layers and the rest.

    def _stack(self, _operation: dict) -> None:
        self._pile()

    def _fuse(self, _operation: dict) -> None:
        self._pile()

    def _pile(self) -> None:
        """
        Lay pieces on each other, each with the side up that the instructions name. What no seam
        holds moves along with the piece that it lies on from then on.
        """
        work = self.work
        layers = work.scene["steps"][self.step]["layers"]
        numbers = [work.number[layer["piece"]] for layer in layers]
        held = [i for i, layer in enumerate(layers) if layer["side"]]
        if not held:
            self.enter([[number] for number in numbers])
            self.picture()
            return
        first = numbers[held[0]]
        gap = max(0.0012, 0.005 * work.size(work.group(first)))
        goal = self._piled(layers, numbers, held, gap)
        riders = self._laid_in(layers, numbers, held, gap)
        for rider in riders.values():
            goal[rider.points] = rider.place(goal)
        base = work.group(first)
        self.shown = [part for part in self.shown if part in base]
        if self.shown:
            self.go(base, goal, 14)
        for i, number in enumerate(numbers):
            group = [number] if i in riders else work.group(number)
            new = [part for part in group if part not in self.shown]
            if not new:
                continue
            # What goes below something slides in on the table.
            is_below = bool(self.shown) and i < held[0]
            off = np.array([0.7, 0.0, 0.0 if is_below else 0.2]) * work.size(base)
            points = work.points_of(new)
            work.at[points] = goal[points]
            self.shown += new
            ways = {p: slide(goal[work.parts[p].points].copy(), off) for p in new}
            self.move(ways, 18)
        work.riders += riders.values()
        for i in held[1:]:
            below = work.parts[first].points
            for mine in work.parts[numbers[i]].ring[::6].tolist():
                away = np.linalg.norm((work.at[below] - work.at[mine])[:, :2], axis=1)
                work.held.append((mine, int(below[int(np.argmin(away))])))
            self.fixed.update(work.group(first))
        # The camera saw the layers come in from the side, and needs this long to come back.
        self.wait(26)
        self.picture()

    def _piled(self, layers: list[dict], numbers: list[int], held: list[int], gap: float) -> Points:
        """
        Where the pieces of a pile are that a seam holds: on each other by a seam that they share
        later, or by their middles.
        """
        work = self.work
        first = numbers[held[0]]
        base = work.points_of(work.group(first))
        goal, _ = self.laid(work.group(first), right_side_up=layers[held[0]]["side"] == "up")
        goal[base] -= _middle_of(goal[base]) * (1, 1, 0)
        goal[base, 2] += held[0] * gap - goal[base, 2].min()
        for i in held[1:]:
            group = work.group(numbers[i])
            if first in group:
                continue
            mine = work.points_of(group)
            shared = self._shared(first, numbers[i])
            if shared is None:
                flat, _ = self.laid(group, right_side_up=layers[i]["side"] == "up")
                here, there = (work.parts[k].points for k in (numbers[i], first))
                goal[mine] = flat[mine] + _middle_of(goal[there]) - _middle_of(flat[here])
            else:
                a, b = shared
                is_up = self._up(work.at, int(b[len(b) // 2]))
                lay, _ = fit(work.at[b], goal[a], flip=is_up != (layers[i]["side"] == "up"))
                goal[mine] = lay.of(work.at[mine])
            goal[mine, 2] += i * gap - goal[mine, 2].min()
        return goal

    def _laid_in(
        self, layers: list[dict], numbers: list[int], held: list[int], gap: float
    ) -> dict[int, Rider]:
        """
        How the loose layers of a pile lie on the pieces that hold them.
        """
        out = {}
        for i, layer in enumerate(layers):
            if layer["on"]:
                name, ring = layer["on"]
                below = next(k for k in held if layers[k]["piece"] == name)
                up = 1.0 if layers[below]["side"] == "up" else -1.0
                out[i] = self._lain(numbers[i], numbers[below], ring)
                out[i].above = (i - below) * gap * up
        return out

    def _lain(self, part: int, host: int, ring: list[dict]) -> Rider:
        """
        A piece on another one, where its outline lies there.
        """
        work = self.work
        there = np.array([(p["x_mm"], p["y_mm"], 0.0) for p in ring]) * MM
        mine, own = (
            np.column_stack([work.rest[points], np.zeros(len(points))])
            for points in (work.parts[part].points, work.parts[part].ring)
        )
        lay, _ = min((fit(own, there, flip=flip) for flip in (False, True)), key=lambda f: f[1])
        rider = work.on(host, lay.of(mine)[:, :2])
        rider.points, rider.on_flat = work.parts[part].points, LOW
        return rider

    def _shared(self, first: int, second: int) -> tuple[Indices, Indices] | None:
        """
        The points of a seam that holds two parts.
        """
        for name in self.work.scene["seams"]:
            rows = self.work.rows(name, {first, second})
            owner = self.work.owner[rows.points]
            if (owner == first).any() and (owner == second).any():
                return _facing(rows.points, owner == first, owner == second)
        return None

    def _press(self, operation: dict) -> None:
        self._go_on()
        target = operation["target"]
        points = self._points_at(target)
        self.enter([self.work.group(int(self.work.owner[points[0]]))])
        self.face(points)
        self.glow = (
            self.lines_of(points)
            if "seam" not in target
            else self.lines_of(self.work.rows(target["seam"]).points[:, 0])
        )
        self.wait(16)
        self.picture()
        self.glow = []

    def _manual(self, _operation: dict) -> None:
        self._go_on()
        self.wait(14)

    def _go_on(self) -> None:
        """
        Push in the lining that hangs out after its gap was closed.
        """
        if self.waiting:
            self._tuck(*self.waiting)

    def _points_at(self, target: dict) -> Indices:
        """
        The points of a gap in a seam, or of some edges.
        """
        if "seam" in target:
            rows = self.work.rows(target["seam"])
            return rows.points[rows.gap].ravel() if rows.gap.any() else rows.points[:, 0]
        return np.concatenate(self.along(self._strips_of(target)))


def _facing(points: Indices, first: Indices, second: Indices) -> tuple[Indices, Indices]:
    """
    For each place of a seam that has both, a point of the first and one of the second part.
    """
    rows = first.any(axis=1) & second.any(axis=1)
    a = points[rows, np.argmax(first[rows], axis=1)]
    b = points[rows, np.argmax(second[rows], axis=1)]
    return a, b


def _nearest(points: Points, line: Points, there: Points) -> tuple[Points, Points]:
    """
    For each point the place on a line that is closest to it, as it is in `there`, and how far.
    """
    a, b = line[:-1], line[1:]
    along = b - a
    share = ((points[:, None] - a) * along).sum(axis=2) / np.maximum((along**2).sum(axis=1), 1e-15)
    share = np.clip(share, 0, 1)
    away = np.linalg.norm(points[:, None] - (a + share[:, :, None] * along), axis=2)
    best = np.argmin(away, axis=1)
    rows = np.arange(len(points))
    part = share[rows, best][:, None]
    return there[best] * (1 - part) + there[best + 1] * part, away[rows, best]


def _linked(pairs: Indices, owner: Indices, part: int) -> set[int]:
    """
    The parts that some pairs of points link to one, over others or not.
    """
    links = {tuple(pair) for pair in owner[pairs].tolist()}
    found = {part}
    while True:
        more = {p for link in links if found & set(link) for p in link} - found
        if not more:
            return found
        found |= more


def along(line: Points, rest: Points) -> Points:
    """
    A strap on a line of a panel, with its middle on the middle of the line.
    """
    steps = np.linalg.norm(np.diff(line, axis=0), axis=1)
    at = np.concatenate([[0.0], np.cumsum(steps)])
    ways = np.diff(line, axis=0) / np.maximum(steps, 1e-12)[:, None]
    along = rest[:, 0] + (at[-1] - rest[:, 0].max()) / 2
    side = np.clip(np.searchsorted(at, along, side="right") - 1, 0, len(steps) - 1)
    way = ways[side]
    # What is longer than the line goes straight on.
    middle = line[side] + (along - at[side])[:, None] * way
    return middle + rest[:, 1:2] * way[:, ::-1] * (-1.0, 1.0)


def _held(points: Indices, held: Indices) -> list[Indices]:
    """
    The parts of a line that are held.
    """
    cuts = np.flatnonzero(np.diff(held.astype(int))) + 1
    pieces, flags = np.split(points, cuts), np.split(held, cuts)
    return [p for p, f in zip(pieces, flags, strict=True) if f[0]]


def _middle_of(points: Points) -> Points:
    return (points.min(axis=0) + points.max(axis=0)) / 2


def _unit(way: Points) -> Points:
    return way / max(float(np.linalg.norm(way)), 1e-12)
