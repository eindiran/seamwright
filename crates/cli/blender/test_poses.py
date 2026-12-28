"""
Tests of the placements and of the cloth. Blender runs them, as in `crates/cli/tests/film.rs`.
"""

import math
import sys
import traceback
from pathlib import Path
from typing import TYPE_CHECKING

import numpy as np

sys.path.insert(0, str(Path(__file__).parent))

from cloth import Cloth, neighbors
from form import volume
from play import Play
from poses import carry, closed, fit, fit_space, fold_between, through, wrapped
from stage import SMALLER, fitted
from steps import Steps, along
from work import MM, Work

if TYPE_CHECKING:
    from collections.abc import Sequence

SQUARE = np.array([[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 1.0, 0.0], [0.0, 1.0, 0.0]])


def test_a_piece_is_laid_on_another_by_turning_it_over() -> None:
    """
    The right edge of one lies on the left edge of the other, and the rest on the same side.
    """
    lay, miss = fit(SQUARE[[1, 2]], SQUARE[[0, 3]], flip=True)
    assert miss < 1e-9
    assert np.allclose(lay.of(SQUARE)[:, 0], [2.0, 0.0, 0.0, 2.0])
    beside, _ = fit(SQUARE[[1, 2]], SQUARE[[0, 3]], flip=False)
    assert np.allclose(beside.of(SQUARE)[:, 0], [-2.0, 0.0, 0.0, -2.0])


def test_a_fold_brings_two_edges_together() -> None:
    """
    The side that moves goes over the table, and a point close to the line ends up on it.
    """
    fold, miss = fold_between(SQUARE[[0, 3]], SQUARE[[1, 2]], SQUARE.mean(axis=0))
    assert miss < 1e-9
    half = fold.apply(SQUARE, 0.5, 0.0)
    assert half[1, 2] > 0.9
    done = fold.apply(np.vstack([SQUARE, [1.04, 0.5, 0.0]]), 1.0, 0.01, snap=0.1)
    assert np.allclose(done[1, :2], SQUARE[0, :2])
    assert math.isclose(done[4, 0], 1.0)


def test_a_stiff_piece_keeps_its_shape_on_its_way() -> None:
    """
    Also while it turns over.
    """
    lay, _ = fit(SQUARE[[1, 2]], SQUARE[[0, 3]], flip=True)
    way = carry(SQUARE, lay.of(SQUARE))
    side = np.linalg.norm(SQUARE[1] - SQUARE[0])
    for share in (0.0, 0.3, 0.7, 1.0):
        now = way(share)
        assert math.isclose(float(np.linalg.norm(now[1] - now[0])), side)
    assert np.allclose(way(1.0), lay.of(SQUARE))


def test_a_band_goes_around_a_rim() -> None:
    """
    It keeps its length and stands up, and what is left over goes on beyond the end.
    """
    turn = np.linspace(0, 2 * math.pi, 73)
    rim = np.column_stack([np.cos(turn), np.zeros(73), np.sin(turn)])
    around = 72 * float(np.linalg.norm(rim[1] - rim[0]))
    seam = np.column_stack([np.full(73, 0.5), np.linspace(0, around, 73)])
    band = np.concatenate([seam, seam - (0.5, 0.0), [[0.5, around + 0.2]]])
    done = wrapped(band, seam, rim, np.array([0.0, 1.0, 0.0]))
    assert np.allclose(done[:73], rim)
    assert np.allclose(done[73:146] - rim, (0.0, 0.5, 0.0))
    assert math.isclose(float(np.linalg.norm(done[146] - rim[-1])), 0.2, abs_tol=1e-6)


def test_turning_ends_in_the_mirror_image() -> None:
    """
    A shape that is turned right side out through an opening is its own mirror image beyond it.
    """
    rng = np.random.default_rng(1)
    cloud = rng.random((40, 3)) - np.array([0.5, 1.5, 0.5])
    axis, door = np.array([0.0, 1.0, 0.0]), np.zeros(3)
    depth = -cloud[:, 1] / 1.5
    done = through(cloud, depth, door, axis, 1.0)
    assert np.allclose(done, cloud * (1.0, -1.0, 1.0))
    placed = fit_space(cloud, done)
    assert np.abs(placed.of(cloud) - done).max() > 0.1


