"""
What the camera sees: cloth, seam allowances, thread, a needle, and a caption.
"""

import colorsys
import math
import textwrap
from dataclasses import dataclass, field
from itertools import pairwise

import bpy
import numpy as np
from mathutils import Matrix, Vector
from mathutils.bvhtree import BVHTree

from poses import Indices, Points
from work import Part, Work

PAPER = (0.80, 0.78, 0.74)
INK = (0.055, 0.06, 0.075)
BANDS = {"binding": (0.62, 0.10, 0.16), "zip": (0.10, 0.11, 0.13), "cord": (0.93, 0.90, 0.80)}
THREAD = (0.95, 0.30, 0.04)
# Around batting and the like, which has nearly the color of the table.
OUTLINE = (0.30, 0.27, 0.22)
# The part of the picture that the caption takes.
CAPTION = 0.21
# The size of its text as a share of the width, how many letters a line has, and how many lines fit
# above a rating. A long text gets smaller letters.
TEXT, WRAP, LINES = 0.0225, 84, 3
SMALLER = (1.0, 0.86, 0.75, 0.67, 0.6)
# What reaches further than the first share of the work's size beyond it is a tie, of which only the
# second share has to be in the picture.
HANDLE, TIE = 0.8, 0.25
# It hangs this close to the camera, in meters, so that nothing gets in between.
CAPTION_AWAY = 0.015
EASES = {
    "natural": (0.10, 0.42, 0.24),
    "difficult": (0.80, 0.42, 0.02),
    "impossible": (0.75, 0.07, 0.05),
}
# Hue, saturation, and value of the right side of each fabric, in the order of their first use.
FABRICS = [
    (0.60, 0.62, 0.50),
    (0.10, 0.45, 0.88),
    (0.44, 0.42, 0.55),
    (0.95, 0.45, 0.72),
    (0.76, 0.35, 0.60),
]


# Two colors whose red, green, and blue are closer than this look alike.
ALIKE = 0.2
# The same for the thread of embroidery, by a word in its name.
THREADS = {
    "black": (0.0, 0.0, 0.06),
    "white": (0.0, 0.0, 0.95),
    "gray": (0.0, 0.0, 0.5),
    "red": (0.99, 0.85, 0.75),
    "pink": (0.95, 0.45, 0.92),
    "orange": (0.07, 0.85, 0.92),
    "yellow": (0.14, 0.75, 0.92),
    "gold": (0.12, 0.7, 0.8),
    "green": (0.36, 0.65, 0.45),
    "blue": (0.6, 0.75, 0.6),
    "purple": (0.78, 0.6, 0.55),
    "brown": (0.07, 0.6, 0.3),
}


@dataclass
class Line:
    """
    A line of stitches: points of the mesh, how much of it is sewn, and how far inside the edge.
    """

    points: Indices
    share: float = 1.0
    is_active: bool = False
    inset: float = 0.0
    # The stitches of a seam show on the wrong side only.
    is_hidden: bool = False


@dataclass
class Frame:
    """
    One picture of the film.
    """

    at: Points
    shown: list[int]
    lines: list[Line]
    folded: dict[tuple[int, int], float]
    step: int
    look: tuple[float, float]
    glow: list[Indices] = field(default_factory=list)
    # Colored bands along edges, such as a binding or a zip: points, inset, and color.
    bands: list[tuple[Indices, float, str]] = field(default_factory=list)


