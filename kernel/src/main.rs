#![no_std]
#![no_main]
extern crate alloc;
mod disk;
mod mouse;
mod shell;
use core::{
    arch::{asm, x86_64::_rdtsc},
    ptr,
};
use pixel_platform::*;
use uefi::{
    Status,
    boot::{self, AllocateType, MemoryType},
    cstr16, entry,
    proto::console::gop::{GraphicsOutput, PixelFormat},
};

// Single-core cooperative execution: only the kernel/application on this CPU
// accesses these globals. Interrupts stay disabled after ExitBootServices.
static mut FB: *mut u32 = ptr::null_mut();
static mut BACK: *mut u32 = ptr::null_mut();
static mut PREV: *mut u32 = ptr::null_mut();
static mut VIDEO_PAGES: usize = 1;
static mut FRONT_PAGE: usize = 0;
static mut WIDTH: usize = 0;
static mut HEIGHT: usize = 0;
static mut STRIDE: usize = 0;
static mut RGB: bool = false;
static mut START: u64 = 0;
static mut TICKS_MS: u64 = 1;

fn log(s: &str) {
    for b in s.bytes() {
        unsafe { out(0xe9, b) }
    }
}
unsafe fn out(port: u16, v: u8) {
    unsafe { asm!("out dx, al",in("dx")port,in("al")v,options(nomem,nostack,preserves_flags)) }
}
unsafe fn input(port: u16) -> u8 {
    let v: u8;
    unsafe { asm!("in al, dx",in("dx")port,out("al")v,options(nomem,nostack,preserves_flags)) }
    v
}
fn tsc() -> u64 {
    unsafe { _rdtsc() }
}
extern "sysv64" fn millis() -> u64 {
    unsafe { tsc().wrapping_sub(START) / TICKS_MS }
}
extern "sysv64" fn rect(x: u32, y: u32, w: u32, h: u32, color: u32) {
    // SAFETY: buffers are reserved before kernel entry. Clipping guarantees bounds.
    unsafe {
        let x = (x as usize).min(WIDTH);
        let y = (y as usize).min(HEIGHT);
        let right = x.saturating_add(w as usize).min(WIDTH);
        let bottom = y.saturating_add(h as usize).min(HEIGHT);
        let color = if RGB {
            (color & 0xff00) | ((color & 0xff) << 16) | ((color >> 16) & 0xff)
        } else {
            color
        };
        for yy in y..bottom {
            for xx in x..right {
                BACK.add(yy * WIDTH + xx).write(color);
            }
        }
    }
}
// Bochs DISPI registers exposed by the QEMU standard VGA device.
fn vbe_read(index: u16) -> u16 {
    let value: u16;
    // SAFETY: index and data ports are owned by this single display driver.
    unsafe {
        asm!("out dx, ax", in("dx") 0x1ceu16, in("ax") index, options(nomem, nostack));
        asm!("in ax, dx", in("dx") 0x1cfu16, out("ax") value, options(nomem, nostack));
    }
    value
}

fn vbe_write(index: u16, value: u16) {
    // SAFETY: writes select a full frame within the validated VGA aperture.
    unsafe {
        asm!("out dx, ax", in("dx") 0x1ceu16, in("ax") index, options(nostack));
        asm!("out dx, ax", in("dx") 0x1cfu16, in("ax") value, options(nostack));
    }
}

fn video_init() {
    // SAFETY: graphics metadata came from GOP; the supported VM identity maps
    // the standard VGA PCI BAR, whose virtual height is reported by DISPI.
    unsafe {
        if (0xb0c3..=0xb0c5).contains(&vbe_read(0))
            && vbe_read(4) & 0x41 == 0x41
            && usize::from(vbe_read(1)) == WIDTH
            && usize::from(vbe_read(2)) == HEIGHT
            && vbe_read(3) == 32
            && usize::from(vbe_read(6)) == STRIDE
            && usize::from(vbe_read(7)) >= HEIGHT * 2
            && vbe_read(8) == 0
        {
            vbe_write(9, 0);
            VIDEO_PAGES = 2;
        }
    }
    log(if unsafe { VIDEO_PAGES == 2 } {
        "PIXEL: VGA page flipping active\n"
    } else {
        "PIXEL: VGA single-page fallback\n"
    });
}