def test_a_rim_closes_to_a_line_and_the_bag_follows() -> None:
    """
    Both sides of an oval rim meet at full length, and the base stays where it is.
    """
    turn = np.linspace(0.0, math.pi, 25)
    one = np.column_stack([np.cos(turn), np.full(25, 1.0), 0.5 * np.sin(turn)])
    other = one * (1.0, 1.0, -1.0)
    base = np.column_stack([1.5 * np.linspace(1, -1, 25), np.zeros(25), np.zeros(25)])
    goal = closed(np.concatenate([one, other, base]), one, other)
    left, right, low = goal[:25], goal[25:50], goal[50:]
    assert np.abs(left - right).max() < 1e-9
    assert np.abs(left[:, 1:] - (1.0, 0.0)).max() < 1e-9
    length = np.linalg.norm(np.diff(one, axis=0), axis=1).sum()
    assert abs(np.ptp(left[:, 0]) - length) < 1e-6
    assert np.abs(low[5:20] - base[5:20]).max() < 0.02


def test_cloth_opens_to_a_tube_and_hardly_stretches() -> None:
    """
    Two layers that are sewn at both sides, with pressure between them.
    """
    n = 12
    grid = np.array([(x, y) for y in range(n + 1) for x in range(n + 1)], dtype=float) / n
    cell = np.array([y * (n + 1) + x for y in range(n) for x in range(n)])
    faces = np.concatenate(
        [
            np.column_stack([cell, cell + 1, cell + n + 2]),
            np.column_stack([cell, cell + n + 2, cell + n + 1]),
        ]
    )
    count = len(grid)
    rest = np.concatenate([grid, grid])
    start = np.column_stack([rest, np.repeat([0.0, 0.01], count)])
    both = np.concatenate([faces[:, ::-1], faces + count])
    side = np.flatnonzero((grid[:, 0] == 0.0) | (grid[:, 0] == 1.0))
    cloth = Cloth(rest, both, np.column_stack([side, side + count]))
    end = cloth.run(start, frames=40, push=0.001)[-1]
    assert np.allclose(end[side], end[side + count])
    # A circle of the same way around is 2 / pi across.
    middle = (n // 2) * (n + 1) + n // 2
    assert 0.4 < end[middle + count, 2] - end[middle, 2] < 0.7
    pairs = both[:, :2]
    now = np.linalg.norm(end[pairs[:, 0]] - end[pairs[:, 1]], axis=1)
    flat = np.linalg.norm(rest[pairs[:, 0]] - rest[pairs[:, 1]], axis=1)
    assert np.percentile(np.abs(now / flat - 1), 90) < 0.1


def test_a_band_that_is_folded_back_in_places_is_twisted() -> None:
    """
    One that stands up everywhere is not, and neither is one that lies down everywhere.
    """
    wide, high, count = 600.0, 200.0, 40
    x = np.linspace(0, wide, count + 1)
    pieces = []
    for name, tall in (("form", high), ("band", 40.0)):
        ring = [(v, 0.0) for v in x] + [(v, tall) for v in x[::-1]]
        pieces.append(
            {
                "piece": name,
                "fabric": "cotton",
                "points": [{"x_mm": a, "y_mm": b} for a, b in ring],
                "allowance_mm": [0.0] * len(ring),
                "creases": [],
                "marks": {},
                "edges": ["edge"] * len(ring),
                "finishes": {},
            }
        )
    last = 2 * count + 1
    seam = {
        "kind": "plain",
        "places": [[[0, last - i], [1, i]] for i in range(count + 1)],
        "at": (x / wide).tolist(),
        "opening": None,
        "layers": [{"face": "up"}, {"face": "down"}],
        "caught": [],
    }
    work = Work(
        {"step_mm": 15.0, "pieces": pieces, "seams": {"waist": seam}, "trims": {}, "bows": {}}
    )
    work.sewn.append("waist")
    band = work.parts[1].points
    play = Play(work)
    rows = work.rows("waist")
    flat = work.at[band].copy()
    for share, expected in ((0.0, False), (0.3, True), (1.0, False)):
        up = np.where(flat[:, 0] < share * wide * MM + 1e-9 * share, -1.0, 1.0)
        work.at[band] = flat * np.column_stack([up**2, up, up**2]) + (0.0, high * MM, 0.0)
        assert play.is_twisted(1, rows) == expected, share


def _ring(points: list[tuple[float, float]], name: str, fabric: str = "cotton") -> dict:
    return {
        "piece": name,
        "fabric": fabric,
        "points": [{"x_mm": x, "y_mm": y} for x, y in points],
        "allowance_mm": [5.0] * len(points),
        "creases": [],
        "marks": {},
        "edges": ["edge"] * len(points),
        "finishes": {},
        "is_filling": False,
    }


SIDE, PARTS = 100.0, 10


def _squares(
    more: list[dict], middle: list[list[list[int]]], steps: list[dict], *, is_padded: bool = False
) -> Work:
    """
    Two squares of which one lies on the other. The upper seam also holds a third piece, by those of
    its points that lie between each two others, and the seam around the rest has an opening. With
    padding, both seams hold batting below the front.
    """
    side, n = SIDE, PARTS
    way = [side * i / n for i in range(n)]
    square = [(x, 0.0) for x in way] + [(side, y) for y in way]
    square += [(side - x, side) for x in way] + [(0.0, side - y) for y in way]
    # The back lies on the front with its left and right exchanged.
    back = [square.index((side - x, y)) for x, y in square]
    around = [*range(3 * n, 4 * n), *range(2 * n + 1)]
    top = list(range(2 * n, 3 * n + 1))
    faces = [{"face": "up"}, {"face": "down"}]

    def seam(places: list, opening: list[float] | None, layers: list[dict]) -> dict:
        at = np.linspace(0, 1, len(places)).tolist()
        plain = {"kind": "plain", "caught": [], "zip": None}
        return {**plain, "places": places, "at": at, "opening": opening, "layers": layers}

    held = middle or [[] for _ in top]
    seams = {
        "top": seam([[[0, i], *held[k], [1, back[i]]] for k, i in enumerate(top)], None, faces),
        "around": seam([[[0, i], [1, back[i]]] for i in around], [0.4, 0.6], faces),
    }
    if middle:
        seams["top"]["layers"] = [faces[0], *faces]
    pieces = [_ring(square, "front"), _ring(square, "back"), *more]
    if is_padded:
        pieces.append(_ring(square, "pad") | {"is_filling": True, "is_batting": True})
        for data in seams.values():
            data["layers"] = [faces[0], *data["layers"]]
            data["places"] = [[[len(pieces) - 1, row[0][1]], *row] for row in data["places"]]
    scene = {"step_mm": 10.0, "pieces": pieces, "seams": seams, "trims": {}, "bows": {}}
    steps = [{"lies": None, "layers": [], **step} for step in steps]
    return Work({**scene, "steps": steps, "on_top": []})


THROUGH = {"on": "seam", "seam": "around"}


def test_what_a_seam_catches_stands_out_of_a_toy_in_the_end() -> None:
    """
    A small cushion with a strip in its upper seam: the strip is inside until the cushion is turned.
    """
    high = 20.0
    way = np.linspace(0, SIDE, PARTS + 1).tolist()
    strip = [(x, 0.0) for x in way] + [(SIDE - x, high) for x in way]
    operations = [
        {"type": "sew", "seam": "top"},
        {"type": "sew", "seam": "around"},
        {"type": "turn", "through": THROUGH},
        {"type": "stuff", "through": THROUGH},
        {"type": "close", "seam": "around"},
    ]
    middle = [[[2, k]] for k in range(PARTS + 1)]
    work = _squares([_ring(strip, "spikes")], middle, [{"operation": o} for o in operations])
    played = Steps(work)
    played.play()
    assert played.missed == []
    toy = played.body_of(0)
    assert toy is not None
    body, held = np.concatenate([work.parts[0].points, work.parts[1].points]), work.parts[2].points
    outside = played.pose(toy)
    toy.is_out = False
    inside = played.pose(toy)
    assert inside[held][:, 1].max() < inside[body][:, 1].max() + 0.003
    assert outside[held][:, 1].max() > outside[body][:, 1].max() + 0.8 * high * MM
    faces = work.faces_of([0, 1])
    assert np.isclose(volume(outside, faces), -volume(inside, faces))
    assert volume(outside, faces) > 0.1 * (SIDE * MM) ** 3
    # The finished work has the strip on top. The third direction is up in a picture.
    last = played.frames[played.pictures[-1]].at
    assert last[held][:, 2].max() > last[body][:, 2].max()


def test_a_mat_lies_flat_with_its_batting_inside() -> None:
    """
    Batting that was laid on the front, and batting that the seams hold.
    """
    square = [(0.0, 0.0), (SIDE, 0.0), (SIDE, SIDE), (0.0, SIDE)]
    pad = _ring(square, "pad") | {"is_filling": True}
    ring = [{"x_mm": x, "y_mm": y} for x, y in square]
    layers = [
        {"piece": "pad", "side": None, "on": ["front", ring]},
        {"piece": "front", "side": "up", "on": None},
    ]
    steps = [
        {"operation": {"type": "sew", "seam": "top"}},
        {"operation": {"type": "sew", "seam": "around"}},
        {"operation": {"type": "turn", "through": THROUGH}},
        {"operation": {"type": "close", "seam": "around"}},
    ]
    stack = {"operation": {"type": "stack"}, "layers": layers}
    _look_at_mat(_squares([pad], [], [stack, *steps]), lying=[0, 4])
    _look_at_mat(_squares([], [], steps, is_padded=True), lying=[3])


def _look_at_mat(work: Work, lying: list[int]) -> None:
    """
    Its front is above in the end, with the right side up, and the batting between both squares.
    """
    played = Steps(work)
    played.play()
    assert played.missed == []
    assert played.stand == 0.0
    # Nothing but the turning lifts it off the table.
    for step in (-1, *lying):
        assert np.ptp(played.frames[played.pictures[step]].at[:, 2]) < 0.05 * SIDE * MM
    front, back, inner = (work.at[work.parts[i].points] for i in range(3))
    middle = [np.median(part[:, 2]) for part in (back, inner, front)]
    assert middle == sorted(middle) and middle[0] < middle[1] < middle[2]
    a, b, c = (work.at[work.parts[0].faces[:, i]] for i in range(3))
    assert (np.cross(b - a, c - a)[:, 2] > 0).all()
    assert np.allclose(np.ptp(front[:, :2], axis=0), SIDE * MM, rtol=0.02)
    # The batting is not seen any more.
    assert played.frames[-1].shown == [0, 1]


def test_an_open_seam_and_cloth_that_goes_through_cloth_are_told() -> None:
    """
    Each seam counts by itself, and so do two pieces that cut each other.
    """
    steps = [{"operation": {"type": "sew", "seam": seam}} for seam in ("top", "around")]
    work = _squares([], [], steps)
    played = Steps(work)
    played.play()
    assert played.missed == []
    front, before = work.parts[0].points, work.at.copy()
    top = np.unique(work.rows("top").points[:, 0])
    work.at[top, 1] += 0.1 * SIDE * MM
    assert played.doubt_of_seams() == 'seam "top" is open by 10 mm'
    work.at = before
    height = np.ptp(work.at[front, 0])
    work.at[front, 2] += 0.4 * (work.at[front, 0] - work.at[front, 0].min() - height / 2)
    said = played.doubt_of_seams()
    assert said is not None and "goes through" in said


def test_the_inside_of_an_open_tube_is_no_wrong_side() -> None:
    """
    It is seen through the opening. A tube that is inside out shows its wrong side.
    """
    corners = [(0.0, 0.0), (120.0, 0.0), (120.0, 40.0), (0.0, 40.0)]
    scene = {"seams": {}, "trims": {}, "bows": {}, "on_top": [], "steps": []}
    work = Work({"step_mm": 4.0, "pieces": [_ring(corners, "tube")], **scene})
    played = Steps(work)
    played.shown, played.stand = [0], 1.0
    angle, height = 2 * math.pi * work.rest[:, 0] / (120.0 * MM), work.rest[:, 1]
    radius = 120.0 * MM / (2 * math.pi)
    shares = []
    for way in (1, -1):
        x, z = radius * np.sin(way * angle), radius * np.cos(angle)
        work.at = np.column_stack([x, height, z])
        right, wrong = played.sides_seen()[0]
        shares.append(wrong / (right + wrong))
    assert min(shares) < 0.02
    assert max(shares) > 0.7


ARCH_PLACES = 11


def test_an_envelope_has_two_backs_over_each_other() -> None:
    """
    A cushion whose two backs overlap in the middle, with a pad pushed in between them.
    """
    side, n = SIDE, PARTS
    way = [side * i / n for i in range(n)]

    def sheet(high: float, rows: int) -> list[tuple[float, float]]:
        up = [high * i / rows for i in range(rows)]
        around = [(x, 0.0) for x in way] + [(side, y) for y in up]
        return around + [(side - x, high) for x in way] + [(0.0, high - y) for y in up]

    front, back = sheet(side, n), sheet(0.6 * side, 6)

    def on(low: float, i: int) -> list[int]:
        # Both backs lie on the front with their left and right exchanged.
        x, y = front[i]
        found = [k for k, (a, b) in enumerate(back) if np.allclose((side - x, y), (a, b + low))]
        return found[:1]

    places = [
        [[0, i], *([1, k] for k in on(0.4 * side, i)), *([2, k] for k in on(0.0, i))]
        for i in range(len(front))
    ]
    faces = [{"face": "up"}, {"face": "down"}, {"face": "down"}]
    runs: dict[str, Sequence[int]] = {
        "top": range(20, 31),
        "bottom": range(11),
        "low": range(10, 15),
        "high": range(16, 21),
        "other_high": range(30, 35),
        "other_low": (36, 37, 38, 39, 0),
        "middle": range(14, 17),
        "other": range(34, 37),
    }
    seams = {}
    for name, run in runs.items():
        rows = [places[i] for i in run]
        if name not in ("middle", "other"):
            # Of two backs at a corner of the overlap, the one that goes on belongs to this seam.
            part = 1 if "high" in name or name == "top" else 2
            rows = [[row[0], *(p for p in row if p[0] == part)] for row in rows]
        seams[name] = {
            "kind": "plain",
            "caught": [],
            "zip": None,
            "opening": None,
            "places": rows,
            "at": np.linspace(0, 1, len(rows)).tolist(),
            "layers": faces[: len(rows[0])],
        }
    pieces = [_ring(front, "front"), _ring(back, "upper"), _ring(back, "lower")]
    through = {"on": "edges", "edges": [{"piece": "upper", "edge": "edge"}]}
    operations: list[dict] = [{"type": "sew", "seam": name} for name in seams]
    operations += [{"type": "turn", "through": through}, {"type": "insert_pad", "through": through}]
    steps = [{"operation": o, "lies": None, "layers": []} for o in operations]
    scene = {"step_mm": 10.0, "pieces": pieces, "seams": seams, "trims": {}, "bows": {}}
    work = Work({**scene, "steps": steps, "on_top": []})
    played = Steps(work)
    played.play()
    assert played.missed == []
    cushion = played.body_of(0)
    assert cushion is not None and cushion.over is not None
    assert cushion.over.base == 0
    # In the middle, the upper one is outside once the cushion is turned, and inside before.
    center = np.array([[50.0, 50.0], [50.0, 10.0], [50.0, 50.0]]) * MM
    spots = [
        part.points[np.argmin(np.linalg.norm(work.rest[part.points] - place, axis=1))]
        for part, place in zip(work.parts[:3], center, strict=True)
    ]
    for is_out in (True, False):
        cushion.is_out = is_out
        at = played.pose(cushion)
        upper, lower = (float(np.linalg.norm(at[spots[0]] - at[spots[i]])) for i in (1, 2))
        assert (upper > lower) == is_out, (upper, lower)


def test_a_lining_lies_in_its_shell_and_a_pair_side_by_side() -> None:
    """
    Two bags with a pocket at one side, of which only the outline tells where the lining has to go.
    """
    outline = [(x, 0.0) for x in range(0, 60, 10)] + [(60.0, y) for y in range(0, 40, 10)]
    outline += [(x, 40.0) for x in range(60, 90, 10)] + [(90.0, y) for y in range(40, 70, 10)]
    outline += [(x, 70.0) for x in range(90, 60, -10)] + [(60.0, y) for y in range(70, 100, 10)]
    outline += [(x, 100.0) for x in range(60, 0, -10)] + [(0.0, y) for y in range(100, 0, -10)]
    ring = [(float(x), float(y)) for x, y in outline]
    turned = [(-x, y) for x, y in ring[:1] + ring[:0:-1]]
    count = len(ring)
    pieces, seams, operations = [], {}, []
    faces = [{"face": "up"}, {"face": "down"}]
    for side in ("left", "right"):
        first = len(pieces)
        for kind, fabric in (("shell", "canvas"), ("lining", "cotton")):
            shapes = (ring, turned) if kind == "shell" else (turned, ring)
            for half, shape in zip(("front", "back"), shapes, strict=True):
                pieces.append(_ring(shape, f"{side}_{kind}_{half}", fabric))
        mouth = [(i, (count - i) % count) for i in range(7)]
        around = [(i, (count - i) % count) for i in [*range(6, count), 0]]
        for name, a, b, places in (
            ("shell", 0, 1, around),
            ("lining", 2, 3, around),
            ("front", 0, 2, mouth),
            ("back", 1, 3, mouth),
        ):
            is_drawn = a != 0 and name != "shell"
            rows = [[[first + a, i], [first + b, j]] for i, j in places]
            if is_drawn:
                rows = [[[first + a, j], [first + b, i]] for i, j in places]
            seams[f"{side}_{name}"] = {
                "kind": "plain",
                "caught": [],
                "zip": None,
                "opening": [0.4, 0.6] if name == "lining" else None,
                "places": rows,
                "at": np.linspace(0, 1, len(rows)).tolist(),
                "layers": faces,
            }
            operations.append({"operation": {"type": "sew", "seam": f"{side}_{name}"}})
        through = {"on": "seam", "seam": f"{side}_lining"}
        operations += [
            {"operation": {"type": "turn", "through": through}},
            {"operation": {"type": "close", "seam": f"{side}_lining"}},
            {
                "operation": {
                    "type": "insert",
                    "piece": f"{side}_lining_front",
                    "into": f"{side}_shell_front",
                },
                "inner": [f"{side}_lining_front", f"{side}_lining_back"],
            },
        ]
    scene = {"step_mm": 10.0, "pieces": pieces, "seams": seams, "trims": {}, "bows": {}}
    steps = [{"lies": None, "layers": [], **step} for step in operations]
    work = Work({**scene, "steps": steps, "on_top": []})
    played = Steps(work)
    played.play()
    assert played.missed == []
    assert sorted(played.shown) == list(range(8))
    left, right = (work.at[work.points_of(list(range(k, k + 4)))] for k in (0, 4))
    assert left[:, 0].max() < right[:, 0].min()
    # The pocket of the lining is in that of the shell, and nothing of it is outside.
    for k in (0, 4):
        shell, lining = (work.at[work.points_of([k + i, k + i + 1])] for i in (0, 2))
        assert (lining.min(axis=0) > shell.min(axis=0) - 0.001).all()
        assert (lining.max(axis=0) < shell.max(axis=0) + 0.001).all()
        assert np.ptp(lining[:, 0]) > 0.8 * np.ptp(shell[:, 0])


def _arched(high: float) -> list[tuple[float, float]]:
    """
    A piece with a straight lower edge and an arched upper one.
    """
    way = [SIDE * i / (ARCH_PLACES - 1) for i in range(ARCH_PLACES)]
    top = [(x, high + 0.12 * SIDE * (1 - (2 * x / SIDE - 1) ** 2)) for x in reversed(way)]
    return [*((x, 0.0) for x in way), (SIDE, high / 2), *top, (0.0, high / 2)]


def test_two_halves_with_an_arched_seam_are_folded_along_it() -> None:
    """
    They cannot lie flat when they are opened. The lining is folded inside of them.
    """
    last = ARCH_PLACES - 1
    first_of_top, count = last + 2, 2 * ARCH_PLACES + 2
    over = [last - i for i in range(ARCH_PLACES)]
    over += [count - 1, *(first_of_top + last - i for i in range(ARCH_PLACES)), last + 1]
    top = range(first_of_top, first_of_top + ARCH_PLACES)
    round_it = [first_of_top + last, count - 1, *range(first_of_top + 1)]
    names, highs = ["inside", "outside", "lining_in", "lining_out"], [60.0, 40.0, 60.0, 40.0]
    pieces = [_ring(_arched(high), name) for name, high in zip(names, highs, strict=True)]

    def seam(places: list, opening: list[float] | None = None) -> dict:
        at = np.linspace(0, 1, len(places)).tolist()
        layers = [{"face": "up"}, {"face": "down"}]
        plain = {"kind": "plain", "caught": [], "zip": None, "layers": layers}
        return {**plain, "places": places, "at": at, "opening": opening}

    around = [[[piece, i], [piece + 2, over[i]]] for piece in (0, 1) for i in round_it]
    seams = {
        "arch": seam([[[0, i], [1, over[i]]] for i in top]),
        "lining_arch": seam([[[2, i], [3, over[i]]] for i in top]),
        "around": seam(around, [0.15, 0.3]),
    }
    operations = [
        *({"type": "sew", "seam": name} for name in seams),
        {"type": "turn", "through": THROUGH},
        {"type": "close", "seam": "around"},
    ]
    scene = {"step_mm": 10.0, "pieces": pieces, "seams": seams, "trims": {}, "bows": {}}
    steps = [{"operation": o, "lies": None, "layers": []} for o in operations]
    work = Work({**scene, "steps": steps, "on_top": []})
    played = Steps(work)
    played.play()
    assert played.missed == []
    body = played.body_of(0)
    assert body is not None and body.is_folded
    assert played.widest_gap([0, 1, 2, 3])[0] < 0.01 * SIDE * MM
    assert played.most_cut([0, 1, 2, 3])[0] == 0
    # The two outer pieces are above and below, and the lining is between them.
    height = [float(np.median(work.at[work.parts[i].points][:, 2])) for i in range(4)]
    assert abs(height[0]) > 1.5 * abs(height[2]) and abs(height[1]) > 1.5 * abs(height[3])
    assert np.sign(height[0]) == np.sign(height[2]) == -np.sign(height[1]) == -np.sign(height[3])


def test_a_loop_stands_out_of_a_bound_edge() -> None:
    """
    Nothing is turned after the binding, so the loop is outside from then on.
    """
    scene = _squares([], [], [{"operation": {"type": "sew", "seam": "top"}}]).scene
    made = {"type": "bought", "what": "tape"}
    scene["trims"] = {"loop": {"made": made, "length_mm": 60.0, "width_mm": 8.0}}
    scene["seams"]["top"] |= {
        "kind": "bound",
        "caught": [{"trim": "loop", "end": end, "at": 0.5} for end in ("start", "end")],
        "layers": [{"face": "up", "allowance_mm": 0.0}, {"face": "down", "allowance_mm": 0.0}],
    }
    work = Work(scene)
    played = Steps(work)
    played.play()
    assert played.missed == []
    loop, front = (work.at[work.parts[i].points] for i in (work.ribbon["loop"], 0))
    edge = work.at[work.rows("top").points[:, 0]].mean(axis=0)
    out = edge - front.mean(axis=0)
    out /= np.linalg.norm(out)
    # Half of its length, and half of its width around the bend.
    assert 28.0 * MM < float(((loop - edge) @ out).max()) < 35.0 * MM
    assert float(((loop - edge) @ out).min()) > -4.0 * MM
    assert {kind for _, _, kind in played.frames[-1].bands} == {"binding"}


def test_a_long_text_gets_smaller_letters() -> None:
    """
    It is cut only where the smallest ones do not fit.
    """
    short, size = fitted("Sew seam A.", 3)
    assert (short, size) == (["Sew seam A."], 1.0)
    lines, size = fitted("word " * 80, 3)
    assert SMALLER[-1] < size < 1.0
    assert len(lines) * size <= 3 and " ".join(lines).count("word") == 80
    lines, size = fitted("word " * 400, 3)
    assert size == SMALLER[-1] and lines[-1].endswith(" ...")


def test_embroidery_stays_on_its_piece() -> None:
    """
    A motif is on the table with its piece from its step on, at its place and on the right side.
    """
    pieces = [_ring([(0.0, 0.0), (90.0, 0.0), (90.0, 60.0), (0.0, 60.0)], "face")]
    scene = {"step_mm": 10.0, "pieces": pieces, "seams": {}, "trims": {}, "bows": {}, "on_top": []}
    nose = {"type": "embroider", "piece": "face", "thread": "black thread"}
    text = "Embroider a nose with black thread. " * 4
    steps = [{"operation": nose, "lies": [{"x_mm": 60.0, "y_mm": 20.0}], "text": text}]
    work = Work({**scene, "steps": steps})
    played = Steps(work)
    played.play()
    assert played.missed == []
    motif = work.parts[work.motifs[0]]
    assert played.frames[-1].shown == [0, work.motifs[0]]
    spot = work.at[motif.points] - work.at[work.parts[0].points[0]]
    assert np.allclose(spot[0, :2], (60.0 * MM, 20.0 * MM))
    assert (spot[:, 2] > 0).all()
    # The film shows the step for about as long as it takes to read it.
    shown = sum(1 + played.holds.get(i, 0) for i, f in enumerate(played.frames) if f.step == 0)
    assert 6 * 24 < shown < 7 * 24


def test_stitches_run_along_a_marked_line() -> None:
    """
    They lie on the cloth where the mark is, from its first point to its last one.
    """
    pieces = [_ring([(0.0, 0.0), (90.0, 0.0), (90.0, 60.0), (0.0, 60.0)], "pocket")]
    pieces[0]["marks"] = {"divider": [{"x_mm": 30.0, "y_mm": 0.0}, {"x_mm": 30.0, "y_mm": 60.0}]}
    scene = {"step_mm": 10.0, "pieces": pieces, "seams": {}, "trims": {}, "bows": {}, "on_top": []}
    divide = {"type": "stitch_line", "piece": "pocket", "marks": ["divider"]}
    work = Work({**scene, "steps": [{"operation": divide, "lies": [], "text": "Divide it."}]})
    played = Steps(work)
    played.play()
    assert played.missed == []
    (line,) = played.frames[-1].lines
    sewn = work.at[line.points] - work.at[work.parts[0].points[0]]
    assert np.allclose(sewn[:, 0], 30.0 * MM, atol=0.2 * MM)
    assert np.allclose(sewn[[0, -1], 1], (0.0, 60.0 * MM), atol=0.2 * MM)
    assert line.share == 1.0 and not line.is_active


def test_a_strap_follows_the_line_that_it_is_stitched_onto() -> None:
    """
    Up along a line, and around the corner of another one. What is too long goes straight on.
    """
    rest = np.array([(x, y) for x in (0.0, 1.0, 2.0) for y in (-0.1, 0.1)])
    up = along(np.array([(5.0, 0.0), (5.0, 2.0)]), rest)
    assert np.allclose(up, [(5.0 - y, x) for x, y in rest])
    bent = along(np.array([(0.0, 0.0), (1.0, 0.0), (1.0, 0.5)]), rest)
    assert np.allclose(bent[2], (0.75, -0.1))
    assert np.allclose(bent[4], (1.1, 0.75))


def test_a_step_whose_cloth_has_no_place_is_undone_and_reported() -> None:
    """
    Its pictures would be blank. The steps around it are still shown.
    """
    pieces = [_ring([(0.0, 0.0), (90.0, 0.0), (90.0, 90.0), (0.0, 90.0)], "mat")]
    scene = {"step_mm": 10.0, "pieces": pieces, "seams": {}, "trims": {}, "bows": {}, "on_top": []}
    steps = [{"operation": {"type": kind}, "lies": None} for kind in ("manual", "spoil", "manual")]
    work = Work({**scene, "steps": steps})
    played = Steps(work)

    def spoil(_operation: dict) -> None:
        played.snap()
        work.at[0] = np.nan
        played.snap()

    vars(played)["_spoil"] = spoil
    played.play()
    assert played.missed[0] == (1, "the cloth flew apart")
    assert [step for step, _ in played.missed] == [1, 2, -1]
    assert all(np.isfinite(frame.at).all() for frame in played.frames)
    assert sorted(played.pictures) == [-1, 0, 1, 2]


def test_neighbors_share_a_side() -> None:
    """
    Two triangles of a square are neighbors once.
    """
    found = neighbors(np.array([[0, 1, 2], [0, 2, 3]]))
    assert np.sort(found, axis=1).tolist() == [[0, 1]]


def main() -> None:
    """
    Run all tests, and end with an error when one fails.
    """
    failed = 0
    for name, test in list(globals().items()):
        if name.startswith("test_"):
            try:
                test()
            except AssertionError:
                failed += 1
                traceback.print_exc()
            print(("FAILED " if failed else "passed ") + name, flush=True)
    if failed:
        sys.exit(1)


main()