class Stage:
    """
    A scene in Blender that is set up once and changed for each frame.
    """

    def __init__(self, work: Work, *, width: int, height: int, samples: int) -> None:
        """
        Set up everything but the places of the points.
        """
        self.work = work
        self.scene = bpy.context.scene
        render = self.scene.render
        render.engine = "BLENDER_EEVEE"
        render.resolution_x, render.resolution_y = width, height
        self.scene.eevee.taa_render_samples = samples
        self.scene.view_settings.view_transform = "Standard"
        self._light()
        fabrics = list(dict.fromkeys(p.fabric for p in work.parts))
        own = work.scene["colors"]
        cloth = {}
        threads = {p.fabric for p in work.parts if p.kind == "motif"}
        colors = {n: colorsys.rgb_to_hsv(*(part / 255 for part in own[n])) for n in own}
        colors |= {name: _thread_color(name) for name in threads if name not in own}
        for i, name in enumerate(fabrics):
            if name not in colors:
                order = FABRICS[i % len(FABRICS) :] + FABRICS[: i % len(FABRICS)]
                colors[name] = _unlike(order, [colors[n] for n in fabrics if n in colors])
            cloth[name] = _cloth(name, colors[name])
        # A strap is folded, so that its wrong side is inside.
        straps = {
            name: _plain(name, _linear(colorsys.hsv_to_rgb(*colors[name])))
            for name in {part.fabric for part in work.parts if part.kind in ("ribbon", "bow")}
        }
        self.pieces = [
            self._piece(part, (straps if part.kind in ("ribbon", "bow") else cloth)[part.fabric])
            for part in work.parts
        ]
        self.flaps = [self._flap(part, cloth[part.fabric]) for part in work.parts]
        self.thread = self._curve("thread", _flat("thread", THREAD))
        self.glow = self._curve("glow", _flat("glow", (1.0, 0.62, 0.02)))
        self.outline = self._curve("outline", _flat("outline", OUTLINE))
        self.bands = {name: self._curve(name, _plain(name, color)) for name, color in BANDS.items()}
        self.needle = self._needle()
        self.ground = self._ground()
        self.camera = self._camera()
        self.texts = self._captions()
        self._views: list[Points] = []

    def _new(self, name: str, data: bpy.types.ID | None) -> bpy.types.Object:
        thing = bpy.data.objects.new(name, data)
        self.scene.collection.objects.link(thing)
        return thing

    def _light(self) -> None:
        world = bpy.data.worlds.new("world")
        self.scene.world = world
        world.use_nodes = True
        world.node_tree.nodes["Background"].inputs[0].default_value = (0.95, 0.97, 1.0, 1.0)
        world.node_tree.nodes["Background"].inputs[1].default_value = 0.42
        for name, energy, angle, turn in (
            ("key", 1.9, 0.25, (0.75, 0.15, 0.6)),
            ("fill", 0.45, 1.0, (0.9, 0.0, -1.9)),
        ):
            sun = bpy.data.lights.new(name, "SUN")
            sun.energy, sun.angle = energy, angle
            self._new(name, sun).rotation_euler = turn

    def _piece(self, part: Part, material: bpy.types.Material) -> bpy.types.Object:
        mesh = bpy.data.meshes.new(part.name)
        faces = part.faces - part.points[0]
        mesh.from_pydata([(0, 0, 0)] * len(part.points), [], faces.tolist())
        mesh.materials.append(material)
        mesh.polygons.foreach_set("use_smooth", [True] * len(faces))
        return self._new(part.name, mesh)

    def _flap(self, part: Part, material: bpy.types.Material) -> bpy.types.Object | None:
        """
        The allowance: one strip of four corners for each line of the ring.
        """
        count = len(part.ring)
        if not count:
            return None
        mesh = bpy.data.meshes.new(part.name + "_flap")
        faces = [(4 * i + 1, 4 * i, 4 * i + 2, 4 * i + 3) for i in range(count)]
        mesh.from_pydata([(0, 0, 0)] * (4 * count), [], faces)
        mesh.materials.append(material)
        return self._new(part.name + "_flap", mesh)

    def _curve(self, name: str, material: bpy.types.Material) -> bpy.types.Object:
        curve = bpy.data.curves.new(name, "CURVE")
        curve.dimensions = "3D"
        curve.bevel_resolution = 2
        curve.use_fill_caps = True
        curve.materials.append(material)
        thing = self._new(name, curve)
        thing.visible_shadow = False
        return thing

    def _needle(self) -> bpy.types.Object:
        sides = 12
        ring = [
            (math.cos(2 * math.pi * i / sides), math.sin(2 * math.pi * i / sides))
            for i in range(sides)
        ]
        points = [(0.0, 0.0, 0.0)] + [(0.05 * x, 0.05 * y, z) for z in (0.35, 1.6) for x, y in ring]
        faces: list[tuple[int, ...]] = [(0, 1 + (i + 1) % sides, 1 + i) for i in range(sides)]
        for i in range(sides):
            after = (i + 1) % sides
            faces.append((1 + i, 1 + after, 1 + sides + after, 1 + sides + i))
        faces.append(tuple(range(1 + sides, 1 + 2 * sides)))
        mesh = bpy.data.meshes.new("needle")
        mesh.from_pydata(points, [], faces)
        steel = _plain("steel", (0.62, 0.64, 0.68))
        steel.node_tree.nodes["Principled BSDF"].inputs["Metallic"].default_value = 1.0
        steel.node_tree.nodes["Principled BSDF"].inputs["Roughness"].default_value = 0.25
        mesh.materials.append(steel)
        return self._new("needle", mesh)

    def _ground(self) -> bpy.types.Object:
        mesh = bpy.data.meshes.new("ground")
        mesh.from_pydata(
            [(-50, -50, 0), (50, -50, 0), (50, 50, 0), (-50, 50, 0)], [], [(0, 1, 2, 3)]
        )
        mesh.materials.append(_plain("paper", PAPER))
        return self._new("ground", mesh)

    def _camera(self) -> bpy.types.Object:
        data = bpy.data.cameras.new("camera")
        data.lens, data.sensor_width = 50, 36
        data.clip_start, data.clip_end = 0.005, 100
        camera = self._new("camera", data)
        self.scene.camera = camera
        return camera

    def _captions(self) -> dict[str, bpy.types.Object]:
        """
        Texts that hang right before the camera, below the work.
        """
        ratio = self.scene.render.resolution_y / self.scene.render.resolution_x
        self.wide = CAPTION_AWAY * 36 / 50
        self.high = self.wide * ratio
        band = bpy.data.meshes.new("band")
        x, top = self.wide * 0.55, -self.high * 0.5 + self.high * CAPTION
        band.from_pydata(
            [(-x, -self.high, 0), (x, -self.high, 0), (x, top, 0), (-x, top, 0)], [], [(0, 1, 2, 3)]
        )
        band.materials.append(_flat("band", INK))
        out = {"band": self._new("band", band)}
        for name, size, color in (
            ("number", 0.038, (1, 1, 1)),
            ("text", TEXT, (0.93, 0.93, 0.93)),
            ("ease", 0.0215, (1, 1, 1)),
        ):
            curve = bpy.data.curves.new(name, "FONT")
            curve.size = size * self.wide
            curve.align_y = "TOP"
            curve.materials.append(_flat(name, color))
            out[name] = self._new(name, curve)
        left, line = -self.wide * 0.47, -self.high * 0.5 + self.high * 0.175
        places = {
            "band": (0, 0, -CAPTION_AWAY),
            "number": (left, line, -0.999 * CAPTION_AWAY),
            "text": (left + self.wide * 0.125, line, -0.999 * CAPTION_AWAY),
            "ease": (left + self.wide * 0.125, line - self.high * 0.124, -0.999 * CAPTION_AWAY),
        }
        for name, thing in out.items():
            thing.parent = self.camera
            thing.location = places[name]
            thing.visible_shadow = False
        return out

    def draw(self, frame: Frame, number: int, path: str) -> None:
        """
        Render one frame to a file.
        """
        at = frame.at
        shown = set(frame.shown)
        size = self._look(number)
        for i, part in enumerate(self.work.parts):
            for thing in (self.pieces[i], self.flaps[i]):
                if thing is not None:
                    thing.hide_render = i not in shown
            if i in shown:
                _move(self.pieces[i], at[part.points])
        normals = _normals(at, self.work.faces)
        for i in shown:
            flap = self.flaps[i]
            if flap is not None:
                part = self.work.parts[i]
                share = np.array([frame.folded.get((i, k), 0.0) for k in range(len(part.ring))])
                corners = _strips(part, at, normals, share, size)
                wide = np.repeat(part.allowance, 4) > 0.02 * size
                folded = np.repeat((share > 0.9) & (share < 1.5), 4) & wide
                folded[0::4] = folded[1::4] = False
                if folded.any():
                    # A deep hem follows the cloth that it lies on.
                    down, normal = _on_cloth(at, part.faces, corners[folded])
                    corners[folded] = down - 0.002 * size * normal
                _move(flap, corners)
        self._sew(frame, at, normals, size)
        low = min(at[self.work.parts[i].points][:, 2].min() for i in shown)
        self.ground.location.z = low - 0.004 * size
        self._caption(frame.step)
        output = self.scene.render.image_settings
        output.file_format = "JPEG" if path.endswith(".jpg") else "PNG"
        output.color_mode, output.quality = "RGB", 93
        output.compression = 60
        self.scene.render.filepath = path
        bpy.ops.render.render(write_still=True)

    def plan(self, frames: list[Frame]) -> None:
        """
        Plan the way of the camera. It sees what is coming, so that nothing leaves the picture.
        """
        self._views = []
        # A cut, where nothing of what was there before is seen any more.
        cuts = [
            i for i in range(1, len(frames)) if not set(frames[i].shown) & set(frames[i - 1].shown)
        ]
        for start, end in zip([0, *cuts], [*cuts, len(frames)], strict=True):
            self._views += _soft(np.array([self._want(frame) for frame in frames[start:end]]))

    def _want(self, frame: Frame) -> Points:
        """
        The middle, the distance, and the angles from which the work fills the picture.
        """
        points = frame.at[np.concatenate([self.work.parts[i].points for i in frame.shown])]
        pieces = [self.work.parts[i].points for i in frame.shown if not self.work.parts[i].kind]
        if pieces:
            # A long tie may leave the picture, and a handle may not.
            low, high = (way(frame.at[np.concatenate(pieces)], axis=0) for way in (np.min, np.max))
            size = float((high - low).max())
            room = [
                np.where(over > HANDLE * size, TIE * size, over)
                for over in (low - points.min(axis=0), points.max(axis=0) - high)
            ]
            points = np.clip(points, low - room[0], high + room[1])
        rise, turn = frame.look
        toward = np.array(
            [math.cos(rise) * math.sin(turn), -math.cos(rise) * math.cos(turn), math.sin(rise)]
        )
        right = np.array([math.cos(turn), math.sin(turn), 0.0])
        above = np.cross(toward, right)
        middle = (points.min(axis=0) + points.max(axis=0)) / 2
        x, y = (points - middle) @ right, (points - middle) @ above
        middle = middle + right * (x.min() + x.max()) / 2 + above * (y.min() + y.max()) / 2
        x, y, z = ((points - middle) @ way for way in (right, above, toward))
        # Half of what the lens sees at a distance of 1, with a margin.
        wide = 0.36 * 0.84
        high = (
            0.36
            * self.scene.render.resolution_y
            / self.scene.render.resolution_x
            * (1 - CAPTION)
            * 0.84
        )
        # The allowances that are not folded back reach beyond the points.
        lie_open = [
            float(self.work.parts[i].allowance[k])
            for i in frame.shown
            for k in range(len(self.work.parts[i].allowance))
            if frame.folded.get((i, k), 0.0) < 0.5
        ]
        more = max(lie_open, default=0.0)
        x, y = np.abs(x) + more, np.abs(y) + more
        away = float(max((x / wide + z).max(), (y / high + z).max()))
        return np.array([*middle, away, rise, turn])

    def _look(self, number: int) -> float:
        """
        Put the camera where it was planned. Returns the size of what it sees.
        """
        *middle, away, rise, turn = self._views[number].tolist()
        way = Vector(
            (math.cos(rise) * math.sin(turn), -math.cos(rise) * math.cos(turn), math.sin(rise))
        )
        turned = way.to_track_quat("Z", "Y").to_matrix().to_4x4()
        # The middle of what is free above the caption.
        down = (
            0.36 * self.scene.render.resolution_y / self.scene.render.resolution_x * CAPTION * away
        )
        place = Vector(middle) + way * away - turned.to_3x3() @ Vector((0, down, 0))
        self.camera.matrix_world = Matrix.Translation(place) @ turned
        bpy.context.view_layer.update()
        return 0.55 * away

    def _sew(self, frame: Frame, at: Points, normals: Points, size: float) -> None:
        stitches, active = [], None
        width = 0.0016 * size
        eye = self.camera.location
        for line in frame.lines:
            path, normal = at[line.points], normals[line.points]
            if len(path) < 2:
                continue
            if line.inset:
                path = path + line.inset * _inward(path, normal)
                part = self.work.parts[int(self.work.owner[line.points[0]])]
                path, normal = _on_cloth(at, part.faces, path)
            seen = ((np.array(eye) - path) * normal).sum(axis=1)
            path = path + _toward(path, normal, eye) * 1.3 * width
            if line.is_hidden and not line.is_active:
                shows = np.append(seen < 0, False)
                for run in np.split(
                    np.arange(len(path)), np.flatnonzero(np.diff(shows[:-1].astype(int))) + 1
                ):
                    if shows[run[0]] and len(run) > 1:
                        stitches += _dashes(path[run], 0.016 * size)
                continue
            part = _first(path, line.share)
            stitches += _dashes(part, 0.016 * size)
            if line.is_active:
                active = part[-1]
        cover = [self.work.parts[i].faces for i in frame.shown]
        cloth = BVHTree.FromPolygons(at.tolist(), np.concatenate(cover).tolist())
        stitches = [s for s in stitches if _is_seen(cloth, eye, Vector(s[1]), 0.0006 * size)]
        _splines(self.thread.data, stitches, width)
        glowing = [
            at[points] + _toward(at[points], normals[points], eye) * width for points in frame.glow
        ]
        _splines(self.glow.data, glowing, 1.5 * width)
        pieces = self.work.scene["pieces"]
        rings = [
            np.append(self.work.parts[i].ring, self.work.parts[i].ring[0])
            for i in frame.shown
            if i < len(pieces) and pieces[i]["is_filling"]
        ]
        _splines(self.outline.data, [at[ring] for ring in rings], 0.6 * width)
        for name, curve in self.bands.items():
            here = [(points, inset) for points, inset, kind in frame.bands if kind == name]
            _splines(
                curve.data,
                [at[p] + inset * _inward(at[p], normals[p]) for p, inset in here],
                3.2 * width,
            )
        self.needle.hide_render = active is None
        if active is not None:
            up = (
                Vector((0, 0, 1))
                if abs(frame.look[0]) > 0.7
                else Vector((0.25, -0.75, 0.6)).normalized()
            )
            self.needle.matrix_world = (
                Matrix.Translation(Vector(active))
                @ up.to_track_quat("Z", "Y").to_matrix().to_4x4()
                @ Matrix.Scale(0.11 * size, 4)
            )

    def _caption(self, number: int) -> None:
        steps = self.work.scene["steps"]
        self.texts["text"].data.size = TEXT * self.wide
        if number < 0:
            self.texts["number"].data.body = ""
            self.texts["text"].data.body = self.work.scene["name"].capitalize()
            self.texts["ease"].data.body = ""
            return
        step = steps[number]
        self.texts["number"].data.body = f"{number + 1}/{len(steps)}"
        ease = step["ease"]
        reason = "" if ease == "natural" else f"{ease.capitalize()}: {step['reason'] or ''}"
        for name, text, room in (
            ("text", step["text"], LINES if reason else LINES + 1),
            ("ease", reason, 1.2),
        ):
            lines, size = fitted(text, room)
            self.texts[name].data.body = "\n".join(lines)
            self.texts[name].data.size = TEXT * size * self.wide
        color = EASES[ease]
        bright = tuple(min(1.0, c * 1.25 + 0.12) for c in color)
        self.texts["ease"].data.materials[0].node_tree.nodes["Emission"].inputs[0].default_value = (
            *bright,
            1,
        )