fn present() {
    // SAFETY: each destination row fits the confirmed VGA virtual height.
    unsafe {
        let page = if VIDEO_PAGES == 2 { FRONT_PAGE ^ 1 } else { 0 };
        let pixels = WIDTH * HEIGHT;
        let current = PREV.add(FRONT_PAGE * pixels);
        let back = core::slice::from_raw_parts(BACK, pixels);
        if back == core::slice::from_raw_parts(current, pixels) {
            return;
        }
        let shadow = PREV.add(page * pixels);
        for (i, &color) in back.iter().enumerate() {
            if shadow.add(i).read() != color {
                FB.add((page * HEIGHT + i / WIDTH) * STRIDE + i % WIDTH)
                    .write_volatile(color);
                shadow.add(i).write(color);
            }
        }
        asm!("sfence", options(nostack, preserves_flags));
        if VIDEO_PAGES == 2 {
            vbe_write(9, (page * HEIGHT) as u16);
        }
        FRONT_PAGE = page;
    }
}

fn wait_ms(ms: u32) {
    let until = millis().saturating_add(ms as u64);
    while millis() < until {
        core::hint::spin_loop();
    }
}

extern "sysv64" fn sleep(ms: u32) {
    present();
    wait_ms(ms);
}
extern "sysv64" fn key() -> u32 {
    // Route auxiliary bytes to the mouse and decode set-1 keyboard make codes.
    unsafe {
        for _ in 0..32 {
            let status = input(0x64);
            if status & 1 == 0 {
                return NONE;
            }
            let code = input(0x60);
            if status & 0x20 != 0 {
                mouse::byte(code);
                continue;
            }
            if code & 0x80 != 0 {
                continue;
            }
            return match code {
                0x48 | 0x11 => UP,
                0x50 | 0x1f => DOWN,
                0x4b | 0x1e => LEFT,
                0x4d | 0x20 => RIGHT,
                0x1c => ENTER,
                0x01 => ESC,
                0x39 => SPACE,
                0x13 => RESTART,
                _ => NONE,
            };
        }
    }
    NONE
}
fn wait_write() {
    for _ in 0..100_000 {
        if unsafe { input(0x64) } & 2 == 0 {
            return;
        }
        core::hint::spin_loop();
    }
}
fn keyboard_init() {
    unsafe {
        wait_write();
        out(0x64, 0xae); // enable first PS/2 port
        wait_write();
        out(0x64, 0x20);
        let mut config = 0x40;
        for _ in 0..100_000 {
            if input(0x64) & 1 != 0 {
                config = input(0x60);
                break;
            }
        }
        wait_write();
        out(0x64, 0x60);
        wait_write();
        out(0x60, (config | 0x40) & !0x13);
        wait_write();
        out(0x60, 0xf4);
    }
    for _ in 0..64 {
        let _ = key();
    }
}

