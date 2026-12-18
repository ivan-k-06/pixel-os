//! Relative three-byte PS/2 mouse packets received via the i8042 auxiliary port.
use crate::{input, log, millis, out};

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub x: u32,
    pub y: u32,
}

pub struct Update {
    pub position: Point,
    pub moved: bool,
    pub click: Option<Point>,
    pub back: bool,
}

struct Mouse {
    packet: [u8; 3],
    count: usize,
    width: u32,
    height: u32,
    buttons: u8,
    update: Update,
}

impl Mouse {
    fn byte(&mut self, byte: u8) {
        if self.count == 0 && byte & 8 == 0 {
            return;
        }
        self.packet[self.count] = byte;
        self.count += 1;
        if self.count != 3 {
            return;
        }
        self.count = 0;
        let [flags, x, y] = self.packet;
        let old = self.update.position;
        let dx = i32::from(x) - if flags & 0x10 != 0 { 256 } else { 0 };
        let dy = i32::from(y) - if flags & 0x20 != 0 { 256 } else { 0 };
        let mut position = old;
        if flags & 0x40 == 0 {
            position.x = (old.x as i32 + dx).clamp(0, self.width as i32 - 1) as u32;
        }
        if flags & 0x80 == 0 {
            position.y = (old.y as i32 - dy).clamp(0, self.height as i32 - 1) as u32;
        }
        self.update.moved |= position != old;
        self.update.position = position;
        let buttons = flags & 3;
        let pressed = buttons & !self.buttons;
        self.buttons = buttons;
        if pressed & 1 != 0 {
            self.update.click = Some(position);
        }
        self.update.back |= pressed & 2 != 0;
    }
}

// The kernel polls on a single core with interrupts disabled. No reference
// to this state survives the call that borrows it.
static mut MOUSE: Option<Mouse> = None;

fn send(port: u16, byte: u8) -> Option<()> {
    let deadline = millis() + 40;
    // SAFETY: initialization owns the i8042 ports while waiting for ACKs.
    unsafe {
        while input(0x64) & 2 != 0 {
            if millis() >= deadline {
                return None;
            }
            core::hint::spin_loop();
        }
        out(port, byte);
    }
    Some(())
}

fn command(byte: u8) -> Option<()> {
    send(0x64, 0xd4)?; // route the following byte to the auxiliary device
    send(0x60, byte)?;
    let deadline = millis() + 40;
    // SAFETY: initialization owns the i8042 ports while waiting for ACKs.
    unsafe {
        while millis() < deadline {
            let flags = input(0x64);
            if flags & 1 != 0 {
                let response = input(0x60);
                if flags & 0x20 != 0 {
                    return (response == 0xfa).then_some(());
                }
            }
        }
    }
    None
}

pub fn init(width: u32, height: u32) {
    if send(0x64, 0xa8)
        .and_then(|_| command(0xf6))
        .and_then(|_| command(0xf4))
        .is_none()
    {
        log("PIXEL: PS/2 mouse unavailable\n");
        return;
    }
    // SAFETY: this is called once, after keyboard initialization and before polling.
    unsafe {
        MOUSE = Some(Mouse {
            packet: [0; 3],
            count: 0,
            width,
            height,
            buttons: 0,
            update: Update {
                position: Point {
                    x: width / 2,
                    y: height / 2,
                },
                moved: false,
                click: None,
                back: false,
            },
        });
    }
    log("PIXEL: PS/2 mouse ready\n");
}

pub fn byte(byte: u8) {
    // SAFETY: only the synchronous i8042 poller supplies mouse bytes.
    let state = &raw mut MOUSE;
    if let Some(mouse) = unsafe { (*state).as_mut() } {
        mouse.byte(byte);
    }
}

pub fn take() -> Option<Update> {
    // SAFETY: polling and consuming input occur sequentially on the same core.
    let state = &raw mut MOUSE;
    let mouse = unsafe { (*state).as_mut() }?;
    let update = &mut mouse.update;
    Some(Update {
        position: update.position,
        moved: core::mem::take(&mut update.moved),
        click: update.click.take(),
        back: core::mem::take(&mut update.back),
    })
}