def fitted(text: str, room: float) -> tuple[list[str], float]:
    """
    The lines of a text and the size of its letters, so that it fits where there is room for some
    lines of the full size.
    """
    for size in SMALLER:
        lines = textwrap.wrap(text, int(WRAP / size))
        if len(lines) * size <= room:
            return lines, size
    size = SMALLER[-1]
    wide, most = int(WRAP / size), int(room / size)
    return textwrap.wrap(text, wide, max_lines=most, placeholder=" ..."), size


def _move(thing: bpy.types.Object, points: Points) -> None:
    thing.data.vertices.foreach_set("co", points.astype(np.float32).ravel())
    thing.data.update()


def _normals(at: Points, faces: Indices) -> Points:
    a, b, c = (at[faces[:, i]] for i in range(3))
    whole = np.zeros_like(at)
    normal = np.cross(b - a, c - a)
    for i in range(3):
        np.add.at(whole, faces[:, i], normal)
    return whole / np.maximum(np.linalg.norm(whole, axis=1), 1e-12)[:, None]


def _strips(
    part: Part,
    at: Points,
    normals: Points,
    share: Points,
    size: float,
) -> Points:
    """
    The four corners of each strip of allowance, folded to the wrong side by its share.
    """
    a, b = at[part.ring], at[np.roll(part.ring, -1)]
    normal = normals[part.ring] + normals[np.roll(part.ring, -1)]
    normal /= np.maximum(np.linalg.norm(normal, axis=1), 1e-12)[:, None]
    along = b - a
    along /= np.maximum(np.linalg.norm(along, axis=1), 1e-12)[:, None]
    out = np.cross(along, normal)
    # What is folded further than that lies inside the work.
    gone = share > 1.5
    ready = np.clip(share, 0.0, 1.0)
    share = np.where(gone, 1.0, share) * math.pi
    way = np.cos(share)[:, None] * out - np.sin(share)[:, None] * normal
    # Neighbors that lie flat meet at the corner between them.
    before, after = np.roll(way, 1, axis=0), np.roll(way, -1, axis=0)
    width = np.where(gone, 0.0, part.allowance)[:, None]
    # The second fold comes along with the first one.
    width += (part.band[:, None] - width) * np.where(gone, 0.0, ready)[:, None]
    first, last = (
        _miter(before, way, np.roll(width, 1, axis=0), width),
        _miter(after, way, np.roll(width, -1, axis=0), width),
    )
    under = -0.0012 * size * np.sin(share / 2)[:, None] * normal
    return np.stack([a, b, a + first + under, b + last + under], axis=1).reshape(-1, 3)