#[entry]
fn main() -> Status {
    uefi::helpers::init().unwrap();
    boot::set_watchdog_timer(0, 0x10000, None).unwrap();
    log("PIXEL: bootloader start\n");
    let mut fs =
        uefi::fs::FileSystem::new(boot::get_image_file_system(boot::image_handle()).unwrap());
    let snake = fs
        .read(cstr16!("\\APPS\\SNAKE.ELF"))
        .expect("SNAKE.ELF missing");
    let pong = fs
        .read(cstr16!("\\APPS\\PONG.ELF"))
        .expect("PONG.ELF missing");
    Elf::parse(&snake).expect("invalid Snake ELF");
    Elf::parse(&pong).expect("invalid Pong ELF");
    drop(fs);
    // Leak bytes deliberately: no allocator/deallocator is used after firmware exit.
    let snake = alloc::boxed::Box::leak(snake.into_boxed_slice());
    let pong = alloc::boxed::Box::leak(pong.into_boxed_slice());
    boot::allocate_pages(
        AllocateType::Address(APP_BASE),
        MemoryType::LOADER_CODE,
        APP_SIZE / 4096,
    )
    .expect("application region unavailable");
    let handle = boot::get_handle_for_protocol::<GraphicsOutput>().unwrap();
    let mut gop = boot::open_protocol_exclusive::<GraphicsOutput>(handle).unwrap();
    let mode = gop
        .modes()
        .find(|m| {
            m.info().resolution() == (1024, 768)
                && matches!(m.info().pixel_format(), PixelFormat::Rgb | PixelFormat::Bgr)
        })
        .expect("1024x768 RGB/BGR mode required");
    gop.set_mode(&mode).unwrap();
    let info = gop.current_mode_info();
    unsafe {
        WIDTH = info.resolution().0;
        HEIGHT = info.resolution().1;
        STRIDE = info.stride();
        RGB = info.pixel_format() == PixelFormat::Rgb;
        FB = gop.frame_buffer().as_mut_ptr().cast();
        let pages = (WIDTH * HEIGHT * 4).div_ceil(4096);
        BACK = boot::allocate_pages(AllocateType::AnyPages, MemoryType::LOADER_DATA, pages)
            .unwrap()
            .as_ptr()
            .cast();
        PREV = boot::allocate_pages(AllocateType::AnyPages, MemoryType::LOADER_DATA, pages * 2)
            .unwrap()
            .as_ptr()
            .cast();
        ptr::write_bytes(BACK, 0, WIDTH * HEIGHT);
        ptr::write_bytes(PREV, 0xff, WIDTH * HEIGHT * 2);
    }
    drop(gop);
    let before = tsc();
    boot::stall(20_000);
    unsafe {
        TICKS_MS = ((tsc() - before) / 20).max(1);
        START = tsc();
    }
    log("PIXEL: applications validated; framebuffer ready\n");
    // SAFETY: all file/protocol handles are closed, live allocations are deliberately
    // retained, and kernel() never returns or invokes any UEFI service.
    let map = unsafe { boot::exit_boot_services(None) };
    core::mem::forget(map);
    unsafe {
        asm!("cli", options(nomem, nostack));
    }
    log("PIXEL: ExitBootServices OK; kernel active\n");
    video_init();
    keyboard_init();
    kernel(snake, pong)
}
fn kernel(snake: &[u8], pong: &[u8]) -> ! {
    let api = Api {
        version: ABI_VERSION,
        width: unsafe { WIDTH as u32 },
        height: unsafe { HEIGHT as u32 },
        rect,
        key,
        millis,
        sleep,
    };
    mouse::init(api.width, api.height);
    shell::run(&api, snake, pong)
}
fn launch(bytes: &[u8], api: &Api) -> bool {
    let Ok(elf) = Elf::parse(bytes) else {
        return false;
    };
    // SAFETY: ELF parser checks every segment and entry inside a separately reserved
    // 2 MiB region. Only trusted, bundled binaries execute, synchronously at ring 0.
    unsafe {
        ptr::write_bytes(APP_BASE as *mut u8, 0, APP_SIZE);
        for s in elf.segments() {
            ptr::copy_nonoverlapping(
                bytes.as_ptr().add(s.offset),
                s.address as *mut u8,
                s.file_size,
            );
        }
        let entry: unsafe extern "sysv64" fn(*const Api) = core::mem::transmute(elf.entry);
        entry(api);
    }
    true
}

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    use core::fmt::Write;
    struct Debug;
    impl core::fmt::Write for Debug {
        fn write_str(&mut self, s: &str) -> core::fmt::Result {
            log(s);
            Ok(())
        }
    }
    let _ = writeln!(Debug, "PIXEL PANIC: {}", info);
    loop {
        unsafe {
            asm!("cli; hlt", options(nomem, nostack));
        }
    }
}
