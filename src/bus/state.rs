//! The bus's part of a save state: the RAM and the devices on the bus, in
//! sections. Every field of `Bus` is named here, as saved in one of the
//! sections or as left alone, so a field added to it fails to compile
//! until it is one or the other.

use super::Bus;
use crate::savestate::{Reader, Result, State, StateError, Writer, load_device, save_device};

/// The sections' versions, changed with what a section holds.
const RAM_VERSION: u16 = 2;
const CORE_VERSION: u16 = 11;
/// The CORE versions this rust-dos loads: its own, 9, which kept the
/// phase of the speaker's square wave where 10 and 11 keep its level, and
/// 10, which keeps the time high in the frame being made where 11 keeps
/// it in the eighth of the frame being made (`Bus::speaker_high`).
const CORE_LOADS: [u16; 3] = [9, 10, CORE_VERSION];
const VIDEO_VERSION: u16 = 2;
const PANNING_VERSION: u16 = 1;
const VESA_VERSION: u16 = 1;
const MODE_SWITCH_VERSION: u16 = 1;
const SOUND_VERSION: u16 = 5;
/// The SOUN versions this rust-dos loads: its own, and 4, which has no
/// right OPL2 of a dual OPL2 (`Opl::save_right`): on a machine with one,
/// it gets what the one chip's second bank held (`Opl::right_from_bank_1`).
const SOUND_LOADS: [u16; 2] = [4, SOUND_VERSION];
const DOS_VERSION: u16 = 6;
const CD_HEAD_VERSION: u16 = 1;
const CD_TIMING_VERSION: u16 = 1;
const CD_KEPT_VERSION: u16 = 1;
const VCPI_VERSION: u16 = 1;
const MOUSE_CURSOR_VERSION: u16 = 1;
const MOUSE_TEXT_VERSION: u16 = 1;
/// `MouseState::steered`'s section.
const MOUSE_STICK_VERSION: u16 = 1;
const LOCK_VERSION: u16 = 1;
const LABEL_VERSION: u16 = 1;
const MUSIC_CD_VERSION: u16 = 1;
const JOINED_VERSION: u16 = 1;
const ALIAS_VERSION: u16 = 1;
const OPEN_DISC_VERSION: u16 = 1;
const IMAGES_VERSION: u16 = 1;
const VOODOO_VERSION: u16 = 1;
const POWERVR_VERSION: u16 = 1;
const IDE_VERSION: u16 = 3;
const FDC_VERSION: u16 = 1;
const DPMI_VERSION: u16 = 4;
const WIN32_VERSION: u16 = 272;
/// The W32 versions this rust-dos loads: 136 to 184 and 189 through its
/// own (138's
/// have no Direct3D 9, `d3d8::D3D9_SAVED`, 139's no vertex shader of
/// Direct3D 9's, `d3d9::states::VS_SAVED`, 140's no VxDs loaded from
/// files, `vxdldr::VXD_SAVED`, 141's no graph's video renderer,
/// `dshow::renderer::SAVED`, 142's no AVI files open to write,
/// `vfw::WRITER_SAVED`, 143's no rich edit's text color,
/// `controls::edit::FORE_SAVED`, 144's no DirectDraw window that gave
/// up the screen, `ddraw::DEACTIVATED_SAVED`, 145's no animation
/// controls, `comctl32::ANIMATE_SAVED`, 146's no 16-bit handles of the
/// Win32 programs WinExec started, `win16::task::EXEC32_SAVED`, 147's
/// no ADPCM the wave mapper converts, `wave::MAPPED_SAVED`, 148's no
/// desktop's own depth beside the one it has, `version::OWN_DEPTH_SAVED`,
/// 150's no block of Winsock's answers, `wsock32::BLOCK_SAVED`, 151's
/// no list of alias window users, `win16::flat::ALIAS_USERS_SAVED`, 152's
/// no extended PCM format or DirectSound 8 object type,
/// `dsound::DIRECTSOUND8_SAVED`, 153's no VDD display owner,
/// `ddraw::display::VDD_SAVED`, 154's no Win16 task's shims, VMM of
/// Windows 3.1 or task that ran last, `win16::task::TASK_SHIMS_SAVED`,
/// 155's no MCIAVI position marks, `winmm::mci::video::SIGNAL_SAVED`,
/// 156's no multimedia stream's renderer volume,
/// `dshow::stream::GAIN_SAVED`, 157's one cursor count for all input
/// queues, `user32::input::CURSOR_COUNTS_SAVED`, 158's 16-bit queue
/// counts, `user32::input::WIDE_CURSOR_COUNTS_SAVED`, 159's no Win16
/// DISPDIB nesting, `ddraw::display::DISPDIB16_SAVED`, 160's no
/// DirectX file objects, `d3dxof::SAVED`, 161's no Winsock startup
/// references or tokens, `wsock32::STARTUP_SAVED`, 162's no
/// per-thread answer buffers, `wsock32::ANSWER_BLOCK_SAVED`, 163's no
/// datagram sockets, `wsock32::SOCKETS_SAVED`, 164's no threads
/// AttachThreadInput joined, `user32::input::ATTACHED_SAVED`, 165's no
/// data of messages sent to another process,
/// `user32::marshal::MARSHAL_SAVED`, 166's no record of what a docfile's
/// stream lacks, `ole32::storage::CUT_SAVED`, 167's no effects of a
/// DirectMusic port, `dmusic::core::EFFECTS_SAVED`, 168's no Internet
/// sessions, `wininet::HANDLES_SAVED`, 169's no hot key controls,
/// `comctl32::HOTKEY_SAVED`, 170's no Direct3D 8 vertex buffer clip
/// coordinates, `d3d8::resource::CLIPPED_VERTICES_SAVED`, 171's no
/// CoLockObjectExternal locks, `ole32::rpc::LOCKS_SAVED`, 172's no
/// journal playback hook's wait, `user32::message::JOURNAL_SAVED`, and
/// 173's no record of whose file dialog it is,
/// `comdlg32::filedlg::CALLER_SAVED`, 174's no XML documents,
/// `msxml::SAVED`, 175's no record of a file dialog's NULL default
/// extension, `comdlg32::filedlg::DEF_EXT_SAVED`, 176's no time the
/// built-in Windows had run when the machine's clock started,
/// `idle::UPTIME_SAVED`, so their clocks count from the machine's
/// power-on, as they did when they were saved, 177's no Internet
/// shortcuts, `shell32::SHORTCUT_SAVED`, 178's no date and time pickers
/// or month calendars, `comctl32::DATETIME_SAVED`, 179's no Win16 codecs
/// registered at run time, `win16::icm::SAVED`, 180's no pending shortcut
/// order, `comctl32::listview::LINKS_SAVED`, 181's no pipes or handles
/// excluded from inheritance, `object::Handles`, 182's no foreground
/// permission for newly launched processes, `input::LAUNCHED_SAVED`,
/// 183's no Win32 console titles, `kernel32::console::TITLE_SAVED`, and
/// 184's no retained input status, record of which timers or waits the
/// thread has seen, or APC re-entry for alertable message waits,
/// `user32::message::INPUT_STATUS_SAVED`). Versions 185 to 188 were used
/// by drafts with different layouts. 189 has no DirectMusic directory
/// scans, `dmusic::loader::SCANS_SAVED`, 190 has no record of
/// scanned classes, `dmusic::loader::SCAN_CLASSES_SAVED`, and 191 has no
/// MCIWnd timer intervals, `vfw::MCIWND_TIMERS_SAVED`. Versions through
/// 194 lack the DrawDib replay rectangles, 195 lacks the filter graph's
/// `IMediaSeeking` frame time format (`dshow::graph::FRAME_FORMAT_SAVED`),
/// 196 has no time at which the desktop comes for a program without a
/// window (`win32::DESKTOP_SAVED`), 197 has no DOS programs that wait
/// to start, `dosvm::DOSVM_WAITING`, 198 lacks the projection that a
/// Direct3D device's table fog follows
/// (`d3d::device::PROJECTION_SET_SAVED`), 199 keeps DirectDraw's
/// attachments as pairs (`ddraw::links`), 200 has no turns of a DOS
/// program and the Windows threads, `dosvm::DOSVM_TURNS`, and 201 has
/// no WebBrowser controls, `shdocvw::SAVED`. DirectInput's keyboards
/// from versions through 202 keep their 104 keys
/// (`dinput::objects::OLD_KEYS`), which their shape says. 203 has no
/// threads whose unowned windows open behind, `input::BOXED_SAVED`,
/// 204 has no SETUPAPI INF files or queues, `setupapi::SAVED`, 205 has
/// no counts of loaded Win16 resources, `win16::resource::REFS_SAVED`,
/// 206 no values that a WebBrowser control's PutProperty stored,
/// `shdocvw::PROPERTIES_SAVED`, 207 has no sockets' WSAEventSelect,
/// `udp::EVENT_SELECT_SAVED`, 208 has no SETUPAPI device information
/// sets, `setupapi::DEVICES_SAVED`, and 209 has no image list
/// `palette_adopted` flag, `comctl32::imagelist::PALETTE_ADOPTED_SAVED`.
/// Versions through 210 lack DCs that make monochrome compatible
/// bitmaps, `gdi32::dc::ONE_BIT_SAVED`, the colour table of the last
/// upload, `gdi32::UPLOAD_COLORS_SAVED`, and which bitmaps nothing has
/// drawn into, `gdi32::FRESH_SAVED`. Versions through 211 lack the
/// protected-mode CR4 saved across real-mode calls,
/// `system::PM_CR4_SAVED`. Versions through 212 have no Winsock stream
/// handles, and 213 has those handles without their keepalive flag.
/// Versions through 214 lack enhanced metafiles
/// (`gdi32::Kind::EnhMetaFile`), DCs that something stretched into, the
/// memory DCs a DC was blitted from, GDI's list of deleted DCs, the
/// LOGPEN each pen was made with (`gdi32::dc::STRETCHED_SAVED`) and
/// DrawDib's palettes (`vfw::msvfw32::PALETTES_SAVED`).
/// Versions through 215 have no fibers, and those through 216 no scene
/// state of Direct3D Retained Mode, `d3drm::scene::SAVED`. Its meshes and
/// textures are missing through 217 (`VISUALS_SAVED` there), and textures
/// made from surfaces through 218 (`SURFACES_SAVED`). The control word a
/// Win16 program gave WIN87EM is missing through 219
/// (`win16::misc::EM_CONTROL_SAVED`), and which property sheets got
/// PSM_CANCELTOCLOSE through 220
/// (`comctl32::propsheet::CANCEL_TO_CLOSE_SAVED`). Versions through 222
/// have no metafile DCs (`gdi32::record`). Whether the caret blinked away
/// and SetCaretBlinkTime's time are missing through 223
/// (`user32::input::CARET_BLINK_SAVED`). The loaders of self-loading Win16
/// modules that run, and the imports that wait for them, are missing
/// through 224 (`win16::module::LOADERS_SAVED`). The 16-bit OLESVR's
/// servers are missing through 225 (`win16::olesvr::OLESVR16_SAVED`).
/// Versions through 226 have one fog range for a Direct3D device's light
/// and render states, and don't say whether its view was set
/// (`d3d::device::LIGHT_FOG_SAVED`). The size SetFormat gave a DirectDraw
/// media stream is missing through 227 (`dshow::stream::SIZE_SAVED`). Which
/// threads turned the input method off is missing through 228
/// (`user32::ime::IME_SAVED`). A rich edit's character formats are missing
/// through 229 (`edit::rich::FORMATS_SAVED`). Whether a multimedia thread
/// is in a timer's function is missing through 230. The buffer that a
/// DirectDraw flip still to show takes off the screen is missing through 231
/// (`ddraw::display::LEAVING_SAVED`). The 3D look that a program turned on
/// with CTL3D32.DLL is missing through 233 (`ctl3d32::SAVED`). The order of
/// the threads that wait for a critical section is missing through 235
/// (`thread::PLACE_SAVED`). A rich edit's interface, callback, options and
/// wrapping are missing through 236 (`edit::rich::HOST_SAVED`). What
/// Win16's EnableHardwareInput was given and the extra information of
/// messages are missing through 237 (`user32::input::HARDWARE_INPUT_SAVED`).
/// Who holds the lock of a DirectDraw surface is missing through 238
/// (`ddraw::system_lock::SYSTEM_LOCK_SAVED`). The mode a DirectDraw object
/// set is missing through 239 (`ddraw::OWN_MODE_SAVED`). Whether a wave out
/// device was opened as the mapper is missing through 240
/// (`winmm::wave::MAPPER_SAVED`). Retained Mode's fog, motion, sort and
/// depth modes and lights' attenuation are missing through 241
/// (`d3drm::scene::FOG_SAVED`), and its mesh builders through 242
/// (`d3drm::scene::BUILDERS_SAVED`). The installed video codecs that a
/// process has open and the codecs of MCI's films are missing through 243
/// (`vfw::driver::INSTALLED_SAVED`, `winmm::mci::film::SAVED`), the
/// window that Glide made as large as its mode through 244
/// (`glide::window::WINDOW_SAVED`), and the numbers of the 16-bit MCI
/// drivers' command tables through 245 (`win16::misc::MCI_TABLES_SAVED`).
/// Which of a filter graph's filters joined it after RenderFile's, and the
/// enumerators of its filters, are missing through 246
/// (`dshow::graph::NEWER_SAVED`).
/// The threads whose window in front closed are missing through 247
/// (`user32::input::CLOSED_FRONT_SAVED`).
/// When a window timer's seen message is new again is missing through 248
/// (`user32::message::TIMER_NEW_AGAIN_SAVED`): with
/// `window_timers=win98` such a message is new once more after the load.
/// The window that was active before the active one is missing through 249
/// (`user32::input::FRONTS_SAVED`).
/// The memory of the cursors that Win16 programs locked is missing through
/// 250 (`win16::shapes::SHAPES_SAVED`).
/// Which blocks have an owner that FarSetOwner gave them is missing
/// through 251 (`win16::global::OWNER_GIVEN_SAVED`).
/// Retained Mode's user visuals, the textures it read from files and what a
/// Render keeps during a call are missing through 252
/// (`d3drm::scene::USERS_SAVED`).
/// The system palette's entries that a palette has on the screen, and
/// whether they still hold, are missing through 253
/// (`gdi32::palette::SCREEN_SAVED`).
/// The 16-bit module that a font file added holds is missing through 254
/// (`gdi32::fnt::MODULE_SAVED`), and so is the height of each window's menu
/// bar (`user32::window::BAR_ROOM_SAVED`).
/// The palette that waits for an AVI device's next play is missing through
/// 255 (`winmm::mci::video::GIVEN_SAVED`).
/// Decoder progress for a truncated SZDD stream is missing through 256
/// (`win32::kernel32::lz::TRUNCATED_SAVED`).
/// The cursors of Direct3D 8's and 9's devices are missing through 260
/// (`d3d8::cursor::CURSORS_SAVED`).
/// Threads through 265 keep their old startup frame
/// (`win32::thread::WORKER_FRAME_SAVED`).
/// Whether a serial port's transmit queue was taken away is missing
/// through 266 (`win32::kernel32::comm::Port::no_out`).
/// The names that a program gave its Retained Mode objects, its devices
/// made on a surface, the triangles that a device drew for it and which
/// lights it put into a viewport are missing through 267
/// (`d3drm::scene::NAMES_SAVED`, `ddraw::d3d::device::RETAINED_SAVED`).
/// The Windows programs that a DOS program of a DOS machine started, and
/// the DOS programs under the one running, are missing through 268
/// (`win32::dosvm::children::CHILDREN_SAVED`).
/// The calls that wait for a serial port's events and for the machine's
/// addresses to change, and the arguments of I/O completion routines, are
/// missing through 270 (`win32::IO_WAITS_SAVED`).
/// A state saved before 136 holds the built-in Windows' stubs in RAM
/// with traps of 16-bit ids (`FE 3E lo hi`), which this one reads as
/// 24-bit ones (`win32::trap`): the program would call other functions
/// than its own, so the state doesn't load. States without a Windows
/// program running have no W32 section and load as they did.
/// Versions through 271 don't know which lights before Direct3D 7 are a
/// D3DLIGHT (`ddraw::d3d::light::LightObject::law` guesses it).
const WIN32_LOADS: [u16; 130] = [
    136,
    137,
    138,
    139,
    140,
    141,
    142,
    143,
    144,
    145,
    146,
    147,
    148,
    149,
    150,
    151,
    152,
    153,
    154,
    155,
    156,
    157,
    158,
    159,
    160,
    161,
    162,
    163,
    164,
    165,
    166,
    167,
    168,
    169,
    170,
    171,
    172,
    173,
    174,
    175,
    176,
    177,
    178,
    179,
    180,
    181,
    182,
    183,
    184,
    189,
    190,
    191,
    192,
    193,
    194,
    195,
    196,
    197,
    198,
    199,
    200,
    201,
    202,
    203,
    204,
    205,
    206,
    207,
    208,
    209,
    210,
    211,
    212,
    213,
    214,
    215,
    216,
    217,
    218,
    219,
    220,
    221,
    222,
    223,
    224,
    225,
    226,
    227,
    228,
    229,
    230,
    231,
    232,
    234,
    236,
    237,
    238,
    239,
    240,
    241,
    242,
    243,
    244,
    245,
    246,
    247,
    248,
    249,
    250,
    251,
    252,
    253,
    254,
    255,
    256,
    257,
    259,
    260,
    261,
    262,
    263,
    264,
    265,
    266,
    267,
    268,
    269,
    270,
    271,
    WIN32_VERSION,
];
const NET_VERSION: u16 = 2;
const SERIAL_VERSION: u16 = 2;
const VFX1_VERSION: u16 = 1;
const AWE_VERSION: u16 = 1;
const ADLIB_GOLD_VERSION: u16 = 1;
/// The ReelMagic card: its films with their unread bytes and pictures.
const REELMAGIC_VERSION: u16 = 1;
const CMS_VERSION: u16 = 2;
const VIRGE_VERSION: u16 = 1;
const VERITE_VERSION: u16 = 3;
const ET4000_VERSION: u16 = 1;
const FONT_VERSION: u16 = 1;
const MACH64_VERSION: u16 = 1;
const TOADFORCE_VERSION: u16 = crate::toadforce::STATE_VERSION;
const SHARED_VERSION: u16 = 1;
const SB_HIGH_SPEED_VERSION: u16 = 1;
const ISAPNP_VERSION: u16 = 1;
const PIT2_VERSION: u16 = 1;
/// The 8254's parts that states saved before it lack: where a mode 3
/// count loaded at a half-cycle starts, the control words' bits the
/// read-back status gives, the status latches and channel 1.
const PIT_8254_VERSION: u16 = 1;
const TSC_VERSION: u16 = 1;
/// What is left of video memory's bus time to charge (`bus::video_bus`).
const VIDEO_BUS_VERSION: u16 = 1;
/// 2: each queued make code's scan code, and whether one was read and not
/// handled yet. Version 1 still loads.
const KEY_QUEUE_VERSION: u16 = 2;
const RTC_ALARM_VERSION: u16 = 1;
const TYPEMATIC_VERSION: u16 = 1;
const FRAME_CAP_VERSION: u16 = 1;
const GAME_FIXES_VERSION: u16 = 1;

