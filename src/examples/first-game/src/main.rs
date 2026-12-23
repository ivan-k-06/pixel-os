#![no_std]
#![no_main]

use pixel_platform::{ABI_VERSION, Api, Canvas, DOWN, ESC, GREEN, LEFT, RESTART, RIGHT, UP};

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    loop {
        core::hint::spin_loop();
    }
}

/// # Safety
/// Pixel OS передаёт действительный указатель на Api на время вызова.
#[unsafe(no_mangle)]
pub unsafe extern "sysv64" fn app_main(api: *const Api) {
    // SAFETY: ядро гарантирует срок жизни таблицы до возврата из app_main.
    let Some(api) = (unsafe { api.as_ref() }) else {
        return;
    };
    if api.version != ABI_VERSION {
        return;
    }

    let canvas = Canvas(api);
    let size = 28;
    let max_x = api.width.saturating_sub(size);
    let max_y = api.height.saturating_sub(size);
    let (mut x, mut y) = (max_x / 2, max_y / 2);

    loop {
        match (api.key)() {
            LEFT => x = x.saturating_sub(12),
            RIGHT => x = (x + 12).min(max_x),
            UP => y = y.saturating_sub(12),
            DOWN => y = (y + 12).min(max_y),
            RESTART => (x, y) = (max_x / 2, max_y / 2),
            ESC => return,
            _ => {}
        }
        canvas.header("MOVE THE SQUARE", "ARROWS - MOVE   R - RESET   ESC - MENU");
        canvas.rect(x, y, size, size, GREEN);
        (api.sleep)(16);
    }
}
