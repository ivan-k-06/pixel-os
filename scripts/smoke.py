#!/usr/bin/env python3
"""Exercise the boot disk through QMP using a disposable writable copy."""
import argparse
import json
import os
from pathlib import Path
import select
import shutil
import subprocess
import tempfile
import time

import run

EVIDENCE = run.ROOT / 'evidence'


class Qmp:
    def __init__(self, process):
        self.process = process
        self.buffer = b''

    def receive(self):
        deadline = time.monotonic() + 30
        while b'\n' not in self.buffer:
            if time.monotonic() > deadline:
                raise TimeoutError('QMP response timeout')
            if select.select([self.process.stdout], [], [], 0.1)[0]:
                chunk = os.read(self.process.stdout.fileno(), 65536)
                if not chunk:
                    raise RuntimeError('QEMU stopped unexpectedly')
                self.buffer += chunk
        line, self.buffer = self.buffer.split(b'\n', 1)
        return json.loads(line)

    def command(self, name, args=None):
        message = json.dumps({'execute': name, 'arguments': args or {}}) + '\n'
        self.process.stdin.write(message.encode())
        self.process.stdin.flush()
        while True:
            obj = self.receive()
            if 'error' in obj:
                raise RuntimeError(obj['error'])
            if 'return' in obj:
                return obj['return']


class Session:
    def __init__(self, scratch, disk, video):
        self.scratch = scratch
        self.disk = disk
        self.video = video
        self.log = scratch / 'guest.log'
        self.frame = 0
        self.process = None

    def start(self):
        self.log.unlink(missing_ok=True)
        with (EVIDENCE / 'qemu-stderr.log').open('a') as stderr:
            self.process = subprocess.Popen(
                run.command(True, self.disk, self.log) + ['-qmp', 'stdio'],
                stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=stderr,
            )
        self.qmp = Qmp(self.process)
        self.qmp.receive()
        self.qmp.command('qmp_capabilities')
        deadline = time.monotonic() + 60
        while 'settings loaded from disk' not in self.logs():
            if time.monotonic() > deadline or self.process.poll() is not None:
                raise RuntimeError(f'Pixel OS failed to load disk settings:\n{self.logs()}')
            time.sleep(0.1)
        text = self.logs()
        for expected in ('ExitBootServices OK', 'VGA page flipping active', 'FAT16 mounted after firmware exit', 'PS/2 mouse ready'):
            assert expected in text, text
        self.wait(0.7)

    def stop(self):
        if self.process is None:
            return
        if self.process.poll() is None:
            self.process.terminate()
            try:
                self.process.wait(timeout=5)
            except subprocess.TimeoutExpired:
                self.process.kill()
                self.process.wait()
        self.process.stdin.close()
        self.process.stdout.close()
        self.process = None

    def logs(self):
        return self.log.read_text() if self.log.exists() else ''

    def dump(self, path):
        self.qmp.command('screendump', {'filename': str(path)})

    def capture(self, name, expected_pixels=()):
        path = self.scratch / f'{name}.ppm'
        self.dump(path)
        data = path.read_bytes()
        signature, dimensions, depth, pixels = data.split(b'\n', 3)
        assert (signature, dimensions, depth) == (b'P6', b'1024 768', b'255')
        for x, y, color in expected_pixels:
            index = (1024 * y + x) * 3
            assert pixels[index:index + 3] == bytes.fromhex(color), (name, x, y, color)
        if shutil.which('ffmpeg'):
            subprocess.run(['ffmpeg', '-loglevel', 'error', '-y', '-i', str(path),
                            '-frames:v', '1', str(EVIDENCE / f'{name}.png')], check=True)
        else:
            shutil.copyfile(path, EVIDENCE / path.name)
        return data

    def wait(self, seconds):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            before = time.monotonic()
            if self.video:
                self.dump(self.scratch / f'frame-{self.frame:05}.ppm')
                self.frame += 1
            time.sleep(max(0, 0.125 - (time.monotonic() - before)))

    def press(self, *keys):
        for key in keys:
            self.qmp.command('human-monitor-command', {'command-line': f'sendkey {key}'})
            self.wait(0.25)


    def move(self, x, y):
        previous_x, previous_y = getattr(self, 'pointer', (512, 384))
        while (previous_x, previous_y) != (x, y):
            dx = max(-100, min(100, x - previous_x))
            dy = max(-100, min(100, y - previous_y))
            self.qmp.command('input-send-event', {'events': [
                {'type': 'rel', 'data': {'axis': 'x', 'value': dx}},
                {'type': 'rel', 'data': {'axis': 'y', 'value': dy}},
            ]})
            previous_x += dx
            previous_y += dy
            self.wait(0.06)
        self.pointer = (x, y)

    def click(self, x, y, button='left'):
        self.move(x, y)
        for down in (True, False):
            self.qmp.command('input-send-event', {'events': [
                {'type': 'btn', 'data': {'button': button, 'down': down}},
            ]})
            self.wait(0.15)


