//! INT 2Fh — DOS multiplex interrupt.
//!
//! Only the XMS driver (AX=43xxh), the DPMI host (AX=1687h, see dpmi.rs),
//! the MSCDEX CD-ROM extensions (AH=15h, and MSCDEX's installation check
//! through the network redirector's, AX=1100h, see `mscdex.rs`), the DOS
//! internal calls that find DOS's data segment and file tables (AX=1203h,
//! 1216h, 1220h), DOS's interface for Windows' DOSMGR (AX=1607h BX=0015h),
//! the expanded memory manager's part of Windows' start and exit (AX=1605h,
//! 1606h), Windows' installation and version checks (AX=1600h, 160Ah) from
//! a DOS program the built-in Windows started, SHARE's installation check
//! (AX=1000h) while the built-in Windows runs, and the ReelMagic card's
//! driver (AH=98h), are there.
//! Every other function leaves the registers untouched, which callers read
//! as "not installed" (AL stays 00h for the usual install checks, AX stays
//! 1687h for the DPMI check with the host off, ...).

use crate::cpu::{Cpu, CpuFlags};
use crate::dos_data;
use crate::dos_files;

/// What DOSMGR's calls return in AX and DX when the DOS kernel did them.
const DOSMGR_AX: u16 = 0xB97C;
const DOSMGR_DX: u16 = 0xA2AB;

/// ES:DI at the linear address `at`, or CF set for none.
fn point_es_di(cpu: &mut Cpu, at: Option<usize>) {
    if let Some(at) = at {
        cpu.set_es((at >> 4) as u16);
        cpu.set_di((at & 0x0F) as u16);
    }
    cpu.set_cpu_flag(CpuFlags::CF, at.is_none());
}

