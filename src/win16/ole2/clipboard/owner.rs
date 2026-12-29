//! The data object a Win16 application publishes with OleSetClipboard.

use super::super::{cdecl_words, current, dx_ax, method_address, ole, task_initialized_com};
use super::{CLIPBRD_E_CANT_OPEN, CO_E_NOTINITIALIZED, E_FAIL, E_INVALIDARG, E_OUTOFMEMORY};
use crate::cpu::Cpu;
use crate::dpmi::Context;
use crate::win16::{kernel, linear, poke, read_16, read_32, thunk, write_32};
use crate::win32::com::{S_FALSE, S_OK};
use crate::win32::user32::input;

const ENUMERATE: u32 = 0;
const NEXT: u32 = 1;
const RELEASE: u32 = 2;
const DATADIR_GET: u32 = 1;
const ENUM_OUT: u32 = 20;
const COUNT_OUT: u32 = 24;
const SCRATCH: u16 = 28;

#[derive(Clone, Debug, Default)]
pub(in crate::win16) struct Provider {
    pub task: u16,
    pub object: u32,
    formats: Vec<Format>,
}

#[derive(Clone, Copy, Debug, Default)]
struct Format {
    id: u16,
    aspect: u32,
    index: u32,
    media: u32,
}

crate::state_fields!(Provider {
    task,
    object,
    formats
});
crate::state_fields!(Format {
    id,
    aspect,
    index,
    media
});

/// Clear the OLE object when USER empties the system clipboard.
pub(crate) fn replaced(cpu: &mut Cpu) {
    *ole(cpu).clipboard_provider = Provider::default();
}

pub(in crate::win16) fn task_ended(cpu: &mut Cpu, task: u16) {
    if ole(cpu).clipboard_provider.task == task {
        replaced(cpu);
    }
}

pub(super) fn current_object(cpu: &mut Cpu) -> u32 {
    let task = current(cpu);
    let provider = &ole(cpu).clipboard_provider;
    if provider.task == task {
        provider.object
    } else {
        0
    }
}

fn initialized(cpu: &mut Cpu) -> bool {
    super::super::this_task(cpu).is_some_and(|task| task.co_inits != 0)
}

pub(in crate::win16) fn is_current(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !initialized(cpu) {
        return Some(CO_E_NOTINITIALIZED);
    }
    let object = current_object(cpu);
    Some(if object != 0 && object == args[0] {
        S_OK
    } else {
        S_FALSE
    })
}

pub(in crate::win16) fn set(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !initialized(cpu) {
        return Some(CO_E_NOTINITIALIZED);
    }
    if super::clipboard_is_open(cpu) {
        return Some(CLIPBRD_E_CANT_OPEN);
    }
    if thunk::call16_pending(cpu, thunk::THEN_OLE_CLIPBOARD_ENUM)
        || thunk::call16_pending(cpu, thunk::THEN_OLE_CLIPBOARD_RENDER)
    {
        return Some(E_FAIL);
    }
    let object = args[0];
    if object == 0 {
        return Some(publish(cpu, Provider::default()));
    }
    let context = Context::of(cpu);
    let (ss, sp) = thunk::stack16_for(cpu, &context);
    let Some(scratch_sp) = sp.checked_sub(SCRATCH + 24).map(|sp| sp + 24) else {
        return Some(E_OUTOFMEMORY);
    };
    let scratch = (u32::from(ss) << 16) | u32::from(scratch_sp);
    if kernel::bad_range(cpu, scratch - 24, u32::from(SCRATCH + 24)) {
        return Some(E_OUTOFMEMORY);
    }
    let at = linear(cpu, scratch);
    if !poke(cpu, at, &[0; SCRATCH as usize]) {
        return Some(E_OUTOFMEMORY);
    }
    let provider = Provider {
        task: current(cpu),
        object,
        formats: Vec::new(),
    };
    let enumeration = Enumeration {
        provider,
        scratch,
        iterator: 0,
        result: S_OK,
    };
    enumeration.call(
        cpu,
        context,
        ENUMERATE,
        object,
        8,
        &[DATADIR_GET, scratch + ENUM_OUT],
    )
}

struct Enumeration {
    provider: Provider,
    scratch: u32,
    iterator: u32,
    result: u32,
}

impl Enumeration {
    fn packed(&self, phase: u32) -> Vec<u32> {
        let mut data = vec![
            phase,
            self.provider.task.into(),
            self.provider.object,
            self.scratch,
            self.iterator,
            self.result,
        ];
        for format in &self.provider.formats {
            data.extend([format.id.into(), format.aspect, format.index, format.media]);
        }
        data
    }

    fn from_data(data: &[u32]) -> Self {
        Self {
            provider: Provider {
                task: data[1] as u16,
                object: data[2],
                formats: data[6..]
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .map(|&[id, aspect, index, media]| Format {
                        id: id as u16,
                        aspect,
                        index,
                        media,
                    })
                    .collect(),
            },
            scratch: data[3],
            iterator: data[4],
            result: data[5],
        }
    }