/// Save or load each of a list of fields.
/// Each field is labelled with its name, for comparing states part by
/// part (`Writer::labelled`).
macro_rules! save_all {
    ($w:expr; $($f:ident),* $(,)?) => { $( $w.label(stringify!($f)); State::save($f, $w); )* };
}
macro_rules! load_all {
    ($r:expr; $($f:expr),* $(,)?) => { $( State::load($f, $r)?; )* };
}

impl Bus {
    /// Write the bus's sections.
    pub(crate) fn save_state(&self, w: &mut Writer) {
        // Where the shell's own cursor was kept: the BIOS's now, so that a
        // build that still has it loads the cursor the screen has.
        let (cursor_x, cursor_y) = &self.console_cursor();
        let Bus {
            ram,
            boot,
            pci,
            voodoo,
            powervr,
            powervr_line,
            hold: _,
            frame_cap,
            notices: _,
            glide: _,
            file_trouble: _,
            ide,
            fdc,
            net,
            serial,
            keyboard_buffer,
            kbd,
            kbc,
            kbc_release_at: _,
            rtc_next: _,
            rtc_alarm_next: _,
            a20_mask,
            cmos,
            pit_divisor,
            pit_read_msb,
            pit_mode,
            pit_write_msb,
            pit2,
            speaker_data,
            ppi_checks,
            pit2_gate_at_start: _,
            pit0_divisor,
            pit0_write_msb,
            pit0_read_msb,
            pit0_access,
            pit0_latched,
            pit0_latched_active,
            pit0_status,
            pit0,
            pit1,
            pit1_port,
            clock,
            pic,
            dma,
            joystick,
            vfx1,
            dta_segment,
            dta_offset,
            sda_written: _,
            search_handles,
            search_serial,
            post_code,
            refresh_toggle,
            speaker_on,
            speaker_high,
            speaker_until,
            audio_frames,
            sb_frame,
            beep_frames,
            video_mode,
            vga,
            vbe,
            s3_engine,
            virge,
            verite,
            mach64,
            toadforce,
            toadforce_memory,
            // A setting, which the state's header brings.
            toadforce_identity: _,
            vesa: _,
            retraces,
            last_flip,
            last_present: _,
            gate_array_shadow,
            gate_array_shadow_at,
            opl,
            sb,
            game_fixes: _,
            game_fixes_only: _,
            game_fixes_off: _,
            bypass_wrappers: _,
            wrappers: _,
            music_cd,
            game_fixes_applied,
            read_fixes: _,
            isapnp,
            mpu,
            gus,
            gus_line,
            adlib_gold,
            adlib_gold_line,
            reelmagic,
            awe,
            awe_rom: _,
            awe_ram_kb: _,
            tandy_sound,
            cms,
            lpt_dac,
            cdaudio,
            xms,
            ems,
            vcpi,
            dpmi,
            win32,
            umb,
            dos_high,
            mouse,
            mscdex,
            disk,
            disk_io,
            // Set from the configuration, which a state carries in its
            // header.
            tandy_mode: _,
            ultrasnd_drive: _,
            ultrasnd_missing: _,
            ultrasnd_lacked: _,
            dos_version: _,
            ide_hard_disks: _,
            floppy_controller: _,
            ansi_sys: _,
            boot_cdrom: _,
            idle_hint: _,
            yielded: _,
            charged: _,
            disk_notices: _,
            // Worked out again after a load.
            sb_irq: _,
            irq_ready: _,
            page_gen: _,
            observe: _,
            audio_settled: _,
            code_blocks: _,
            // A service's port accesses for a V86 monitor, made within the
            // instructions after it.
            port_accesses: _,
            faked_io: _,
            port_log: _,
            profile: _,
            // Its timings come from the settings, its charges from the
            // speed; what is left of them goes in the VBUS section.
            video_cost,
            guest_paging: _,
            guest_fault: _,
            guest_fault_waits: _,
            // Requests to the front end, which it carries out before a
            // state can be saved.
            reset_requested: _,
            config_ui_requested: _,
            installed: _,
            exit_requested: _,
            mixer_changed: _,
            win32_depth_changed: _,
            // The host's: its output, its settings and what it shows.
            config_dir: _,
            freezes: _,
            frames_drawn: _,
            activity: _,
            debug_console: _,
            start_time: _,
            audio_device: _,
            log_file: _,
            disknoise: _,
            monitor_noise: _,
            cpu_draws_told: _,
            power_ons: _,
            setup_requested: _,
            drives_active: _,
            disks_in: _,
            last_disc_drive: _,
            audio_out: _,
            // The printer is the host's: loading a state takes back no
            // paper.
            printer: _,
            spool: _,
            printer_settings: _,
            printer_dir: _,
            audio_feed: _,
            mixer: _,
            audio_peak: _,
            audio_underruns: _,
            host_frames: _,
            service_time: _,
            host_blocked: _,
            key_waits: _,
            unhandled_writes: _,
            limited_logs: _,
            warnings: _,
            attribute_reset: _,
            memory_derived: _,
            cpu_derived: _,
            log_hook: _,
            log_backlog: _,
            audio_hook: _,
        } = self;
        w.section(b"RAM ", RAM_VERSION, |w| ram.save(w));
        w.section(b"CORE", CORE_VERSION, |w| {
            save_all!(w;
                keyboard_buffer, kbd, kbc, a20_mask, cmos,
                pit_divisor, pit_read_msb, pit_mode, pit_write_msb,
                pit0_divisor, pit0_write_msb, pit0_read_msb, pit0_access, pit0_latched, pit0_latched_active,
                pit0, clock, pic, dma, joystick,
                dta_segment, dta_offset, search_handles, search_serial, cursor_x, cursor_y,
                post_code, refresh_toggle, speaker_on, speaker_high, speaker_until,
                audio_frames, sb_frame, beep_frames, boot, pci,
            );
        });
        // Channel 2's counter and gate, in a section of their own so states
        // saved before it load. The fields after `speaker_data` came later:
        // a section that ends before them loads with their defaults.
        let pit2_count_due = &pit2.count_due;
        w.section(b"PIT2", PIT2_VERSION, |w| {
            save_all!(w; pit2, speaker_data, pit2_count_due, ppi_checks);
        });
        // The 8254's read-back state, channel 1 and the half-cycle loads,
        // in a section of their own so states saved before it load.
        // Channel 1's phase, load tick and control word go with it, which
        // `Pit0`'s own fields leave out as channel 0's CORE layout does.
        let (pit0_phase, pit0_pending_at, pit0_control) =
            (&pit0.phase, &pit0.pending_at, &pit0.control);
        let (pit1_phase, pit1_pending_at, pit1_control) =
            (&pit1.phase, &pit1.pending_at, &pit1.control);
        let (pit2_phase, pit2_control, pit2_status) = (&pit2.phase, &pit2.control, &pit2.status);
        w.section(b"8254", PIT_8254_VERSION, |w| {
            save_all!(w;
                pit0_phase, pit0_pending_at, pit0_control, pit0_status, pit1, pit1_port,
                pit1_phase, pit1_pending_at, pit1_control,
                pit2_phase, pit2_control, pit2_status,
            );
        });
        // The time stamp counter's clock, in a section of its own so states
        // saved before it load (counting instructions, as it did then).
        w.section(b"TSC ", TSC_VERSION, |w| clock.tsc.save(w));
        // What is left of video memory's bus time to charge, likewise.
        w.section(b"VBUS", VIDEO_BUS_VERSION, |w| {
            clock.video_frac.save(w);
            video_cost.pending_reads().save(w);
        });
        // Which queued keystrokes the BIOS never saw, in a section of its
        // own so states saved before it load.
        w.section(b"KEYQ", KEY_QUEUE_VERSION, |w| kbd.save_queue(w));
        // The keyboard's typematic rate and the key it repeats, likewise.
        w.section(b"TYPM", TYPEMATIC_VERSION, |w| {
            kbd.save_typematic(kbc.typematic, w)
        });
        // Where the look for the clock's alarm got to, while the alarm is
        // enabled: only then, so other states load as they did.
        if let Some(at) = cmos.alarm_look() {
            w.section(b"RTCA", RTC_ALARM_VERSION, |w| at.save(w));
        }
        w.section(b"VIDE", VIDEO_VERSION, |w| {
            save_all!(w; video_mode, vga);
            // A ToadForce's memory is saved with what its host renderer
            // drew read back into the state's bytes: saving changes
            // nothing.
            w.label("vbe");
            match toadforce.as_deref() {
                Some(card) => vbe.save_settled(w, |copy| card.settle_into(&vbe.vram, copy)),
                None => State::save(vbe, w),
            }
            save_all!(w; s3_engine, retraces, last_flip, gate_array_shadow, gate_array_shadow_at);
        });
        // The VESA BIOS's memory and the modes added to its list, where
        // it has more than 4 MB or any: other states keep their layout.
        if Bus::vesa_set(vbe) {
            w.section(b"VESM", VESA_VERSION, |w| vbe.save_modes(w));
        }
        // The panning the display latched, in a section of its own so
        // states saved before it load.
        w.section(b"PANL", PANNING_VERSION, |w| vga.save_panning(w));
        // A mode change through the registers is pending until the
        // next retrace. Leave settled states in their original layout.
        if vga.mode_switched {
            w.section(b"VMSW", MODE_SWITCH_VERSION, |_| {});
        }
        // That plane 2 holds the text modes' font, in a section only when
        // it does, so states saved before it load with the ROM's fonts.
        if vga.font_loaded {
            w.section(b"FONT", FONT_VERSION, |_| {});
        }
        // An S3 ViRGE's engines, only on one, so other states load as they
        // did.
        if vga.adapter.is_virge() {
            w.section(b"VIRG", VIRGE_VERSION, |w| virge.save(w));
        }
        // The Vérité's registers and FIFO, only on one, likewise.
        if vga.adapter.is_verite() {
            w.section(b"VRTE", VERITE_VERSION, |w| verite.save(w));
        }
        // The ET4000's registers, only on one, likewise.
        if vga.adapter.is_et4000() {
            w.section(b"ET4K", ET4000_VERSION, |w| vga.et4000.save(w));
        }
        // An ATI mach64's registers and engine, only on one, likewise.
        if vga.adapter.is_mach64() {
            w.section(b"MC64", MACH64_VERSION, |w| mach64.save(w));
        }
        // A ToadForce's registers and ring, only on one, likewise. Its
        // memory is the Super VGA's, in the section above. How much it
        // has is the machine's setting, which the card saved carries.
        let _ = toadforce_memory;
        if let Some(toadforce) = toadforce {
            w.section(b"TOAD", TOADFORCE_VERSION, |w| toadforce.save(w));
        }
        // A booted system's disks made of shared host directories, before
        // the drives, which need them for their checkpoints; only with
        // them, so other states load as they did.
        let shared = disk.shared_manifests();
        if !shared.is_empty() {
            w.section(b"SHRD", SHARED_VERSION, |w| {
                shared.len().save(w);
                for (drive, manifest) in &shared {
                    drive.save(w);
                    manifest.save(w);
                }
            });
        }
        // The aliases host folders keep where they differ from those made
        // afresh, only with any, so other states are as they were. Before
        // the drives: the open files are found again by their names.
        let aliases = disk.saved_aliases();
        if !aliases.is_empty() {
            w.section(b"ALIA", ALIAS_VERSION, |w| aliases.save(w));
        }
        // The discs of open files that aren't in their drives, only with
        // any, so other states are as they were. Before the drives, whose
        // open files need them.
        let discs = disk.saved_discs();
        if !discs.is_empty() {
            w.section(b"ODSC", OPEN_DISC_VERSION, |w| discs.save(w));
        }
        // The discs that joined those drives were mounted from, only with
        // any, so other states are as they were. Before the drives, which get
        // them as they are mounted.
        let joined = disk.saved_joined();
        if !joined.is_empty() {
            w.section(b"JOIN", JOINED_VERSION, |w| joined.save(w));
        }
        // The images that a booted system writes to, only with any, so
        // other states are as they were. Before the drives, which are
        // checked against them.
        let images = disk.saved_images();
        if !images.is_empty() {
            w.section(b"DIMG", IMAGES_VERSION, |w| images.save(w));
        }
        w.section(b"DOS ", DOS_VERSION, |w| {
            save_all!(w; xms, mouse, mscdex, disk_io);
            w.label("ems");
            save_device(ems, w);
            w.label("umb");
            save_device(umb, w);
            save_all!(w; dos_high);
            w.label("disk");
            disk.save_state(w);
        });
        // Where MSCDEX's drives' heads are, in a section of their own so
        // states saved before it load (with every head at sector 0).
        w.section(b"CDHD", CD_HEAD_VERSION, |w| mscdex.save_heads(w));
        // What the CD drives last read with `cd_speed`, only once one has,
        // so other states are as they were.
        if mscdex.has_timing() {
            w.section(b"CDTM", CD_TIMING_VERSION, |w| mscdex.save_timing(w));
        }
        if mscdex.kept.iter().any(|kept| !kept.is_empty()) {
            w.section(b"CDKP", CD_KEPT_VERSION, |w| mscdex.save_kept(w));
        }
        // VCPI's, in a section of its own so states saved before it load
        // (with none of its pages handed out).
        w.section(b"VCPI", VCPI_VERSION, |w| vcpi.save(w));
        // The mouse cursor a program defined, in a section of its own so
        // states saved before it load (with the driver's arrow).
        w.section(b"MCUR", MOUSE_CURSOR_VERSION, |w| mouse.graphics_cursor.save(w));
        // And its text cursor, for the same reason (with the driver's
        // default, which inverts the cell's colours).
        w.section(b"MTXT", MOUSE_TEXT_VERSION, |w| mouse.text_cursor.save(w));
        // Where the mouse is as a joystick while a program steers with its
        // motion, only where it is one, so other states are as they were.
        if joystick.settings().kind == crate::joystick::JoystickType::Mouse
            && mouse.steered_at(clock.now_ns()).is_some()
        {
            w.section(b"MSTK", MOUSE_STICK_VERSION, |w| mouse.steered.save(w));
        }
        // The locked ranges of open files (INT 21h AH=5Ch), only with any,
        // so other states are as they were.
        if !disk.locks().is_empty() {
            w.section(b"LOCK", LOCK_VERSION, |w| disk.locks().to_vec().save(w));
        }
        // The labels SetVolumeLabelA gave drives, only with any, so other
        // states are as they were.
        let labels = disk.set_labels();
        if !labels.is_empty() {
            w.section(b"LABL", LABEL_VERSION, |w| labels.save(w));
        }
        // Which drive has a game's music CD (`wrappers`), only with one, so
        // other states are as they were. Without it a load in another run
        // would take the disc for one that the player mounted.
        if let Some(drive) = music_cd.as_ref().and_then(|_| self.music_drive()) {
            w.section(b"MUCD", MUSIC_CD_VERSION, |w| drive.save(w));
        }
        // The Ultrasound's memory first, where it stays in place for
        // rewind's deltas (rewind.rs) whatever the queues after it hold.
        w.section(b"SOUN", SOUND_VERSION, |w| {
            w.label("gus");
            save_device(gus, w);
            save_all!(w; opl, mpu, gus_line, tandy_sound);
            w.label("opl_right");
            opl.save_right(w);
            w.label("sb");
            save_device(sb, w);
            w.label("lpt_dac");
            save_device(lpt_dac, w);
            w.label("cdaudio");
            cdaudio.save_state(w);
        });
        // The AWE32's EMU8000 (its RAM first, for rewind), only with one,
        // so states of machines without load as they did.
        if let Some(awe) = awe {
            w.section(b"AWE ", AWE_VERSION, |w| awe.save(w));
        }
        // The ISA Plug and Play cards (a ViBRA16C), likewise.
        if let Some(isapnp) = isapnp {
            w.section(b"PNP ", ISAPNP_VERSION, |w| isapnp.save(w));
        }
        // The AdLib Gold, likewise.
        if let Some(gold) = adlib_gold {
            w.section(b"AGLD", ADLIB_GOLD_VERSION, |w| {
                gold.save(w);
                adlib_gold_line.save(w);
            });
        }
        // The ReelMagic card, likewise.
        if let Some(card) = reelmagic {
            w.section(b"RMGC", REELMAGIC_VERSION, |w| card.save(w));
        }
        // The CMS chips, likewise.
        if let Some(cms) = cms {
            w.section(b"CMS ", CMS_VERSION, |w| cms.save(w));
        }
        // A 3dfx card, whose memory comes first, and only on a machine
        // with one, so states of machines without load as they did.
        if let Some(voodoo) = voodoo {
            w.section(b"3DFX", VOODOO_VERSION, |w| voodoo.save(w));
        }
        // The frame rate cap's last frame, which a 3dfx card's section
        // held before every card's present went through the cap: in a
        // section of its own, on every machine, so states saved before it
        // load (with the 3dfx card's, if they have one).
        w.section(b"PACE", FRAME_CAP_VERSION, |w| frame_cap.save(w));
        // The game fixes that have applied (`Bus::game_fixes_applied`),
        // whose patches the memory holds, by name: in a section of its
        // own, on every machine, so states saved before it load, with
        // none.
        w.section(b"GFIX", GAME_FIXES_VERSION, |w| {
            let names: Vec<String> = game_fixes_applied.iter().map(|n| n.to_string()).collect();
            names.save(w);
        });
        // A PowerVR card, likewise.
        if let Some(powervr) = powervr {
            w.section(b"PVR ", POWERVR_VERSION, |w| {
                powervr.save(w);
                powervr_line.save(w);
            });
        }
        // A booted system's IDE channels, likewise.
        if ide.iter().any(Option::is_some) {
            w.section(b"IDE ", IDE_VERSION, |w| ide.save(w));
        }
        // A booted system's floppy disk controller, likewise.
        if let Some(fdc) = fdc {
            w.section(b"FDC ", FDC_VERSION, |w| fdc.save(w));
        }
        // The DPMI host, while it has clients.
        if dpmi.active() {
            w.section(b"DPMI", DPMI_VERSION, |w| {
                dpmi.save(w);
                dpmi.save_ldt_limits(w);
                dpmi.save_vm(w);
            });
        }
        // The built-in Windows, while it runs a program or is about to.
        if win32.active() || win32.pending() {
            w.section(b"W32 ", WIN32_VERSION, |w| win32.save(w));
        }
        // The IPX driver, once installed, and the network card. The LAN
        // isn't part of the machine: frames in flight are lost with a load.
        if net.ipx.is_some() || net.nic.is_some() {
            w.section(b"NET ", NET_VERSION, |w| {
                w.label("ipx");
                net.ipx.save(w);
                w.label("nic");
                save_device(&net.nic, w);
            });
        }
        // The serial ports. A modem's call, like the LAN, isn't part of the
        // machine.
        if serial.any() {
            w.section(b"SER ", SERIAL_VERSION, |w| serial.save(w));
        }
        // The VFX1's card and driver, only with one.
        if let Some(vfx1) = vfx1 {
            w.section(b"VFX1", VFX1_VERSION, |w| vfx1.save(w));
        }
        // A high-speed command's transfer on the Sound Blaster, an empty
        // section that is there only while one runs, so states saved before
        // rust-dos kept this load as they did, with a plain one. It comes
        // last: rewind pairs the sections of two states by position, and a
        // section that comes and goes with each 91h block would otherwise
        // shift the ones after it (a 3dfx card's memory) out of their pairs.
        if sb.as_ref().is_some_and(|sb| sb.high_speed_command()) {
            w.section(b"SBHS", SB_HIGH_SPEED_VERSION, |_| {});
        }
    }