def _miter(other: Points, way: Points, other_width: Points, width: Points) -> Points:
    turn = (other * way).sum(axis=1)[:, None]
    even = (np.abs(other_width - width) < 1e-6) & (turn > -0.3) & (width > 0)
    return np.where(even, (other + way) / np.maximum(1 + turn, 0.5) * width, way * width)


def _toward(path: Points, normals: Points, eye: Vector) -> Points:
    """
    The side of the cloth that the camera sees, as a unit direction for each point.
    """
    way = np.array(eye) - path
    side = np.sign((way * normals).sum(axis=1))
    side[side == 0] = 1
    return normals * side[:, None]


def _soft(wants: Points) -> list[Points]:
    """
    A soft way through all that the camera should see, with the largest distance around each moment.
    """
    around, half = 10, 12
    padded = np.pad(wants[:, 3], around, mode="edge")
    wants[:, 3] = [padded[i : i + 2 * around + 1].max() for i in range(len(wants))]
    weights = np.exp(-(np.linspace(-2.2, 2.2, 2 * half + 1) ** 2))
    weights /= weights.sum()
    for i in range(wants.shape[1]):
        wants[:, i] = np.convolve(np.pad(wants[:, i], half, mode="edge"), weights, mode="valid")
    return list(wants)


def _is_seen(cloth: BVHTree, eye: Vector, place: Vector, close: float) -> bool:
    """
    False when some cloth lies between the camera and a place.
    """
    way = place - eye
    hit = cloth.ray_cast(eye, way.normalized(), way.length - close)
    return hit[0] is None


