//! GDI: drawing, on GDI32's. The handles are the same in both; what
//! differs are the structures (LOGFONT, LOGPEN, TEXTMETRIC and BITMAP have
//! 16-bit integers in Windows 3.1), the arrays of points, and the
//! functions that return a point in DX:AX, which GDI32 has as the *Ex
//! functions that write it.

use super::builtin::{Api16, Def, rust, win32};
use super::global;
use super::thunk::{self, KIND_FONTENUM, KIND_PLAIN};
use super::user::{P_GDI, P_POINTS, P_WORDS};
use crate::cpu::Cpu;
use crate::dpmi::Context;
use crate::win32::gdi32::{font, gdi, metafile, print, record};

pub static MODULE: Def = Def {
    name: "GDI",
    file: "GDI.EXE",
    apis: APIS,
    library: false,
};

const G: &str = "GDI32.DLL";

/// The functions. Append only: a function's place is its id's.
static APIS: &[Api16] = &[
    win32("SetBkColor", 1, "wl", G, "SetBkColor", b'w'),
    win32("SetBkMode", 2, "ww", G, "SetBkMode", b'w'),
    win32("SetMapMode", 3, "ww", G, "SetMapMode", b'w'),
    win32("SetROP2", 4, "ww", G, "SetROP2", b'w'),
    rust("SetRelAbs", 5, "ww", one),
    win32("SetPolyFillMode", 6, "ww", G, "SetPolyFillMode", b'w'),
    win32("SetStretchBltMode", 7, "ww", G, "SetStretchBltMode", b'w'),
    rust("SetTextCharacterExtra", 8, "ws", zero),
    win32("SetTextColor", 9, "wl", G, "SetTextColor", b'w'),
    win32(
        "SetTextJustification",
        10,
        "wss",
        G,
        "SetTextJustification",
        b'w',
    ),
    rust("SetWindowOrg", 11, "wss", set_window_org),
    rust("SetWindowExt", 12, "wss", set_window_ext),
    rust("SetViewportOrg", 13, "wss", set_viewport_org),
    rust("SetViewportExt", 14, "wss", set_viewport_ext),
    rust("OffsetWindowOrg", 15, "wss", offset_window_org),
    rust("ScaleWindowExt", 16, "wssss", scale_window_ext),
    rust("OffsetViewportOrg", 17, "wss", offset_viewport_org),
    rust("ScaleViewportExt", 18, "wssss", scale_viewport_ext),
    win32("LineTo", 19, "wss", G, "LineTo", b'b'),
    rust("MoveTo", 20, "wss", move_to),
    win32("ExcludeClipRect", 21, "wssss", G, "ExcludeClipRect", b'w'),
    win32(
        "IntersectClipRect",
        22,
        "wssss",
        G,
        "IntersectClipRect",
        b'w',
    ),
    win32("Arc", 23, "wssssssss", G, "Arc", b'b'),
    win32("Ellipse", 24, "wssss", G, "Ellipse", b'b'),
    win32("FloodFill", 25, "wssl", G, "FloodFill", b'b'),
    win32("Pie", 26, "wssssssss", G, "Pie", b'b'),
    win32("Rectangle", 27, "wssss", G, "Rectangle", b'b'),
    win32("RoundRect", 28, "wssssss", G, "RoundRect", b'b'),
    win32("PatBlt", 29, "wssssl", G, "PatBlt", b'b'),
    win32("SaveDC", 30, "w", G, "SaveDC", b'w'),
    win32("SetPixel", 31, "wssl", G, "SetPixel", b'w'),
    win32("OffsetClipRgn", 32, "wss", G, "OffsetClipRgn", b'w'),
    win32("TextOut", 33, "wsspw", G, "TextOutA", b'b'),
    // BitBlt and StretchBlt give back GDI32's answer, rows included, as
    // 16-bit GDI does: the probe's ROWS16.EXE gives the same values as
    // emfprb.c's "rule32" and "rule34" lines (fixtures/probe-enh-metafile,
    // README, "DELE16.EXE").
    win32("BitBlt", 34, "wsssswssl", G, "BitBlt", b'w'),
    win32("StretchBlt", 35, "wsssswssssl", G, "StretchBlt", b'w'),
    rust("Polygon", 36, "wpw", polygon),
    rust("Polyline", 37, "wpw", polyline),
    rust("Escape", 38, "wwwll", escape),
    win32("RestoreDC", 39, "ws", G, "RestoreDC", b'b'),
    win32("FillRgn", 40, "www", G, "FillRgn", b'b'),
    win32("FrameRgn", 41, "wwwss", G, "FrameRgn", b'b'),
    win32("InvertRgn", 42, "ww", G, "InvertRgn", b'b'),
    win32("PaintRgn", 43, "ww", G, "PaintRgn", b'b'),
    win32("SelectClipRgn", 44, "ww", G, "SelectClipRgn", b'w'),
    win32("SelectObject", 45, "ww", G, "SelectObject", b'w'),
    win32("CombineRgn", 47, "wwws", G, "CombineRgn", b'w'),
    rust("CreateBitmap", 48, "wwwwp", create_bitmap),
    rust("CreateBitmapIndirect", 49, "p", create_bitmap_indirect),
    rust("CreateBrushIndirect", 50, "p", create_brush_indirect),
    win32(
        "CreateCompatibleBitmap",
        51,
        "www",
        G,
        "CreateCompatibleBitmap",
        b'w',
    ),
    win32("CreateCompatibleDC", 52, "w", G, "CreateCompatibleDC", b'w'),
    rust("CreateDC", 53, "plll", create_dc),
    win32(
        "CreateEllipticRgn",
        54,
        "ssss",
        G,
        "CreateEllipticRgn",
        b'w',
    ),
    win32(
        "CreateEllipticRgnIndirect",
        55,
        "R",
        G,
        "CreateEllipticRgnIndirect",
        b'w',
    ),
    win32("CreateFont", 56, "ssssswwwwwwwwp", G, "CreateFontA", b'w'),
    rust("CreateFontIndirect", 57, "p", create_font_indirect),
    win32("CreateHatchBrush", 58, "wl", G, "CreateHatchBrush", b'w'),
    win32("CreatePatternBrush", 60, "w", G, "CreatePatternBrush", b'w'),
    win32("CreatePen", 61, "ssl", G, "CreatePen", b'w'),
    rust("CreatePenIndirect", 62, "p", create_pen_indirect),
    rust("CreatePolygonRgn", 63, "pws", create_polygon_rgn),
    win32("CreateRectRgn", 64, "ssss", G, "CreateRectRgn", b'w'),
    win32(
        "CreateRectRgnIndirect",
        65,
        "R",
        G,
        "CreateRectRgnIndirect",
        b'w',
    ),
    win32("CreateSolidBrush", 66, "l", G, "CreateSolidBrush", b'w'),
    rust("DPtoLP", 67, "wps", dp_to_lp),
    rust("DeleteDC", 68, "w", delete_dc),
    rust("DeleteObject", 69, "w", delete_object),
    rust("EnumFonts", 70, "wpSl", enum_fonts),
    rust("EnumObjects", 71, "wwSl", enum_objects),
    win32("EqualRgn", 72, "ww", G, "EqualRgn", b'b'),
    rust("GetBitmapBits", 74, "wlp", get_bitmap_bits),
    win32("GetBkColor", 75, "w", G, "GetBkColor", b'w'),
    win32("GetBkMode", 76, "w", G, "GetBkMode", b'w'),
    win32("GetClipBox", 77, "wR", G, "GetClipBox", b'w'),
    rust("GetCurrentPosition", 78, "w", get_current_position),
    rust("GetDCOrg", 79, "w", get_dc_org),
    win32("GetDeviceCaps", 80, "ws", G, "GetDeviceCaps", b'w'),
    win32("GetMapMode", 81, "w", G, "GetMapMode", b'w'),
    rust("GetObject", 82, "wsS", get_object),
    win32("GetPixel", 83, "wss", G, "GetPixel", b'w'),
    win32("GetPolyFillMode", 84, "w", G, "GetPolyFillMode", b'w'),
    win32("GetROP2", 85, "w", G, "GetROP2", b'w'),
    rust("GetRelAbs", 86, "w", one),
    win32("GetStockObject", 87, "w", G, "GetStockObject", b'w'),
    win32("GetStretchBltMode", 88, "w", G, "GetStretchBltMode", b'w'),
    rust("GetTextCharacterExtra", 89, "w", zero),
    win32("GetTextColor", 90, "w", G, "GetTextColor", b'w'),
    rust("GetTextExtent", 91, "wps", get_text_extent),
    win32("GetTextFace", 92, "wsp", G, "GetTextFaceA", b'w'),
    rust("GetTextMetrics", 93, "wp", get_text_metrics),
    rust("GetViewportExt", 94, "w", get_viewport_ext),
    rust("GetViewportOrg", 95, "w", get_viewport_org),
    rust("GetWindowExt", 96, "w", get_window_ext),
    rust("GetWindowOrg", 97, "w", get_window_org),
    rust("LPtoDP", 99, "wps", lp_to_dp),
    rust("LineDDA", 100, "ssssSl", line_dda),
    win32("OffsetRgn", 101, "wss", G, "OffsetRgn", b'w'),
    win32("PtVisible", 103, "wss", G, "PtVisible", b'b'),
    win32("RectVisible", 104, "wR", G, "RectVisible", b'b'),
    rust("SetBitmapBits", 106, "wlp", set_bitmap_bits),
    rust("AddFontResource", 119, "l", add_font_resource),
    rust("Death", 121, "w", zero),
    rust("Resurrection", 122, "wwwwwww", zero),
    rust("PlayMetaFile", 123, "ww", play_meta_file),
    rust("GetMetaFile", 124, "p", zero),
    rust("CreateMetaFile", 125, "p", zero),
    rust("CloseMetaFile", 126, "w", zero),
    rust("DeleteMetaFile", 127, "w", delete_meta_file),
    rust("MulDiv", 128, "sss", mul_div),
    rust("SetEnvironment", 132, "ppw", zero),
    rust("GetEnvironment", 133, "ppw", zero),
    win32("GetRgnBox", 134, "wR", G, "GetRgnBox", b'w'),
    rust("RemoveFontResource", 136, "l", remove_font_resource),
    rust("SetBrushOrg", 148, "wss", set_brush_org),
    rust("GetBrushOrg", 149, "w", get_brush_org),
    win32("UnrealizeObject", 150, "w", G, "UnrealizeObject", b'b'),
    rust("CopyMetaFile", 151, "wp", zero),
    rust("CreateIC", 153, "plll", create_ic),
    win32("GetNearestColor", 154, "wl", G, "GetNearestColor", b'w'),
    rust("QueryAbort", 155, "ww", one),
    rust("GetMetaFileBits", 159, "w", meta_file_bits),
    rust("SetMetaFileBits", 160, "w", meta_file_bits),
    win32(
        "CreateDiscardableBitmap",
        156,
        "www",
        G,
        "CreateDiscardableBitmap",
        b'w',
    ),
    win32("PtInRegion", 161, "wss", G, "PtInRegion", b'b'),
    rust("GetBitmapDimension", 162, "w", zero),
    rust("SetBitmapDimension", 163, "wss", zero),
    win32("SetRectRgn", 172, "wssss", G, "SetRectRgn", b'b'),
    rust("EnumMetaFile", 175, "wwSl", zero),
    rust("PlayMetaFileRecord", 176, "wppw", zero),
    win32("RectInRegion", 181, "wR", G, "RectInRegion", b'b'),
    win32("SetBoundsRect", 193, "wRw", G, "SetBoundsRect", b'w'),
    win32("GetBoundsRect", 194, "wRw", G, "GetBoundsRect", b'w'),
    rust("GetFontData", 311, "wllpl", get_font_data),
    win32("GetRasterizerCaps", 313, "pw", G, "GetRasterizerCaps", b'b'),
    rust("EnumFontFamilies", 330, "wpSl", enum_font_families),
    win32("GetTextAlign", 345, "w", G, "GetTextAlign", b'w'),
    win32("SetTextAlign", 346, "ww", G, "SetTextAlign", b'w'),
    win32("Chord", 348, "wssssssss", G, "Chord", b'b'),
    win32("SetMapperFlags", 349, "wl", G, "SetMapperFlags", b'w'),
    rust("GetCharWidth", 350, "wwwp", get_char_width),
    rust("ExtTextOut", 351, "wsswpSwp", ext_text_out),
    win32("CreatePalette", 360, "p", G, "CreatePalette", b'w'),
    rust("GDISelectPalette", 361, "www", gdi_select_palette),
    win32("GDIRealizePalette", 362, "w", G, "RealizePalette", b'w'),
    win32(
        "GetPaletteEntries",
        363,
        "wwwp",
        G,
        "GetPaletteEntries",
        b'w',
    ),
    win32(
        "SetPaletteEntries",
        364,
        "wwwp",
        G,
        "SetPaletteEntries",
        b'w',
    ),
    rust("RealizeDefaultPalette", 365, "w", realize_default_palette),
    win32("UpdateColors", 366, "w", G, "UpdateColors", b'b'),
    win32("AnimatePalette", 367, "wwwp", G, "AnimatePalette", b'b'),
    win32("ResizePalette", 368, "ww", G, "ResizePalette", b'b'),
    win32(
        "GetNearestPaletteIndex",
        370,
        "wl",
        G,
        "GetNearestPaletteIndex",
        b'w',
    ),
    win32("ExtFloodFill", 372, "wsslw", G, "ExtFloodFill", b'b'),
    win32(
        "SetSystemPaletteUse",
        373,
        "ww",
        G,
        "SetSystemPaletteUse",
        b'w',
    ),
    win32(
        "GetSystemPaletteUse",
        374,
        "w",
        G,
        "GetSystemPaletteUse",
        b'w',
    ),
    win32(
        "GetSystemPaletteEntries",
        375,
        "wwwp",
        G,
        "GetSystemPaletteEntries",
        b'w',
    ),
    rust("ResetDC", 376, "wp", reset_dc),
    rust("StartDoc", 377, "wl", start_doc),
    win32("EndDoc", 378, "w", G, "EndDoc", b'w'),
    win32("StartPage", 379, "w", G, "StartPage", b'w'),
    win32("EndPage", 380, "w", G, "EndPage", b'w'),
    rust("SetAbortProc", 381, "wl", set_abort_proc),
    win32("AbortDoc", 382, "w", G, "AbortDoc", b'w'),
    rust("GetCurLogFont", 411, "w", get_cur_log_font),
    win32(
        "StretchDIBits",
        439,
        "wssssssssppwl",
        G,
        "StretchDIBits",
        b'w',
    ),
    win32("SetDIBits", 440, "wwwwppw", G, "SetDIBits", b'w'),
    win32("GetDIBits", 441, "wwwwppw", G, "GetDIBits", b'w'),
    win32("CreateDIBitmap", 442, "wplppw", G, "CreateDIBitmap", b'w'),
    win32(
        "SetDIBitsToDevice",
        443,
        "wsssssswwppw",
        G,
        "SetDIBitsToDevice",
        b'w',
    ),
    win32(
        "CreateRoundRectRgn",
        444,
        "ssssss",
        G,
        "CreateRoundRectRgn",
        b'w',
    ),
    rust("CreateDIBPatternBrush", 445, "ww", create_dib_pattern_brush),
    rust("PolyPolygon", 450, "wppw", poly_polygon),
    rust("CreatePolyPolygonRgn", 451, "ppws", create_poly_polygon_rgn),
    rust("SetObjectOwner", 461, "ww", zero),
    rust("IsGDIObject", 462, "w", is_gdi_object),
    rust("MakeObjectPrivate", 463, "ww", zero),
    win32("RectVisible_EHH", 465, "wR", G, "RectVisible", b'b'),
    win32("RectInRegion_EHH", 466, "wR", G, "RectInRegion", b'b'),
    rust("GetBitmapDimensionEx", 468, "wP", zero),
    win32("GetBrushOrgEx", 469, "wP", G, "GetBrushOrgEx", b'b'),
    win32(
        "GetCurrentPositionEx",
        470,
        "wP",
        G,
        "GetCurrentPositionEx",
        b'b',
    ),
    win32(
        "GetTextExtentPoint",
        471,
        "wpsP",
        G,
        "GetTextExtentPointA",
        b'b',
    ),
    win32("GetViewportExtEx", 472, "wP", G, "GetViewportExtEx", b'b'),
    win32("GetViewportOrgEx", 473, "wP", G, "GetViewportOrgEx", b'b'),
    win32("GetWindowExtEx", 474, "wP", G, "GetWindowExtEx", b'b'),
    win32("GetWindowOrgEx", 475, "wP", G, "GetWindowOrgEx", b'b'),
    win32(
        "OffsetViewportOrgEx",
        476,
        "wssP",
        G,
        "OffsetViewportOrgEx",
        b'b',
    ),
    win32(
        "OffsetWindowOrgEx",
        477,
        "wssP",
        G,
        "OffsetWindowOrgEx",
        b'b',
    ),
    rust("SetBitmapDimensionEx", 478, "wssP", zero),
    win32("SetViewportExtEx", 479, "wssP", G, "SetViewportExtEx", b'b'),
    win32("SetViewportOrgEx", 480, "wssP", G, "SetViewportOrgEx", b'b'),
    win32("SetWindowExtEx", 481, "wssP", G, "SetWindowExtEx", b'b'),
    win32("SetWindowOrgEx", 482, "wssP", G, "SetWindowOrgEx", b'b'),
    win32("MoveToEx", 483, "wssP", G, "MoveToEx", b'b'),
    win32(
        "ScaleViewportExtEx",
        484,
        "wssssP",
        G,
        "ScaleViewportExtEx",
        b'b',
    ),
    win32(
        "ScaleWindowExtEx",
        485,
        "wssssP",
        G,
        "ScaleWindowExtEx",
        b'b',
    ),
    rust("PolyBezier", 502, "wpw", poly_bezier),
    rust("PolyBezierTo", 503, "wpw", poly_bezier_to),
    win32("ExtSelectClipRgn", 508, "www", G, "ExtSelectClipRgn", b'w'),
    win32("AbortPath", 511, "w", G, "AbortPath", b'b'),
    win32("BeginPath", 512, "w", G, "BeginPath", b'b'),
    win32("CloseFigure", 513, "w", G, "CloseFigure", b'b'),
    win32("EndPath", 514, "w", G, "EndPath", b'b'),
    win32("FillPath", 515, "w", G, "FillPath", b'b'),
    win32("FlattenPath", 516, "w", G, "FlattenPath", b'b'),
    win32("PathToRegion", 518, "w", G, "PathToRegion", b'w'),
    win32("SelectClipPath", 519, "ww", G, "SelectClipPath", b'b'),
    win32("StrokeAndFillPath", 520, "w", G, "StrokeAndFillPath", b'b'),
    win32("StrokePath", 521, "w", G, "StrokePath", b'b'),
    win32("WidenPath", 522, "w", G, "WidenPath", b'b'),
    win32("GetArcDirection", 524, "w", G, "GetArcDirection", b'w'),
    win32("SetArcDirection", 525, "ww", G, "SetArcDirection", b'w'),
    rust("GetAspectRatioFilter", 353, "w", get_aspect_ratio_filter),
    win32(
        "GetAspectRatioFilterEx",
        486,
        "wP",
        G,
        "GetAspectRatioFilterEx",
        b'b',
    ),
    rust("IsDCCurrentPalette", 412, "w", is_dc_current_palette),
    win32(
        "CreateScalableFontResource",
        310,
        "wppp",
        G,
        "CreateScalableFontResourceA",
        b'b',
    ),
    rust(
        "GetOutlineTextMetrics",
        308,
        "wwp",
        get_outline_text_metrics,
    ),
    rust("GetCharABCWidths", 307, "wwwp", get_char_abc_widths),
    rust("GetGlyphOutline", 309, "wwwplpp", get_glyph_outline),
    rust("GetKerningPairs", 332, "wwp", get_kerning_pairs),
    win32(
        "CreateHalftonePalette",
        529,
        "w",
        G,
        "CreateHalftonePalette",
        b'w',
    ),
    // Barkanoid asks for it by its number. On Windows 98 SE it draws
    // nothing and leaves 0 in AX (fixtures/probe-win16-fastwindowframe).
    rust("FastWindowFrame", 400, "wpwwl", zero),
    rust("SetMetaFileBitsBetter", 196, "w", meta_file_bits),
];

