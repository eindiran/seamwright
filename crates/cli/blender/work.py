"""
The work as one mesh: every piece with its points, and the seams that are sewn so far.
"""

import math
from collections.abc import Collection
from dataclasses import dataclass, field
from itertools import pairwise

import numpy as np
from mathutils import Vector
from mathutils.geometry import delaunay_2d_cdt

from cloth import Cloth
from poses import Indices, Mask, Placement, Points, fit, fit_space

MM = 0.001
# The mean of all directions in which a piece looks is about this long when it is flat.
FLAT = 0.9


@dataclass
class Part:
    """
    A piece, or a finished strap.
    """

    name: str
    fabric: str
    points: Indices
    ring: Indices
    allowance: Points
    faces: Indices
    # How much of the allowance is seen once it is folded, which is half of it in a double hem.
    band: Points = field(default_factory=lambda: np.zeros(0))
    # Empty for a piece of the pattern, else what became of one: ribbon, strip, or bow. A motif is
    # embroidered.
    kind: str = ""
    ends: dict[str, Indices] = field(default_factory=dict)


@dataclass
class Rows:
    """
    The points of a seam, one column for each layer. `gap` marks the places that stay open.
    """

    points: Indices
    gap: Mask
    flips: list[bool]


@dataclass(eq=False)
class Rider:
    """
    Points that lie on a mesh: the corners of the face below each one, and its place between them.
    `whole` are all faces of the piece.
    """

    points: Indices
    corners: Indices
    shares: Points
    # One height for all points, or one for each.
    above: float | Points
    whole: Indices
    # What is left of the height where the piece lies flat. A high strap hides what is behind it.
    on_flat: float = 1.0

    def place(self, at: Points) -> Points:
        """
        Where the points are when the mesh is somewhere.
        """
        normal, all_over = (_normals(at, faces) for faces in (self.corners, self.whole))
        mean = all_over.mean(axis=0)
        if np.linalg.norm(mean) > FLAT:
            # A flat piece slopes at its edges, and a few squeezed triangles can face the other way.
            normal = mean[None] / np.linalg.norm(mean)
            normal *= self.on_flat
        flat = sum(self.shares[:, i : i + 1] * at[self.corners[:, i]] for i in range(3))
        return flat + self.above * normal


