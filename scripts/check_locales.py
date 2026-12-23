#!/usr/bin/env python3
"""Check all shell languages and the persisted selection on a temporary disk."""
from pathlib import Path
import shutil
import tempfile

import run
import smoke


def main():
    with tempfile.TemporaryDirectory(prefix="pixel-locales-") as directory:
        scratch = Path(directory)
        disk = scratch / "locales.img"
        shutil.copyfile(run.RELEASE_DISK, disk)
        session = smoke.Session(scratch, disk, False)
        try:
            session.start()
            session.press("down", "right", "ret", "down", "down")
            images = set()
            for lang in ("ru", "de", "zh", "fr"):
                session.press("right", "esc", "up")
                image = session.capture(f"locale-{lang}")
                assert image not in images, f"Home did not change for {lang}"
                images.add(image)
                session.press("down", "right", "ret")
            assert session.logs().count("settings saved and read back") == 4
            session.press("esc", "up")
            french = session.capture("locale-fr")
            session.stop()
            session.start()
            assert french == session.capture("locale-persisted"), "Language changed after reboot"
        finally:
            session.stop()
    print("PASS: four new shell languages and persisted selection.")


if __name__ == "__main__":
    main()