/// A Win16 metafile in memory uses the global block itself as its
/// handle. SetMetaFileBits validates the header without copying the
/// block or creating a separate GDI object.
fn meta_file_block(cpu: &mut Cpu, handle: u16) -> Option<(global::Arena, [u8; metafile::HEADER])> {
    // Win16 accepts the four low-bit aliases that select the LDT.
    if handle & 4 == 0 {
        return None;
    }
    let block = global::get(cpu, handle)?;
    let mut header = [0; metafile::HEADER];
    if block.base == 0
        || block.size < metafile::HEADER as u32
        || !cpu.bus.guest_probe(block.base, header.len(), false)
    {
        return None;
    }
    cpu.bus.guest_read_bytes(block.base, &mut header);
    let version = u16::from_le_bytes([header[4], header[5]]);
    (!cpu.bus.guest_faulted()
        && matches!(version, 0x0100 | 0x0300)
        && metafile::is_metafile(&header))
    .then_some((block, header))
}

/// GetMetaFileBits and both SetMetaFileBits exports give back the
/// supplied handle, including aliases of the global block. Ownership
/// stays with the block until DeleteMetaFile frees it.
fn meta_file_bits(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let handle = args[0] as u16;
    let valid = meta_file_block(cpu, handle).is_some();
    (!cpu.bus.guest_faulted()).then_some(if valid { u32::from(handle) } else { 0 })
}