class Work:
    """
    Where every point of a design is, and what is sewn.
    """

    def __init__(self, scene: dict) -> None:
        """
        Every piece lies flat in its own place, and nothing is sewn.
        """
        self.scene = scene
        self.step = scene["step_mm"] * MM
        self.parts: list[Part] = []
        self._rest: list[Points] = []
        self._count = 0
        rings = []
        for piece in scene["pieces"]:
            corners = np.array([(p["x_mm"], p["y_mm"]) for p in piece["points"]]) * MM
            creases = [
                np.array([(p["x_mm"], p["y_mm"]) for p in line]) * MM for line in piece["creases"]
            ]
            points, faces = _filled(corners, self.step, creases)
            part = self._add(piece["piece"], piece["fabric"], points, faces)
            part.ring = part.points[: len(corners)]
            part.allowance = np.array(piece["allowance_mm"]) * MM
            folds = {e: f.get("folds", 1) for e, f in piece["finishes"].items()}
            part.band = part.allowance / [max(folds.get(edge, 1), 1) for edge in piece["edges"]]
            rings.append(part)
        self._pieces = rings
        self.bows: dict[str, Points] = {}
        self.riders: list[Rider] = []
        self.held: list[tuple[int, int]] = []
        self.hosts: dict[int, int] = {}
        for name, trim in scene["trims"].items():
            self._ribbon(name, trim)
            if trim["made"]["type"] == "fabric":
                self._strip(name, trim)
        for name, bow in scene["bows"].items():
            self._bow(name, bow)
        self.motifs: dict[int, int] = {}
        # The part of a line that a step stitches along, and its points in order.
        self.tracks: dict[int, tuple[int, list[Indices]]] = {}
        for i, step in enumerate(scene.get("steps", [])):
            if step["operation"]["type"] == "embroider":
                self._motif(i, step)
            elif step["operation"]["type"] == "stitch_line":
                self._track(i, step["operation"])
        self.number = {p.name: i for i, p in enumerate(self.parts) if not p.kind}
        self.ribbon = {p.name: i for i, p in enumerate(self.parts) if p.kind in ("ribbon", "bow")}
        self.strip = {p.name: i for i, p in enumerate(self.parts) if p.kind == "strip"}
        self.rest = np.concatenate(self._rest)
        self.faces = np.concatenate([p.faces for p in self.parts])
        self.at = np.column_stack([self.rest, np.zeros(len(self.rest))])
        self.owner = np.zeros(len(self.rest), dtype=np.int64)
        for i, part in enumerate(self.parts):
            self.owner[part.points] = i
        self.sewn: list[str] = []
        self.closed: set[str] = set()
        # Batting that seams hold lies on the fabric beside it, and is no layer of its own.
        self.batting = {i for i, piece in enumerate(scene["pieces"]) if piece.get("is_batting")}
        # The pieces that seams only hold between their outer layers, such as spikes.
        layers = [self.owner[self.rows(seam).points] for seam in scene["seams"]]
        inner = {int(i) for owner in layers for i in np.unique(owner[:, 1:-1])}
        self.between = inner - {int(i) for owner in layers for i in np.unique(owner[:, [0, -1]])}

    def _add(self, name: str, fabric: str, points: Points, faces: Indices) -> Part:
        index = np.arange(len(points)) + self._count
        part = Part(name, fabric, index, index[:0], np.zeros(0), faces + self._count)
        self._count += len(points)
        self._rest.append(points)
        self.parts.append(part)
        return part

    def _ribbon(self, name: str, trim: dict) -> None:
        """
        A finished strap, or a bought one, as a grid with three points across.
        """
        long, wide = trim["length_mm"] * MM, trim["width_mm"] * MM
        strip = next((p for p in self.scene["pieces"] if p["piece"] == name), None)
        fabric = strip["fabric"] if strip else trim["made"]["what"]
        count = int(np.clip(round(long / max(self.step, wide / 2)), 8, 80))
        x, y = np.meshgrid(
            np.linspace(0, long, count + 1), np.linspace(-wide / 2, wide / 2, 3), indexing="ij"
        )
        corner = np.arange(3 * count).reshape(count, 3)[:, :2].ravel()
        faces = np.concatenate(
            [
                np.column_stack([corner, corner + 3, corner + 4]),
                np.column_stack([corner, corner + 4, corner + 1]),
            ]
        )
        part = self._add(name, fabric, np.column_stack([x.ravel(), y.ravel()]), faces)
        part.kind = "ribbon"
        part.ends = {"start": part.points[:3], "end": part.points[-3:]}

    def _strip(self, name: str, trim: dict) -> None:
        """
        What a strap is made from, as a grid that can be folded along its quarters.
        """
        long = trim["length_mm"] * MM
        layers = 4 if trim["made"]["fold"] == "in_four" else 2
        seams = 0 if layers == 4 else 2 * trim["made"]["allowance_mm"]
        wide = (layers * trim["width_mm"] + seams) * MM
        count = int(np.clip(round(long / max(self.step, wide / 8)), 8, 80))
        x, y = np.meshgrid(
            np.linspace(-long / 2, long / 2, count + 1),
            np.linspace(-wide / 2, wide / 2, 9),
            indexing="ij",
        )
        corner = np.arange(9 * count).reshape(count, 9)[:, :8].ravel()
        faces = np.concatenate(
            [
                np.column_stack([corner, corner + 9, corner + 10]),
                np.column_stack([corner, corner + 10, corner + 1]),
            ]
        )
        fabric = next(p["fabric"] for p in self.scene["pieces"] if p["piece"] == name)
        self._add(name, fabric, np.column_stack([x.ravel(), y.ravel()]), faces).kind = "strip"

    def _bow(self, name: str, bow: dict) -> None:
        """
        A made-up bow: two loops, a knot, and tails, around its middle.
        """
        wide, high = bow["width_mm"] * MM, bow["height_mm"] * MM
        ways = []
        t = np.linspace(0, 1, 25)
        for side in (-1, 1):
            bulge = np.sin(math.pi * t)
            line = np.column_stack(
                [
                    side * wide / 2 * bulge**0.8,
                    0 * t,
                    0.16 * wide * np.sin(2 * math.pi * t) + 0.05 * wide,
                ]
            )
            ways.append((line, high / 2 * (0.3 + 0.7 * bulge)))
        if bow["tails"]:
            long = self.scene["trims"][bow["tails"]]["length_mm"] * MM / 2
            for side in (-1, 1):
                line = np.outer(t, (side * 0.45 * long, -0.85 * long, 0.0))
                line[:, 2] += 0.01 * wide
                ways.append((line, np.full(len(t), 0.16 * high) + 0.12 * high * t))
        turn = np.linspace(0, 2 * math.pi, 17)
        knot = np.column_stack(
            [0.07 * wide * np.cos(turn), 0 * turn, 0.05 * wide + 0.075 * wide * np.sin(turn)]
        )
        ways.append((knot, np.full(len(turn), 0.2 * high)))
        points, faces, base = [], [], 0
        for i, (line, half) in enumerate(ways):
            is_tail = i >= 2 and i < len(ways) - 1
            across = (
                np.array([0.88, 0.47 * np.sign(line[-1, 0]), 0.0])
                if is_tail
                else np.array([0.0, 1.0, 0.0])
            )
            points += [line - half[:, None] * across, line + half[:, None] * across]
            n = np.arange(len(line) - 1) + base
            faces += [
                np.column_stack([n, n + 1, n + 1 + len(line)]),
                np.column_stack([n, n + 1 + len(line), n + len(line)]),
            ]
            base += 2 * len(line)
        shape = np.concatenate(points)
        fabric = next(p["fabric"] for p in self.scene["pieces"] if p["piece"] == bow["loops"])
        part = self._add(name, fabric, shape[:, :2], np.concatenate(faces))
        part.kind = "bow"
        self.bows[name] = shape

    def _motif(self, step: int, data: dict) -> None:
        """
        What a step embroiders, as a round patch of thread. Its size is not known.
        """
        host = next(p for p in self._pieces if p.name == data["operation"]["piece"])
        size = float(np.linalg.norm(np.ptp(self._rest[self._pieces.index(host)], axis=0)))
        radius = float(np.clip(0.022 * size, 3 * MM, 12 * MM))
        turn = np.linspace(0, 2 * math.pi, 24, endpoint=False)
        rim = radius * np.column_stack([np.cos(turn), 0.8 * np.sin(turn)])
        place = np.array([data["lies"][0]["x_mm"], data["lies"][0]["y_mm"]]) * MM
        n = np.arange(24)
        faces = np.column_stack([0 * n, 1 + n, 1 + (n + 1) % 24])
        points = place + np.concatenate([[(0.0, 0.0)], rim])
        self._add(f"motif {step}", data["operation"]["thread"], points, faces).kind = "motif"
        self.motifs[step] = len(self.parts) - 1

    def _track(self, step: int, operation: dict) -> None:
        """
        A hairline of cloth along some marks of a piece. The needle follows its points.
        """
        host = next(i for i, p in enumerate(self._pieces) if p.name == operation["piece"])
        size = float(np.linalg.norm(np.ptp(self._rest[host], axis=0)))
        points: list[Points] = []
        faces: list[Indices] = []
        runs = []
        for mark in operation["marks"]:
            corners = self.scene["pieces"][host]["marks"][mark]
            line = np.array([(p["x_mm"], p["y_mm"]) for p in corners]) * MM
            along = np.append(0.0, np.cumsum(np.linalg.norm(np.diff(line, axis=0), axis=1)))
            count = max(2, math.ceil(along[-1] / (0.02 * size)) + 1)
            at = np.linspace(0, along[-1], count)
            path = np.column_stack([np.interp(at, along, line[:, i]) for i in range(2)])
            way = np.gradient(path, axis=0)
            way /= np.maximum(np.linalg.norm(way, axis=1, keepdims=True), 1e-12)
            aside = 0.05 * MM * np.column_stack([-way[:, 1], way[:, 0]])
            first = sum(len(p) for p in points)
            here = first + np.arange(count)
            points += [path, path + aside]
            a, b = here[:-1], here[1:]
            faces += [
                np.column_stack([a, b, b + count]),
                np.column_stack([a, b + count, a + count]),
            ]
            runs.append(here)
        fabric = self.parts[host].fabric
        part = self._add(f"line {step}", fabric, np.concatenate(points), np.concatenate(faces))
        part.kind = "track"
        self.tracks[step] = (len(self.parts) - 1, [part.points[run] for run in runs])

    def on(self, host: int, places: Points) -> "Rider":
        """
        Where some places of the flat piece are on its mesh.
        """
        faces = self.parts[host].faces
        a, b, c = (self.rest[faces[:, i]] for i in range(3))
        whole = (b - a)[:, 0] * (c - a)[:, 1] - (b - a)[:, 1] * (c - a)[:, 0]
        found, shares = [], []
        for p in places:
            u = ((p - a)[:, 0] * (c - a)[:, 1] - (p - a)[:, 1] * (c - a)[:, 0]) / whole
            v = ((b - a)[:, 0] * (p - a)[:, 1] - (b - a)[:, 1] * (p - a)[:, 0]) / whole
            best = int(np.argmax(np.minimum(np.minimum(u, v), 1 - u - v)))
            found.append(faces[best])
            shares.append((1 - u[best] - v[best], u[best], v[best]))
        none = np.zeros(0, dtype=np.int64)
        return Rider(none, np.array(found), np.array(shares), 0.0, faces)

    def follow(self) -> None:
        """
        Move what is stitched flat onto other pieces along with them.
        """
        for rider in self.riders:
            self.at[rider.points] = rider.place(self.at)

    def hold(self, ribbon: int, end: str, points: Indices) -> None:
        """
        Fasten an end of a strap to the points that lie closest to it.
        """
        for mine in self.parts[ribbon].ends[end].tolist():
            away = np.linalg.norm(self.at[points] - self.at[mine], axis=1)
            self.held.append((mine, int(points[int(np.argmin(away))])))
        self.hosts.setdefault(ribbon, int(self.owner[points[0]]))

    def rows(self, seam: str, batting: Collection[int] = ()) -> Rows:
        """
        The points that a seam brings together, with those of the named batting.
        """
        data = self.scene["seams"][seam]
        points = np.array(
            [[self._pieces[piece].ring[point] for piece, point in row] for row in data["places"]]
        )
        at = np.array(data["at"])
        gap = np.zeros(len(at), dtype=bool)
        if data["opening"] and seam not in self.closed:
            low, high = data["opening"]
            gap = (at > low + 1e-6) & (at < high - 1e-6)
        flips = [layer["face"] == "down" for layer in data["layers"]]
        left_out = sorted(self.batting - set(batting))
        kept = np.flatnonzero(~np.isin(self.owner[points], left_out).all(axis=0))
        if len(kept) > 1:
            points, flips = points[:, kept], [flips[i] for i in kept]
        return Rows(points, gap, flips)

    def pairs(self, seams: list[str] | None = None) -> Indices:
        """
        The pairs of points that some seams, or all that are sewn, hold together.
        """
        out = [np.zeros((0, 2), dtype=np.int64)]
        for seam in self.sewn if seams is None else seams:
            rows = self.rows(seam)
            held = rows.points[~rows.gap]
            out += [held[:, i : i + 2] for i in range(held.shape[1] - 1)]
        if seams is None and self.held:
            out.append(np.array(self.held, dtype=np.int64))
        pairs = np.concatenate(out)
        return pairs[pairs[:, 0] != pairs[:, 1]]

    def group(self, part: int) -> list[int]:
        """
        The parts that hang together with one.
        """
        links = {tuple(sorted(p)) for p in self.owner[self.pairs()].tolist()}
        links |= {
            (int(self.owner[r.points[0]]), int(self.owner[r.corners[0, 0]])) for r in self.riders
        }
        found, todo = {part}, [part]
        while todo:
            here = todo.pop()
            for link in links:
                if here in link:
                    todo += [other for other in link if other not in found]
                    found.update(link)
        return sorted(found)

    def points_of(self, parts: list[int]) -> Indices:
        """
        The points of some parts.
        """
        return np.concatenate([self.parts[i].points for i in parts])

    def faces_of(self, parts: list[int]) -> Indices:
        """
        The faces of some parts.
        """
        return np.concatenate([self.parts[i].faces for i in parts])

    def flat(self, parts: list[int], first: int | None = None) -> tuple[Points, float]:
        """
        The parts opened out in the plane, each next to the one it is sewn to, with right sides
        up. The first one is upright. Also returns how far their seams are apart then.
        """
        at = self.at.copy()
        riding = {int(self.owner[r.points[0]]) for r in self.riders}
        straps = [i for i in parts if self.parts[i].kind and i not in riding]
        parts = [i for i in parts if i not in straps and i not in riding]
        if first is None:
            first = max(parts, key=lambda i: _area(self.rest[self.parts[i].ring]))
        flat = np.column_stack([self.rest, np.zeros(len(self.rest))])
        points = self.parts[first].points
        at[points] = flat[points]
        placed, pairs = {first}, self.pairs()
        while len(placed) < len(parts):
            # The seam that fits best comes first: a straight one before a curved one.
            best: tuple[int, Placement, float] | None = None
            for part in sorted(set(parts) - placed):
                here = _oriented(pairs, self.owner, part, placed)
                if len(here) > 1:
                    lay, miss = fit(flat[here[:, 0]], at[here[:, 1]], flip=False)
                    if best is None or miss < best[2]:
                        best = part, lay, miss
            if best is None:
                break
            points = self.parts[best[0]].points
            at[points] = best[1].of(flat[points])
            placed.add(best[0])
        for part in parts:
            if part in self.between:
                at[self.parts[part].points, 2] += 0.006 * self.size(parts)
        for strap in straps:
            host = self.parts[self.hosts[strap]].points
            points = self.parts[strap].points
            at[points] = fit_space(self.at[host], at[host]).of(self.at[points])
        inside = np.isin(self.owner[pairs], parts).all(axis=1)
        apart = np.linalg.norm(at[pairs[inside, 0]] - at[pairs[inside, 1]], axis=1)
        widest = float(apart.max(initial=0.0))
        if widest > 0.0005:
            points = self.points_of(parts)
            index = np.full(len(at), -1)
            index[points] = np.arange(len(points))
            cloth = Cloth(self.rest[points], index[self.faces_of(parts)], index[pairs[inside]])
            at[points] = cloth.run(at[points], frames=12, push=0.0, bend=0.0, is_flat=True)[-1]
        for rider in self.riders:
            if self.owner[rider.points[0]] in riding:
                at[rider.points] = rider.place(at)
        return at, widest

    def weld(self) -> None:
        """
        Put the points of every seam onto each other.
        """
        for a, b in self.pairs():
            self.at[a] = self.at[b] = (self.at[a] + self.at[b]) / 2

    def size(self, parts: list[int]) -> float:
        """
        The diagonal of some parts where they are.
        """
        points = self.at[self.points_of(parts)]
        return float(np.linalg.norm(points.max(axis=0) - points.min(axis=0)))


