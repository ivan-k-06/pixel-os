#!/usr/bin/env python3
"""Boot Pixel OS with a writable copy of the release disk."""
import argparse
import os
from pathlib import Path
import shutil
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
RELEASE_DISK = ROOT / 'build/pixel-os.img'
USER_DISK = ROOT / 'build/pixel-os-user.img'


def firmware(qemu):
    candidates = [
        os.environ.get('OVMF_CODE'),
        Path(qemu).parent / 'share' / 'edk2-x86_64-code.fd',
        Path(qemu).parent.parent / 'share' / 'qemu' / 'edk2-x86_64-code.fd',
        '/opt/homebrew/share/qemu/edk2-x86_64-code.fd',
        '/usr/share/OVMF/OVMF_CODE.fd', '/usr/share/OVMF/OVMF_CODE_4M.fd',
        '/usr/share/edk2/x64/OVMF_CODE.fd',
    ]
    for path in candidates:
        if path and Path(path).is_file():
            return str(Path(path).resolve())
    raise SystemExit('UEFI firmware not found. Set OVMF_CODE=/path/to/OVMF_CODE.fd')


def command(headless=False, image=USER_DISK, log=ROOT / 'build/debug.log', fullscreen=False):
    qemu = shutil.which('qemu-system-x86_64')
    if not qemu:
        raise SystemExit('Install QEMU first.')
    drive = str(image.resolve()).replace(',', ',,')
    flash = firmware(qemu).replace(',', ',,')
    cmd = [qemu, '-machine', 'pc', '-accel', 'tcg', '-cpu', 'max', '-m', '256M',
           '-smp', '1', '-drive', f'if=pflash,format=raw,readonly=on,file={flash}',
           '-drive', f'format=raw,file={drive},if=ide', '-vga', 'std', '-no-reboot',
           '-net', 'none', '-debugcon', f'file:{log}', '-global', 'isa-debugcon.iobase=0xe9']
    if headless:
        cmd += ['-display', 'none']
    elif sys.platform == 'darwin':
        options = 'cocoa,zoom-to-fit=on' + (',full-screen=on' if fullscreen else '')
        cmd += ['-display', options]
    elif fullscreen:
        cmd += ['-full-screen']
    return cmd


if __name__ == '__main__':
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--headless', action='store_true')
    parser.add_argument('--fullscreen', action='store_true')
    parser.add_argument('--image', type=Path, help='Use an existing writable Pixel OS disk.')
    args = parser.parse_args()
    image = args.image or USER_DISK
    if args.image is None and not image.exists():
        if not RELEASE_DISK.is_file():
            raise SystemExit('Run python3 scripts/build.py first.')
        shutil.copyfile(RELEASE_DISK, image)
    if not image.is_file():
        raise SystemExit(f'Disk not found: {image}')
    subprocess.run(command(args.headless, image, fullscreen=args.fullscreen), check=True)