fn play_meta_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[hdc, handle] = args else { unreachable!() };
    // A Win16 global handle takes priority over an overlapping GDI32
    // handle. Thunked callers can still use the GDI32 handle when no
    // valid Win16 block has that number.
    let Some((block, header)) = meta_file_block(cpu, handle as u16) else {
        return if cpu.bus.guest_faulted() {
            None
        } else {
            record::play_meta_file(cpu, args)
        };
    };
    if gdi(cpu).dc(hdc).is_none() && !record::recording(cpu, hdc) {
        return Some(0);
    }
    if !cpu.bus.guest_probe(block.base, block.size as usize, false) {
        return None;
    }
    let mut data = vec![0; block.size as usize];
    cpu.bus.guest_read_bytes(block.base, &mut data);
    if cpu.bus.guest_faulted() {
        return None;
    }
    if u16::from_le_bytes([header[0], header[1]]) == 2 {
        data = disk_meta_file(cpu, &data, &header);
        if data.is_empty() {
            return Some(1);
        }
    }
    // A memory metafile's records end at EOF or the block boundary.
    // Windows reads them even when the header's mtSize is inaccurate.
    record::play_meta_file_data(cpu, hdc, &data)
}

fn disk_meta_file(cpu: &mut Cpu, descriptor: &[u8], header: &[u8; metafile::HEADER]) -> Vec<u8> {
    // The Windows probe plays a 192-byte disk descriptor with a
    // path at byte 32. Use that layout and keep the path read within
    // the descriptor. A missing file plays no records.
    let Some(name) = descriptor
        .get(32..192)
        .and_then(|path| path.iter().position(|&byte| byte == 0).map(|end| &path[..end]))
        .filter(|path| !path.is_empty())
    else {
        return Vec::new();
    };
    let name = crate::dosstr::from_bytes(name);
    metafile::read_file(cpu, &name, header, global::MAX_ALLOC as usize)
}

fn delete_meta_file(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let handle = args[0] as u16;
    if meta_file_block(cpu, handle).is_some() {
        Some(u32::from(global::free(cpu, handle)))
    } else if cpu.bus.guest_faulted() {
        None
    } else {
        metafile::delete_meta_file(cpu, args)
    }
}

fn zero(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(0)
}

fn one(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(1)
}

/// The address of GDI32's function `name`.
fn api(cpu: &Cpu, name: &str) -> u32 {
    super::builtin::win32_address(cpu, G, name).unwrap_or_else(|| panic!("GDI32 has no {}", name))
}

/// Go on to GDI32's `name` with `args`, the 32-bit stack below `top`
/// (scratch space above it from `thunk::scratch32`, or the stack's top),
/// `post` seeing to what it returns with `data` when there is any.
fn go_at(cpu: &mut Cpu, top: u32, name: &str, args: &[u32], data: Vec<u32>) -> Option<u32> {
    let ctx = Context::of(cpu);
    let post = if data.is_empty() {
        thunk::POST_PLAIN
    } else {
        thunk::POST_USER
    };
    let target = api(cpu, name);
    thunk::enter32_at(cpu, ctx, top, target, args, post, data);
    None
}

fn go(cpu: &mut Cpu, name: &str, args: &[u32]) -> Option<u32> {
    let top = thunk::scratch32(cpu, 0);
    go_at(cpu, top, name, args, Vec::new())
}

/// What `post` does: `data[0]`.
const P_POINT_DWORD: u32 = P_GDI;
const P_OBJECT: u32 = P_GDI + 1;
const P_TEXTMETRIC: u32 = P_GDI + 2;
const P_NO_DATA: u32 = P_GDI + 3;

/// A GDI32 function returned `value`: what 16-bit code gets.
pub fn post(cpu: &mut Cpu, value: u32, data: &[u32]) -> Option<u32> {
    let d = |i: usize| data.get(i).copied().unwrap_or(0);
    match d(0) {
        // The point written at d(1) as DX:AX, or 0 when the function
        // failed.
        P_POINT_DWORD => {
            if value == 0 {
                return Some(0);
            }
            let x = super::read_32(cpu, d(1));
            let y = super::read_32(cpu, d(1) + 4);
            Some(x & 0xFFFF | y << 16)
        }
        P_OBJECT => Some(object16(cpu, value, d(1), d(2), d(3), d(4))),
        // GetFontData copied nothing, or failed.
        P_NO_DATA => Some(if value == u32::MAX { value } else { 0 }),
        P_TEXTMETRIC => {
            if value != 0 {
                text_metric16(cpu, d(1), d(2));
            }
            Some((value != 0) as u32)
        }
        _ => Some(value),
    }
}