    fn call(
        &self,
        cpu: &mut Cpu,
        resume: Context,
        phase: u32,
        object: u32,
        method: u32,
        args: &[u32],
    ) -> Option<u32> {
        let target = method_address(cpu, object, method);
        if target == 0 {
            return Some(E_INVALIDARG);
        }
        let words = cdecl_words(object, args, "lll");
        let stack = ((self.scratch >> 16) as u16, self.scratch as u16);
        thunk::call16_at(
            cpu,
            target,
            &words,
            0,
            resume,
            thunk::THEN_OLE_CLIPBOARD_ENUM,
            self.packed(phase),
            stack,
        );
        None
    }

    fn next(&self, cpu: &mut Cpu, resume: Context) -> Option<u32> {
        let count = linear(cpu, self.scratch + COUNT_OUT);
        write_32(cpu, count, 0);
        self.call(
            cpu,
            resume,
            NEXT,
            self.iterator,
            3,
            &[1, self.scratch, self.scratch + COUNT_OUT],
        )
    }
}

/// A callback cannot leave USER holding an open clipboard.
fn publish(cpu: &mut Cpu, provider: Provider) -> u32 {
    if super::clipboard_is_open(cpu) {
        return CLIPBRD_E_CANT_OPEN;
    }
    if input::open_clipboard(cpu, &[0]) != Some(1) {
        return CLIPBRD_E_CANT_OPEN;
    }
    if input::empty_clipboard(cpu, &[]) != Some(1) {
        input::close_clipboard(cpu, &[]);
        return E_FAIL;
    }
    input::close_clipboard(cpu, &[]);
    *ole(cpu).clipboard_provider = provider;
    S_OK
}

pub(in crate::win16) fn then_enum(
    cpu: &mut Cpu,
    value: u32,
    data: &[u32],
    resume: &mut Context,
) -> Option<u32> {
    let phase = data[0];
    let mut enumeration = Enumeration::from_data(data);
    if current(cpu) != enumeration.provider.task {
        return dx_ax(resume, CO_E_NOTINITIALIZED);
    }
    let at = linear(cpu, enumeration.scratch);
    let result = if !initialized(cpu) {
        if phase == ENUMERATE && value == S_OK {
            enumeration.iterator = read_32(cpu, at + ENUM_OUT);
        }
        if phase != RELEASE && enumeration.iterator != 0 {
            enumeration.result = CO_E_NOTINITIALIZED;
            enumeration.call(cpu, *resume, RELEASE, enumeration.iterator, 2, &[])
        } else {
            Some(CO_E_NOTINITIALIZED)
        }
    } else {
        match phase {
            ENUMERATE if value == S_OK => {
                enumeration.iterator = read_32(cpu, at + ENUM_OUT);
                enumeration.next(cpu, *resume)
            }
            ENUMERATE => Some(value),
            NEXT => {
                if value == S_OK
                    && read_32(cpu, at + COUNT_OUT) == 1
                    && enumeration.provider.formats.len() < 0x1_0000
                {
                    enumeration.provider.formats.push(Format {
                        id: read_16(cpu, at),
                        aspect: read_32(cpu, at + 6),
                        index: read_32(cpu, at + 10),
                        media: read_32(cpu, at + 14),
                    });
                    enumeration.next(cpu, *resume)
                } else {
                    enumeration.result = if value == S_FALSE {
                        S_OK
                    } else if value == S_OK {
                        E_FAIL
                    } else {
                        value
                    };
                    enumeration.call(cpu, *resume, RELEASE, enumeration.iterator, 2, &[])
                }
            }
            RELEASE if enumeration.result == S_OK => Some(publish(cpu, enumeration.provider)),
            RELEASE => Some(enumeration.result),
            _ => Some(E_FAIL),
        }
    };
    result.and_then(|status| dx_ax(resume, status))
}

const TYMED_HGLOBAL: u32 = 1;
const MEDIUM_OUT: u32 = 20;
const RENDER_SCRATCH: u16 = 32;

struct Rendering {
    task: u16,
    object: u32,
    scratch: u32,
    next: usize,
    handles: Vec<(u16, u16)>,
}

impl Rendering {
    fn data(&self) -> Vec<u32> {
        let mut data = vec![
            self.task.into(),
            self.object,
            self.scratch,
            self.next as u32,
        ];
        for &(format, handle) in &self.handles {
            data.extend([u32::from(format), u32::from(handle)]);
        }
        data
    }