def _oriented(pairs: Indices, owner: Indices, part: int, placed: set[int]) -> Indices:
    """
    The pairs between a part and those that are placed, with the part's point first.
    """
    others = np.array(sorted(placed))
    first = (owner[pairs[:, 0]] == part) & np.isin(owner[pairs[:, 1]], others)
    second = (owner[pairs[:, 1]] == part) & np.isin(owner[pairs[:, 0]], others)
    return np.concatenate([pairs[first], pairs[second][:, ::-1]])


def _normals(at: Points, faces: Indices) -> Points:
    a, b, c = (at[faces[:, i]] for i in range(3))
    normal = np.cross(b - a, c - a)
    return normal / np.maximum(np.linalg.norm(normal, axis=1), 1e-15)[:, None]


def _area(ring: Points) -> float:
    after = np.roll(ring, -1, axis=0)
    return float((ring[:, 0] * after[:, 1] - after[:, 0] * ring[:, 1]).sum() / 2)


def _filled(ring: Points, step: float, creases: list[Points]) -> tuple[Points, Indices]:
    """
    A polygon as triangles of about one size, with sides along its creases. Its corners come first.
    """
    low, high = ring.min(axis=0), ring.max(axis=0)
    height = step * 0.866
    inner: list[Points] = []
    lines: list[tuple[int, int]] = []
    for start, end in creases:
        count = max(2, round(float(np.linalg.norm(end - start)) / step))
        marks = [int(np.argmin(np.linalg.norm(ring - p, axis=1))) for p in (start, end)]
        between = [start + (end - start) * i / count for i in range(1, count)]
        names = [marks[0], *(len(ring) + len(inner) + i for i in range(count - 1)), marks[1]]
        lines += pairwise(names)
        inner += between
    fixed = np.concatenate([ring, *(p[None] for p in inner)])
    for j in range(int((high[1] - low[1]) / height) + 1):
        for i in range(int((high[0] - low[0]) / step) + 1):
            p = low + np.array([(i + 0.5 * (j % 2)) * step, (j + 0.5) * height])
            if np.linalg.norm(fixed - p, axis=1).min() > 0.6 * step and inside(p, ring):
                inner.append(p)
    points = np.concatenate([ring, np.array(inner).reshape(-1, 2)])
    count = len(ring)
    # The triangulation compares lengths with a fixed tolerance, so it gets millimeters.
    corners = [Vector(p) for p in (points / MM).tolist()]
    border = [(i, (i + 1) % count) for i in range(count)] + lines
    done = delaunay_2d_cdt(corners, border, [list(range(count))], 1, 1e-4)
    if len(done[0]) != len(points):
        message = f"the outline touches itself: {len(points)} points became {len(done[0])}"
        raise ValueError(message)
    return points, np.array(done[2], dtype=np.int64)


def inside(p: Points, ring: Points) -> bool:
    """
    Whether a point lies within a polygon.
    """
    a, b = ring, np.roll(ring, -1, axis=0)
    crosses = (a[:, 1] > p[1]) != (b[:, 1] > p[1])
    a, b = a[crosses], b[crosses]
    left = a[:, 0] + (p[1] - a[:, 1]) / (b[:, 1] - a[:, 1]) * (b[:, 0] - a[:, 0])
    return bool((p[0] < left).sum() % 2)
