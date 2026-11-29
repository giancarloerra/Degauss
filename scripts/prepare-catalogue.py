"""Prepare the metadata for an independently reviewed catalogue tag. Never pushes."""
import argparse
from functools import cache
import hashlib
import json
from pathlib import Path
import re
import subprocess


@cache
def validator():
    """Resolve Cargo's actual host executable once, even with a custom target directory."""
    built = subprocess.run(["cargo", "build", "--locked", "--target", "host-tuple", "--bin", "degauss",
                            "--message-format=json-render-diagnostics"],
                           cwd=Path(__file__).resolve().parents[1], check=True,
                           text=True, stdout=subprocess.PIPE)
    artifacts = (json.loads(line) for line in built.stdout.splitlines())
    return next(item["executable"] for item in artifacts
                if item.get("reason") == "compiler-artifact" and item["target"]["name"] == "degauss"
                and "bin" in item["target"]["kind"] and item.get("executable"))


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--revision", type=int, required=True)
    parser.add_argument("--minimum", required=True, help="Oldest frontend/Main pair verified to launch the affected media")
    parser.add_argument("--summary", required=True)
    parser.add_argument("--root", type=Path, default=Path(__file__).resolve().parents[1])
    args = parser.parse_args(argv)
    if (not 0 < args.revision < 2**64 or not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", args.minimum)
            or any(int(part) >= 2**32 for part in args.minimum.split("."))
            or not 0 < len(args.summary.strip()) <= 160 or not args.summary.isprintable()):
        parser.error("Expected a positive revision, x.y.z minimum and a short summary")
    body = (args.root / "assets/systems.toml").read_bytes()
    if (args.root / "deploy/Scripts/.config/degauss/systems.toml").read_bytes() != body:
        parser.error("The release and Update All catalogues differ")
    if len(body) > 4 * 1024 * 1024:
        parser.error("Oversized catalogue")
    candidate = (args.root / "assets/systems.toml").resolve()
    result = subprocess.run([validator(), "--validate-catalogue", str(candidate)], text=True, stderr=subprocess.PIPE)
    if result.returncode:
        parser.error(result.stderr.strip() or "The device table validator rejected this catalogue")
    if candidate.read_bytes() != body:
        parser.error("Catalogue changed during validation")
    meta = dict(revision=args.revision, format=1, min_app=args.minimum, bytes=len(body),
                sha256=hashlib.sha256(body).hexdigest(), summary=args.summary.strip())
    dest = args.root / "catalogue/revision.json"
    dest.parent.mkdir(exist_ok=True)
    dest.write_text(json.dumps(meta, indent=2) + "\n", encoding="utf-8")
    print("Prepared", dest, "for lightweight tag", f"catalogue-v1-{args.revision}")


if __name__ == "__main__":
    main()
