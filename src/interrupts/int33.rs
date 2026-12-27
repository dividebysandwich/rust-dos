use crate::cpu::Cpu;
use crate::mouse::{BUTTON_LEFT, BUTTON_MIDDLE, BUTTON_RIGHT};
use iced_x86::Register;

/// Words of driver state AX=16h saves: the event handler's mask and
/// address, the show/hide counter and the position (6), then whether the
/// program defined a graphics cursor (AX=0009h), its hot spot and its
/// two masks (35).
const STATE_WORDS: u32 = 41;
/// The same in bytes, for the DPMI host, which copies the state to and
/// from its clients.
pub(crate) const STATE_BYTES: u32 = STATE_WORDS * 2;

/// The mouse type AX=0024h (in CH) and AX=002Ah (in DX) report: PS/2.
const MOUSE_TYPE: u8 = 4;

/// The functions from AX=0025h to AX=0034h this driver answers, as
/// AX=0032h reports them: bit 15 for AX=0025h down to bit 0 for AX=0034h.
const ADVANCED_FUNCTIONS: u16 =
    advanced_bit(0x0026) | advanced_bit(0x002A) | advanced_bit(0x0031) | advanced_bit(0x0032);

const fn advanced_bit(function: u16) -> u16 {
    1 << (0x0034 - function)
}