def _on_cloth(at: Points, faces: Indices, places: Points) -> tuple[Points, Points]:
    """
    The closest places on some cloth, with the direction in which its right side looks there.
    """
    cloth = BVHTree.FromPolygons(at.tolist(), faces.tolist())
    found = [cloth.find_nearest(place) for place in places.tolist()]
    return np.array([hit[0] for hit in found]), np.array([hit[1] for hit in found])


def _inward(path: Points, normals: Points) -> Points:
    """
    The direction into the piece from its edge. The piece lies to the left of the edge.
    """
    along = np.gradient(path, axis=0)
    way = np.cross(normals, along)
    return way / np.maximum(np.linalg.norm(way, axis=1), 1e-12)[:, None]


def _first(path: Points, share: float) -> Points:
    lengths = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(path, axis=0), axis=1))])
    end = share * lengths[-1]
    keep = lengths < end - 1e-9
    last = [np.interp(end, lengths, path[:, i]) for i in range(3)]
    return np.concatenate([path[keep], [last]]) if keep.any() else path[:1]


def _dashes(path: Points, pitch: float) -> list[Points]:
    if len(path) < 2:
        return []
    lengths = np.concatenate([[0], np.cumsum(np.linalg.norm(np.diff(path, axis=0), axis=1))])
    count = max(1, round(lengths[-1] / pitch))
    ends = np.linspace(0, lengths[-1], count + 1)
    out = []
    for a, b in pairwise(ends):
        places = np.array([a + 0.14 * (b - a), (a + b) / 2, a + 0.86 * (b - a)])
        out.append(np.column_stack([np.interp(places, lengths, path[:, i]) for i in range(3)]))
    return out


