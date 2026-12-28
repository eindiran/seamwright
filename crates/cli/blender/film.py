"""
Shows the steps of a design one after the other, as a picture of each and as a film.

Run by `seamwright film` inside Blender. Several of these draw a film together, each its share of
the frames, and a last one puts them together:

film.py -- draw SCENE_JSON OUTPUT --share 0/3 [--pictures] [--frames]
film.py -- join FRAMES FILM

What goes wrong is printed as lines that start with `DOUBT` and the number of the step. Before it
draws, the first one prints `COUNT` with the numbers of all pictures and of all frames.
"""

import argparse
import json
import sys
from pathlib import Path

import bpy

sys.path.insert(0, str(Path(__file__).parent))

from bodies import ALL, CLOSED, STUFFED
from play import InOnePlace
from stage import Stage
from steps import FRAMES_PER_S, Steps
from work import Work

WIDTH, HEIGHT = 1280, 720
# The file beside the frames that says which of them are held, and for how long.
HOLDS = "holds.json"


def _much_missed(steps: Steps) -> float:
    return sum(0.5 if isinstance(why, InOnePlace) else 1.0 for _, why in steps.missed)


def main() -> None:
    """
    Draw a share of a film, or join its frames.
    """
    options = argparse.ArgumentParser()
    actions = options.add_subparsers(dest="action", required=True)
    drawing = actions.add_parser("draw")
    drawing.add_argument("scene", type=Path)
    drawing.add_argument("output", type=Path)
    drawing.add_argument("--share", default="0/1")
    drawing.add_argument("--pictures", action="store_true")
    drawing.add_argument("--frames", action="store_true")
    joining = actions.add_parser("join")
    joining.add_argument("frames", type=Path)
    joining.add_argument("film", type=Path)
    chosen = options.parse_args(sys.argv[sys.argv.index("--") + 1 :])
    bpy.ops.wm.read_factory_settings(use_empty=True)
    if chosen.action == "draw":
        draw(chosen)
    else:
        join(chosen.frames, chosen.film)


def draw(chosen: argparse.Namespace) -> None:
    """
    Play all steps, and draw this share of the pictures and of the frames.
    """
    part, parts = (int(n) for n in chosen.share.split("/"))
    scene = json.loads(chosen.scene.read_text())
    # Where one way to show the work ends in doubt, another may not.
    played: list[Steps] = []
    for bodies in (CLOSED, STUFFED, ALL):
        played.append(Steps(Work(scene), bodies))
        played[-1].play()
        if not played[-1].missed:
            break
    steps = min(played, key=_much_missed)
    work = steps.work
    if part == 0:
        for step, reason in steps.missed:
            print(f"DOUBT {step + 1} {reason}", flush=True)
        count = len(steps.pictures) + len(steps.views)
        print(f"COUNT {count} {len(steps.frames)}", flush=True)
    stage = Stage(work, width=WIDTH, height=HEIGHT, samples=16)
    stage.plan(steps.frames)
    if chosen.pictures:
        for i, (step, frame) in enumerate(steps.pictures.items()):
            if i % parts == part:
                name = "finished" if step < 0 else f"{step + 1:02}"
                stage.draw(steps.frames[frame], frame, str(chosen.output / f"{name}.png"))
        if part == 0:
            for name, frame in steps.views.items():
                stage.plan([frame])
                stage.draw(frame, 0, str(chosen.output / f"{name}.png"))
            stage.plan(steps.frames)
    if chosen.frames:
        if part == 0:
            (chosen.output / HOLDS).write_text(json.dumps(steps.holds))
        for i in range(part, len(steps.frames), parts):
            stage.draw(steps.frames[i], i, str(chosen.output / f"{i:06}.jpg"))


def join(frames: Path, film: Path) -> None:
    """
    Put the frames of a directory together to a film.
    """
    holds = json.loads((frames / HOLDS).read_text())
    files = [
        path.name
        for path in sorted(frames.glob("*.jpg"))
        for _ in range(1 + holds.get(str(int(path.stem)), 0))
    ]
    scene = bpy.context.scene
    editor = scene.sequence_editor_create()
    strip = editor.strips.new_image("film", str(frames / files[0]), 1, 1)
    for name in files[1:]:
        strip.elements.append(name)
    strip.frame_final_duration = len(files)
    scene.frame_start, scene.frame_end = 1, len(files)
    scene.view_settings.view_transform = "Standard"
    render = scene.render
    render.resolution_x, render.resolution_y, render.fps = WIDTH, HEIGHT, FRAMES_PER_S
    render.image_settings.media_type = "VIDEO"
    render.image_settings.file_format = "FFMPEG"
    render.ffmpeg.format, render.ffmpeg.codec = "MPEG4", "H264"
    render.ffmpeg.constant_rate_factor = "HIGH"
    render.filepath = str(film)
    render.use_file_extension = False
    bpy.ops.render.render(animation=True)


main()