fn sx(v: u32) -> u32 {
    v as u16 as i16 as i32 as u32
}

fn r16(cpu: &Cpu, at: u32) -> u32 {
    super::read_16(cpu, at) as u32
}

fn r32(cpu: &Cpu, at: u32) -> u32 {
    super::read_32(cpu, at)
}

fn w32(cpu: &mut Cpu, at: u32, value: u32) {
    cpu.bus.guest_write_32(at, value);
}

// The functions that return a point.

/// Call GDI32's `name` with `args` and a POINT it writes, which 16-bit
/// code gets in DX:AX.
fn point_dword(cpu: &mut Cpu, name: &str, args: &[u32]) -> Option<u32> {
    let pt = thunk::scratch32(cpu, 8);
    w32(cpu, pt, 0);
    w32(cpu, pt + 4, 0);
    let mut all = args.to_vec();
    all.push(pt);
    go_at(cpu, pt, name, &all, vec![P_POINT_DWORD, pt])
}

fn move_to(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    point_dword(cpu, "MoveToEx", args)
}

fn set_window_org(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    point_dword(cpu, "SetWindowOrgEx", args)
}

fn set_window_ext(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    point_dword(cpu, "SetWindowExtEx", args)
}

fn set_viewport_org(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    point_dword(cpu, "SetViewportOrgEx", args)
}

fn set_viewport_ext(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    point_dword(cpu, "SetViewportExtEx", args)
}

fn offset_window_org(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    point_dword(cpu, "OffsetWindowOrgEx", args)
}

fn offset_viewport_org(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    point_dword(cpu, "OffsetViewportOrgEx", args)
}

fn scale_window_ext(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    point_dword(cpu, "ScaleWindowExtEx", args)
}

fn scale_viewport_ext(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    point_dword(cpu, "ScaleViewportExtEx", args)
}

fn get_current_position(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    point_dword(cpu, "GetCurrentPositionEx", args)
}

fn get_dc_org(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    point_dword(cpu, "GetDCOrgEx", args)
}

fn get_viewport_ext(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    point_dword(cpu, "GetViewportExtEx", args)
}

fn get_viewport_org(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    point_dword(cpu, "GetViewportOrgEx", args)
}

fn get_window_ext(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    point_dword(cpu, "GetWindowExtEx", args)
}

fn get_window_org(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    point_dword(cpu, "GetWindowOrgEx", args)
}

fn set_brush_org(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    point_dword(cpu, "SetBrushOrgEx", args)
}

/// GetAspectRatioFilter(hdc): GetAspectRatioFilterEx's size, x in the
/// low word.
fn get_aspect_ratio_filter(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    point_dword(cpu, "GetAspectRatioFilterEx", args)
}

fn get_brush_org(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    point_dword(cpu, "GetBrushOrgEx", args)
}

fn get_text_extent(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    point_dword(cpu, "GetTextExtentPointA", args)
}

// Arrays of points.

/// The most points a call converts.
const MAX_POINTS: u32 = 0x4000;

/// Room for `n` POINTs and `extra` bytes after them on the 32-bit stack,
/// the `n` POINT16s at `at16` copied to it: its address.
fn points32(cpu: &mut Cpu, at16: u32, n: u32, extra: u32) -> u32 {
    let n = n.min(MAX_POINTS);
    let at = thunk::scratch32(cpu, 8 * n + extra);
    for i in 0..2 * n {
        let v = sx(r16(cpu, at16 + 2 * i));
        w32(cpu, at + 4 * i, v);
    }
    at
}

fn points_call(cpu: &mut Cpu, name: &str, args: &[u32]) -> Option<u32> {
    let n = args[2].min(MAX_POINTS);
    let pts = points32(cpu, args[1], n, 0);
    go_at(cpu, pts, name, &[args[0], pts, n], Vec::new())
}

fn polygon(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    points_call(cpu, "Polygon", args)
}

fn polyline(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    points_call(cpu, "Polyline", args)
}

fn poly_bezier(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    points_call(cpu, "PolyBezier", args)
}

fn poly_bezier_to(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    points_call(cpu, "PolyBezierTo", args)
}

/// LPtoDP and DPtoLP: the points converted in place.
fn points_in_place(cpu: &mut Cpu, name: &str, args: &[u32]) -> Option<u32> {
    let n = (args[2] as i32).clamp(0, MAX_POINTS as i32) as u32;
    let pts = points32(cpu, args[1], n, 0);
    go_at(
        cpu,
        pts,
        name,
        &[args[0], pts, n],
        vec![P_POINTS, pts, args[1], n],
    )
}

fn lp_to_dp(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    points_in_place(cpu, "LPtoDP", args)
}

fn dp_to_lp(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    points_in_place(cpu, "DPtoLP", args)
}

fn create_polygon_rgn(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let n = args[1].min(MAX_POINTS);
    let pts = points32(cpu, args[0], n, 0);
    go_at(cpu, pts, "CreatePolygonRgn", &[pts, n, args[2]], Vec::new())
}

/// The counts of PolyPolygon's polygons, 16-bit ones at `at16`, `n` of
/// them: as 32-bit ones, and how many points they come to.
fn counts(cpu: &Cpu, at16: u32, n: u32) -> (Vec<u32>, u32) {
    let counts: Vec<u32> = (0..n.min(0x400)).map(|i| r16(cpu, at16 + 2 * i)).collect();
    let total = counts.iter().sum::<u32>().min(MAX_POINTS);
    (counts, total)
}

/// The points and the counts of a PolyPolygon on the 32-bit stack: the
/// points' address, and the counts'.
fn poly_polygon32(cpu: &mut Cpu, pts16: u32, counts16: u32, n: u32) -> (u32, u32, u32) {
    let (counts, total) = counts(cpu, counts16, n);
    let pts = points32(cpu, pts16, total, 4 * counts.len() as u32);
    let at = pts + 8 * total;
    for (i, c) in counts.iter().enumerate() {
        w32(cpu, at + 4 * i as u32, *c);
    }
    (pts, at, counts.len() as u32)
}

fn poly_polygon(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (pts, counts, n) = poly_polygon32(cpu, args[1], args[2], args[3]);
    go_at(
        cpu,
        pts,
        "PolyPolygon",
        &[args[0], pts, counts, n],
        Vec::new(),
    )
}

fn create_poly_polygon_rgn(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (pts, counts, n) = poly_polygon32(cpu, args[0], args[1], args[2]);
    go_at(
        cpu,
        pts,
        "CreatePolyPolygonRgn",
        &[pts, counts, n, args[3]],
        Vec::new(),
    )
}

// Structures.

/// CreateBitmap: the planes and the bits per pixel are bytes, which
/// programs push with whatever the word's high byte has.
fn create_bitmap(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (planes, bpp) = (args[2] & 0xFF, args[3] & 0xFF);
    go(
        cpu,
        "CreateBitmap",
        &[args[0], args[1], planes, bpp, args[4]],
    )
}

fn create_bitmap_indirect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // BITMAP16: type, width, height, width in bytes, planes (a byte),
    // bits per pixel (a byte), the bits (16:16).
    let b = args[0];
    let width = r16(cpu, b + 2);
    let height = r16(cpu, b + 4);
    let planes = super::peek(cpu, b + 8, 2).unwrap_or(vec![1, 1]);
    let bits = super::linear(cpu, r32(cpu, b + 10));
    go(
        cpu,
        "CreateBitmap",
        &[width, height, planes[0] as u32, planes[1] as u32, bits],
    )
}

fn create_brush_indirect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // LOGBRUSH16: style, color (a long), hatch.
    let b = args[0];
    let lb = thunk::scratch32(cpu, 12);
    w32(cpu, lb, r16(cpu, b));
    w32(cpu, lb + 4, r32(cpu, b + 2));
    w32(cpu, lb + 8, sx(r16(cpu, b + 6)));
    go_at(cpu, lb, "CreateBrushIndirect", &[lb], Vec::new())
}

fn create_pen_indirect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // LOGPEN16: style, width (a POINT16), color.
    let p = args[0];
    let lp = thunk::scratch32(cpu, 16);
    w32(cpu, lp, r16(cpu, p));
    w32(cpu, lp + 4, sx(r16(cpu, p + 2)));
    w32(cpu, lp + 8, sx(r16(cpu, p + 4)));
    w32(cpu, lp + 12, r32(cpu, p + 6));
    go_at(cpu, lp, "CreatePenIndirect", &[lp], Vec::new())
}

/// A LOGFONT16 at `lf16` as a LOGFONTA at `lf`.
fn log_font32(cpu: &mut Cpu, lf16: u32, lf: u32) {
    for i in 0..5 {
        let v = sx(r16(cpu, lf16 + 2 * i));
        w32(cpu, lf + 4 * i, v);
    }
    let rest = super::peek(cpu, lf16 + 10, 40).unwrap_or(vec![0; 40]);
    super::poke(cpu, lf + 20, &rest);
}