def _splines(curve: bpy.types.Curve, lines: list[Points], width: float) -> None:
    curve.splines.clear()
    curve.bevel_depth = width
    for line in lines:
        spline = curve.splines.new("POLY")
        spline.points.add(len(line) - 1)
        spline.points.foreach_set(
            "co", np.column_stack([line, np.ones(len(line))]).astype(np.float32).ravel()
        )


def _unlike(
    order: list[tuple[float, float, float]], others: list[tuple[float, float, float]]
) -> tuple[float, float, float]:
    """
    The first color that cannot be mistaken for one of the others, or else the most different one.
    """
    apart = [min((_apart(color, other) for other in others), default=1.0) for color in order]
    return next(
        (c for c, much in zip(order, apart, strict=True) if much > ALIKE),
        order[int(np.argmax(apart))],
    )


def _apart(one: tuple[float, float, float], other: tuple[float, float, float]) -> float:
    a, b = (np.array(colorsys.hsv_to_rgb(*color)) for color in (one, other))
    return float(np.linalg.norm(a - b))


def _thread_color(name: str) -> tuple[float, float, float]:
    """
    The color that the name of a thread says, or a dark one.
    """
    words = name.lower().replace("grey", "gray").split()
    return next((THREADS[word] for word in words if word in THREADS), THREADS["black"])


