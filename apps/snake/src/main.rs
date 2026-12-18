#![no_std]
#![no_main]
use pixel_game::*;
use pixel_platform::*;
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop {
        core::hint::spin_loop()
    }
}

/// The loader validates this ELF entry and passes a live ABI table.
/// # Safety
/// api must point to a valid Api for the duration of this call.
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn app_main(api: *const Api) {
    if api.is_null() {
        return;
    }
    // SAFETY: guaranteed by the kernel's application entry contract.
    let api = unsafe { &*api };
    if api.version != ABI_VERSION {
        return;
    }
    let c = Canvas(api);

    let mut s = Snake::new((api.millis)() as u32);
    let mut paused = false;
    let mut end = false;
    let mut last = (api.millis)();
    loop {
        let key = (api.key)();
        match key {
            ESC => return,
            UP => s.turn(Direction::Up),
            DOWN => s.turn(Direction::Down),
            LEFT => s.turn(Direction::Left),
            RIGHT => s.turn(Direction::Right),
            SPACE => {
                paused = !paused;
                last = (api.millis)();
            }
            RESTART => {
                s = Snake::new((api.millis)() as u32);
                end = false;
                paused = false;
                last = (api.millis)();
            }
            _ => {}
        }
        let now = (api.millis)();
        if !paused && !end && now - last >= 130u64.saturating_sub((s.score / 10).min(60) as u64) {
            let result = s.tick();
            end = matches!(result, Step::Dead | Step::Won);
            last = now;
        }
        c.header("SNAKE", "ARROWS / WASD - MOVE   SPACE - PAUSE");
        c.text(690, 38, "SCORE", 2, MUTED);
        c.number(770, 38, s.score, 2, GREEN);
        let ox = 40;
        let oy = 166;
        let cell = 18;
        c.rect(
            ox - 3,
            oy - 3,
            COLS as u32 * cell + 6,
            ROWS as u32 * cell + 6,
            BLUE,
        );
        c.rect(ox, oy, COLS as u32 * cell, ROWS as u32 * cell, PANEL);
        c.rect(
            ox + s.food.x as u32 * cell + 3,
            oy + s.food.y as u32 * cell + 3,
            12,
            12,
            RED,
        );
        for (i, p) in s.body[..s.len].iter().enumerate() {
            c.rect(
                ox + p.x as u32 * cell + 1,
                oy + p.y as u32 * cell + 1,
                16,
                16,
                if i == 0 { TEXT } else { GREEN },
            );
        }
        c.text(620, 184, "30 X 20 CELLS", 2, MUTED);
        c.text(620, 229, "R - RESTART", 2, TEXT);
        c.text(620, 267, "ESC - MENU", 2, TEXT);
        if end {
            c.text(
                620,
                335,
                if s.len == CAPACITY {
                    "YOU WIN!"
                } else {
                    "GAME OVER"
                },
                3,
                RED,
            );
        } else if paused {
            c.text(620, 335, "PAUSED", 3, BLUE);
        }
        c.text(40, 558, "EAT. GROW. AVOID THE WALLS.", 2, MUTED);
        (api.sleep)(16);
    }
}