/// A LOGFONTA at `lf` as a LOGFONT16 at `lf16`, `max` bytes of it.
fn log_font16(cpu: &mut Cpu, lf: u32, lf16: u32, max: u32) -> u32 {
    let mut b = Vec::new();
    for i in 0..5 {
        b.extend_from_slice(&(r32(cpu, lf + 4 * i) as u16).to_le_bytes());
    }
    b.extend(super::peek(cpu, lf + 20, 40).unwrap_or(vec![0; 40]));
    write_max(cpu, lf16, &b, max)
}

/// Write `bytes` at `at`, at most `max` of them: how many.
fn write_max(cpu: &mut Cpu, at: u32, bytes: &[u8], max: u32) -> u32 {
    let n = bytes.len().min(max as usize);
    super::poke(cpu, at, &bytes[..n]);
    n as u32
}

fn create_font_indirect(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let lf = thunk::scratch32(cpu, 60);
    log_font32(cpu, args[0], lf);
    go_at(cpu, lf, "CreateFontIndirectA", &[lf], Vec::new())
}

/// GetObject: GDI32's into 128 bytes, then the structure it wrote (told
/// by its size) as the 16-bit one. A bitmap's fills the size the program
/// gives, so a negative one, or one past the end of the buffer's segment,
/// ends the program (Windows 98 SE, fixtures/probe-win16-dib-object,
/// which tries a monochrome bitmap and doesn't show that it is by a
/// general protection fault, as here). Those sizes aren't measured for
/// the other objects, which get their structure alone.
fn get_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let to = super::linear(cpu, args[2]);
    let room = super::segment_room(cpu, args[2]);
    let past = (args[1] as i32) < 0 || args[1] > room;
    if past && to != 0 && crate::win32::gdi32::gdi(cpu).bitmap(args[0]).is_some() {
        let ctx = crate::dpmi::Context::of(cpu);
        super::task::fault(cpu, 13, Some(0), ctx);
        return None;
    }
    let max = args[1].min(room);
    let buf = thunk::scratch32(cpu, 128);
    go_at(
        cpu,
        buf,
        "GetObjectA",
        &[args[0], 128, buf],
        vec![P_OBJECT, buf, to, max, args[0]],
    )
}

/// GDI32's GetObject wrote `size` bytes for the object `handle` at `buf`:
/// as the 16-bit structure at `to`, `max` bytes of it at most. How many:
/// 0 without a buffer, and for a bitmap `max` when the structure is
/// shorter, with zeros after it (Windows 98 SE,
/// fixtures/probe-win16-dib-object).
fn object16(cpu: &mut Cpu, size: u32, buf: u32, to: u32, max: u32, handle: u32) -> u32 {
    if to == 0 {
        return 0;
    }
    let mut b = Vec::new();
    match size {
        // LOGPEN.
        16 => {
            b.extend_from_slice(&(r32(cpu, buf) as u16).to_le_bytes());
            b.extend_from_slice(&(r32(cpu, buf + 4) as u16).to_le_bytes());
            b.extend_from_slice(&(r32(cpu, buf + 8) as u16).to_le_bytes());
            b.extend_from_slice(&r32(cpu, buf + 12).to_le_bytes());
        }
        // LOGBRUSH.
        12 => {
            b.extend_from_slice(&(r32(cpu, buf) as u16).to_le_bytes());
            b.extend_from_slice(&r32(cpu, buf + 4).to_le_bytes());
            b.extend_from_slice(&(r32(cpu, buf + 8) as u16).to_le_bytes());
        }
        // BITMAP: the bits' pointer isn't one 16-bit code can use.
        24 => {
            b = bitmap16(cpu, buf, 0);
            b.resize(b.len().max(max as usize), 0);
        }
        // DIBSECTION, as Windows 98 SE gives it: the 16-bit BITMAP with
        // the 16:16 pointer to the bits, the BITMAPINFOHEADER, the masks
        // of a BI_BITFIELDS one, and zeros.
        84 => {
            const BI_BITFIELDS: u32 = 3;
            let bits = super::misc::wing_bits(cpu, handle);
            b = bitmap16(cpu, buf, bits);
            b.extend(super::peek(cpu, buf + 24, 40).unwrap_or(vec![0; 40]));
            if r32(cpu, buf + 24 + 16) == BI_BITFIELDS {
                b.extend(super::peek(cpu, buf + 64, 12).unwrap_or(vec![0; 12]));
            }
            b.resize(b.len().max(max as usize), 0);
        }
        // LOGFONTA, to the end of its face name.
        60 => {
            let face = super::peek(cpu, buf + 28, 32).unwrap_or_default();
            let len = face.iter().position(|&c| c == 0).unwrap_or(31) as u32;
            return log_font16(cpu, buf, to, max.min(18 + len + 1));
        }
        // A palette's count of entries, and the rest as they are.
        _ => {
            b = super::peek(cpu, buf, size.min(128) as usize).unwrap_or_default();
        }
    }
    write_max(cpu, to, &b, max)
}

/// The 32-bit BITMAP at `buf` as a 16-bit one, with `bits` for its bits.
fn bitmap16(cpu: &mut Cpu, buf: u32, bits: u32) -> Vec<u8> {
    let mut b = Vec::new();
    for i in 0..4 {
        b.extend_from_slice(&(r32(cpu, buf + 4 * i) as u16).to_le_bytes());
    }
    let planes = super::peek(cpu, buf + 16, 4).unwrap_or(vec![0; 4]);
    b.extend_from_slice(&[planes[0], planes[2]]);
    b.extend_from_slice(&bits.to_le_bytes());
    b
}

/// GetBitmapBits's and SetBitmapBits's count as GDI32's take it: a
/// negative one means all the bits in a Win16 program, where in a Win32
/// one it is an error (fixtures/probe-dib-to-16bit, `Win16 count -1`).
fn bits_count(count: u32) -> u32 {
    if (count as i32) < 0 {
        i32::MAX as u32
    } else {
        count
    }
}

fn get_bitmap_bits(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    go(cpu, "GetBitmapBits", &[args[0], bits_count(args[1]), args[2]])
}

fn set_bitmap_bits(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    go(cpu, "SetBitmapBits", &[args[0], bits_count(args[1]), args[2]])
}

fn get_text_metrics(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let tm = thunk::scratch32(cpu, 56);
    go_at(
        cpu,
        tm,
        "GetTextMetricsA",
        &[args[0], tm],
        vec![P_TEXTMETRIC, tm, args[1]],
    )
}

/// GetOutlineTextMetrics(hdc, size, metrics): the bytes that the
/// structure and its names take without a buffer; with one, as many of
/// them as `size` says and TRUE. 0 for a raster font.
fn get_outline_text_metrics(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(otm) = font::outline_text_metric16(cpu, args[0]) else {
        return Some(0);
    };
    if args[2] == 0 {
        return Some(otm.len() as u32);
    }
    let n = otm.len().min(args[1] as u16 as usize);
    super::poke(cpu, args[2], &otm[..n]);
    Some(1)
}

/// GetFontData(hdc, table, offset, buffer, size), as GDI32's
/// (`font::get_font_data`), but a size of 0 with a buffer copies nothing
/// and gives 0 (fixtures/probe-rasterizer-caps).
fn get_font_data(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[3] == 0 || args[4] != 0 {
        return go(cpu, "GetFontData", args);
    }
    let top = thunk::scratch32(cpu, 0);
    go_at(cpu, top, "GetFontData", args, vec![P_NO_DATA])
}

/// GetCharABCWidths(hdc, first, last, widths): FALSE for a raster font.
fn get_char_abc_widths(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let Some(widths) = font::abc_widths(cpu, args[0], args[1], args[2]) else {
        return Some(0);
    };
    if args[3] == 0 {
        return Some(0);
    }
    let words = widths.into_iter().flatten();
    let bytes: Vec<u8> = words.flat_map(|w| (w as i16).to_le_bytes()).collect();
    super::poke(cpu, args[3], &bytes);
    Some(1)
}

/// GetGlyphOutline(hdc, char, format, metrics, size, buffer, matrix), as
/// GDI32's (`font::get_glyph_outline`): the metrics in words, and only the
/// identity matrix.
fn get_glyph_outline(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    const GDI_ERROR: u32 = u32::MAX;
    const GGO_METRICS: u32 = 0;
    const IDENTITY: [u8; 16] = [0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0];
    let &[hdc, ch, format, metrics, size, buffer, matrix] = args else {
        unreachable!()
    };
    if metrics == 0 || matrix == 0 || super::peek_upto(cpu, matrix, 16) != IDENTITY {
        return Some(GDI_ERROR);
    }
    let Some((box_and_cell, bits)) = font::glyph_outline(cpu, hdc, ch, format) else {
        return Some(GDI_ERROR);
    };
    let words = box_and_cell.into_iter().chain([0]);
    let bytes: Vec<u8> = words.flat_map(|w| (w as i16).to_le_bytes()).collect();
    super::poke(cpu, metrics, &bytes);
    if format & !font::GGO_GLYPH_INDEX == GGO_METRICS {
        return Some(0);
    }
    if buffer != 0 && size as usize >= bits.len() {
        super::poke(cpu, buffer, &bits);
    }
    Some(bits.len() as u32)
}