def exercise_mouse(s):
    s.move(900, 590)
    s.capture('16-pointer', ((900, 590, '050c0b'), (901, 592, 'ffffff'), (680, 560, '4fe0b0')))
    s.click(900, 590)
    s.capture('17-mouse-system', ((50, 215, '172829'),))
    s.click(900, 727, 'right')
    s.click(160, 590)
    s.click(260, 240)
    s.click(260, 240)
    s.capture('18-mouse-guide', ((50, 230, '172829'),))
    for _ in range(3):
        s.click(900, 727)
    s.click(475, 590)
    s.click(780, 240)
    s.capture('19-mouse-settings', ((3, 3, 'e9efed'),))
    s.click(780, 540)
    s.capture('20-mouse-defaults', ((3, 3, '101a1b'),))
    s.click(900, 727)
    s.click(350, 360)
    s.capture('21-mouse-snake', ((38, 166, '78a9ff'),))
    s.press('esc')
    s.click(820, 360)
    s.capture('22-mouse-pong', ((40, 166, '78a9ff'),))
    s.press('esc')
    assert s.logs().count('application returned to menu') == 2, s.logs()
    assert s.logs().count('FAT16 read text file') == 1, s.logs()
    assert s.logs().count('settings saved and read back') == 3, s.logs()


def exercise(session):
    s = session
    dark_home = ((3, 3, '101a1b'), (40, 196, '4fe0b0'), (70, 220, '104336'))
    home = s.capture('01-menu', dark_home)
    s.wait(0.5)
    assert s.capture('01-menu', dark_home) == home, 'Idle home frame changed'
    s.press('ret')
    s.wait(0.6)
    s.capture('02-snake', ((38, 166, '78a9ff'),))
    s.press('up', 'left', 'down', 'spc')
    s.capture('03-snake-paused', ((38, 166, '78a9ff'),))
    s.press('r', 'esc')
    assert s.capture('04-return-menu', dark_home) == home
    s.press('right', 'ret')
    s.wait(0.6)
    s.capture('05-pong', ((40, 166, '78a9ff'),))
    s.press('up', 'down', 'spc')
    s.capture('06-pong-paused', ((40, 166, '78a9ff'),))
    s.press('esc', 'down', 'ret')
    s.capture('07-files', ((40, 225, '4fe0b0'), (200, 225, '233839')))
    s.press('ret', 'ret')
    s.capture('08-guide', ((50, 230, '172829'),))
    s.press('esc', 'esc', 'esc', 'right', 'ret')
    s.capture('09-settings', ((40, 206, '4fe0b0'),))
    s.press('right', 'down', 'right')
    s.capture('10-settings-light', ((3, 3, 'e9efed'), (40, 304, 'aa482e')))
    s.press('esc', 'right', 'ret')
    s.capture('11-system', ((50, 215, 'fafcfb'),))
    s.press('esc', 'up')
    s.capture('12-home-light', ((3, 3, 'e9efed'), (524, 196, 'aa482e')))

    log = s.logs()
    for expected in ('launch SNAKE.ELF', 'launch PONG.ELF', 'FAT16 opened directory', 'FAT16 read text file'):
        assert expected in log, log
    assert log.count('application returned to menu') == 2, log
    assert log.count('settings saved and read back') == 2, log
    assert 'PANIC' not in log, log
    return log


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--video', action='store_true')
    args = parser.parse_args()
    if args.video and not shutil.which('ffmpeg'):
        parser.error('--video requires ffmpeg')
    EVIDENCE.mkdir(exist_ok=True)
    (EVIDENCE / 'qemu-stderr.log').write_text('')
    with tempfile.TemporaryDirectory(prefix='pixel-') as tmp:
        scratch = Path(tmp)
        disk = scratch / 'disk.img'
        shutil.copyfile(run.RELEASE_DISK, disk)
        session = Session(scratch, disk, args.video)
        try:
            session.start()
            exercise(session)
            # Keep the altered theme for the reboot test before exercising the mouse.
            log = session.logs()
            session.stop()
            session.start()
            session.capture('13-reboot', ((3, 3, 'e9efed'), (40, 196, 'aa482e')))
            session.press('down', 'right', 'ret', 'down')
            session.capture('14-persisted-settings', ((40, 304, 'aa482e'),))
            session.press('down', 'down', 'ret', 'esc', 'up')
            session.capture('15-defaults-restored', ((3, 3, '101a1b'), (40, 196, '4fe0b0')))
            assert session.logs().count('settings saved and read back') == 1, session.logs()
            exercise_mouse(session)
            assert 'PANIC' not in session.logs(), session.logs()
            (EVIDENCE / 'boot.log').write_text(log + '\n--- Reboot and mouse ---\n' + session.logs())
        finally:
            session.stop()
        if args.video:
            subprocess.run(['ffmpeg', '-loglevel', 'error', '-y', '-framerate', '8',
                            '-i', str(scratch / 'frame-%05d.ppm'), '-c:v', 'libx264',
                            '-pix_fmt', 'yuv420p', '-crf', '20', '-movflags', '+faststart',
                            str(EVIDENCE / 'demo.mp4')], check=True)
    (EVIDENCE / 'smoke.json').write_text(json.dumps({
        'result': 'PASS', 'graphics': 'two VGA pages; stable idle home; exact return frame',
        'applications': ['SNAKE.ELF', 'PONG.ELF'], 'returns_to_menu': 4,
        'mouse': 'PS/2 cursor, both games, system, folders, text preview, settings and back',
        'fat16': 'mounted after ExitBootServices; directory and TXT opened',
        'settings': 'two changes verified; light theme and accent persisted after VM restart; defaults restored',
    }, indent=2) + '\n')
    print('PASS: VGA page flipping, two games, FAT16 browser, and persistent settings after reboot.')


if __name__ == '__main__':
    main()