    /// Read the bus's sections into it, in place: the RAM keeps its
    /// allocation, and must be as large as the saved one. Returns the
    /// files open in the state that couldn't be opened again.
    pub(crate) fn load_state(&mut self, r: &mut Reader) -> Result<Vec<String>> {
        let Bus {
            ram,
            boot,
            pci,
            voodoo,
            powervr,
            powervr_line,
            hold: _,
            frame_cap,
            notices: _,
            glide,
            file_trouble,
            ide,
            fdc,
            net,
            serial,
            keyboard_buffer,
            kbd,
            kbc,
            kbc_release_at: _,
            rtc_next: _,
            rtc_alarm_next: _,
            a20_mask,
            cmos,
            pit_divisor,
            pit_read_msb,
            pit_mode,
            pit_write_msb,
            pit2,
            speaker_data,
            ppi_checks,
            pit2_gate_at_start: _,
            pit0_divisor,
            pit0_write_msb,
            pit0_read_msb,
            pit0_access,
            pit0_latched,
            pit0_latched_active,
            pit0_status,
            pit0,
            pit1,
            pit1_port,
            clock,
            pic,
            dma,
            joystick,
            vfx1,
            dta_segment,
            dta_offset,
            sda_written: _,
            search_handles,
            search_serial,
            post_code,
            refresh_toggle,
            speaker_on,
            speaker_high,
            speaker_until,
            audio_frames,
            sb_frame,
            beep_frames,
            video_mode,
            vga,
            vbe,
            s3_engine,
            virge,
            verite,
            mach64,
            toadforce,
            toadforce_memory,
            // A setting, which the state's header brings.
            toadforce_identity: _,
            vesa: _,
            retraces,
            last_flip,
            last_present,
            gate_array_shadow,
            gate_array_shadow_at,
            opl,
            sb,
            game_fixes: _,
            game_fixes_only: _,
            game_fixes_off: _,
            bypass_wrappers: _,
            wrappers: _,
            music_cd,
            game_fixes_applied,
            read_fixes: _,
            isapnp,
            mpu,
            gus,
            gus_line,
            adlib_gold,
            adlib_gold_line,
            reelmagic,
            awe,
            awe_rom: _,
            awe_ram_kb: _,
            tandy_sound,
            cms,
            lpt_dac,
            cdaudio,
            xms,
            ems,
            vcpi,
            dpmi,
            win32,
            umb,
            dos_high,
            mouse,
            mscdex,
            disk,
            disk_io,
            tandy_mode: _,
            ultrasnd_drive: _,
            ultrasnd_missing: _,
            ultrasnd_lacked,
            dos_version: _,
            ide_hard_disks: _,
            floppy_controller: _,
            ansi_sys: _,
            boot_cdrom: _,
            idle_hint: _,
            yielded: _,
            charged: _,
            disk_notices: _,
            sb_irq: _,
            irq_ready: _,
            page_gen,
            observe: _,
            audio_settled: _,
            code_blocks,
            reset_requested: _,
            port_accesses: _,
            faked_io: _,
            port_log: _,
            profile: _,
            video_cost,
            guest_paging: _,
            guest_fault: _,
            guest_fault_waits: _,
            config_ui_requested: _,
            installed: _,
            exit_requested: _,
            mixer_changed: _,
            win32_depth_changed: _,
            config_dir: _,
            freezes: _,
            frames_drawn: _,
            activity: _,
            debug_console: _,
            start_time: _,
            audio_device: _,
            log_file: _,
            disknoise: _,
            monitor_noise: _,
            cpu_draws_told: _,
            power_ons: _,
            setup_requested: _,
            drives_active: _,
            disks_in: _,
            last_disc_drive: _,
            audio_out: _,
            printer: _,
            spool: _,
            printer_settings: _,
            printer_dir: _,
            audio_feed: _,
            mixer: _,
            audio_peak: _,
            audio_underruns: _,
            host_frames: _,
            service_time: _,
            host_blocked: _,
            key_waits: _,
            unhandled_writes: _,
            limited_logs: _,
            warnings: _,
            attribute_reset: _,
            // The front end's, which sets them from the settings a load
            // leaves (`slots::loaded_settings`).
            memory_derived: _,
            cpu_derived: _,
            log_hook: _,
            log_backlog: _,
            audio_hook: _,
        } = self;
        // It doesn't have the programs' Glide files: one that waited for
        // the player's choice asks again.
        glide.forget_programs();
        *ultrasnd_lacked = None;
        file_trouble.forget_programs();
        let mut section = r.section(b"RAM ", RAM_VERSION)?;
        let len = section.count()?;
        if len != ram.len() {
            // A state of another memsize: the memory takes the state's size.
            let mb = len >> 20;
            if len & 0xF_FFFF != 0 || !(crate::config::MIN_MEMSIZE..=crate::config::MAX_MEMSIZE).contains(&mb) {
                return Err(StateError::Invalid(format!("{} KB of memory", len / 1024)));
            }
            // Its size is part of `Bus::banshee_direct`'s answer.
            crate::voodoo::watch::bump();
            *ram = vec![0; len];
            *page_gen = vec![0; len >> super::GEN_SHIFT];
            *code_blocks = vec![0; len >> super::GEN_SHIFT];
        }
        ram.copy_from_slice(section.take(len)?);
        // Where the shell's own cursor was kept. The BIOS's, in the RAM,
        // is the cursor now.
        let (mut cursor_x, mut cursor_y) = (0usize, 0usize);
        let mut section = r.section_of(b"CORE", &CORE_LOADS)?;
        load_all!(&mut section;
            keyboard_buffer, kbd, kbc, a20_mask, cmos,
            pit_divisor, pit_read_msb, pit_mode, pit_write_msb,
            pit0_divisor, pit0_write_msb, pit0_read_msb, pit0_access, pit0_latched, pit0_latched_active,
            pit0, clock, pic, dma, joystick,
            dta_segment, dta_offset, search_handles, search_serial, &mut cursor_x, &mut cursor_y,
            post_code, refresh_toggle, speaker_on,
        );
        if section.version() == Some(9) {
            // The square wave's phase, which the speaker's level replaced:
            // the frame being made starts at the frames mixed.
            let mut phase = 0.0f32;
            load_all!(&mut section; &mut phase, audio_frames);
            *speaker_high = 0.0;
            *speaker_until = super::frame_tick(*audio_frames);
        } else {
            load_all!(&mut section; speaker_high, speaker_until, audio_frames);
            if section.version() == Some(10) {
                // The time high since the frame began: its mean over that
                // time, over the eighth being made.
                let (part, frame) = super::speaker_starts(*speaker_until);
                let span = *speaker_until - frame;
                let mean = if span > 0.0 {
                    *speaker_high / span
                } else {
                    0.0
                };
                *speaker_high = mean * (*speaker_until - part);
            }
        }
        load_all!(&mut section; sb_frame, beep_frames, boot, pci);
        if r.next_is(b"PIT2") {
            let mut section = r.section(b"PIT2", PIT2_VERSION)?;
            load_all!(&mut section; pit2, speaker_data);
            pit2.count_due = false;
            *ppi_checks = 0;
            if !section.is_empty() {
                load_all!(&mut section; &mut pit2.count_due, ppi_checks);
            }
        } else {
            // An older state: a stopped channel 2 with the gate and the
            // speaker as they were.
            *pit2 = crate::timer::Pit2::new();
            let now = clock.now_ticks();
            pit2.write_count(*pit_divisor, now);
            pit2.set_gate(*speaker_on, now);
            *speaker_data = *speaker_on;
            *ppi_checks = 0;
        }
        if r.next_is(b"8254") {
            let mut section = r.section(b"8254", PIT_8254_VERSION)?;
            load_all!(&mut section;
                &mut pit0.phase, &mut pit0.pending_at, &mut pit0.control, pit0_status, pit1, pit1_port,
                &mut pit1.phase, &mut pit1.pending_at, &mut pit1.control,
                &mut pit2.phase, &mut pit2.control, &mut pit2.status,
            );
        } else {
            // An older state: counts loaded at the end of a period, which
            // is where it kept a pending channel 0 count, no status
            // latched, the control words' bits as the access and mode give
            // them (not BCD), and channel 1 as the BIOS leaves it.
            pit0.without_8254_state(*pit0_access);
            *pit0_status = None;
            *pit1 = crate::timer::Pit0::refresh();
            *pit1_port = crate::timer::PitPort::new(1);
            pit2.without_8254_state();
        }
        clock.tsc = Default::default();
        if r.next_is(b"TSC ") {
            clock.tsc.load(&mut r.section(b"TSC ", TSC_VERSION)?)?;
        }
        // States saved before video memory's bus time had none left.
        clock.video_frac = 0;
        video_cost.set_pending_reads(0);
        if r.next_is(b"VBUS") {
            let mut section = r.section(b"VBUS", VIDEO_BUS_VERSION)?;
            clock.video_frac.load(&mut section)?;
            let mut reads = 0u64;
            reads.load(&mut section)?;
            video_cost.set_pending_reads(reads);
        }
        if r.next_is(b"KEYQ") {
            kbd.load_queue(&mut r.section_of(b"KEYQ", &[1, KEY_QUEUE_VERSION])?)?;
        } else {
            kbd.forget_queue();
        }
        kbc.typematic = if r.next_is(b"TYPM") {
            kbd.load_typematic(&mut r.section(b"TYPM", TYPEMATIC_VERSION)?)?
        } else {
            kbd.forget_typematic()
        };
        if r.next_is(b"RTCA") {
            let mut at = 0i64;
            at.load(&mut r.section(b"RTCA", RTC_ALARM_VERSION)?)?;
            cmos.set_alarm_look(at);
        }
        let mut section = r.section(b"VIDE", VIDEO_VERSION)?;
        load_all!(&mut section; video_mode, vga, vbe, s3_engine, retraces, last_flip, gate_array_shadow, gate_array_shadow_at);
        // Without the section the machine was one with 4 MB and no added
        // modes.
        vbe.memory = crate::video::vbe::VRAM_SIZE;
        vbe.total = vbe.memory;
        vbe.added.clear();
        if r.next_is(b"VESM") {
            vbe.load_modes(&mut r.section(b"VESM", VESA_VERSION)?)?;
        }
        if r.next_is(b"PANL") {
            vga.load_panning(&mut r.section(b"PANL", PANNING_VERSION)?)?;
        } else {
            vga.panning_from_register();
        }
        // Older saves have no pending switch. In particular, a switch
        // queued on the machine being replaced must not survive a load.
        vga.mode_switched = r.next_is(b"VMSW");
        if vga.mode_switched && !r.section(b"VMSW", MODE_SWITCH_VERSION)?.is_empty() {
            return Err(StateError::Invalid("extra VGA mode switch data".into()));
        }
        vga.font_loaded = r.next_is(b"FONT");
        if vga.font_loaded {
            r.section(b"FONT", FONT_VERSION)?;
        }
        *last_present = None;
        *virge = Default::default();
        if r.next_is(b"VIRG") {
            virge.load(&mut r.section(b"VIRG", VIRGE_VERSION)?)?;
        }
        verite.reset();
        if r.next_is(b"VRTE") {
            verite.load(&mut r.section(b"VRTE", VERITE_VERSION)?)?;
        }
        vga.et4000 = Default::default();
        if r.next_is(b"ET4K") {
            vga.et4000.load(&mut r.section(b"ET4K", ET4000_VERSION)?)?;
        }
        mach64.reset();
        mach64.rage2 = vga.adapter == crate::video::adapter::Adapter::AtiRage2;
        if r.next_is(b"MC64") {
            mach64.load(&mut r.section(b"MC64", MACH64_VERSION)?)?;
        }
        match (r.next_is(b"TOAD"), toadforce) {
            (true, Some(toadforce)) => {
                toadforce.load(&mut r.section_of(b"TOAD", &crate::toadforce::STATE_LOADS)?)?;
                // The card is the state's, with the memory it had there.
                if toadforce.memory() as usize != vbe.vram.len() {
                    let what = "a ToadForce whose memory isn't its size";
                    return Err(StateError::Invalid(what.into()));
                }
                *toadforce_memory = toadforce.memory();
            }
            (false, None) => {}
            (true, None) => {
                let what = "it has a ToadForce and this machine hasn't";
                return Err(StateError::Mismatch(what.into()));
            }
            (false, Some(_)) => {
                let what = "this machine has a ToadForce and it hasn't";
                return Err(StateError::Mismatch(what.into()));
            }
        }
        disk.shared_from_state = None;
        if r.next_is(b"SHRD") {
            let mut section = r.section(b"SHRD", SHARED_VERSION)?;
            let mut shared = Vec::new();
            for _ in 0..section.count()? {
                let (mut drive, mut manifest) = (0u8, String::new());
                drive.load(&mut section)?;
                manifest.load(&mut section)?;
                shared.push((drive, manifest));
            }
            disk.shared_from_state = Some(shared);
        }
        disk.aliases_from_state = None;
        if r.next_is(b"ALIA") {
            let mut aliases = Vec::new();
            aliases.load(&mut r.section(b"ALIA", ALIAS_VERSION)?)?;
            disk.aliases_from_state = Some(aliases);
        }
        disk.discs_from_state = None;
        if r.next_is(b"ODSC") {
            let mut discs = Vec::new();
            discs.load(&mut r.section(b"ODSC", OPEN_DISC_VERSION)?)?;
            disk.discs_from_state = Some(discs);
        }
        disk.joined_from_state.clear();
        if r.next_is(b"JOIN") {
            disk.joined_from_state.load(&mut r.section(b"JOIN", JOINED_VERSION)?)?;
        }
        disk.images_from_state.clear();
        if r.next_is(b"DIMG") {
            disk.images_from_state.load(&mut r.section(b"DIMG", IMAGES_VERSION)?)?;
        }
        // The drives before the sound: the CD playing is in one.
        let mut section = r.section(b"DOS ", DOS_VERSION)?;
        load_all!(&mut section; xms, mouse, mscdex, disk_io);
        load_device(ems, "expanded memory manager", &mut section)?;
        load_device(umb, "upper memory", &mut section)?;
        dos_high.load(&mut section)?;
        let lost = disk.load_state(&mut section)?;
        if r.next_is(b"CDHD") {
            mscdex.load_heads(Some(&mut r.section(b"CDHD", CD_HEAD_VERSION)?))?;
        } else {
            mscdex.load_heads(None)?;
        }
        if r.next_is(b"CDTM") {
            mscdex.load_timing(Some(&mut r.section(b"CDTM", CD_TIMING_VERSION)?))?;
        } else {
            mscdex.load_timing(None)?;
        }
        if r.next_is(b"CDKP") {
            mscdex.load_kept(Some(&mut r.section(b"CDKP", CD_KEPT_VERSION)?))?;
        } else {
            mscdex.load_kept(None)?;
        }
        // A time of the session's clock before the load.
        disk_io.cd_held_until = 0;
        if r.next_is(b"VCPI") {
            vcpi.load(&mut r.section(b"VCPI", VCPI_VERSION)?)?;
        } else {
            *vcpi = crate::vcpi::Vcpi::default();
        }
        mouse.graphics_cursor = None;
        if r.next_is(b"MCUR") {
            mouse.graphics_cursor.load(&mut r.section(b"MCUR", MOUSE_CURSOR_VERSION)?)?;
        }
        mouse.text_cursor = Default::default();
        if r.next_is(b"MTXT") {
            mouse.text_cursor.load(&mut r.section(b"MTXT", MOUSE_TEXT_VERSION)?)?;
        }
        mouse.steered = None;
        if r.next_is(b"MSTK") {
            mouse.steered.load(&mut r.section(b"MSTK", MOUSE_STICK_VERSION)?)?;
        }
        if r.next_is(b"LOCK") {
            let mut locks = Vec::new();
            locks.load(&mut r.section(b"LOCK", LOCK_VERSION)?)?;
            disk.set_locks(locks);
        }
        // Without the section, every drive has the label it was mounted
        // with, whatever the machine before the load set.
        let mut labels: Vec<(u8, String)> = Vec::new();
        if r.next_is(b"LABL") {
            labels.load(&mut r.section(b"LABL", LABEL_VERSION)?)?;
        }
        disk.restore_set_labels(&labels);
        *music_cd = None;
        if r.next_is(b"MUCD") {
            let mut drive = 0u8;
            drive.load(&mut r.section(b"MUCD", MUSIC_CD_VERSION)?)?;
            // By the path it is mounted from here, which can be another
            // folder than the state's (`folders_from_state`).
            let mount = disk.drive_info(drive).and_then(|info| info.mount);
            *music_cd = mount.map(|mount| (drive, mount.path));
        }
        let mut section = r.section_of(b"SOUN", &SOUND_LOADS)?;
        load_device(gus, "Gravis Ultrasound", &mut section)?;
        load_all!(&mut section; opl, mpu, gus_line, tandy_sound);
        if section.version() >= Some(5) {
            opl.load_right(&mut section)?;
        } else {
            opl.right_from_bank_1();
        }
        load_device(sb, "Sound Blaster", &mut section)?;
        load_device(lpt_dac, "DAC on LPT1", &mut section)?;
        cdaudio.load_state(&mut section, |drive| disk.cd_image(drive))?;
        match (r.next_is(b"AWE "), awe) {
            (true, Some(awe)) => awe.load(&mut r.section(b"AWE ", AWE_VERSION)?)?,
            (false, None) => {}
            (true, None) => return Err(StateError::Mismatch("it has an AWE32 and this machine hasn't".into())),
            (false, Some(_)) => return Err(StateError::Mismatch("this machine has an AWE32 and it hasn't".into())),
        }
        match (r.next_is(b"PNP "), isapnp) {
            (true, Some(isapnp)) => isapnp.load(&mut r.section(b"PNP ", ISAPNP_VERSION)?)?,
            (false, None) => {}
            (true, None) => return Err(StateError::Mismatch("it has a ViBRA16C and this machine hasn't".into())),
            (false, Some(_)) => return Err(StateError::Mismatch("this machine has a ViBRA16C and it hasn't".into())),
        }
        match (r.next_is(b"AGLD"), adlib_gold) {
            (true, Some(gold)) => {
                let mut section = r.section(b"AGLD", ADLIB_GOLD_VERSION)?;
                gold.load(&mut section)?;
                adlib_gold_line.load(&mut section)?;
            }
            (false, None) => {}
            (true, None) => return Err(StateError::Mismatch("it has an AdLib Gold and this machine hasn't".into())),
            (false, Some(_)) => return Err(StateError::Mismatch("this machine has an AdLib Gold and it hasn't".into())),
        }
        match (r.next_is(b"RMGC"), reelmagic) {
            (true, Some(card)) => card.load(&mut r.section(b"RMGC", REELMAGIC_VERSION)?)?,
            (false, None) => {}
            (true, None) => {
                return Err(StateError::Mismatch("it has a ReelMagic card and this machine hasn't".into()));
            }
            (false, Some(_)) => {
                return Err(StateError::Mismatch("this machine has a ReelMagic card and it hasn't".into()));
            }
        }
        match (r.next_is(b"CMS "), cms) {
            (true, Some(cms)) => cms.load(&mut r.section(b"CMS ", CMS_VERSION)?)?,
            (false, None) => {}
            (true, None) => {
                return Err(StateError::Mismatch("it has CMS chips and this machine hasn't".into()));
            }
            (false, Some(_)) => {
                return Err(StateError::Mismatch("this machine has CMS chips and it hasn't".into()));
            }
        }
        // A state saved before the cap had its section has the 3dfx
        // card's last capped frame, which the card's load puts in.
        frame_cap.forget();
        match (r.next_is(b"3DFX"), voodoo) {
            (true, Some(voodoo)) => voodoo.load(&mut r.section(b"3DFX", VOODOO_VERSION)?)?,
            (false, None) => {}
            (true, None) => return Err(StateError::Mismatch("it has a 3dfx card and this machine hasn't".into())),
            (false, Some(_)) => return Err(StateError::Mismatch("this machine has a 3dfx card and it hasn't".into())),
        }
        if r.next_is(b"PACE") {
            frame_cap.load(&mut r.section(b"PACE", FRAME_CAP_VERSION)?)?;
        }
        // The state's game fixes, once each, without those this rust-dos
        // doesn't have; none in a state saved before they were kept.
        game_fixes_applied.clear();
        if r.next_is(b"GFIX") {
            let mut names: Vec<String> = Vec::new();
            names.load(&mut r.section(b"GFIX", GAME_FIXES_VERSION)?)?;
            for fix in names
                .iter()
                .filter_map(|name| crate::game_fixes::by_name(name))
            {
                if !game_fixes_applied.contains(&fix.name) {
                    game_fixes_applied.push(fix.name);
                }
            }
        }
        match (r.next_is(b"PVR "), powervr) {
            (true, Some(powervr)) => {
                let mut section = r.section(b"PVR ", POWERVR_VERSION)?;
                powervr.load(&mut section)?;
                powervr_line.load(&mut section)?;
            }
            (false, None) => {}
            (true, None) => return Err(StateError::Mismatch("it has a PowerVR card and this machine hasn't".into())),
            (false, Some(_)) => return Err(StateError::Mismatch("this machine has a PowerVR card and it hasn't".into())),
        }
        // The IDE channels come and go with the booted system.
        *ide = [None, None];
        if r.next_is(b"IDE ") {
            ide.load(&mut r.section(b"IDE ", IDE_VERSION)?)?;
        }
        // So does the floppy disk controller; a state saved before
        // rust-dos had one has none.
        *fdc = None;
        if r.next_is(b"FDC ") {
            let mut controller = crate::fdc::Fdc::new();
            controller.load(&mut r.section(b"FDC ", FDC_VERSION)?)?;
            *fdc = Some(controller);
        }
        dpmi.reset();
        if r.next_is(b"DPMI") {
            // Version 2 has no LDT limits (`Dpmi::load_ldt_limits`), and 2
            // and 3 no virtual memory (`Dpmi::load_vm`).
            let mut section = r.section_of(b"DPMI", &[2, 3, DPMI_VERSION])?;
            dpmi.load(&mut section)?;
            let version = section.version();
            dpmi.load_ldt_limits(&mut section, version)?;
            dpmi.load_vm(&mut section, version)?;
        }
        win32.reset();
        let mut w32_version = None;
        if r.next_is(b"W32 ") {
            let mut section = r.section_of(b"W32 ", &WIN32_LOADS)?;
            win32.load(&mut section)?;
            w32_version = section.version();
            if section
                .version()
                .is_some_and(|v| v < crate::win16::module::USERS_COUNTED)
            {
                crate::win16::module::recount_users(&mut win32.win16.modules);
            }
            if let Some(version) = section.version() {
                crate::win32::version::loaded(win32, version);
            }
        }
        // The extended memory they hold.
        xms.dpmi = dpmi.reservations();
        xms.dpmi.extend(win32.reservations());
        // The IPX driver and the network card come and go with the state.
        if r.next_is(b"NET ") {
            let mut section = r.section(b"NET ", NET_VERSION)?;
            net.ipx.load(&mut section)?;
            load_device(&mut net.nic, "NE2000", &mut section)?;
        } else if net.nic.is_some() {
            return Err(StateError::Mismatch("this machine has an NE2000 and it hasn't".into()));
        } else {
            net.ipx = None;
        }
        // The serial ports come and go with the state.
        if r.next_is(b"SER ") {
            serial.load(&mut r.section(b"SER ", SERIAL_VERSION)?)?;
        } else {
            serial.ports = Default::default();
            serial.pic_lines = 0;
        }
        // The VFX1's card is the settings': a state's goes to it if it is
        // there, and a state without one leaves it as it was set up.
        if r.next_is(b"VFX1") {
            let mut section = r.section(b"VFX1", VFX1_VERSION)?;
            if let Some(vfx1) = vfx1 {
                vfx1.load(&mut section)?;
            }
        }
        let high_speed = r.next_is(b"SBHS");
        if high_speed {
            r.section(b"SBHS", SB_HIGH_SPEED_VERSION)?;
        }
        match sb {
            Some(sb) => {
                if !sb.set_high_speed(high_speed) {
                    return Err(StateError::Invalid("a Sound Blaster's high-speed mode without a transfer".into()));
                }
                sb.restart_dma_identification();
            }
            None if high_speed => return Err(StateError::Invalid("a Sound Blaster's high-speed mode without a Sound Blaster".into())),
            None => {}
        }
        // The processes' stubs from older tables call what their programs
        // were bound to.
        crate::win32::stub_tables::mend(self, w32_version)?;
        if w32_version.is_some_and(|version| version < crate::win16::resource::REFS_SAVED) {
            crate::win16::resource::restore_legacy(&mut self.win32.win16);
        }
        if w32_version.is_some_and(|v| v < crate::win16::global::OWNER_GIVEN_SAVED) {
            crate::win32::mend_wing_blocks(&mut self.win32);
        }
        crate::win32::user32::input::mend_cursor_count(&mut self.win32);
        crate::win32::user32::controls::button::mend_extra_state(&mut self.win32);
        // Their TIBs from before the TIB had the last error, with the TLS
        // slots where Windows 98 has them.
        crate::win32::thread::mend_tibs(self);
        // The Win16 KERNEL's stubs for imports nothing has keep their ids
        // when KERNEL's table grows.
        crate::win16::builtin::mend(self, w32_version)?;
        Ok(lost)
    }

