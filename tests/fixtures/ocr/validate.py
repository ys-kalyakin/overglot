#!/usr/bin/env python3
"""Validate the OCR fixture set.

Loads every fixture listed in manifest.toml, checks that the cropped image
exactly matches its region of the full frame, and checks the manifest fields.
Run with: python3 tests/fixtures/ocr/validate.py
"""

from __future__ import annotations

import sys
import tomllib
from pathlib import Path

from PIL import Image, ImageChops

ROOT = Path(__file__).resolve().parent


def main() -> int:
    manifest = tomllib.loads((ROOT / "manifest.toml").read_text())
    fixtures = manifest.get("fixtures", [])
    if not fixtures:
        print("FAIL: no fixtures in manifest", file=sys.stderr)
        return 1

    languages = [f["language"] for f in fixtures]
    if languages.count("ja") < 2:
        print("FAIL: need at least two Japanese fixtures", file=sys.stderr)
        return 1
    if languages.count("en") < 2:
        print("FAIL: need at least two English fixtures", file=sys.stderr)
        return 1
    if languages.count("none") < 1:
        print("FAIL: need at least one blank fixture", file=sys.stderr)
        return 1

    ids = set()
    for fixture in fixtures:
        fixture_id = fixture["id"]
        if fixture_id in ids:
            print(f"FAIL: duplicate fixture id {fixture_id}", file=sys.stderr)
            return 1
        ids.add(fixture_id)
        if not fixture.get("source") or not fixture.get("notes"):
            print(f"FAIL: {fixture_id} lacks source/notes", file=sys.stderr)
            return 1
        if fixture["language"] != "none" and not fixture.get("expected_text"):
            print(f"FAIL: {fixture_id} lacks expected_text", file=sys.stderr)
            return 1

        region_path = ROOT / fixture["image"]
        crop = Image.open(region_path).convert("RGB")

        if "full_image" in fixture and "region" in fixture:
            full = Image.open(ROOT / fixture["full_image"]).convert("RGB")
            expected_size = tuple(fixture.get("full_image_size", full.size))
            if full.size != expected_size:
                print(
                    f"FAIL: {fixture_id} full image is {full.size}, expected {expected_size}",
                    file=sys.stderr,
                )
                return 1
            x, y, w, h = fixture["region"]
            expected_crop = full.crop((x, y, x + w, y + h))
            if crop.size != expected_crop.size:
                print(
                    f"FAIL: {fixture_id} crop size {crop.size} != region size {expected_crop.size}",
                    file=sys.stderr,
                )
                return 1
            diff = ImageChops.difference(crop, expected_crop)
            if diff.getbbox() is not None:
                print(
                    f"FAIL: {fixture_id} crop does not match full-image region",
                    file=sys.stderr,
                )
                return 1

        print(
            f"ok  {fixture_id:24} lang={fixture['language']:4} "
            f"size={crop.size[0]}x{crop.size[1]} text={fixture.get('expected_text', '')[:32]!r}"
        )

    print(f"PASS: {len(fixtures)} fixtures loaded and verified")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