pub fn handle(cpu: &mut Cpu) {
    // The VFX1's driver shares the interrupt (AH=60h..70h).
    if crate::vfx1::sense::handle(cpu) {
        return;
    }
    let ax = cpu.ax();
    let func = ax;
    let now = cpu.bus.clock.now_ns();
    cpu.bus.mouse.last_call_ns = Some(now);
    if func == 0x000B {
        cpu.bus.mouse.last_relative_ns = Some(now);
    }

    match func {
        // AX=0021h is the software reset of drivers from 6.0 on: AX=0000h
        // but for the mouse hardware, which this driver has none of.
        // BloodNet resets the driver with it alone.
        0x0000 | 0x0021 => {
            // Reset driver + query installation status.
            // Returns: AX = FFFFh, as this driver is always installed (one
            // that isn't leaves AX alone). BX = button count for both: HelpPC
            // lists BX=2 for AX=0021h, but RBIL, CuteMouse and DOSBox-X
            // return the button count there too.
            let (w, h) = crate::mouse::driver_screen(&cpu.bus);
            cpu.bus.mouse.reset(w, h);
            crate::mouse::clear_callback_busy(&mut cpu.bus);
            cpu.set_ax(0xFFFF);
            cpu.set_bx(3); // 3-button mouse
        }

        0x0001 => {
            // Show mouse cursor. Decrements hide_counter; visible when 0.
            if cpu.bus.mouse.hide_counter > 0 {
                cpu.bus.mouse.hide_counter -= 1;
            }
        }

        0x0002 => {
            // Hide mouse cursor. Increments hide_counter.
            cpu.bus.mouse.hide_counter += 1;
        }

        0x0003 => {
            // Get position + button state.
            //   BX = button state (bit 0 = left, 1 = right, 2 = middle)
            //   CX = X in virtual coords
            //   DX = Y in virtual coords
            cpu.set_bx(cpu.bus.mouse.buttons as u16);
            cpu.set_cx(cpu.bus.mouse.x as u16);
            cpu.set_dx(cpu.bus.mouse.y as u16);
        }

        0x0004 => {
            // Set cursor position. CX = X, DX = Y.
            let x = cpu.cx() as i16 as i32;
            let y = cpu.dx() as i16 as i32;
            cpu.bus.mouse.warp(x, y);
        }

        0x0005 => {
            // Get button press info. BX selects button (0=L, 1=R, 2=M).
            // Returns AX = current button state, BX = press count since last
            // query (reset to 0), CX = X at last press, DX = Y at last press.
            let btn = (cpu.bx() as usize).min(2);
            let count = cpu.bus.mouse.press_count[btn];
            cpu.set_ax(cpu.bus.mouse.buttons as u16);
            cpu.set_bx(count);
            cpu.set_cx(cpu.bus.mouse.press_x[btn] as u16);
            cpu.set_dx(cpu.bus.mouse.press_y[btn] as u16);
            cpu.bus.mouse.press_count[btn] = 0;
        }

        0x0006 => {
            // Get button release info. Mirror of 0x0005.
            let btn = (cpu.bx() as usize).min(2);
            let count = cpu.bus.mouse.release_count[btn];
            cpu.set_ax(cpu.bus.mouse.buttons as u16);
            cpu.set_bx(count);
            cpu.set_cx(cpu.bus.mouse.release_x[btn] as u16);
            cpu.set_dx(cpu.bus.mouse.release_y[btn] as u16);
            cpu.bus.mouse.release_count[btn] = 0;
        }

        0x0007 => {
            // Set horizontal range: CX = min, DX = max.
            let lo = cpu.cx() as i16 as i32;
            let hi = cpu.dx() as i16 as i32;
            let (min, max) = if lo <= hi { (lo, hi) } else { (hi, lo) };
            cpu.bus.mouse.min_x = min;
            cpu.bus.mouse.max_x = max;
            cpu.bus.mouse.range_set.x = true;
            // Also clamp current position.
            let cx = cpu.bus.mouse.x;
            let cy = cpu.bus.mouse.y;
            cpu.bus.mouse.warp(cx, cy);
        }

        0x0008 => {
            // Set vertical range: CX = min, DX = max.
            let lo = cpu.cx() as i16 as i32;
            let hi = cpu.dx() as i16 as i32;
            let (min, max) = if lo <= hi { (lo, hi) } else { (hi, lo) };
            cpu.bus.mouse.min_y = min;
            cpu.bus.mouse.max_y = max;
            cpu.bus.mouse.range_set.y = true;
            let cx = cpu.bus.mouse.x;
            let cy = cpu.bus.mouse.y;
            cpu.bus.mouse.warp(cx, cy);
        }

        0x0009 => {
            // Define the graphics cursor: BX, CX = its hot spot, ES:DX =
            // 16 words of screen mask, then 16 of cursor mask.
            let addr = cpu.get_physical_addr(cpu.es(), cpu.dx()) as u32;
            let words: Vec<u16> = (0..32).map(|i| cpu.bus.guest_read_16(addr + i * 2)).collect();
            if cpu.bus.guest_faulted() {
                return;
            }
            let mut shape = crate::mouse::GraphicsCursor {
                hot_x: cpu.bx() as i16,
                hot_y: cpu.cx() as i16,
                ..Default::default()
            };
            shape.screen.copy_from_slice(&words[..16]);
            shape.cursor.copy_from_slice(&words[16..]);
            cpu.bus.mouse.graphics_cursor = Some(shape);
        }

        0x000A => {
            // Define the text cursor: BX=0000h the software cursor, the
            // cell ANDed with CX and XORed with DX; BX=0001h the hardware
            // cursor on scan lines CX to DX.
            let (cx, dx) = (cpu.cx(), cpu.dx());
            cpu.bus.mouse.text_cursor = match cpu.bx() {
                0 => crate::mouse::TextCursor::Software { screen: cx, cursor: dx },
                _ => crate::mouse::TextCursor::Hardware { first: cx as u8, last: dx as u8 },
            };
        }

        0x000B => {
            // Read motion counters. Returns CX = mickey X, DX = mickey Y.
            // Clears them, so the event handler's SI and DI count from
            // here too (see `deliver_callback`).
            cpu.set_cx(cpu.bus.mouse.mickey_x as u16);
            cpu.set_dx(cpu.bus.mouse.mickey_y as u16);
            cpu.bus.mouse.mickey_x = 0;
            cpu.bus.mouse.mickey_y = 0;
        }

        0x000C => {
            // Set event handler. CX = event mask, ES:DX = far pointer to a
            // handler the main loop CALL FARs on those events.
            cpu.bus.mouse.callback_mask = cpu.cx();
            cpu.bus.mouse.callback_cs = cpu.es();
            cpu.bus.mouse.callback_ip = cpu.dx();
            crate::mouse::clear_callback_busy(&mut cpu.bus);
        }

        0x0014 => {
            // Swap event handlers: install CX / ES:DX, return the old ones.
            let (mask, seg, off) = (cpu.cx(), cpu.es(), cpu.dx());
            let m = &mut cpu.bus.mouse;
            let old = (m.callback_mask, m.callback_cs, m.callback_ip);
            (m.callback_mask, m.callback_cs, m.callback_ip) = (mask, seg, off);
            crate::mouse::clear_callback_busy(&mut cpu.bus);
            cpu.set_cx(old.0);
            cpu.set_es(old.1);
            cpu.set_dx(old.2);
        }

        0x0015 => {
            // Size of the driver state that AX=16h/17h save and restore.
            cpu.set_bx((STATE_WORDS * 2) as u16);
        }

        0x0016 | 0x0017 => {
            // Save the driver state to ES:DX, or restore it from there: the
            // event handler, the cursor's visibility and position, and the
            // graphics cursor the program defined (`STATE_WORDS`), so a
            // program that saves the state around a child's run gets its
            // own cursor back with the rest.
            // The buffer is the caller's, through the page tables of a
            // Windows virtual machine.
            let addr = cpu.get_physical_addr(cpu.es(), cpu.dx()) as u32;
            if func == 0x0016 {
                let m = &cpu.bus.mouse;
                let shape = m.graphics_cursor.unwrap_or_default();
                let mut words = vec![m.callback_mask, m.callback_cs, m.callback_ip];
                words.extend([m.hide_counter as u16, m.x as u16, m.y as u16]);
                words.extend([m.graphics_cursor.is_some() as u16, shape.hot_x as u16]);
                words.push(shape.hot_y as u16);
                words.extend(shape.screen.iter().chain(&shape.cursor));
                for (i, w) in words.into_iter().enumerate() {
                    cpu.bus.guest_write_16(addr + i as u32 * 2, w);
                }
            } else {
                let w: Vec<u16> =
                    (0..STATE_WORDS).map(|i| cpu.bus.guest_read_16(addr + i * 2)).collect();
                if cpu.bus.guest_faulted() {
                    return;
                }
                let m = &mut cpu.bus.mouse;
                (m.callback_mask, m.callback_cs, m.callback_ip) = (w[0], w[1], w[2]);
                m.hide_counter = w[3] as i16 as i32;
                (m.x, m.y) = (w[4] as i16 as i32, w[5] as i16 as i32);
                m.graphics_cursor = (w[6] != 0).then(|| {
                    let mut shape = crate::mouse::GraphicsCursor {
                        hot_x: w[7] as i16,
                        hot_y: w[8] as i16,
                        ..Default::default()
                    };
                    shape.screen.copy_from_slice(&w[9..25]);
                    shape.cursor.copy_from_slice(&w[25..41]);
                    shape
                });
                crate::mouse::clear_callback_busy(&mut cpu.bus);
            }
        }

        0x000F => {
            // Set mickeys-per-8-pixels. CX = X mickeys, DX = Y mickeys. Ignored.
        }

        0x0010 => {
            // Conditional-off region. We don't implement.
        }

        0x0013 => {
            // Set double-speed threshold. Ignored.
        }

        0x001A => {
            // Set mouse sensitivity. Ignored.
        }

        0x001B => {
            // Get mouse sensitivity. Return plausible defaults.
            cpu.set_bx(50); // horiz mickeys per 8px
            cpu.set_cx(50); // vert
            cpu.set_dx(50); // double-speed threshold
        }

        0x0020 => {
            // Enable the driver without resetting its position, ranges or
            // event handler. Some games enable it without calling AX=0000h.
            // Descent II expects FFFFh here, as returned by DOSBox Staging's
            // modern driver, or it abandons mouse initialization entirely.
            cpu.bus.mouse.installed = true;
            cpu.set_ax(0xFFFF);
        }

        0x002A => {
            // Get the cursor's hot spot (7.02 on): AX = the show/hide
            // counter, 0 where the cursor shows and less for each hide,
            // BX, CX = the hot spot (AX=0009h), DX = the mouse type, as
            // AX=0024h's CH.
            let m = &cpu.bus.mouse;
            let (hot_x, hot_y) = m.graphics_cursor.map_or((0, 0), |c| (c.hot_x, c.hot_y));
            cpu.set_ax((-m.hide_counter) as u16);
            cpu.set_bx(hot_x as u16);
            cpu.set_cx(hot_y as u16);
            cpu.set_dx(MOUSE_TYPE as u16);
        }

        0x0024 => {
            // Get driver version, type and IRQ.
            // BX = version (high byte major, low byte minor) -> 8.20
            // CH = mouse type (4 = PS/2)
            // CL = IRQ (0 = PS/2)
            cpu.set_bx(0x0814);
            cpu.set_reg8(Register::CH, MOUSE_TYPE);
            cpu.set_reg8(Register::CL, 0x00);
        }

        0x0026 => {
            // Get the maximum virtual coordinates (6.26 on): BX = 0000h
            // while the driver is enabled (this one has no AX=001Fh to
            // disable it), CX and DX = the largest x and y of the video
            // mode's virtual screen, the range a reset gives. From 7.05 on
            // the driver returns these whatever range AX=0007h and
            // AX=0008h set (RBIL); AX=0031h returns that range.
            let (w, h) = crate::mouse::driver_screen(&cpu.bus);
            cpu.set_bx(0);
            cpu.set_cx((w - 1) as u16);
            cpu.set_dx((h - 1) as u16);
        }

        0x0031 => {
            // Get the virtual coordinates' range, which Microsoft's driver
            // has from 7.05 on: AX = minimum x, BX = minimum y, CX =
            // maximum x, DX = maximum y. It is the range AX=0007h and
            // AX=0008h set, or the one a reset or a mode set gave.
            // Waterworld asks for it after each mode set.
            let m = &cpu.bus.mouse;
            let (min_x, min_y, max_x, max_y) = (m.min_x, m.min_y, m.max_x, m.max_y);
            cpu.set_ax(min_x as u16);
            cpu.set_bx(min_y as u16);
            cpu.set_cx(max_x as u16);
            cpu.set_dx(max_y as u16);
        }

        0x0032 => {
            // Get the active advanced functions (7.05 on): a bit in AX for
            // each function from AX=0025h to AX=0034h the driver answers
            // (`ADVANCED_FUNCTIONS`); BX, CX and DX are unused, 0 here.
            // Left unanswered, AX would come back 0032h, whose bits claim
            // AX=002Fh, 0030h and 0033h and deny AX=0031h.
            cpu.set_ax(ADVANCED_FUNCTIONS);
            cpu.set_bx(0);
            cpu.set_cx(0);
            cpu.set_dx(0);
        }

        _ => {
            cpu.bus.log_string(&format!(
                "[MOUSE] Unhandled INT 33h AX={:04X} BX={:04X} CX={:04X} DX={:04X}",
                cpu.ax(), cpu.bx(), cpu.cx(), cpu.dx()
            ));
        }
    }

    // The mickeys count the motion on the picture, which a reset, a range
    // or another screen of the built-in Windows changes against the
    // virtual screen. A program that reads them, itself or through its
    // event handler (set with AX=000Ch or swapped in with AX=0014h),
    // calls one of these.
    if matches!(func, 0x0000 | 0x0007 | 0x0008 | 0x000B | 0x000C | 0x0014 | 0x0021) {
        crate::mouse::update_mickey_scale(&mut cpu.bus);
    }

    // Keep BUTTON_* used even when only some call sites reference them.
    let _ = (BUTTON_LEFT, BUTTON_RIGHT, BUTTON_MIDDLE);
}