    /// Bring what is worked out from the saved state up to date after a
    /// load, once the CPU's caches are empty: the code generations start
    /// again from nothing (so machines loaded from one state are alike),
    /// the interrupt lines follow the devices, the picture is drawn anew,
    /// the FM chip and the MIDI synthesizer are told their registers and
    /// setup again, and the sound rendered before the load is dropped with
    /// what rang on of it in the mixer, and the idle skipper forgets the
    /// loops of the run before the load.
    pub(crate) fn after_load(&mut self) {
        self.after_reload();
        self.observe.after_load();
        self.opl.after_load();
        self.mpu.after_load();
        if let Some(gus) = &mut self.gus {
            gus.after_load();
        }
        self.mixer.clear_tails();
        self.audio_out.clear();
        // The frames that came for the machine before the load are gone,
        // and the IPX driver's node is the state's.
        self.net.ipx_queue.clear();
        self.net.ipx_installed();
        // The clock's periodic interrupt and the look for its alarm as the
        // state's registers have them, and the keyboard's next byte at once.
        self.rtc_next = None;
        self.rtc_alarm_next = None;
        self.schedule_rtc();
        self.kbc_release_at = None;
        self.kbc.after_load();
        // With its IRQ 1, without which INT 16h never has the key.
        self.sync_keyboard_irq();
        self.net.nic_changed();
        // What the machine last wrote into its SDA isn't what the state's
        // SDA holds: until the next DOS call writes it, nothing in it
        // counts as the program's.
        self.sda_written = None;
        // The shell's code, which older builds cleared as an .EXE started.
        crate::shell::repair_code(self);
        // DOS's code in the ROM, which a state of an older build lacks.
        crate::bios::write_dos_code(self);
        // The DPMI host's entry points there, of which it may lack some.
        crate::dpmi::install_rom(self);
    }

