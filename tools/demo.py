"""Render the README's moving lamp with the release CLI and encode a looping GIF."""
import argparse
import json
import math
from pathlib import Path
import subprocess

from PIL import Image


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("engine", type=Path)
    parser.add_argument("output", type=Path, help="fresh frame directory")
    args = parser.parse_args()
    args.output.mkdir(parents=True)
    frames = []
    for index in range(21):
        bend = -96 + 22 * (1 - math.cos(math.pi * index / 20)) / 2
        png = args.output / f"frame-{index:02d}.png"
        result = subprocess.check_output([
            args.engine, "render", "examples/atelier.ax", "--set", f"sea__bend={bend:.4f}deg",
            "--width", "640", "--height", "392", "--samples", "12", "--seed", "27",
            "--denoise", "--out", png, "--json",
        ])
        data = json.loads(result)
        if data["status"] != "passed_screen" or not data["solver"]["converged"] or not data["rotation"]["converged"]:
            raise RuntimeError(f"solver or geometry failure at {bend} degrees")
        with Image.open(png) as image:
            frames.append(image.convert("RGB"))
    sequence = frames + frames[-2:0:-1]
    frames[0].save(args.output / "atelier.gif", save_all=True, append_images=sequence[1:],
                   duration=[600 if k in (0, 20) else 80 for k in range(len(sequence))], loop=0)


if __name__ == "__main__":
    main()