    fn from_data(data: &[u32]) -> Self {
        Self {
            task: data[0] as u16,
            object: data[1],
            scratch: data[2],
            next: data[3] as usize,
            handles: data[4..]
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&[format, handle]| (format as u16, handle as u16))
                .collect(),
        }
    }

    fn free_handles(self, cpu: &mut Cpu) {
        for (_, handle) in self.handles {
            crate::win16::global::free(cpu, handle);
        }
    }

    fn finish(self, cpu: &mut Cpu) -> u32 {
        if current_object(cpu) != self.object
            || self.handles.len() != ole(cpu).clipboard_provider.formats.len()
        {
            self.free_handles(cpu);
            return E_FAIL;
        }
        if super::clipboard_is_open(cpu) || input::open_clipboard(cpu, &[0]) != Some(1) {
            self.free_handles(cpu);
            return CLIPBRD_E_CANT_OPEN;
        }
        if input::empty_clipboard(cpu, &[]) != Some(1) {
            input::close_clipboard(cpu, &[]);
            self.free_handles(cpu);
            return E_FAIL;
        }
        for (format, handle) in self.handles {
            if let Some(bytes) = crate::win16::global_bytes(cpu, handle)
                && input::set_win16_clipboard_block(cpu, format.into(), handle, bytes) != 0
            {
                crate::win16::global::give(cpu, handle, 0);
                continue;
            }
            crate::win16::global::free(cpu, handle);
        }
        input::close_clipboard(cpu, &[]);
        S_OK
    }

    fn render(mut self, cpu: &mut Cpu, resume: Context) -> Option<u32> {
        if current_object(cpu) != self.object {
            self.free_handles(cpu);
            return Some(E_FAIL);
        }
        let formats = &ole(cpu).clipboard_provider.formats;
        let next = formats
            .iter()
            .copied()
            .enumerate()
            .skip(self.next)
            .find(|(_, format)| format.media & TYMED_HGLOBAL != 0);
        let Some((index, format)) = next else {
            return Some(self.finish(cpu));
        };
        let target = method_address(cpu, self.object, 3);
        if target == 0 {
            self.free_handles(cpu);
            return Some(E_INVALIDARG);
        }
        self.next = index + 1;
        let at = linear(cpu, self.scratch);
        let mut scratch = [0; RENDER_SCRATCH as usize];
        scratch[0..2].copy_from_slice(&format.id.to_le_bytes());
        scratch[6..10].copy_from_slice(&format.aspect.to_le_bytes());
        scratch[10..14].copy_from_slice(&format.index.to_le_bytes());
        scratch[14..18].copy_from_slice(&TYMED_HGLOBAL.to_le_bytes());
        if !poke(cpu, at, &scratch) {
            self.free_handles(cpu);
            return Some(E_OUTOFMEMORY);
        }
        let words = cdecl_words(
            self.object,
            &[self.scratch, self.scratch + MEDIUM_OUT],
            "ll",
        );
        thunk::call16_at(
            cpu,
            target,
            &words,
            0,
            resume,
            thunk::THEN_OLE_CLIPBOARD_RENDER,
            self.data(),
            ((self.scratch >> 16) as u16, self.scratch as u16),
        );
        None
    }
}

pub(in crate::win16) fn flush(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    if !task_initialized_com(cpu) {
        return Some(CO_E_NOTINITIALIZED);
    }
    let object = current_object(cpu);
    if object == 0
        || thunk::call16_pending(cpu, thunk::THEN_OLE_CLIPBOARD_ENUM)
        || thunk::call16_pending(cpu, thunk::THEN_OLE_CLIPBOARD_RENDER)
    {
        return Some(E_FAIL);
    }
    if super::clipboard_is_open(cpu) {
        return Some(CLIPBRD_E_CANT_OPEN);
    }
    let formats = &ole(cpu).clipboard_provider.formats;
    if formats.is_empty()
        || formats
            .iter()
            .any(|format| format.media & TYMED_HGLOBAL == 0)
    {
        return Some(E_FAIL);
    }
    let resume = Context::of(cpu);
    let (ss, sp) = thunk::stack16_for(cpu, &resume);
    let Some(scratch_sp) = sp.checked_sub(RENDER_SCRATCH + 24).map(|sp| sp + 24) else {
        return Some(E_OUTOFMEMORY);
    };
    let scratch = (u32::from(ss) << 16) | u32::from(scratch_sp);
    if kernel::bad_range(cpu, scratch - 24, u32::from(RENDER_SCRATCH + 24)) {
        return Some(E_OUTOFMEMORY);
    }
    Rendering {
        task: current(cpu),
        object,
        scratch,
        next: 0,
        handles: Vec::new(),
    }
    .render(cpu, resume)
}

pub(in crate::win16) fn then_render(
    cpu: &mut Cpu,
    value: u32,
    data: &[u32],
    resume: &mut Context,
) -> Option<u32> {
    let mut rendering = Rendering::from_data(data);
    if current(cpu) != rendering.task {
        rendering.free_handles(cpu);
        return dx_ax(resume, E_FAIL);
    }
    let at = linear(cpu, rendering.scratch);
    let format = read_16(cpu, at);
    let medium = at + MEDIUM_OUT;
    if value == S_OK && read_32(cpu, medium) == TYMED_HGLOBAL {
        let original = read_16(cpu, medium + 4);
        let release_original = read_32(cpu, medium + 8) == 0;
        if let Some(data) = crate::win16::global_bytes(cpu, original)
            && let handle = crate::win16::global_block_of(cpu, &data)
            && handle != 0
        {
            rendering.handles.push((format, handle));
        }
        if release_original {
            crate::win16::global::free(cpu, original);
        }
    }
    rendering
        .render(cpu, *resume)
        .and_then(|status| dx_ax(resume, status))
}