def _plain(name: str, color: tuple[float, float, float], glow: float = 0.0) -> bpy.types.Material:
    material = bpy.data.materials.new(name)
    material.use_nodes = True
    shader = material.node_tree.nodes["Principled BSDF"]
    shader.inputs["Base Color"].default_value = (*color, 1)
    shader.inputs["Roughness"].default_value = 0.85
    if glow:
        shader.inputs["Emission Color"].default_value = (*color, 1)
        shader.inputs["Emission Strength"].default_value = glow
    return material


def _flat(name: str, color: tuple[float, float, float]) -> bpy.types.Material:
    """
    A color that no light changes.
    """
    material = bpy.data.materials.new(name)
    material.use_nodes = True
    nodes = material.node_tree.nodes
    light = nodes.new("ShaderNodeEmission")
    light.name = "Emission"
    light.inputs[0].default_value = (*color, 1)
    material.node_tree.links.new(light.outputs[0], nodes["Material Output"].inputs[0])
    return material


def _linear(color: tuple[float, float, float]) -> tuple[float, float, float]:
    """
    A color as Blender counts it.
    """
    red, green, blue = (part**2.2 for part in color)
    return red, green, blue


def _cloth(name: str, color: tuple[float, float, float]) -> bpy.types.Material:
    """
    The right side in full color, and the wrong side pale.
    """
    hue, saturation, value = color
    right = colorsys.hsv_to_rgb(hue, saturation, value)
    wrong = colorsys.hsv_to_rgb(hue, saturation * 0.28, 0.45 + 0.45 * value)
    material = _plain(name, right)
    nodes, links = material.node_tree.nodes, material.node_tree.links
    side, mix = nodes.new("ShaderNodeNewGeometry"), nodes.new("ShaderNodeMix")
    mix.data_type = "RGBA"
    mix.inputs["A"].default_value = (*_linear(right), 1)
    mix.inputs["B"].default_value = (*_linear(wrong), 1)
    links.new(side.outputs["Backfacing"], mix.inputs["Factor"])
    links.new(mix.outputs["Result"], nodes["Principled BSDF"].inputs["Base Color"])
    return material