/// GetKerningPairs(hdc, count, pairs): how many there are without a
/// buffer, and with one how many it got.
fn get_kerning_pairs(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (all, pairs) = font::kerning_pairs16(cpu, args[0], args[1] as usize);
    if args[2] == 0 {
        return Some(if args[1] == 0 { all as u32 } else { 0 });
    }
    let bytes: Vec<u8> = (pairs.iter())
        .flat_map(|&(l, r, amount)| {
            let [low, high] = (amount as i16).to_le_bytes();
            [l, 0, r, 0, low, high]
        })
        .collect();
    super::poke(cpu, args[2], &bytes);
    Some(pairs.len() as u32)
}

/// TEXTMETRICA at `tm` as the 16-bit TEXTMETRIC at `tm16`, whose fields
/// are in another order: the first eight as words, the bytes (italic,
/// underlined, struck out, then the characters), then the overhang and
/// the aspects.
fn text_metric16(cpu: &mut Cpu, tm: u32, tm16: u32) {
    let b = text_metric16_bytes(cpu, tm);
    super::poke(cpu, tm16, &b);
}

fn text_metric16_bytes(cpu: &Cpu, tm: u32) -> Vec<u8> {
    let mut b = Vec::new();
    for i in 0..8 {
        b.extend_from_slice(&(r32(cpu, tm + 4 * i) as u16).to_le_bytes());
    }
    // First, last, default and break characters, italic, underlined,
    // struck out, pitch and family, character set.
    let c = super::peek(cpu, tm + 44, 9).unwrap_or(vec![0; 9]);
    b.extend_from_slice(&[c[4], c[5], c[6], c[0], c[1], c[2], c[3], c[7], c[8]]);
    for i in 8..11 {
        b.extend_from_slice(&(r32(cpu, tm + 4 * i) as u16).to_le_bytes());
    }
    b
}

fn get_char_width(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let n = args[2].saturating_sub(args[1]).saturating_add(1).min(0x100);
    let buf = thunk::scratch32(cpu, 4 * n);
    go_at(
        cpu,
        buf,
        "GetCharWidthA",
        &[args[0], args[1], args[1] + n - 1, buf],
        vec![P_WORDS, buf, args[3], n],
    )
}

/// ExtTextOut(hdc, x, y, options, RECT16 *, string, count, INT16 *dx):
/// the rectangle and the widths widened.
fn ext_text_out(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let count = args[6].min(0x1000);
    let has_dx = args[7] != 0;
    let at = thunk::scratch32(cpu, 16 + if has_dx { 4 * count } else { 0 });
    let rect = if args[4] != 0 {
        for i in 0..4 {
            let v = sx(r16(cpu, args[4] + 2 * i));
            w32(cpu, at + 4 * i, v);
        }
        at
    } else {
        0
    };
    let dx = if has_dx {
        for i in 0..count {
            let v = sx(r16(cpu, args[7] + 2 * i));
            w32(cpu, at + 16 + 4 * i, v);
        }
        at + 16
    } else {
        0
    };
    let string = super::linear(cpu, args[5]);
    go_at(
        cpu,
        at,
        "ExtTextOutA",
        &[args[0], args[1], args[2], args[3], rect, string, count, dx],
        Vec::new(),
    )
}

/// Win16 GDI.462 numbers its objects differently from GetObjectType.
/// See the display, memory and driver controls in probe-win16-dib-driver.
fn is_gdi_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    use crate::win32::gdi32::{Kind, dc, gdi};

    let Some(obj) = gdi(cpu).get(args[0]) else {
        return Some(0);
    };
    Some(match &obj.kind {
        Kind::Font { .. } => 3,
        Kind::Palette { .. } => 4,
        Kind::Bitmap { .. } => 5,
        Kind::Region { .. } => 6,
        Kind::Dc { dc } if dc.kind == dc::INFO => 8,
        Kind::Dc { dc } if matches!(dc.kind, dc::DISPLAY | dc::MEMORY | dc::WINDOW) => 7,
        _ => obj.type_of(),
    })
}

fn create_dc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    create_context(cpu, args, false)
}

fn create_ic(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    create_context(cpu, args, true)
}

/// For the display and the printer use GDI32. The 16-bit DEVMODE is
/// shorter, but its fields up to dmOrientation, all the printer reads,
/// are where DEVMODEA has them. DIB and DIRDIB drivers supplied by a
/// program take a packed bitmap in the fourth argument.
fn create_context(cpu: &mut Cpu, args: &[u32], info: bool) -> Option<u32> {
    let bitmap = super::linear(cpu, args[3]);
    let file = if args[0] != 0 && bitmap != 0 {
        let name = crate::win32::user32::string_at(cpu, args[0])?;
        if name.eq_ignore_ascii_case("DIB") {
            Some("DIB.DRV")
        } else if name.eq_ignore_ascii_case("DIRDIB") {
            Some("DIRDIB.DRV")
        } else {
            None
        }
    } else {
        None
    };
    let Some(file) = file else {
        let device = super::linear(cpu, args[1]);
        let output = super::linear(cpu, args[2]);
        return go(
            cpu,
            if info { "CreateICA" } else { "CreateDCA" },
            &[args[0], device, output, bitmap],
        );
    };
    let mut inits = Vec::new();
    let Some(driver) = load_packed_driver(cpu, file, &mut inits) else {
        return Some(0);
    };
    let packed = [
        u32::from(driver),
        args[1],
        args[2],
        args[3],
        u32::from(info),
        u32::from(file == "DIRDIB.DRV"),
    ];
    let mut resume = Context::of(cpu);
    if inits.is_empty() {
        return query_packed_driver(cpu, &packed, resume);
    }
    let mut data = packed.to_vec();
    data.push(0);
    data.extend(
        inits
            .iter()
            .map(|&i| u32::from(cpu.bus.win32.win16.modules[i].handle)),
    );
    then_packed_driver(cpu, 1, &data, &mut resume)
}

/// Run ordinary library initialization before the device is used.
pub(super) fn then_packed_driver(
    cpu: &mut Cpu,
    initialized: u32,
    data: &[u32],
    resume: &mut Context,
) -> Option<u32> {
    let (packed, rest) = data.split_first_chunk::<6>()?;
    let (_, remaining) = rest.split_first()?;
    if initialized as u16 == 0 {
        super::module::release(cpu, packed[0] as u16);
        return Some(0);
    }
    if let Some((&library, later)) = remaining.split_first() {
        let mut next = packed.to_vec();
        next.push(library);
        next.extend_from_slice(later);
        super::task::call_lib_init(
            cpu,
            library as u16,
            *resume,
            super::thunk::THEN_PACKED_DRIVER,
            next,
        );
        return None;
    }
    query_packed_driver(cpu, packed, *resume)
}

/// A rejecting LibMain calls WEP only when it is the driver's own.
pub(super) fn packed_lib_main_failed(
    cpu: &mut Cpu,
    data: &[u32],
    resume: &Context,
) -> Option<u32> {
    let &[driver, _, _, _, _, _, initializing, ..] = data else {
        return Some(0);
    };
    if initializing == driver {
        return reject_packed_driver(cpu, driver as u16, *resume);
    }
    super::module::release(cpu, driver as u16);
    Some(0)
}

/// Ask the packed driver for its GDIINFO. The actual drawing is
/// provided by the packed bitmap context in GDI.
fn query_packed_driver(cpu: &mut Cpu, data: &[u32; 6], resume: Context) -> Option<u32> {
    use super::{global, module};
    use rust_dos_ne as ne;

    let [driver, device, output, bitmap, info, _] = *data;
    let driver = driver as u16;
    let entry = super::module_index(cpu, driver).and_then(|index| {
        let m = &cpu.bus.win32.win16.modules[index];
        let image = ne::Module::parse(&m.file).ok()?;
        if m.name != "DIB" || !image.is_dll() {
            return None;
        }
        for name in ["ENABLE", "DISABLE", "BITBLT", "PIXEL"] {
            if !matches!(
                image.ordinal_of(name).and_then(|ordinal| image.entry(ordinal)),
                Some(ne::Entry::Code { .. })
            ) {
                return None;
            }
        }
        let target = module::entry_point(cpu, driver, image.ordinal_of("ENABLE")?);
        (target != 0).then(|| (target, global::handle_to_sel(m.dgroup)))
    });
    let Some((target, ds)) = entry else {
        module::release(cpu, driver);
        return Some(0);
    };

    let (ss, sp) = thunk::stack16_for(cpu, &resume);
    // Leave room for GDIINFO and the words pushed by the callback.
    let Some(buffer) = sp.checked_sub(110).filter(|&buffer| buffer >= 22) else {
        module::release(cpu, driver);
        return Some(0);
    };
    let at = super::lin(cpu, ss, buffer);
    if at == 0 || !super::poke(cpu, at, &[0; 110]) {
        module::release(cpu, driver);
        return Some(0);
    }
    let style = if info != 0 { 0x8001 } else { 1 };
    let args = [
        ss,
        buffer,
        style,
        (device >> 16) as u16,
        device as u16,
        (output >> 16) as u16,
        output as u16,
        (bitmap >> 16) as u16,
        bitmap as u16,
    ];
    thunk::call16_at(
        cpu,
        target,
        &args,
        ds,
        resume,
        thunk::THEN_PACKED_ENABLE,
        data.to_vec(),
        (ss, buffer),
    );
    None
}

