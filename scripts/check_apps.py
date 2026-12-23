#!/usr/bin/env python3
"""Install an example ELF on a copy of the release disk and exercise its menu card."""
import hashlib
from pathlib import Path
import shutil
import subprocess
import tempfile

import run
import smoke


def main():
    root = run.ROOT
    with tempfile.TemporaryDirectory(prefix='pixel-apps-') as tmp:
        scratch = Path(tmp)
        smoke.EVIDENCE = scratch
        disk = scratch / 'apps.img'
        shutil.copyfile(run.RELEASE_DISK, disk)
        img = f'{disk}@@1048576'

        def bootloader_hash():
            inspection = scratch / 'BOOTX64.EFI'
            inspection.unlink(missing_ok=True)
            subprocess.run(['mcopy', '-i', img, '::/EFI/BOOT/BOOTX64.EFI', str(inspection)], check=True)
            return hashlib.sha256(inspection.read_bytes()).digest()

        original = bootloader_hash()
        subprocess.run([
            'cargo', 'rustc', '--locked', '-p', 'first-game', '--release', '--target',
            'x86_64-unknown-none', '--', '-C', 'relocation-model=static', '-C',
            f'link-arg=-T{root / "src/apps/app.ld"}', '-C', 'link-arg=--no-pie',
        ], cwd=root, check=True)
        binary = root / 'target/x86_64-unknown-none/release/first-game'
        subprocess.run(['mcopy', '-i', img, str(binary), '::/APPS/FIRST.ELF'], check=True)
        bad = scratch / 'bad.elf'
        bad.write_bytes(bytes(64))
        subprocess.run(['mcopy', '-i', img, str(bad), '::/APPS/BAD.ELF'], check=True)
        assert bootloader_hash() == original

        session = smoke.Session(scratch, disk, False)
        try:
            session.start()
            session.press('ret', 'esc', 'right', 'ret', 'esc')
            session.click(907, 536)  # NEXT, then the first card on the next page.
            session.capture('custom-games', ((40, 196, '4fe0b0'), (55, 215, '233839')))
            preview = root / 'evidence/custom-games.png'
            if (scratch / preview.name).exists():
                shutil.copyfile(scratch / preview.name, preview)
            session.click(300, 360)
            session.capture('custom-app', ((498, 370, '63e6be'),))
            session.press('right')
            session.capture('custom-moved', ((498, 370, '0b1020'), (510, 370, '63e6be')))
            session.press('esc', 'right', 'ret')
            session.capture('invalid-elf', ((3, 3, '101a1b'),))
            session.press('right', 'ret', 'esc')
            logs = session.logs()
            for app in ('SNAKE.ELF', 'PONG.ELF', 'FIRST.ELF', 'BAD.ELF'):
                assert f'launch {app}\n' in logs, logs
            assert 'application read or ELF validation failed' in logs, logs
            assert logs.count('application returned to menu') == 4, logs
            assert 'PANIC' not in logs, logs
            (root / 'evidence/custom-apps.log').write_text(logs)
        finally:
            session.stop()
        print('PASS: unchanged EFI, installed app launched, invalid ELF handled, built-ins still run.')


if __name__ == '__main__':
    main()
