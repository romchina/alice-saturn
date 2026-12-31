#![no_std]
#![no_main]

extern crate alloc;

use core::panic::PanicInfo;
use yaul::vdp2;

#[panic_handler]
fn panic(_info: &PanicInfo) -> ! {
    yaul::cpu::intc::mask_set(15);
    vdp2::cram_write_rgb888(0, 200, 0, 0);
    loop {}
}

#[unsafe(no_mangle)]
pub extern "C" fn saturn_main() -> ! {
    alice_sys3::run();
}