pub(super) fn then_packed_enable(
    cpu: &mut Cpu,
    accepted: u32,
    data: &[u32],
    _: &mut Context,
) -> Option<u32> {
    use crate::win32::gdi32::{bitmap, dc};

    let &[driver, _, _, dib, info, dirdib] = data else {
        return Some(0);
    };
    let driver = driver as u16;
    let hdc = if accepted as u16 == 0 {
        0
    } else {
        let dib = super::linear(cpu, dib);
        bitmap::packed_dc(cpu, dib, info != 0, driver)
    };
    if hdc == 0 || dc::share_packed_driver(cpu, hdc, dirdib != 0) {
        super::module::release(cpu, driver);
    }
    Some(hdc)
}

/// Keep CreateDC's zero return while freeing the module and running WEP.
fn reject_packed_driver(cpu: &mut Cpu, driver: u16, mut resume: Context) -> Option<u32> {
    let free_library = super::builtin::find("KERNEL")
        .and_then(|kernel| super::builtin::stub_address(cpu, kernel, "FreeLibrary"));
    let Some(free_library) = free_library else {
        super::module::release(cpu, driver);
        return Some(0);
    };
    thunk::set_ax(&mut resume, 0);
    thunk::call16(
        cpu,
        free_library,
        &[driver],
        0,
        resume,
        thunk::THEN_KEEP,
        Vec::new(),
    );
    None
}

/// Resolve the requested packed device, retaining a module reference.
/// The supplied driver can already be loaded from a private directory.
fn load_packed_driver(cpu: &mut Cpu, file: &str, inits: &mut Vec<usize>) -> Option<u16> {
    use super::module;

    let dir = module::task_dir(cpu);
    let index = module::load(cpu, file, &dir, inits).ok()?;
    let m = &cpu.bus.win32.win16.modules[index];
    let handle = m.handle;
    // A live DIRDIB context can supply DIB by its resident name
    // even when DIB.DRV is absent (the coexistence probe). DIRDIB
    // still looks up its own filename when DIB was loaded first.
    if module::loaded_from(m, file) || (file == "DIB.DRV" && module::loaded_from(m, "DIRDIB.DRV"))
    {
        return Some(handle);
    }
    module::release(cpu, handle);
    None
}

fn delete_dc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    delete_context(cpu, args, "DeleteDC")
}

fn delete_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    delete_context(cpu, args, "DeleteObject")
}

fn delete_context(cpu: &mut Cpu, args: &[u32], call: &str) -> Option<u32> {
    use crate::win32::gdi32::dc;

    let hdc = args[0];
    let Some(driver) = dc::take_packed_driver(cpu, hdc) else {
        return go(cpu, call, args);
    };
    dc::delete(cpu, hdc, call);
    if driver == 0 {
        return Some(1);
    }
    super::freed::free_library(cpu, driver)
}

/// ResetDC(hdc, devmode): a printer DC takes the DEVMODE's orientation;
/// any other stays as it is.
fn reset_dc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if print::is_printer_dc(cpu, args[0]) {
        return Some(print::reset(cpu, args[0], args[1]));
    }
    Some(args[0])
}

/// StartDoc(hdc, docinfo): DOCINFO's size, then 16:16 pointers to the
/// document's name and the output file. Any DC but the printer's
/// fails, as before there was one.
fn start_doc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let hdc = args[0];
    if !print::is_printer_dc(cpu, hdc) {
        return Some(0xFFFF);
    }
    let info = super::linear(cpu, args[1]);
    let string = |cpu: &mut Cpu, segptr: u32| {
        let at = super::linear(cpu, segptr);
        (at != 0).then(|| crate::win32::user32::string_at(cpu, at)).flatten()
    };
    let (name, output) = if info != 0 && cpu.bus.guest_probe(info, 10, false) {
        let name = cpu.bus.guest_read_32(info + 2);
        let output = cpu.bus.guest_read_32(info + 6);
        (string(cpu, name), string(cpu, output))
    } else {
        (None, None)
    };
    Some(print::start_doc(cpu, hdc, name, output))
}

/// Escape's SETABORTPROC.
const SETABORTPROC: u16 = 9;

/// An abort procedure's arguments: (hdc, error), two words, and its BOOL
/// back in AX only (bit 16), so that DX doesn't turn a FALSE into TRUE.
const ABORT_PROC: u32 = 2 | 0x1_0000;

/// SetAbortProc(hdc, proc): the printer's DC keeps the procedure's
/// 32-bit slot, which GDI32's EndPage calls; any other returns 1 as
/// before.
fn set_abort_proc(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if !print::is_printer_dc(cpu, args[0]) {
        return Some(1);
    }
    let proc_ = thunk::proc32(cpu, args[1], KIND_PLAIN, ABORT_PROC);
    Some(print::set_abort_proc(cpu, args[0], proc_))
}

fn get_cur_log_font(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // OBJ_FONT.
    go(cpu, "GetCurrentObject", &[args[0], 6])
}

/// IsDCCurrentPalette(hdc), undocumented: TRUE when the DC's palette is
/// the one last selected in the foreground. Video for Windows 1.1's
/// DrawDib (MSVIDEO.DLL) asks it on a 256-colour display: when TRUE it
/// takes the palette's indices as the system palette's, else it maps
/// each index through GetSystemPaletteEntries and GetNearestColor.
fn is_dc_current_palette(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let current = crate::win32::gdi32::palette::is_dc_current_palette(cpu, args[0]);
    Some(current as u32)
}

/// GDISelectPalette(hdc, hpal, wBkg), which USER's SelectPalette calls:
/// with wBkg FALSE the palette becomes the foreground one, whatever the
/// display and the DC's window (`palette::gdi_select_palette`).
fn gdi_select_palette(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let background = args[2] & 0xFFFF != 0;
    crate::win32::gdi32::palette::gdi_select_palette(cpu, args[0], args[1], background)
}

/// RealizeDefaultPalette(hdc), GDI.365, which USER calls when no window
/// keeps a palette in the foreground: on a palette device DEFAULT_PALETTE
/// becomes the foreground palette (`palette::realize_default`).
fn realize_default_palette(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    use crate::win32::gdi32::palette;
    Some(palette::realize_default_palette(cpu, args[0]))
}

/// The path of the file of the module whose handle, or instance, a font
/// call was given in the low word of its file's name.
fn font_module(cpu: &Cpu, name: u32) -> Option<String> {
    let index = super::module_index(cpu, name as u16)?;
    Some(super::module_path(cpu, index).to_string())
}

/// AddFontResource(file, or the handle of a module in the low word):
/// Chessmaster 4000 Turbo loads its .FON files with LoadLibrary and adds
/// them by their handles. GDI holds the module of a file it added, so the
/// module stays after the program's FreeLibrary until RemoveFontResource
/// (fixtures/probe-font-module). GDI loads the module of a file added by
/// its name too, which isn't done here.
fn add_font_resource(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let before = font::files_added(cpu);
    let count = if args[0] >> 16 == 0 {
        match font_module(cpu, args[0]) {
            Some(path) => font::add_module_fonts(cpu, &path),
            None => 0,
        }
    } else {
        let at = super::linear(cpu, args[0]);
        font::add_font_resource(cpu, &[at])?
    };
    if font::files_added(cpu) > before {
        font::hold_module(cpu);
    }
    Some(count)
}

/// RemoveFontResource(file, or the handle of a module in the low word),
/// whichever of the two the file was added with.
fn remove_font_resource(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if args[0] >> 16 == 0 {
        let path = font_module(cpu, args[0]);
        return Some(path.is_some_and(|p| font::remove_module_fonts(cpu, &p)) as u32);
    }
    let at = super::linear(cpu, args[0]);
    font::remove_font_resource(cpu, &[at])
}