    /// `after_load` for a state loaded into the machine that saved it,
    /// whose FM chip, synthesizer and sound output are still those of the
    /// state.
    pub(crate) fn after_reload(&mut self) {
        // The drives the state mounted as it had them.
        self.log_disk_notes();
        for failed in self.disk.revert_disks() {
            self.log_string(&format!("[STATE] The disk can't go back with the state: {}", failed));
        }
        // A booted system's disks keep journals; the built-in DOS's don't.
        self.disk.keep_journals(self.boot.is_some());
        // A state of the built-in DOS over a booted system: what it wrote
        // on the host directories it had as disks goes into them, and the
        // discs made of host folders go.
        if self.boot.is_none() {
            for line in self.disk.finish_shared_disks(false) {
                self.log_string(&format!("[STATE] {}", line));
                self.disk_notices.push(line);
            }
            self.disk.drop_boot_cds();
        }
        if self.boot.is_some() {
            for line in self.disk.prepare_boot_cds() {
                self.log_string(&format!("[IDE] {}", line));
            }
        }
        self.page_gen.fill(0);
        // The PICs' requests are the state's: the Sound Blaster's interrupts
        // as it has them raise none.
        self.sb_irq = self.sb_irq_now();
        self.refresh_irq();
        self.vga.after_load();
        // Whether the program has drawn is the state's, whatever the cards
        // below work out again.
        let drawn = self.vga.drawn;
        // A Banshee's video timing, which its swaps wait on, isn't in the
        // state: it comes from its VGA core's registers.
        if self.banshee().is_some() {
            self.banshee_settle();
        }
        self.toadforce_after_load();
        if let Some(awe) = &mut self.awe {
            awe.after_load();
        }
        self.verite_after_load();
        self.vga.drawn = drawn;
        // The mouse's mickeys count for the state's picture and range.
        crate::mouse::update_mickey_scale(self);
        // The built-in DLLs' files are of the version of Windows the
        // state's programs run under, which may not be the settings'.
        crate::win32::dll_files::sync(self);
        // The fonts' files, which a program of the state may have open.
        // A state with no program running has none, whatever programs ran
        // before the load, so the folder holds what the state alone says.
        if self.win32.active() {
            crate::win32::dll_files::show_fonts(self);
        } else {
            crate::win32::dll_files::hide_fonts(self);
        }
        // The system's time starts from the machine's clock again, which
        // isn't in the state (`kernel32::time::now`).
        self.win32.system_clock = None;
        // Direct3D's vertex shader programs, which the state doesn't
        // keep, made again from their functions.
        self.win32.after_load();
        // The file mappings are swept after the next call, as the state
        // doesn't say whether something let one go since the last sweep.
        self.win32.mappings_due = true;
        // Each thread's time counts from the load, as the state doesn't
        // keep it (`thread::Times`).
        self.win32.times = Default::default();
        // When the first of the state's threads' timeouts ends, and when
        // the running thread's turn does, which aren't in the state
        // either. The clock's deadline is in the state, so it is worked
        // out again only when a thread has such a wait or a turn to end:
        // a machine without either saves the same bytes it was loaded
        // from.
        let now = self.clock.now_micros();
        self.win32.wait_due = crate::win32::thread::wait_due(&self.win32, now);
        self.win32.turn_due = crate::win32::thread::turn_due(&self.win32, now);
        if self.win32.wait_due.is_some() || self.win32.turn_due.is_some() {
            self.reschedule_timers();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{WIN32_LOADS, WIN32_VERSION};
    use std::path::Path;

    /// The layouts the W32 section has had, oldest first: its version and
    /// `win32_layout()` of that version's code. Changing a saved list
    /// means raising WIN32_VERSION and adding a line here. A version
    /// raised for something the hash doesn't see adds a line with the
    /// same hash as the one before it. Keep the old lines: two branches
    /// that each take the same next version then add different lines at
    /// the same place, and git stops the second merge, where the two
    /// equal changes to WIN32_VERSION alone merge without a word. The
    /// comment on a line says what the version changed, which keeps two
    /// lines with an unchanged hash different as well.
    const WIN32_LAYOUTS: &[(u16, u64)] = &[
        (21, 0x4413_3346_5643_A054), // Video for Windows, last of three
        (22, 0x1329_1DAD_33BC_DC4A), // dinput's app_data
        (23, 0x1329_1DAD_33BC_DC4A), // the mixer's seven lines
        (24, 0xF61B_D786_C674_4FD3), // WNASPI32 and its pending requests
        (25, 0xABF4_8D5F_2FB4_2680), // OLEAUT32's type libraries and error objects
        (26, 0xEFE8_9E7A_456D_99B4), // the boot's work and the program pending
        (27, 0x48DE_57AA_C42E_36F2), // the MPEGVideo and AVIVideo devices
        (28, 0x8D14_5D81_BEAF_AC09), // DirectShow's objects and graph devices
        (29, 0x6A10_30CA_74D4_A5B0), // DirectPlay's connections and sessions
        (30, 0xC6E5_70EA_CFE3_C03E), // Glide 3's vertex layout, viewport and strips
        (31, 0xA966_371F_B41A_E64E), // MSACM32's streams
        (32, 0xC2B1_4444_B41A_6AA5), // when an OpenGL window's next swap may show
        (33, 0xC498_7C01_FF00_3137), // the threads higher ones preempted
        (34, 0x2A81_5B37_A1B7_C90B), // DirectShow's program filters, allocators and clocks
        (35, 0xF4AA_E5DA_D534_7E8F), // which Win16 modules' own loaders are yet to run
        (36, 0xFB13_32FF_2A2F_4AC7), // each thread's debug registers
        (37, 0x9341_EE06_0BDB_0188), // an AVIVideo device's palette and MCI_REALIZE's background
        (38, 0xEED4_AAD5_91F9_E9C2), // Win16's open serial ports
        (39, 0xEC3D_4AFA_6107_B768), // the screens kept under CS_SAVEBITS windows
        (40, 0x7030_77A9_A34C_1A60), // the Win16 task a message handed the turn to
        (41, 0x6147_C450_7D40_D8CF), // the codecs a process opened with ICOpen
        (42, 0x7540_74DC_C874_40DC), // change notification handles
        (43, 0x1974_9F8E_624E_4E47), // DirectShow's joints and media type enumerators
        (44, 0xBE96_CD5A_0B06_51EC), // the program's allocator a DirectShow link uses
        (45, 0xBE96_CD5A_0B06_51EC), // a file mapping's views keep their protection
        (46, 0x5C6F_53A0_DDD4_1506), // ASPI requests' due times, the drive's head
        (47, 0x5C6F_53A0_DDD4_1506), // MSVCRT's variables a page further on
        (48, 0x39FB_7FAD_F632_9763), // OpenGL's lighting state and attribute stack
        (49, 0x39FB_7FAD_F632_9763), // what a qsort or bsearch in progress keeps
        (50, 0x39FB_7FAD_F632_9763), // MSVCRT's descriptors in ioinfo blocks
        (51, 0x85E6_4D93_8609_5176), // the ToadForce HAL's copies of textures
        (52, 0xB8ED_A219_CC6C_C4BC), // a device made as the T&L HAL device
        (53, 0x59CC_53A1_8176_269C), // a filter graph's full-screen mode
        (54, 0xB1D0_B934_F547_E963), // Direct3D 8's cube textures
        (55, 0x33AE_9F33_F125_1478), // a video device's full-screen play
        (56, 0x0BF5_7A03_9493_E7DE), // TrackMouseEvent's request, one for the desktop
        (57, 0xB847_1A2D_27D3_3646), // OpenGL's draws that wait
        (58, 0xDC7D_5C01_8FC2_8FD2), // the system locale
        (59, 0xCDE1_505E_0044_1486), // the page file behind programs' own memory
        (61, 0x9267_6BA0_CE58_B06F), // OpenGL's display lists
        (62, 0x9F78_ACB5_CCD2_8975), // OpenGL's textures in their contexts' group
        (63, 0xD1E3_14A4_31DE_2AAA), // OpenGL's vertices as given, and the card's lights
        (65, 0x0208_3289_86A2_082E), // Win32's serial ports
        (67, 0xD1E3_14A4_31DE_2AAA), // a Direct3D device made as a software device
        (69, 0x0328_CB26_D841_A2ED), // Win32's serial ports, merged with 63's and 67's
        (71, 0x0DD2_950E_C2FB_1628), // copy-on-write views paged, pages held for a fault
        (72, 0x0DD2_950E_C2FB_1628), // the fonts of files AddFontResource added
        (73, 0x2412_6CA7_250D_4193), // the desktop's own size, `windows_resolution`
        (74, 0x6C70_EAD3_11EB_EDB6), // MMSYSTEM's headers keep lpData, callbacks
        (75, 0x9B62_A189_49CB_DB03), // DDEML's 16-bit copies, user handles and transactions
        (76, 0xF698_DBEB_B887_D533), // DirectPlay 8's objects
        (77, 0xA5E9_A942_6FF9_9965), // OLE32's local servers, proxies and stubs
        (78, 0x9A03_DEE6_921B_EE10), // owner-drawn menu items' sizes and drawing
        (79, 0x3960_B363_99FF_D384), // each process's system heap
        (80, 0x2471_174C_D479_E2F6), // Toolhelp32 snapshots
        (81, 0x2471_174C_D479_E2F6), // the TrueType fonts of files AddFontResource added
        (82, 0x7F8F_BB1B_6F82_7B99), // OLE32's drop targets and OleInitialize's processes
        (83, 0xE951_CEB4_D9AD_4CAC), // ExitWindowsExec's command line
        (84, 0x3A9C_D1FD_6601_1D0E), // the 16-bit OLE modules' state
        (85, 0xD065_06B4_D1EE_C645), // the DOS program a Windows program started
        (86, 0x64E2_699F_8225_8EB3), // the DOS program's folder and lent memory
        (87, 0x3CCD_B401_AB6D_F5EF), // real-mode calls through VWIN32's DPMI dispatch
        (88, 0x0BDC_B050_4D43_8EE6), // 16-bit programs' multimedia timers
        (89, 0x8834_B549_9A47_3653), // each program's current directories
        (90, 0x73E4_9EC8_9162_D561), // animated cursors
        (91, 0x73E4_9EC8_9162_D561), // Win16 modules counting their users, not imports
        (92, 0xF14F_686E_F110_2495), // Universal Thunks
        (93, 0x9568_9B5A_F977_006F), // each process's compatibility shims
        (94, 0xEC01_69EA_3820_D56B), // each process's view of Windows 3.1's GDI heap
        (95, 0x61C6_45FE_9AE1_A896), // UTLinearToSelectorOffset's tiled selectors
        (96, 0xAEBE_28D7_7C2C_F660), // OpenGL texture names glGenTextures only reserved
        (97, 0x71EC_E4F5_0D5E_1F97), // the threads that selected a palette
        (98, 0x890A_6080_1C80_4995), // OpenGL's texture coordinate generation and clip planes
        (99, 0x4565_36E9_4B9A_18FF), // MCI elements a program's I/O procedure read
        (100, 0xC44D_7093_8B77_FE65), // LockFile's locks moved to DOS's table (disk/locks.rs)
        (101, 0x019A_DFC6_DCCE_473B), // the step of the CW_USEDEFAULT cascade
        (102, 0x8818_BE2A_4B7B_59B6), // the modules the outermost FreeLibrary frees
        (103, 0x71A7_50FA_4BC4_2EA0), // OpenGL's raster position
        (104, 0x3F37_6484_BDFC_4AF1), // the format GDI's bitmaps were made in
        (105, 0xA544_B486_2D04_DB0B), // palette entries sharing their nearest color's entry
        (106, 0x4045_F07A_2E86_6065), // the DPMI memory of a DOS program's PIF
        (107, 0x191A_8E84_8667_48E1), // a memory DC's bitmap size, and gdi_heap's Viewed::live
        (108, 0xD583_DDB0_E20F_D89B), // the GDI palette a DirectDraw palette is realized through
        (109, 0x5FC6_2F5F_06D7_B415), // SETUPX's open INF files, LDIDs and copy queue
        (110, 0x567C_F664_B7FC_E0F3), // OLE32's Running Object Table
        (111, 0xD41F_776E_514F_5CE1), // MSACM32's installable drivers and their streams
        (112, 0x44D4_782D_337F_ABB0), // DirectShow's filter mapper and device monikers
        (113, 0xF99C_2FAA_09BF_36F8), // TOOLHELP's notification callbacks
        (114, 0x21C4_F6F9_14CC_F1AA), // the last error and TLS slots in the TIB, as Windows 98's
        (115, 0x3DE4_F58C_0828_F3E7), // VxD handles of DeviceIoControl
        (116, 0x331A_F2D2_3CFD_2C62), // DirectInput's Unicode interfaces
        (117, 0x6D75_7369_BF80_C137), // the desktop depths of 24 and 32 bits
        (118, 0x014E_6DAC_6954_2375), // the order the Win16 selectors were freed in
        (119, 0xA26B_235A_D4AE_6628), // the in-process servers a Win16 task's COMPOBJ loaded
        (120, 0xCDA4_31D7_E708_A90D), // OLEAUT32's standard font and picture objects
        (121, 0xE067_B2D5_B323_BD88), // the devices of 16-bit MCI drivers
        (122, 0xAC79_2A5F_CE04_B040), // the palettes the codecs were given
        (123, 0xAD89_D46B_367C_EF87), // the DLLs of other processes' hooks
        (125, 0x3534_2400_17A3_0F52), // which codecs leave transparent pixels alone
        (126, 0xA25B_8A65_8EDE_5A33), // 16-bit code's calls of 32-bit code, selectors' windows
        (128, 0x6AEC_9257_7CCA_72C6), // the printer's DCs
        (130, 0x2AC6_A56E_2198_202B), // a rich edit control's background
        (131, 0x60FB_043A_1EF2_BECC), // raw DDE messages' lParams
        (132, 0x2E4F_7140_95CA_9B57), // heap ranges of one block each
        (133, 0x2A0F_E4F3_7203_C27E), // each process's local atoms and OLE 1 servers
        (135, 0xE499_F261_A865_838A), // DirectMusic styles, chords, commands and motifs
        (136, 0xE499_F261_A865_838A), // traps with ids of three bytes, in RAM
        (137, 0x6628_9309_97FA_0393), // the arguments of an engine DOS started
        (138, 0x1A6A_1C17_82A7_2CC8), // threads' APCs and execution state, alertable waits
        (139, 0x0ACE_48F4_0AB5_5831), // D3D9.DLL
        (140, 0x4501_1CF6_0E5C_2850), // D3D9's vertex shaders
        (141, 0xDA85_10B0_234F_662B), // VxDs loaded from files, threads' run times
        (142, 0x68A8_DA16_219C_B5EA), // DirectShow's graph video renderer and IEnumRegFilters
        (143, 0xFE92_28A4_94BC_22B8), // AVI files open to write
        (144, 0xE562_FA66_5CCC_D6B4), // a rich edit's text colour
        (145, 0x5124_B676_6D05_EC96), // whether a DirectDraw window gave up the screen
        (146, 0x8C0F_5ECD_DDDA_5ACE), // the animation controls
        (147, 0x814D_1BCB_DD95_8BBD), // the 16-bit handles of the Win32 programs WinExec started
        (148, 0x4BFA_4762_2170_EA74), // the ADPCM the wave mapper converts
        (149, 0x8917_4D7D_2E58_8492), // the desktop's own depth beside the one it has
        (150, 0xADA1_AF28_2FD0_ED06), // the Chinese, Japanese and Korean locales
        (151, 0x5A06_52E6_66B5_2756), // the block of Winsock's answers
        (152, 0x0EA4_6EB8_689C_2B89), // Win32's alias window users
        (153, 0xDA5B_E246_1F0A_F5BC), // DirectSound 8 and extended PCM
        (154, 0xDB24_7AAA_3424_A63C), // Win16's VDD display owner
        (155, 0x9341_BE25_5D14_E9BF), // Win16 tasks' shims, Windows 3.1's VMM, last task
        (156, 0x565B_CDF0_8BF6_72B0), // MCIAVI position marks
        (157, 0x6D21_55B3_C073_2A3F), // a multimedia stream's renderer volume
        (158, 0x1521_DE86_D713_9854), // input queues' ShowCursor counts
        (159, 0xA065_8A13_2C58_CDAB), // 32-bit cursor counts
        (160, 0x8493_35C5_0C37_E3DE), // Win16 DISPDIB nesting
        (161, 0x8F7C_E737_7057_7E73), // DirectX file objects
        (162, 0xC736_5416_A689_F1D8), // Winsock startup refs and tokens
        (163, 0x097F_DC68_AF77_E7A8), // Winsock's per-thread answers
        (164, 0xB46F_2404_CF23_16F0), // Winsock datagram sockets
        (165, 0x25F1_B2ED_DBC6_CC5A), // the threads AttachThreadInput joined
        (166, 0x2EB2_697D_CF9E_D9B8), // data of messages to other processes
        (167, 0x92A0_0C8D_04C3_94EB), // what a docfile's stream lacks
        (168, 0x6E63_CFE2_8FAE_A819), // a DirectMusic port's effects
        (169, 0x256A_3283_C8E1_18A8), // WININET's sessions
        (170, 0x8C11_824E_B369_8D15), // COMCTL32's hot key controls
        (171, 0x3823_D4F2_A044_F7DC), // Direct3D 8 vertex buffer clip coordinates
        (172, 0xB4DC_7B66_2E8F_AEF6), // OLE32's CoLockObjectExternal locks
        (173, 0x1E57_4901_3A94_088C), // a journal playback hook's wait and target
        (174, 0xD346_F309_DB1B_0C5F), // whose file dialog it is
        (175, 0x7E81_94C8_167C_98D6), // XML documents (MSXML.DLL)
        (176, 0x422E_00AF_3AB9_4FD7), // whether a file dialog's default extension is NULL
        (177, 0x130F_58FA_8FE1_B123), // the time Windows had run at the clock's start
        (178, 0xCF87_2191_AC1E_8E61), // Internet shortcuts (SHELL32)
        (179, 0xFA4F_45D1_80F0_BFB4), // date and time pickers and month calendars
        (180, 0x4D81_1F4B_D775_FEAC), // Win16 codec functions
        (181, 0x14E8_449B_62B9_6313), // pending Program Manager shortcuts
        (182, 0x9B79_A658_E113_48F2), // anonymous pipes and handle inheritance
        (183, 0x4FAF_95B9_88B7_D2EC), // foreground permission of launched processes
        (184, 0x9FE8_2BB7_2E5F_2130), // shared Win32 console titles
        (189, 0xAAED_22F2_D397_0C06), // retained input queue status
        (190, 0x4973_E4A9_801A_64FE), // DirectMusic directory scans
        (191, 0xD51C_9617_E54D_5388), // DirectMusic scan classes
        (192, 0x3245_ABAA_6162_5990), // MCIWnd active/inactive timer intervals
        (193, 0x9C20_FCAB_0538_5F78), // MCI invocation stack keys
        (194, 0x6B1C_DCF2_D369_0BE8), // MCI AVI child call style
        (195, 0x89B9_FE84_B257_00F0), // DrawDib replay rectangles
        (196, 0xFCFC_240F_3EAD_AC8D), // DirectShow graph IMediaSeeking frame time format
        (197, 0x9282_D77A_5767_DE39), // when the desktop comes for a program without a window
        (198, 0x30C0_C099_67A0_6657), // DOS programs that wait to start
        (199, 0x30C0_C099_67A0_6657), // the projection a Direct3D device's fog follows
        (200, 0xBAF1_48B6_4944_4D76), // the links between DirectDraw surfaces
        (201, 0xC26B_D330_4AAC_1E62), // DOS programs' turns
        (202, 0x8FF0_C595_B56E_0B3E), // SHDOCVW WebBrowser ActiveX control
        (203, 0x8FF0_C595_B56E_0B3E), // DirectInput's keyboards of 128 keys
        (204, 0x72C8_8C90_42E8_D146), // threads whose unowned windows open behind
        (205, 0xD8B7_EA03_6FC0_D49C), // SETUPAPI INF files and queues
        (206, 0xFE16_D04A_0305_5A71), // Win16 resource references
        (207, 0x047B_4F9E_13C6_4228), // the values WebBrowser's PutProperty stored
        (208, 0x48CA_6C51_B9F8_E1BA), // sockets' WSAEventSelect
        (209, 0x7CBB_5E19_7624_C4F1), // SETUPAPI's device information sets
        (210, 0x9BC1_15EC_BA59_F796), // image lists' adopted-palette flag
        (211, 0x3D4E_D180_2113_8B64), // 1-bit DCs, the last upload's colors, fresh bitmaps
        (212, 0x9F73_3CB3_A8BD_9427), // protected-mode CR4 saved across real-mode calls
        (213, 0x3C72_FDA5_4AB1_747F), // unconnected Winsock stream handles
        (214, 0x9942_D608_0C74_EB55), // idle stream keepalive flag
        (215, 0x3801_A88E_BEC6_9236), // enhanced metafiles, DCs stretched into, their sources, deleted DCs
        (216, 0xB2E1_9936_7801_E6DA), // Win98 fibers
        (217, 0xBB77_AEEC_47BB_8ED5), // Retained Mode scenes and cameras
        (218, 0xAB36_5421_E326_3C1C), // Retained Mode meshes, textures and drawing
        (219, 0x2396_14EE_8A10_DBC3), // Retained Mode textures from surfaces, materials and picks
        (220, 0x5D00_7EEA_4116_9C01), // the control word given to WIN87EM
        (221, 0xD358_28FF_300C_DFD0), // property sheets that got PSM_CANCELTOCLOSE
        (222, 0xC460_C4F3_A745_10FE), // when a filter graph gets ready
        (223, 0xF7B3_BB02_D106_0E8A), // metafile DCs
        (224, 0xA7B6_F11B_225A_E90E), // the caret's blinking
        (225, 0x9B1F_DADB_BB91_A03A), // a self-loading module's waiting imports
        (226, 0xC74B_0C04_59C7_1F4F), // the 16-bit OLESVR's servers
        (227, 0xC74B_0C04_59C7_1F4F), // Direct3D's vertex fog range and whether its view was set
        (228, 0x71A0_4468_2D1B_E2A6), // the size of a media stream without a film
        (229, 0x4694_93B8_040E_9988), // the threads without an input method
        (230, 0x06B4_6D38_E152_6176), // a rich edit's character formats
        (231, 0xB231_2356_59BC_F0A5), // a multimedia thread in a timer's function
        (232, 0xA297_0BB8_A398_08A9), // the buffer a flip takes off the screen
        (234, 0xFDCD_A60C_FBA2_563D), // a program's CTL3D32.DLL
        (236, 0x68A8_1B37_7121_5CFF), // the threads waiting for a critical section: their order, turns lent
        (237, 0xE5F9_802B_C7BB_5211), // rich edit's interface, callback, options, wrapping
        (238, 0x3AC3_29DC_ACE3_9A96), // Win16's EnableHardwareInput, messages' extra information
        (239, 0xA47A_9C98_79E4_5616), // who holds the system's lock
        (240, 0xAC69_618A_B1EE_F758), // the mode a DirectDraw object set
        (241, 0xE2A5_0AB5_513D_91E7), // the wave out devices opened as the mapper
        (242, 0x18A8_0B85_36B6_2D78), // Retained Mode's fog and motion
        (243, 0x65E6_3598_2D28_812B), // its mesh builders, what vertices were made ready for
        (244, 0x686B_B50F_3707_9F07), // the open installed video codecs, the codecs of MCI's films
        (245, 0x0D81_E4FB_2273_9847), // the window Glide made as large as its mode
        (246, 0x1E58_BF86_3601_BD2A), // the command tables of 16-bit MCI drivers
        (247, 0x6230_BFB2_AFF8_06F3), // DirectShow's enumerators of a graph's filters
        (248, 0x0D50_1C0F_F4C6_DBAD), // the threads that may come back in front
        (249, 0xA8FA_8E9A_1395_1740), // when a window timer's seen message is new again
        (250, 0xF7C2_B0ED_08EA_9A2E), // the window that was active before
        (251, 0x8E1F_5527_20A8_8031), // the memory of Win16's cursors
        (252, 0xA77B_FE17_478D_034E), // the owners FarSetOwner gave blocks
        (253, 0xEA4C_DEEA_2C2B_7062), // Retained Mode's user visuals and loaded textures
        (254, 0x5618_3490_BF40_DE77), // the entries a palette has on the screen
        (255, 0xE165_632E_E88D_9CD4), // the module an added font file holds, a bar's height
        (256, 0x2952_B8A8_079E_0E51), // the palette that waits for an AVI device's next play
        (257, 0x975C_2A7D_0904_4DC9), // truncated LZRead output windows
        (259, 0x8877_89E0_FC72_F7DE), // Win16 COM initialization history
        (260, 0xFA62_3BC6_66DD_B9DA), // Win16 active-object registrations
        (261, 0x43F7_DD1C_77F6_2FE4), // the cursors of Direct3D 8's and 9's devices
        (262, 0xCC09_C8AE_2867_5745), // clipboard text and converted handles
        (263, 0x8C93_72CE_A2CE_E576), // Win16 running file objects
        (264, 0x1851_C4F4_1D9C_F5B6), // Win16 memory storage and OLE clipboard
        (265, 0x5904_8029_5591_B866), // DirectShow Layer-3 transform
        (266, 0x194E_EAC5_7383_38AE), // Windows 98 SE worker startup frames
        (267, 0xC6A1_D8D3_46E9_A806), // whether a port's transmit queue was taken away
        (268, 0x2F0E_10FC_7E88_B707), // Retained Mode's names, devices on a surface and lights
        (269, 0xE9E5_0EBC_A226_7D87), // the Windows programs a DOS program started
        (270, 0x8E83_71FA_3088_C3B2), // the stream of a program's pin that a graph plays
        (271, 0xC716_93E2_F698_A132), // waits for a port's events and a change of address
        (272, 0xACCD_986E_0C95_43E4), // which structure a light before Direct3D 7 was set with
    ];

    /// The text between the parentheses of `macro_name!(...)` at `from`.
    fn macro_body(source: &str, from: usize) -> Option<&str> {
        let start = from + source[from..].find('(')? + 1;
        let mut depth = 1;
        for (i, c) in source[start..].char_indices() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                return Some(&source[start..start + i]);
            }
        }
        None
    }

