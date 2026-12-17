"""Paints the app icon artwork locally with mflux Z-Image-Turbo.
Run: "${MFLUX_PYTHON:-$HOME/.local/share/uv/tools/mflux/bin/python}" tools/icon_gen.py
MFLUX_PYTHON is the Python of an environment with mflux installed."""
import os, sys
from mflux.models.z_image.cli.z_image_turbo_generate import build_parser, ZImageTurboCommand

OUT = os.path.join(os.path.dirname(__file__), "icon")
PROMPT = ("painterly digital painting, game app icon, a small glowing brass oil lantern with a warm "
          "amber flame, held up in a dark misty night forest, soft orange light spilling around it, "
          "faint pairs of red glowing eyes in the deep blue darkness behind, centered composition, "
          "rich colors, high detail, no text, no border")
sys.argv = [sys.argv[0], "-m", "mflux-community/z-image-turbo-mflux-q4", "--base-model", "z-image-turbo",
            "--steps", "8", "--prompt", PROMPT, "--width", "1024", "--height", "1024"]
os.makedirs(OUT, exist_ok=True)
args = build_parser().parse_args()
model = ZImageTurboCommand.load(args)
for seed in (11, 29, 47):
    img = ZImageTurboCommand.generate(model, args, seed, PROMPT)
    img.save(path=os.path.join(OUT, f"art_{seed}.png"), export_json_metadata=False)
    print("done", seed, flush=True)