pub fn handle(cpu: &mut Cpu) {
    match cpu.ax() {
        // The ReelMagic card's driver.
        0x9800..=0x98FF if cpu.bus.reelmagic.is_some() => crate::reelmagic::multiplex(cpu),
        // XMS driver installation check: AL=80h.
        0x4300 => cpu.set_ax(0x4380),
        // XMS driver entry point in ES:BX.
        0x4310 => {
            cpu.set_es(dos_data::SEGMENT);
            cpu.set_bx(dos_data::XMS_ENTRY);
        }
        // DOS's data segment in DS.
        0x1203 => cpu.set_ds(dos_data::SEGMENT),
        // ANSI.SYS's installation check: installed (AL=FFh) while the
        // console takes its sequences (`ansi_sys`, video/ansi.rs), as
        // DOSBox answers; else AL=00h, as with no ANSI.SYS loaded.
        0x1A00 if cpu.bus.ansi_sys => cpu.set_ax(0x1AFF),
        // SHARE's installation check: installed (AL=FFh) while the
        // built-in Windows runs, whose VSHARE keeps the locks of AH=5Ch
        // (disk/locks.rs), as a DOS box of Windows 98 SE answers. Plain
        // DOS has no SHARE loaded, and AL stays 00h.
        0x1000 if cpu.bus.win32.active() => cpu.set_ax(0x10FF),
        // Windows' DOS manager asking about DOS's data, which the DOS 5
        // kernel answers itself.
        0x1607 if cpu.bx() == 0x0015 => dosmgr(cpu),
        // With `idle_hint`, Windows saying it is idle waits for the next
        // event, as HLT does: 3.1's VMPOLL device calling out from the
        // idle loop of a virtual machine, and its kernel's idle call
        // (AX=1689h). Not exact: the loop runs fewer passes than it would.
        // The registers come back as they were.
        0x1607 if cpu.bx() == 0x0018 && cpu.bus.idle_hint => cpu.bus.idle_until_event(),
        0x1689 if cpu.bus.idle_hint => cpu.bus.idle_until_event(),
        // Windows' 386 enhanced mode (DX bit 0 clear) starts: the keys
        // reach its virtual machines through their BIOS, and under the
        // virtual-8086 monitor DS:SI gets the monitor's switch to real
        // mode, as EMM386 answers. The other registers come back as they
        // were.
        0x1605 if cpu.dx() & 1 == 0 => {
            crate::bios::windows_keyboard(&mut cpu.bus, true);
            crate::v86mon::windows_init(cpu);
        }
        // Windows exited: expanded memory's page frame is the manager's
        // again, and the keys are the built-in DOS's. The registers come
        // back as they were.
        0x1606 => {
            if cpu.dx() & 1 == 0 {
                crate::bios::windows_keyboard(&mut cpu.bus, false);
            }
            crate::ems::windows_exited(&mut cpu.bus);
        }
        // The System File Table entry BX in ES:DI.
        0x1216 => {
            let sft = cpu.bx();
            let at = dos_files::entry_address(&cpu.bus, sft);
            point_es_di(cpu, (sft < crate::disk::FILES).then_some(at));
        }
        // The slot of handle BX in the running process's job file table
        // in ES:DI, which holds the handle's System File Table entry.
        0x1220 => {
            let (psp, handle) = (cpu.current_psp, cpu.bx());
            let at = dos_files::slot_address(&mut cpu.bus, psp, handle);
            point_es_di(cpu, at);
        }
        // Windows' installation check, from a DOS program a Windows
        // program started (win32/dosvm.rs): Windows 4.x in enhanced mode,
        // its version in AL and AH (4.0 for Windows 95, 4.10 for 98).
        0x1600 if crate::win32::dosvm::running(&cpu.bus.win32) => {
            let (major, minor) = crate::win32::dosvm::windows_version(cpu);
            cpu.set_ax((minor as u16) << 8 | major as u16);
        }
        // Its version in BX and its mode in CX (3, enhanced).
        0x160A if crate::win32::dosvm::running(&cpu.bus.win32) => {
            let (major, minor) = crate::win32::dosvm::windows_version(cpu);
            cpu.set_ax(0x0000);
            cpu.set_bx((major as u16) << 8 | minor as u16);
            cpu.set_cx(0x0003);
        }
        // The DPMI host (dpmi.rs): its entry point.
        0x1687 => {
            crate::dpmi::installation_check(cpu);
        }
        // The IPX driver (net/ipx.rs), when installed: AL=FFh and its
        // entry point in ES:DI.
        0x7A00 if cpu.bus.net.ipx.is_some() => {
            cpu.set_reg8(iced_x86::Register::AL, 0xFF);
            cpu.set_es(0xF000);
            cpu.set_di(crate::bios::IPX_ENTRY);
        }
        // Release the time slice: the program waits (for `cycles=auto`).
        // No multitasker answers it, and the registers come back unchanged,
        // but a little time passes, as the mode switches to get here take
        // (`Bus::release_time_slice`).
        0x1680 => {
            cpu.bus.activity.poll();
            cpu.bus.release_time_slice();
            // In a DOS machine of the built-in Windows that takes turns
            // with the Windows threads, the call is supported, AL=00h
            // (Ralf Brown's Interrupt List, INT 2F/AX=1680h), and the
            // program's turn ends if a Windows thread can run
            // (win32/dosvm.rs).
            if crate::win32::dosvm::release_turn(cpu) {
                cpu.set_reg8(iced_x86::Register::AL, 0x00);
            }
        }
        0x1100 => super::mscdex::redirector_check(cpu),
        _ if cpu.get_ah() == 0x15 => super::mscdex::handle(cpu, cpu.get_al()),
        // Everything else (Windows 16xxh, ...) is not installed: the
        // registers come back unchanged.
        _ => {}
    }
}

/// The DOSMGR interface of the MS-DOS 5 kernel (INT 2Fh AX=1607h BX=0015h),
/// function CX.
fn dosmgr(cpu: &mut Cpu) {
    match cpu.cx() {
        // Whether DOS instances its data itself: yes, IO.SYS at the default
        // 0070h, and the patch table in ES:BX.
        0x0000 => {
            cpu.set_cx(0x0001);
            cpu.set_dx(0x0000);
            cpu.set_es(dos_data::SEGMENT);
            cpu.set_bx(dos_data::DOSMGR_PATCHES);
        }
        // Patch DOS for the requests in DX. DOS services run in one step
        // here, which is what each patch achieves: they are all applied.
        0x0001 => {
            cpu.set_bx(cpu.dx());
            cpu.set_ax(DOSMGR_AX);
            cpu.set_dx(DOSMGR_DX);
        }
        // Take the patches out again.
        0x0002 => cpu.set_cx(0x0000),
        // The size of a DOS data structure: bit 0 of DX, a current
        // directory structure.
        0x0003 if cpu.dx() == 0x0001 => {
            cpu.set_cx(0x0058);
            cpu.set_ax(DOSMGR_AX);
            cpu.set_dx(DOSMGR_DX);
        }
        0x0003 => cpu.set_cx(0x0000),
        // Which structures are instanced: not answered, as DOS 5 doesn't.
        0x0004 => cpu.set_dx(0x0000),
        // The size of the device driver at ES: none is loaded.
        0x0005 => {
            cpu.set_ax(0x0000);
            cpu.set_dx(0x0000);
        }
        _ => {}
    }
}