/// CreateDIBPatternBrush(global block, usage): the packed DIB in the
/// block, which GDI32's function takes as it is.
fn create_dib_pattern_brush(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let sel = super::global::handle_to_sel(args[0] as u16);
    let at = super::lin(cpu, sel, 0);
    if at == 0 {
        return Some(0);
    }
    // The 32-bit function locks an HGLOBAL; a flat pointer is one that
    // locks to itself.
    go(cpu, "CreateDIBPatternBrush", &[at, args[1]])
}

/// Escape(hdc, code, len, input, output): the printer's escapes, with
/// its 16:16 pointers and 16-bit numbers, or GDI32's for any other DC,
/// which answers the queries Windows 3.1 programs ask for the display.
fn escape(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if print::is_printer_dc(cpu, args[0]) {
        let caller = print::Caller::Win16;
        let (code, len) = (args[1] as u16, args[2] & 0xFFFF);
        // SETABORTPROC: the procedure itself is the input.
        let input = if code == SETABORTPROC {
            thunk::proc32(cpu, args[3], KIND_PLAIN, ABORT_PROC)
        } else {
            args[3]
        };
        return match print::escape(cpu, caller, args[0], code, len, input, args[4]) {
            print::Escaped::Value(v) => Some(v),
            print::Escaped::EndPage => go(cpu, "EndPage", &[args[0]]),
            print::Escaped::EndDoc => go(cpu, "EndDoc", &[args[0]]),
        };
    }
    let (input, output) = (super::linear(cpu, args[3]), super::linear(cpu, args[4]));
    go(cpu, "Escape", &[args[0], args[1], args[2], input, output])
}

fn mul_div(_: &mut Cpu, args: &[u32]) -> Option<u32> {
    let (a, b, c) = (
        args[0] as i32 as i64,
        args[1] as i32 as i64,
        args[2] as i32 as i64,
    );
    if c == 0 {
        return Some(0x8000);
    }
    // Rounded as Windows rounds, half away from zero.
    let p = a * b;
    let q = if (p < 0) != (c < 0) {
        (p - c / 2) / c
    } else {
        (p + c / 2) / c
    };
    if !(-32768..=32767).contains(&q) {
        return Some(0x8000);
    }
    Some(q as u16 as u32)
}

/// LineDDA's callback: (x, y, lParam).
const LINE_DDA_PROC: u32 = 3 | 0b100 << 8;

fn line_dda(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let proc = thunk::proc32(cpu, args[4], KIND_PLAIN, LINE_DDA_PROC);
    go(
        cpu,
        "LineDDA",
        &[args[0], args[1], args[2], args[3], proc, args[5]],
    )
}

/// EnumObjects' callback: (LOGPEN or LOGBRUSH, lParam). Windows 3.1
/// programs ask it for the pens and brushes there are to choose from;
/// none are listed.
fn enum_objects(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    cpu.bus.log_string("[W16] EnumObjects lists no objects");
    Some(0)
}

/// EnumFonts(hdc, face, proc, data): GDI32's, the procedure called
/// through a thunk that gives it 16-bit LOGFONTs and TEXTMETRICs.
fn enum_fonts(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let proc = thunk::proc32(cpu, args[2], KIND_FONTENUM, 0);
    go(cpu, "EnumFontsA", &[args[0], args[1], proc, args[3]])
}

fn enum_font_families(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let proc = thunk::proc32(cpu, args[2], KIND_FONTENUM, 0);
    go(cpu, "EnumFontFamiliesA", &[args[0], args[1], proc, args[3]])
}

/// Bytes of a 16-bit LOGFONT, and of a NEWTEXTMETRIC.
const LOGFONT16: u16 = 50;
const NEWTEXTMETRIC16: u16 = 41;
/// Bytes of ENUMLOGFONT's elfFullName and elfStyle.
const ENUM_NAMES: u16 = 64 + 32;
const TRUETYPE_FONTTYPE: u32 = 4;

/// A font enumeration procedure's thunk was called with (LOGFONTA *,
/// TEXTMETRICA *, type, data): the 16-bit procedure gets copies of the
/// structures below its stack, a TrueType font's TEXTMETRIC a
/// NEWTEXTMETRIC, and returns an int.
pub fn call_font_enum16(cpu: &mut Cpu, t: &super::Thunk) {
    let esp = cpu.esp();
    let ret = r32(cpu, esp);
    let (lf, tm, kind, data) = (
        r32(cpu, esp + 4),
        r32(cpu, esp + 8),
        r32(cpu, esp + 12),
        r32(cpu, esp + 16),
    );
    let mut resume = Context::of(cpu);
    resume.eip = ret;
    resume.gpr[thunk::ESP] = esp + 20;
    let (ss, sp) = thunk::stack16_for(cpu, &resume);
    let tm_at = sp.wrapping_sub(NEWTEXTMETRIC16 + 1) & !1;
    // An ENUMLOGFONT16, which EnumFontFamilies' procedures read: the
    // LOGFONT, then the full name and style that GDI32 gives after its
    // LOGFONTA. EnumFonts' procedures read only the LOGFONT.
    let lf_at = tm_at.wrapping_sub(LOGFONT16 + ENUM_NAMES);
    let lf16 = super::lin(cpu, ss, lf_at);
    log_font16(cpu, lf, lf16, LOGFONT16 as u32);
    let names = super::peek(cpu, lf + 60, ENUM_NAMES as usize);
    super::poke(
        cpu,
        lf16 + LOGFONT16 as u32,
        &names.unwrap_or(vec![0; ENUM_NAMES as usize]),
    );
    let mut b = text_metric16_bytes(cpu, tm);
    if kind & TRUETYPE_FONTTYPE != 0 {
        // ntmFlags, then ntmSizeEM, ntmCellHeight and ntmAvgWidth.
        b.extend_from_slice(&r32(cpu, tm + 56).to_le_bytes());
        for i in 0..3 {
            b.extend_from_slice(&(r32(cpu, tm + 60 + 4 * i) as u16).to_le_bytes());
        }
    }
    let tm16 = super::lin(cpu, ss, tm_at);
    super::poke(cpu, tm16, &b);
    let args = [
        ss,
        lf_at,
        ss,
        tm_at,
        kind as u16,
        (data >> 16) as u16,
        data as u16,
    ];
    // An int: what it returns is sign-extended.
    let then = vec![KIND_FONTENUM as u32, 0x1_0000];
    thunk::call16_at(
        cpu,
        t.target,
        &args,
        0,
        resume,
        thunk::THEN_PROC,
        then,
        (ss, lf_at),
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::win16::flat::tests::alias_machine;
    use crate::win32::gdi32::{Kind, add};

    #[test]
    fn win16_metafile_alias_takes_priority_over_a_gdi32_metafile() {
        let cpu = &mut *alias_machine();
        let data: Vec<u8> = [
            1u16, 9, 0x300, 19, 0, 0, 7, 0, 0, // WMF header
            7, 0, 0x041f, 0xff, 0, 4, 3, // SetPixel(3, 4, red)
            3, 0, 0, // EOF
        ]
        .into_iter()
        .flat_map(u16::to_le_bytes)
        .collect();
        let base = 0x1_0000;
        cpu.bus.guest_write_bytes(base, &data);
        let memory =
            global::create_block(cpu, global::GMEM_MOVEABLE, base, data.len() as u32, 0, false, true)
                .unwrap();
        let alias = u32::from((memory & !7) | 4);
        assert_eq!(meta_file_bits(cpu, &[alias & !4]), Some(0));
        cpu.bus.guest_write_bytes(base + 4, &0xffffu16.to_le_bytes());
        assert_eq!(meta_file_bits(cpu, &[alias]), Some(0));
        cpu.bus.guest_write_bytes(base + 4, &0x0300u16.to_le_bytes());
        assert_eq!(meta_file_bits(cpu, &[alias]), Some(alias));

        loop {
            let handle = add(cpu, Kind::MetaFile { data: Vec::new() });
            assert!(handle != 0 && handle <= alias);
            if handle == alias {
                break;
            }
        }

        let recorder = record::create_meta_file(cpu, &[0]).unwrap();
        assert_eq!(play_meta_file(cpu, &[recorder, alias]), Some(1));
        let copy = record::close_meta_file(cpu, &[recorder]).unwrap();
        let Kind::MetaFile { data } = &gdi(cpu).get(copy).unwrap().kind else {
            panic!("recording did not produce a metafile");
        };
        assert_eq!(metafile::records(data), [(0x041f, vec![0xff, 0, 4, 3])]);

        assert_eq!(delete_meta_file(cpu, &[alias]), Some(1));
        assert!(global::get(cpu, memory).is_none());
        assert!(gdi(cpu).get(alias).is_some());
        // After the block is freed, the same number finds the GDI32 file.
        assert_eq!(delete_meta_file(cpu, &[alias]), Some(1));
        assert!(gdi(cpu).get(alias).is_none());
    }
}
