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

    let mut p = Pong::new();
    let mut paused = false;
    let mut last = (api.millis)();
    loop {
        match (api.key)() {
            ESC => return,
            UP if !paused => p.move_player(-24),
            DOWN if !paused => p.move_player(24),
            SPACE => paused = !paused,
            RESTART => {
                p = Pong::new();
                paused = false;
            }
            _ => {}
        }
        let now = (api.millis)();
        if now - last >= 16 {
            if !paused && p.left < 5 && p.right < 5 {
                p.tick();
            }
            last = now;
        }
        c.header("PONG", "UP / DOWN OR W / S - MOVE   SPACE - PAUSE");
        c.rect(40, 166, 606, 366, BLUE);
        c.rect(43, 169, 600, 360, PANEL);
        for y in (0..360).step_by(24) {
            c.rect(340, 169 + y, 3, 12, MUTED);
        }
        c.rect(55, 169 + p.player as u32, 12, 70, GREEN);
        c.rect(621, 169 + p.cpu as u32, 12, 70, BLUE);
        c.rect(43 + p.x as u32, 169 + p.y as u32, 10, 10, TEXT);
        c.text(700, 185, "YOU", 2, GREEN);
        c.number(700, 220, p.left, 4, TEXT);
        c.text(700, 280, "CPU", 2, BLUE);
        c.number(700, 315, p.right, 4, TEXT);
        c.text(700, 395, "FIRST TO 5", 2, MUTED);
        if p.left >= 5 {
            c.text(700, 440, "YOU WIN!", 2, GREEN);
        } else if p.right >= 5 {
            c.text(700, 440, "CPU WINS", 2, RED);
        } else if paused {
            c.text(700, 440, "PAUSED", 2, BLUE);
        }
        c.text(40, 558, "R - RESTART   ESC - MENU", 2, MUTED);
        (api.sleep)(8);
    }
}