    /// The lists of saved fields in the Rust source `source`: what each
    /// `state_fields!` saves and each `state_enum!` or `state_variants!`
    /// numbers, without comments, spaces or the fields it skips.
    fn saved_lists(source: &str) -> Vec<String> {
        let code: String = source
            .lines()
            .map(|line| line.split("//").next().unwrap_or(""))
            .collect::<Vec<_>>()
            .join("\n");
        let mut lists = Vec::new();
        for name in ["state_fields!", "state_enum!", "state_variants!"] {
            for (at, _) in code.match_indices(name) {
                let Some(body) = macro_body(&code, at) else {
                    continue;
                };
                let body: String = body.chars().filter(|c| !c.is_whitespace()).collect();
                let saved = body.find("}skip{").map_or(&body[..], |end| &body[..=end]);
                lists.push(saved.to_string());
            }
        }
        lists
    }

    fn collect(dir: &Path, lists: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                collect(&path, lists);
            } else if path.extension().is_some_and(|e| e == "rs") {
                lists.extend(saved_lists(&std::fs::read_to_string(&path).unwrap()));
            }
        }
    }

    /// FNV-1a of the saved lists of `src/win32` and of `src/win16`, which
    /// the W32 section holds as `Win32::win16`, in sorted order, so moving
    /// a type to another file doesn't change it. It doesn't see a field
    /// that changes its type, `dinput::poll::MouseSeen`'s hand-written
    /// `State`, or what the section saves from elsewhere, such as
    /// `dpmi::Context`. `tools/win32_layout.py` computes the same without
    /// a build, for merges that move the version: change both together.
    fn win32_layout() -> u64 {
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut lists = Vec::new();
        collect(&src.join("win32"), &mut lists);
        collect(&src.join("win16"), &mut lists);
        lists.sort();
        lists
            .join("\n")
            .bytes()
            .fold(0xCBF2_9CE4_8422_2325, |hash: u64, byte| {
                (hash ^ byte as u64).wrapping_mul(0x100_0000_01B3)
            })
    }

    #[test]
    fn a_changed_win32_layout_has_its_own_version() {
        for pair in WIN32_LAYOUTS.windows(2) {
            assert!(
                pair[0].0 < pair[1].0,
                "two layouts of the W32 section can't share version {}: take the next one",
                pair[1].0
            );
        }
        let &(version, layout) = WIN32_LAYOUTS.last().unwrap();
        let now = win32_layout();
        assert_eq!(
            (version, layout),
            (WIN32_VERSION, now),
            "WIN32_LAYOUTS doesn't end with the W32 section as it is: raise WIN32_VERSION \
             past {version} if it is still there, and add its version with {now:#X} to \
             WIN32_LAYOUTS, leaving the lines above it",
        );
    }

    /// A raise of WIN32_VERSION that leaves the version before out of
    /// WIN32_LOADS would refuse the states that version saved.
    #[test]
    fn the_w32_versions_since_136_load() {
        for &(version, _) in WIN32_LAYOUTS.iter().filter(|l| l.0 >= 136) {
            assert!(
                WIN32_LOADS.contains(&version),
                "WIN32_LOADS lacks version {version}, whose states then don't load",
            );
        }
    }

    #[test]
    fn saved_lists_leave_out_comments_and_skipped_fields() {
        let source = "// state_fields!(Old { a });\n\
                      crate::state_fields!(Thing {\n    a, // first\n    b,\n} \
                      skip {\n    c,\n});\n\
                      crate::state_fields!(Other { d }\nskip { e });\n\
                      crate::win32::state_variants!(Kind {\n    A { x },\n    B {},\n});\n";
        assert_eq!(
            saved_lists(source),
            ["Thing{a,b,}", "Other{d}", "Kind{A{x},B{},}"]
        );
    }
}
