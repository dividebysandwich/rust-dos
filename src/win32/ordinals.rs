//! The ordinals Windows 98 SE's DLLs export their functions under, which
//! the tables of the built-in DLLs (`Api::ordinal`, `Var::ordinal`) give
//! theirs, and the tests that hold the tables to them. A program may
//! import a function by its ordinal alone, and copy protections such as
//! SafeDisc import KERNEL32's functions that have no name (VxDCall0 at 1,
//! LoadLibrary16 at 35) that way, so the numbers have to be Windows' own.
//!
//! `ordinals/<dll>.txt` lists the exports of the DLL as Windows 98 SE has
//! it, made by `tools/win98_ordinals.py` from the DLLs on its CD (DirectX
//! 6.1's DDRAW, DSOUND, DINPUT, D3DXOF and DirectMusic): a line an
//! export, its ordinal and its name, or "-" for one exported by ordinal
//! only.
//!
//! D3DRM's list is DirectX 5's D3DRM.DLL (4.05.00.0155), from a game's
//! CD: Windows 98 SE's is in an LZX cabinet that wasn't unpacked when
//! the DLL was added. DirectX 3's lists the same 21 exports under the
//! same ordinals, numbered in the order of their names. OLESVR32's list
//! is what a probe of ours found with GetProcAddress on Windows 98 SE:
//! ordinals 1 to 12 at the addresses of its 12 names, and no other
//! ordinal up to 200.
//!
//! A built-in function's ordinal follows these rules, which the tests
//! check:
//!
//! - One Windows 98 exports by name has the ordinal Windows gives it.
//! - One Windows exports by ordinal only has that ordinal, and its name
//!   too, so a program that asks for it by name still finds it:
//!   COMCTL32's DPA functions, SHELL32's ID list ones and KERNEL32's
//!   VxDCall0 are numbered as Windows numbers them. The lists don't say
//!   which function such an ordinal is, so `BY_ORDINAL_ONLY` names each
//!   one the built-in DLLs have.
//! - Any other, a function Windows 98 doesn't have, goes after the last
//!   of Windows' ordinals, where no program expects one of Windows'.
//!
//! The ordinals are the same under every `windows_version`. Programs
//! usually import by ordinal only what has no name, and that is the same
//! on Windows 95. Some import a function that has one by its ordinal, as
//! GeoSafari Animals does MSVFW32's VideoForWindowsVersion (#2523). The
//! built-in DLLs Windows 98 SE doesn't have (GLIDE2X, GLIDE3X, D3D8,
//! DINPUT8, DPNET, DXDIAGN, WING32) number their functions as the DLLs
//! they stand for do.

use super::stubs::{DLLS, Dll};
use std::collections::HashMap;

/// The DLLs' export lists, by the built-in DLL's name.
static LISTS: &[(&str, &str)] = &[
    ("ADVAPI32.DLL", include_str!("ordinals/advapi32_dll.txt")),
    ("ADVPACK.DLL", include_str!("ordinals/advpack_dll.txt")),
    ("AMSTREAM.DLL", include_str!("ordinals/amstream_dll.txt")),
    ("AVIFIL32.DLL", include_str!("ordinals/avifil32_dll.txt")),
    ("COMCTL32.DLL", include_str!("ordinals/comctl32_dll.txt")),
    ("COMDLG32.DLL", include_str!("ordinals/comdlg32_dll.txt")),
    ("D3DRM.DLL", include_str!("ordinals/d3drm_dll.txt")),
    ("D3DXOF.DLL", include_str!("ordinals/d3dxof_dll.txt")),
    ("DCIMAN32.DLL", include_str!("ordinals/dciman32_dll.txt")),
    ("DDRAW.DLL", include_str!("ordinals/ddraw_dll.txt")),
    ("DINPUT.DLL", include_str!("ordinals/dinput_dll.txt")),
    ("DMBAND.DLL", include_str!("ordinals/dmband_dll.txt")),
    ("DMCOMPOS.DLL", include_str!("ordinals/dmcompos_dll.txt")),
    ("DMIME.DLL", include_str!("ordinals/dmime_dll.txt")),
    ("DMLOADER.DLL", include_str!("ordinals/dmloader_dll.txt")),
    ("DMSTYLE.DLL", include_str!("ordinals/dmstyle_dll.txt")),
    ("DMUSIC.DLL", include_str!("ordinals/dmusic_dll.txt")),
    ("DPLAY.DLL", include_str!("ordinals/dplay_dll.txt")),
    ("DPLAYX.DLL", include_str!("ordinals/dplayx_dll.txt")),
    ("DSOUND.DLL", include_str!("ordinals/dsound_dll.txt")),
    ("GDI32.DLL", include_str!("ordinals/gdi32_dll.txt")),
    ("GLU32.DLL", include_str!("ordinals/glu32_dll.txt")),
    ("IMAGEHLP.DLL", include_str!("ordinals/imagehlp_dll.txt")),
    ("IMM32.DLL", include_str!("ordinals/imm32_dll.txt")),
    ("IPHLPAPI.DLL", include_str!("ordinals/iphlpapi_dll.txt")),
    ("KERNEL32.DLL", include_str!("ordinals/kernel32_dll.txt")),
    ("LZ32.DLL", include_str!("ordinals/lz32_dll.txt")),
    ("MFC42.DLL", include_str!("ordinals/mfc42_dll.txt")),
    ("MPR.DLL", include_str!("ordinals/mpr_dll.txt")),
    ("MSACM32.DLL", include_str!("ordinals/msacm32_dll.txt")),
    ("MSIMG32.DLL", include_str!("ordinals/msimg32_dll.txt")),
    ("MSVCRT.DLL", include_str!("ordinals/msvcrt_dll.txt")),
    ("MSVFW32.DLL", include_str!("ordinals/msvfw32_dll.txt")),
    ("MSXML.DLL", include_str!("ordinals/msxml_dll.txt")),
    ("NETAPI32.DLL", include_str!("ordinals/netapi32_dll.txt")),
    ("NTDLL.DLL", include_str!("ordinals/ntdll_dll.txt")),
    ("OLE32.DLL", include_str!("ordinals/ole32_dll.txt")),
    ("OLEAUT32.DLL", include_str!("ordinals/oleaut32_dll.txt")),
    ("OLEDLG.DLL", include_str!("ordinals/oledlg_dll.txt")),
    ("OLEPRO32.DLL", include_str!("ordinals/olepro32_dll.txt")),
    ("OLESVR32.DLL", include_str!("ordinals/olesvr32_dll.txt")),
    ("OPENGL32.DLL", include_str!("ordinals/opengl32_dll.txt")),
    ("QUARTZ.DLL", include_str!("ordinals/quartz_dll.txt")),
    ("RASAPI32.DLL", include_str!("ordinals/rasapi32_dll.txt")),
    ("RICHED20.DLL", include_str!("ordinals/riched20_dll.txt")),
    ("RICHED32.DLL", include_str!("ordinals/riched32_dll.txt")),
    ("RPCRT4.DLL", include_str!("ordinals/rpcrt4_dll.txt")),
    ("SETUPAPI.DLL", include_str!("ordinals/setupapi_dll.txt")),
    ("SHDOCVW.DLL", include_str!("ordinals/shdocvw_dll.txt")),
    ("SHELL32.DLL", include_str!("ordinals/shell32_dll.txt")),
    ("SHFOLDER.DLL", include_str!("ordinals/shfolder_dll.txt")),
    ("SHLWAPI.DLL", include_str!("ordinals/shlwapi_dll.txt")),
    ("STREAMCI.DLL", include_str!("ordinals/streamci_dll.txt")),
    ("TAPI32.DLL", include_str!("ordinals/tapi32_dll.txt")),
    ("URLMON.DLL", include_str!("ordinals/urlmon_dll.txt")),
    ("CTL3D32.DLL", include_str!("ordinals/ctl3d32_dll.txt")),
    ("USER32.DLL", include_str!("ordinals/user32_dll.txt")),
    ("VERSION.DLL", include_str!("ordinals/version_dll.txt")),
    ("WININET.DLL", include_str!("ordinals/wininet_dll.txt")),
    ("WINMM.DLL", include_str!("ordinals/winmm_dll.txt")),
    ("WINSPOOL.DRV", include_str!("ordinals/winspool_drv.txt")),
    ("WINTRUST.DLL", include_str!("ordinals/wintrust_dll.txt")),
    ("WNASPI32.DLL", include_str!("ordinals/wnaspi32_dll.txt")),
    ("WOW32.DLL", include_str!("ordinals/wow32_dll.txt")),
    ("WS2_32.DLL", include_str!("ordinals/ws2_32_dll.txt")),
    ("WSOCK32.DLL", include_str!("ordinals/wsock32_dll.txt")),
];

/// A DLL's exports on Windows 98 SE.
struct Exports {
    /// The ordinal of each function exported by name.
    named: HashMap<&'static str, u16>,
    /// The ordinals of the functions exported by ordinal only.
    unnamed: Vec<u16>,
    last: u16,
}

impl Exports {
    fn parse(list: &'static str) -> Exports {
        let mut named = HashMap::new();
        let mut unnamed = Vec::new();
        let mut last = 0;
        for line in list.lines() {
            let (ordinal, name) = line.split_once(' ').expect("an ordinal and a name");
            let ordinal: u16 = ordinal.parse().expect("an ordinal");
            last = last.max(ordinal);
            if name == "-" {
                unnamed.push(ordinal);
            } else {
                named.insert(name, ordinal);
            }
        }
        Exports {
            named,
            unnamed,
            last,
        }
    }
}

/// Windows 98 SE's exports of the DLL `dll`, if it has the DLL.
fn win98(dll: &str) -> Option<Exports> {
    let (_, list) = LISTS
        .iter()
        .find(|(name, _)| name.eq_ignore_ascii_case(dll))?;
    Some(Exports::parse(list))
}

/// The exported functions and variables of the built-in DLL `dll`, by
/// name and ordinal.
fn exports(dll: &Dll) -> impl Iterator<Item = (&'static str, u16)> + '_ {
    let apis = dll.apis.iter().map(|a| (a.name, a.ordinal));
    let vars = dll.vars.iter().map(|v| (v.name, v.ordinal));
    apis.chain(vars).filter(|e| e.1 != 0)
}

#[test]
fn every_export_has_windows_98s_ordinal_or_one_after_them() {
    let mut wrong = Vec::new();
    for dll in DLLS {
        let Some(win98) = win98(dll.name) else {
            continue;
        };
        for (name, ordinal) in exports(dll) {
            match win98.named.get(name) {
                Some(&real) if real != ordinal => wrong.push(format!(
                    "{}: {} is #{}, not #{}",
                    dll.name, name, real, ordinal
                )),
                Some(_) => {}
                None if ordinal > win98.last => {}
                None if BY_ORDINAL_ONLY.contains(&(dll.name, name, ordinal)) => {}
                None if win98.unnamed.contains(&ordinal) => wrong.push(format!(
                    "{}: {} is on #{}, which Windows exports without a name: \
                     list it in BY_ORDINAL_ONLY if it is that function",
                    dll.name, name, ordinal
                )),
                None => wrong.push(format!(
                    "{}: {} isn't Windows 98's, so goes after #{}, not at #{}",
                    dll.name, name, win98.last, ordinal
                )),
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn no_two_exports_of_a_dll_share_an_ordinal() {
    for dll in DLLS {
        let mut taken = HashMap::new();
        for (name, ordinal) in exports(dll) {
            if let Some(other) = taken.insert(ordinal, name) {
                panic!("{}: {} and {} are both #{}", dll.name, other, name, ordinal);
            }
        }
    }
}

#[test]
fn every_built_in_dll_windows_98_has_has_its_list() {
    // GLIDE2X and GLIDE3X are 3dfx's, D3D8, DINPUT8 and DPNET DirectX
    // 8's, D3D9 and DXDIAGN DirectX 9's and WING32 WinG's, which games
    // installed: none of them Windows 98 SE's. A DLL added to the
    // built-in ones needs a list made by tools/win98_ordinals.py.
    let others = [
        "GLIDE2X.DLL",
        "GLIDE3X.DLL",
        "D3D8.DLL",
        "D3D9.DLL",
        "DINPUT8.DLL",
        "DPNET.DLL",
        "DXDIAGN.DLL",
        "WING32.DLL",
    ];
    for dll in DLLS {
        let other = others.contains(&dll.name);
        assert_eq!(win98(dll.name).is_some(), !other, "{}", dll.name);
    }
}

/// Every built-in export on an ordinal Windows 98 SE exports without a
/// name: the DLL, the function's name (Wine's, or Windows NT's) and the
/// ordinal. The lists can't tell which function an unnamed ordinal is, so
/// a function goes on one only by being listed here, and a program that
/// imports an ordinal the built-in DLL doesn't have fails to load rather
/// than binding to another function.
const BY_ORDINAL_ONLY: &[(&str, &str, u16)] = &[
    ("MFC42.DLL", "AFX_CLASSINIT_ctor", 266),
    ("MFC42.DLL", "CArchive_ctor", 273),
    ("MFC42.DLL", "CBrush_ctor", 283),
    ("MFC42.DLL", "CClientDC_ctor", 289),
    ("MFC42.DLL", "CCmdTarget_ctor", 290),
    ("MFC42.DLL", "CCommandLineInfo_ctor", 296),
    ("MFC42.DLL", "CDC_ctor", 323),
    ("MFC42.DLL", "CDialog_ctor", 324),
    ("MFC42.DLL", "CDynLinkLibrary_ctor", 342),
    ("MFC42.DLL", "CEvent_ctor", 348),
    ("MFC42.DLL", "CException_ctor", 350),
    ("MFC42.DLL", "CFile_ctor", 353),
    ("MFC42.DLL", "CFile_default_ctor", 354),
    ("MFC42.DLL", "CImageList_ctor", 384),
    ("MFC42.DLL", "CMemFile_ctor", 403),
    ("MFC42.DLL", "CObArray_ctor", 414),
    ("MFC42.DLL", "CObList_ctor", 415),
    ("MFC42.DLL", "CPaintDC_ctor", 470),
    ("MFC42.DLL", "CPen_ctor", 472),
    ("MFC42.DLL", "CPtrList_ctor", 501),
    ("MFC42.DLL", "CSingleLock_ctor", 521),
    ("MFC42.DLL", "CString_copy", 535),
    ("MFC42.DLL", "CString_repeat", 536),
    ("MFC42.DLL", "CString_from_text", 537),
    ("MFC42.DLL", "CString_ctor", 540),
    ("MFC42.DLL", "CStringList_ctor", 542),
    ("MFC42.DLL", "CSyncObject_ctor", 543),
    ("MFC42.DLL", "CUIntArray_ctor", 559),
    ("MFC42.DLL", "CWinApp_ctor", 561),
    ("MFC42.DLL", "CWnd_ctor", 567),
    ("MFC42.DLL", "CArchive_dtor", 603),
    ("MFC42.DLL", "CButton_dtor", 609),
    ("MFC42.DLL", "CClientDC_dtor", 613),
    ("MFC42.DLL", "CComboBox_dtor", 616),
    ("MFC42.DLL", "CCommandLineInfo_dtor", 617),
    ("MFC42.DLL", "CDC_dtor", 640),
    ("MFC42.DLL", "CDialog_dtor", 641),
    ("MFC42.DLL", "CEdit_dtor", 656),
    ("MFC42.DLL", "CEvent_dtor", 663),
    ("MFC42.DLL", "CFile_dtor", 665),
    ("MFC42.DLL", "CImageList_dtor", 686),
    ("MFC42.DLL", "CWnd_dtor", 692),
    ("MFC42.DLL", "CListCtrl_dtor", 693),
    ("MFC42.DLL", "CMemFile_dtor", 703),
    ("MFC42.DLL", "CObArray_dtor", 713),
    ("MFC42.DLL", "CObList_dtor", 715),
    ("MFC42.DLL", "CPaintDC_dtor", 755),
    ("MFC42.DLL", "CPtrList_dtor", 773),
    ("MFC42.DLL", "CRichEditCtrl_dtor", 781),
    ("MFC42.DLL", "CScrollBar_dtor", 783),
    ("MFC42.DLL", "CSpinButtonCtrl_dtor", 793),
    ("MFC42.DLL", "CStatic_dtor", 795),
    ("MFC42.DLL", "CString_dtor", 800),
    ("MFC42.DLL", "CStringList_dtor", 802),
    ("MFC42.DLL", "CSyncObject_dtor", 803),
    ("MFC42.DLL", "CUIntArray_dtor", 812),
    ("MFC42.DLL", "CWinApp_dtor", 815),
    ("MFC42.DLL", "CWnd_base_dtor", 818),
    ("MFC42.DLL", "operator_new", 823),
    ("MFC42.DLL", "operator_delete", 825),
    ("MFC42.DLL", "CString_share", 858),
    ("MFC42.DLL", "CString_assign", 860),
    ("MFC42.DLL", "CArchive_ReadString", 879),
    ("MFC42.DLL", "CArchive_WriteString", 882),
    ("MFC42.DLL", "CString_join", 922),
    ("MFC42.DLL", "CString_join_char", 923),
    ("MFC42.DLL", "CString_concat", 924),
    ("MFC42.DLL", "CString_char_join", 925),
    ("MFC42.DLL", "CString_prefix", 926),
    ("MFC42.DLL", "CString_append", 939),
    ("MFC42.DLL", "CString_append_char", 940),
    ("MFC42.DLL", "CString_append_text", 941),
    ("MFC42.DLL", "CObList_AddHead", 996),
    ("MFC42.DLL", "CPtrList_AddHead", 998),
    ("MFC42.DLL", "CPtrList_AddTail", 1083),
    ("MFC42.DLL", "CStringList_AddTail", 1085),
    ("MFC42.DLL", "CWinApp_AddToRecentFileList", 1089),
    ("MFC42.DLL", "AfxBeginThread", 1105),
    ("MFC42.DLL", "AfxEnableControlContainer", 1134),
    ("MFC42.DLL", "AfxFindResourceHandle", 1146),
    ("MFC42.DLL", "AfxGetModuleState", 1168),
    ("MFC42.DLL", "AfxInitExtensionModule", 1182),
    ("MFC42.DLL", "AfxIsValidAddress", 1187),
    ("MFC42.DLL", "AfxMessageBox", 1200),
    ("MFC42.DLL", "AfxRegisterWndClass", 1233),
    ("MFC42.DLL", "AfxTermExtensionModule", 1253),
    ("MFC42.DLL", "AfxWinMain", 1576),
    ("MFC42.DLL", "CDC_Attach", 1640),
    ("MFC42.DLL", "CGdiObject_Attach", 1641),
    ("MFC42.DLL", "CImageList_Attach", 1642),
    ("MFC42.DLL", "CWnd_Attach", 1651),
    ("MFC42.DLL", "CCmdTarget_BeginWaitCursor", 1669),
    ("MFC42.DLL", "CWnd_CalcWindowRect", 1727),
    ("MFC42.DLL", "CWnd_CenterWindow", 1768),
    ("MFC42.DLL", "CListBox_CharToItem", 1771),
    ("MFC42.DLL", "CDialog_CheckAutoCenter", 1775),
    ("MFC42.DLL", "CWnd_CheckAutoCenter", 1776),
    ("MFC42.DLL", "CWnd_CheckDlgButton", 1779),
    ("MFC42.DLL", "CWnd_CheckRadioButton", 1783),
    ("MFC42.DLL", "CArchiveException_class", 1789),
    ("MFC42.DLL", "CBitmap_class", 1792),
    ("MFC42.DLL", "CBrush_class", 1794),
    ("MFC42.DLL", "CButton_class", 1795),
    ("MFC42.DLL", "CCheckListBox_class", 1797),
    ("MFC42.DLL", "CClientDC_class", 1798),
    ("MFC42.DLL", "CCmdTarget_class", 1799),
    ("MFC42.DLL", "CComboBox_class", 1802),
    ("MFC42.DLL", "CCriticalSection_class", 1804),
    ("MFC42.DLL", "CDC_class", 1815),
    ("MFC42.DLL", "CDialog_class", 1816),
    ("MFC42.DLL", "CDynLinkLibrary_class", 1828),
    ("MFC42.DLL", "CEdit_class", 1829),
    ("MFC42.DLL", "CEvent_class", 1831),
    ("MFC42.DLL", "CException_class", 1832),
    ("MFC42.DLL", "CFile_class", 1833),
    ("MFC42.DLL", "CFileException_class", 1835),
    ("MFC42.DLL", "CFont_class", 1838),
    ("MFC42.DLL", "CGdiObject_class", 1843),
    ("MFC42.DLL", "CImageList_class", 1846),
    ("MFC42.DLL", "CListBox_class", 1847),
    ("MFC42.DLL", "CListCtrl_class", 1848),
    ("MFC42.DLL", "CMemFile_class", 1860),
    ("MFC42.DLL", "CMenu_class", 1862),
    ("MFC42.DLL", "CObArray_class", 1870),
    ("MFC42.DLL", "CObject_class", 1871),
    ("MFC42.DLL", "CObList_class", 1872),
    ("MFC42.DLL", "CPaintDC_class", 1899),
    ("MFC42.DLL", "CPalette_class", 1900),
    ("MFC42.DLL", "CPen_class", 1901),
    ("MFC42.DLL", "CPtrList_class", 1910),
    ("MFC42.DLL", "CRgn_class", 1914),
    ("MFC42.DLL", "CRichEditCtrl_class", 1916),
    ("MFC42.DLL", "CScrollBar_class", 1919),
    ("MFC42.DLL", "CSpinButtonCtrl_class", 1927),
    ("MFC42.DLL", "CStatic_class", 1929),
    ("MFC42.DLL", "CStringList_class", 1935),
    ("MFC42.DLL", "CSyncObject_class", 1936),
    ("MFC42.DLL", "CUIntArray_class", 1943),
    ("MFC42.DLL", "CWinApp_class", 1946),
    ("MFC42.DLL", "CWinThread_class", 1948),
    ("MFC42.DLL", "CWnd_class", 1949),
    ("MFC42.DLL", "CArchive_Close", 1969),
    ("MFC42.DLL", "CFile_Close", 1979),
    ("MFC42.DLL", "CComboBox_CompareItem", 2023),
    ("MFC42.DLL", "CListBox_CompareItem", 2024),
    ("MFC42.DLL", "CWnd_ContinueModal", 2055),
    ("MFC42.DLL", "CButton_Create", 2078),
    ("MFC42.DLL", "CDialog_Create", 2086),
    ("MFC42.DLL", "CListBox_Create", 2099),
    ("MFC42.DLL", "CPlex_Create", 2107),
    ("MFC42.DLL", "CRichEditCtrl_Create", 2111),
    ("MFC42.DLL", "CWnd_Create", 2124),
    ("MFC42.DLL", "CWnd_CreateEx", 2152),
    ("MFC42.DLL", "CRuntimeClass_CreateObject", 2233),
    ("MFC42.DLL", "CFont_CreatePointFont", 2243),
    ("MFC42.DLL", "DDV_MaxChars", 2289),
    ("MFC42.DLL", "DDV_MinMaxInt", 2294),
    ("MFC42.DLL", "DDX_Control", 2302),
    ("MFC42.DLL", "DDX_TextInt", 2362),
    ("MFC42.DLL", "DDX_TextString", 2370),
    ("MFC42.DLL", "CWnd_Default", 2379),
    ("MFC42.DLL", "CRect_DeflateRect", 2380),
    ("MFC42.DLL", "CWnd_DefWindowProc", 2385),
    ("MFC42.DLL", "CWinThread_Delete", 2396),
    ("MFC42.DLL", "CDC_DeleteDC", 2405),
    ("MFC42.DLL", "CComboBox_DeleteItem", 2411),
    ("MFC42.DLL", "CListBox_DeleteItem", 2413),
    ("MFC42.DLL", "CGdiObject_DeleteObject", 2414),
    ("MFC42.DLL", "CWnd_DestroyWindow", 2446),
    ("MFC42.DLL", "CDC_Detach", 2450),
    ("MFC42.DLL", "CGdiObject_Detach", 2452),
    ("MFC42.DLL", "CMemFile_Detach", 2454),
    ("MFC42.DLL", "CWnd_Detach", 2463),
    ("MFC42.DLL", "DialogExchange", 2502),
    ("MFC42.DLL", "CWinApp_DoMessageBox", 2512),
    ("MFC42.DLL", "CDialog_DoModal", 2514),
    ("MFC42.DLL", "CWinApp_DoWaitCursor", 2554),
    ("MFC42.DLL", "CButton_DrawItem", 2575),
    ("MFC42.DLL", "CCheckListBox_DrawItem", 2576),
    ("MFC42.DLL", "CComboBox_DrawItem", 2578),
    ("MFC42.DLL", "CHeaderCtrl_DrawItem", 2580),
    ("MFC42.DLL", "CListBox_DrawItem", 2581),
    ("MFC42.DLL", "CListCtrl_DrawItem", 2582),
    ("MFC42.DLL", "CStatusBarCtrl_DrawItem", 2586),
    ("MFC42.DLL", "CTabCtrl_DrawItem", 2587),
    ("MFC42.DLL", "CCheckListBox_Enable", 2615),
    ("MFC42.DLL", "CWinApp_Enable3dControls", 2621),
    ("MFC42.DLL", "CWnd_EnableWindow", 2642),
    ("MFC42.DLL", "CDialog_EndDialog", 2645),
    ("MFC42.DLL", "CWnd_EndModalLoop", 2648),
    ("MFC42.DLL", "CCmdTarget_EndWaitCursor", 2652),
    ("MFC42.DLL", "CWnd_ExecuteDlgInitData", 2718),
    ("MFC42.DLL", "CWnd_ExecuteDlgInit", 2719),
    ("MFC42.DLL", "CWinApp_ExitInstance", 2725),
    ("MFC42.DLL", "CDataExchange_Fail", 2737),
    ("MFC42.DLL", "CArchive_FillBuffer", 2740),
    ("MFC42.DLL", "CObList_Find", 2762),
    ("MFC42.DLL", "CString_FindChar", 2763),
    ("MFC42.DLL", "CString_Find", 2764),
    ("MFC42.DLL", "CString_FindOneOf", 2784),
    ("MFC42.DLL", "CArchive_Flush", 2801),
    ("MFC42.DLL", "CString_FormatResource", 2817),
    ("MFC42.DLL", "CString_Format", 2818),
    ("MFC42.DLL", "CTime_Format", 2820),
    ("MFC42.DLL", "CPlex_FreeDataChain", 2841),
    ("MFC42.DLL", "CDC_FromHandle", 2859),
    ("MFC42.DLL", "CGdiObject_FromHandle", 2860),
    ("MFC42.DLL", "CImageList_FromHandle", 2862),
    ("MFC42.DLL", "CMenu_FromHandle", 2863),
    ("MFC42.DLL", "CWnd_FromHandle", 2864),
    ("MFC42.DLL", "CString_GetBuffer", 2915),
    ("MFC42.DLL", "CCheckListBox_GetCheck", 2937),
    ("MFC42.DLL", "CCmdTarget_GetCommandMap", 2976),
    ("MFC42.DLL", "CCmdTarget_GetConnectionHook", 2982),
    ("MFC42.DLL", "CCmdTarget_GetConnectionMap", 2985),
    ("MFC42.DLL", "CWnd_GetCurrentMessage", 3021),
    ("MFC42.DLL", "CCmdTarget_GetDispatchIID", 3079),
    ("MFC42.DLL", "CCmdTarget_GetDispatchMap", 3081),
    ("MFC42.DLL", "CWnd_GetDlgCtrlID", 3089),
    ("MFC42.DLL", "CWnd_GetDlgItem", 3092),
    ("MFC42.DLL", "CArchiveException_GetErrorMessage", 3123),
    ("MFC42.DLL", "CFileException_GetErrorMessage", 3127),
    ("MFC42.DLL", "CCmdTarget_GetEventSinkMap", 3136),
    ("MFC42.DLL", "CCmdTarget_GetExtraConnectionPoints", 3147),
    ("MFC42.DLL", "CCmdTarget_GetInterfaceHook", 3259),
    ("MFC42.DLL", "CCmdTarget_GetInterfaceMap", 3262),
    ("MFC42.DLL", "CListCtrl_GetItemData", 3286),
    ("MFC42.DLL", "CComboBox_GetLBText", 3317),
    ("MFC42.DLL", "CFile_GetLength", 3318),
    ("MFC42.DLL", "CWinThread_GetMainWnd", 3346),
    ("MFC42.DLL", "DialogMap", 3361),
    ("MFC42.DLL", "CListCtrl_GetMessageMap", 3370),
    ("MFC42.DLL", "CWinApp_GetMessageMap", 3401),
    ("MFC42.DLL", "DialogParentMap", 3402),
    ("MFC42.DLL", "CWinApp_GetProfileInt", 3521),
    ("MFC42.DLL", "CWinApp_GetProfileString", 3522),
    ("MFC42.DLL", "BitmapClass", 3571),
    ("MFC42.DLL", "BrushClass", 3573),
    ("MFC42.DLL", "ButtonClass", 3574),
    ("MFC42.DLL", "CheckListBoxClass", 3577),
    ("MFC42.DLL", "ComboBoxClass", 3582),
    ("MFC42.DLL", "CriticalSectionClass", 3584),
    ("MFC42.DLL", "DialogClass", 3597),
    ("MFC42.DLL", "EditClass", 3610),
    ("MFC42.DLL", "FileClass", 3614),
    ("MFC42.DLL", "FileExceptionClass", 3616),
    ("MFC42.DLL", "FontClass", 3619),
    ("MFC42.DLL", "GdiClass", 3626),
    ("MFC42.DLL", "ImageListClass", 3634),
    ("MFC42.DLL", "ListBoxClass", 3639),
    ("MFC42.DLL", "ListCtrlClass", 3640),
    ("MFC42.DLL", "ObjectClass", 3663),
    ("MFC42.DLL", "PaletteClass", 3692),
    ("MFC42.DLL", "PenClass", 3693),
    ("MFC42.DLL", "PtrListClass", 3702),
    ("MFC42.DLL", "RgnClass", 3706),
    ("MFC42.DLL", "RichEditCtrlClass", 3708),
    ("MFC42.DLL", "ScrollBarClass", 3711),
    ("MFC42.DLL", "SpinButtonCtrlClass", 3719),
    ("MFC42.DLL", "StaticClass", 3721),
    ("MFC42.DLL", "AppClass", 3738),
    ("MFC42.DLL", "CWnd_GetRuntimeClass", 3742),
    ("MFC42.DLL", "CWnd_GetScrollBarCtrl", 3749),
    ("MFC42.DLL", "CWnd_GetStyle", 3797),
    ("MFC42.DLL", "CWnd_GetSuperWndProcAddr", 3798),
    ("MFC42.DLL", "CListBox_GetText", 3803),
    ("MFC42.DLL", "CTime_GetCurrentTime", 3811),
    ("MFC42.DLL", "CCmdTarget_GetTypeInfoCount", 3825),
    ("MFC42.DLL", "CCmdTarget_GetTypeLib", 3830),
    ("MFC42.DLL", "CCmdTarget_GetTypeLibCache", 3831),
    ("MFC42.DLL", "CWnd_GetWindowTextBuffer", 3873),
    ("MFC42.DLL", "CWnd_GetWindowText", 3874),
    ("MFC42.DLL", "CWinApp_InitApplication", 3922),
    ("MFC42.DLL", "CListCtrl_InsertColumn", 3996),
    ("MFC42.DLL", "CListCtrl_InsertItem", 3998),
    ("MFC42.DLL", "CWnd_IsDialogMessage", 4047),
    ("MFC42.DLL", "CWnd_IsDlgButtonChecked", 4055),
    ("MFC42.DLL", "CCheckListBox_IsEnabled", 4060),
    ("MFC42.DLL", "CWnd_IsFrameWnd", 4078),
    ("MFC42.DLL", "CWinThread_IsIdleMessage", 4079),
    ("MFC42.DLL", "CCmdTarget_IsInvokeAllowed", 4080),
    ("MFC42.DLL", "CObject_IsKindOf", 4083),
    ("MFC42.DLL", "CWnd_IsWindowEnabled", 4123),
    ("MFC42.DLL", "CString_Left", 4129),
    ("MFC42.DLL", "CDC_LineTo", 4133),
    ("MFC42.DLL", "CString_LoadString", 4160),
    ("MFC42.DLL", "CSingleLock_Lock", 4167),
    ("MFC42.DLL", "CString_MakeLower", 4202),
    ("MFC42.DLL", "CCheckListBox_MeasureItem", 4217),
    ("MFC42.DLL", "CComboBox_MeasureItem", 4218),
    ("MFC42.DLL", "CListBox_MeasureItem", 4219),
    ("MFC42.DLL", "CWnd_MessageBox", 4224),
    ("MFC42.DLL", "CCheckListBox_messageMap", 4225),
    ("MFC42.DLL", "CDialog_messageMap", 4234),
    ("MFC42.DLL", "CListCtrl_messageMap", 4243),
    ("MFC42.DLL", "CWinApp_messageMap", 4274),
    ("MFC42.DLL", "CWnd_messageMap", 4275),
    ("MFC42.DLL", "CString_Mid", 4277),
    ("MFC42.DLL", "CString_MidCount", 4278),
    ("MFC42.DLL", "CWnd_ModifyStyle", 4284),
    ("MFC42.DLL", "CWnd_ModifyStyleEx", 4287),
    ("MFC42.DLL", "CDC_MoveTo", 4297),
    ("MFC42.DLL", "CWnd_MoveWindow", 4299),
    ("MFC42.DLL", "CRect_NormalizeRect", 4317),
    ("MFC42.DLL", "CWnd_OnAmbientProperty", 4353),
    ("MFC42.DLL", "CWinApp_OnAppExit", 4357),
    ("MFC42.DLL", "CDialog_OnCancel", 4376),
    ("MFC42.DLL", "CButton_OnChildNotify", 4396),
    ("MFC42.DLL", "CCheckListBox_OnChildNotify", 4397),
    ("MFC42.DLL", "CComboBox_OnChildNotify", 4398),
    ("MFC42.DLL", "CDragListBox_OnChildNotify", 4399),
    ("MFC42.DLL", "CHeaderCtrl_OnChildNotify", 4400),
    ("MFC42.DLL", "CListBox_OnChildNotify", 4401),
    ("MFC42.DLL", "CListCtrl_OnChildNotify", 4402),
    ("MFC42.DLL", "CStatusBarCtrl_OnChildNotify", 4405),
    ("MFC42.DLL", "CTabCtrl_OnChildNotify", 4406),
    ("MFC42.DLL", "CWnd_OnChildNotify", 4407),
    ("MFC42.DLL", "CCmdTarget_OnCmdMsg", 4424),
    ("MFC42.DLL", "DialogOnCmdMsg", 4425),
    ("MFC42.DLL", "CWnd_OnCommand", 4441),
    ("MFC42.DLL", "CWnd_OnCompareItem", 4446),
    ("MFC42.DLL", "CCheckListBox_OnCreate", 4453),
    ("MFC42.DLL", "CCmdTarget_OnCreateAggregates", 4465),
    ("MFC42.DLL", "CDialog_OnCtlColor", 4476),
    ("MFC42.DLL", "CWnd_OnCtlColor", 4480),
    ("MFC42.DLL", "CWinApp_OnDDECommand", 4486),
    ("MFC42.DLL", "CWnd_OnDeleteItem", 4496),
    ("MFC42.DLL", "CCmdTarget_OnFinalRelease", 4622),
    ("MFC42.DLL", "CWnd_OnFinalRelease", 4627),
    ("MFC42.DLL", "CCheckListBox_OnGetCheckPosition", 4644),
    ("MFC42.DLL", "CWinApp_OnIdle", 4698),
    ("MFC42.DLL", "CDialog_OnInitDialog", 4710),
    ("MFC42.DLL", "CCheckListBox_OnKeyDown", 4734),
    ("MFC42.DLL", "CCheckListBox_OnLBAddString", 4744),
    ("MFC42.DLL", "CCheckListBox_OnLBFindString", 4745),
    ("MFC42.DLL", "CCheckListBox_OnLBFindStringExact", 4746),
    ("MFC42.DLL", "CCheckListBox_OnLBGetItemData", 4747),
    ("MFC42.DLL", "CCheckListBox_OnLBGetText", 4748),
    ("MFC42.DLL", "CCheckListBox_OnLBInsertString", 4749),
    ("MFC42.DLL", "CCheckListBox_OnLBSelectString", 4751),
    ("MFC42.DLL", "CCheckListBox_OnLBSetItemData", 4752),
    ("MFC42.DLL", "CCheckListBox_OnLBSetItemHeight", 4753),
    ("MFC42.DLL", "CCheckListBox_OnLButtonDblClk", 4754),
    ("MFC42.DLL", "CCheckListBox_OnLButtonDown", 4758),
    ("MFC42.DLL", "CWnd_OnMeasureItem", 4774),
    ("MFC42.DLL", "CWnd_OnNcDestroy", 4809),
    ("MFC42.DLL", "CWnd_OnNotify", 4837),
    ("MFC42.DLL", "CDialog_OnOK", 4853),
    ("MFC42.DLL", "CWinApp_OnOpenRecentFile", 4862),
    ("MFC42.DLL", "CWnd_OnParentNotify", 4881),
    ("MFC42.DLL", "CCheckListBox_OnSetFont", 4997),
    ("MFC42.DLL", "CDialog_OnSetFont", 4998),
    ("MFC42.DLL", "CWnd_OnToolHitTest", 5065),
    ("MFC42.DLL", "CWinApp_OnUpdateRecentFileMenu", 5130),
    ("MFC42.DLL", "CWnd_OnWndMsg", 5163),
    ("MFC42.DLL", "CFile_Open", 5186),
    ("MFC42.DLL", "CWinApp_OpenDocumentFile", 5199),
    ("MFC42.DLL", "CFileException_OsErrorToException", 5208),
    ("MFC42.DLL", "CWinApp_ParseCommandLine", 5214),
    ("MFC42.DLL", "CCommandLineInfo_ParseParam", 5220),
    ("MFC42.DLL", "CWnd_PostNcDestroy", 5241),
    ("MFC42.DLL", "CWnd_PreCreateWindow", 5261),
    ("MFC42.DLL", "CDialog_PreInitDialog", 5265),
    ("MFC42.DLL", "CWnd_PreSubclassWindow", 5277),
    ("MFC42.DLL", "CDialog_PreTranslateMessage", 5280),
    ("MFC42.DLL", "CWinThread_PreTranslateMessage", 5289),
    ("MFC42.DLL", "CWnd_PreTranslateMessage", 5290),
    ("MFC42.DLL", "CWinThread_ProcessMessageFilter", 5300),
    ("MFC42.DLL", "CWinApp_ProcessWndProcException", 5302),
    ("MFC42.DLL", "CWinThread_PumpMessage", 5307),
    ("MFC42.DLL", "CArchive_Read", 5440),
    ("MFC42.DLL", "CArchive_ReadCount", 5450),
    ("MFC42.DLL", "CString_ReleaseBuffer", 5572),
    ("MFC42.DLL", "CObList_RemoveAll", 5597),
    ("MFC42.DLL", "CPtrList_RemoveAll", 5600),
    ("MFC42.DLL", "CStringList_RemoveAll", 5601),
    ("MFC42.DLL", "CObList_RemoveAt", 5607),
    ("MFC42.DLL", "CObList_RemoveHead", 5621),
    ("MFC42.DLL", "CException_ReportError", 5651),
    ("MFC42.DLL", "CDC_RestoreDC", 5678),
    ("MFC42.DLL", "CString_Right", 5710),
    ("MFC42.DLL", "CWinApp_Run", 5714),
    ("MFC42.DLL", "CWinApp_SaveAllModified", 5731),
    ("MFC42.DLL", "CDC_SaveDC", 5736),
    ("MFC42.DLL", "CDC_SelectObject", 5785),
    ("MFC42.DLL", "CDC_SelectBrush", 5787),
    ("MFC42.DLL", "CDC_SelectPen", 5788),
    ("MFC42.DLL", "CDC_SelectFont", 5789),
    ("MFC42.DLL", "CDC_SelectPalette", 5791),
    ("MFC42.DLL", "CDC_SelectStockObject", 5794),
    ("MFC42.DLL", "CObArray_SetAtGrow", 5859),
    ("MFC42.DLL", "CUIntArray_SetAtGrow", 5862),
    ("MFC42.DLL", "CDC_SetBkColor", 5873),
    ("MFC42.DLL", "CDC_SetBkMode", 5875),
    ("MFC42.DLL", "CCheckListBox_SetCheck", 5890),
    ("MFC42.DLL", "CCheckListBox_SetCheckStyle", 5896),
    ("MFC42.DLL", "CWnd_SetFocus", 5981),
    ("MFC42.DLL", "CListCtrl_SetItem", 6007),
    ("MFC42.DLL", "CDialog_SetOccDialogInfo", 6052),
    ("MFC42.DLL", "CWnd_SetOccDialogInfo", 6055),
    ("MFC42.DLL", "CRichEditCtrl_SetParaFormat", 6070),
    ("MFC42.DLL", "CWinApp_SetRegistryKey", 6117),
    ("MFC42.DLL", "CRichEditCtrl_SetSel", 6134),
    ("MFC42.DLL", "CRichEditCtrl_SetSelectionCharFormat", 6136),
    ("MFC42.DLL", "CObArray_SetSize", 6141),
    ("MFC42.DLL", "CUIntArray_SetSize", 6144),
    ("MFC42.DLL", "CDC_SetTextAlign", 6170),
    ("MFC42.DLL", "CDC_SetTextColor", 6172),
    ("MFC42.DLL", "CWnd_SetWindowPos", 6197),
    ("MFC42.DLL", "CWnd_SetWindowText", 6199),
    ("MFC42.DLL", "CWnd_ShowWindow", 6215),
    ("MFC42.DLL", "CWnd_SubclassWindow", 6242),
    ("MFC42.DLL", "CSingleLock_Unlock", 6307),
    ("MFC42.DLL", "CWnd_UnsubclassWindow", 6320),
    ("MFC42.DLL", "CWnd_UpdateData", 6334),
    ("MFC42.DLL", "CListBox_VKeyToItem", 6366),
    ("MFC42.DLL", "CWnd_WindowProc", 6374),
    ("MFC42.DLL", "CWinApp_WinHelp", 6375),
    ("MFC42.DLL", "CWnd_WinHelp", 6376),
    ("MFC42.DLL", "CWnd_wndBottom", 6377),
    ("MFC42.DLL", "CWnd_wndNoTopMost", 6378),
    ("MFC42.DLL", "CWnd_wndTop", 6379),
    ("MFC42.DLL", "CWnd_wndTopMost", 6380),
    ("MFC42.DLL", "CArchive_Write", 6383),
    ("MFC42.DLL", "CFile_Write", 6385),
    ("MFC42.DLL", "CArchive_WriteCount", 6394),
    ("MFC42.DLL", "CWinApp_WriteProfileInt", 6402),
    ("MFC42.DLL", "CWinApp_WriteProfileString", 6403),
    ("MFC42.DLL", "CWnd_CreateRect", 6442),
    ("MFC42.DLL", "CWnd_OnDestroy", 6453),
    ("KERNEL32.DLL", "VxDCall0", 1),
    ("KERNEL32.DLL", "VxDCall1", 2),
    ("KERNEL32.DLL", "VxDCall2", 3),
    ("KERNEL32.DLL", "VxDCall3", 4),
    ("KERNEL32.DLL", "VxDCall4", 5),
    ("KERNEL32.DLL", "VxDCall5", 6),
    ("KERNEL32.DLL", "VxDCall6", 7),
    ("KERNEL32.DLL", "VxDCall7", 8),
    ("KERNEL32.DLL", "VxDCall8", 9),
    ("KERNEL32.DLL", "LoadLibrary16", 35),
    ("KERNEL32.DLL", "FreeLibrary16", 36),
    ("KERNEL32.DLL", "GetProcAddress16", 37),
    ("KERNEL32.DLL", "ThunkInitLS", 43),
    ("SHLWAPI.DLL", "CreateEventWrapW", 51),
    ("SHLWAPI.DLL", "FindResourceWrapW", 66),
    ("SHLWAPI.DLL", "CreateFileWrapW", 52),
    ("SHLWAPI.DLL", "CompareStringWrapW", 45),
    ("SHLWAPI.DLL", "GetModuleHandleWrapW", 83),
    ("SHELL32.DLL", "ILFindLastID", 16),
    ("SHELL32.DLL", "ILRemoveLastID", 17),
    ("SHELL32.DLL", "ILClone", 18),
    ("SHELL32.DLL", "ILCloneFirst", 19),
    ("SHELL32.DLL", "ILIsEqual", 21),
    ("SHELL32.DLL", "ILIsParent", 23),
    ("SHELL32.DLL", "ILFindChild", 24),
    ("SHELL32.DLL", "ILCombine", 25),
    ("SHELL32.DLL", "SHILCreateFromPath", 28),
    ("SHELL32.DLL", "Shell_MergeMenus", 67),
    ("SHELL32.DLL", "StrRetToStrN", 96),
    ("SHELL32.DLL", "ILGetSize", 152),
    ("SHELL32.DLL", "ILGetNext", 153),
    ("SHELL32.DLL", "ILAppendID", 154),
    ("SHELL32.DLL", "ILFree", 155),
    ("SHELL32.DLL", "ILCreateFromPath", 157),
    ("SHELL32.DLL", "SHSimpleIDListFromPath", 162),
    ("SHELL32.DLL", "SHCreateDirectory", 165),
    ("SHELL32.DLL", "SHGetSpecialFolderPath", 175),
    ("SHELL32.DLL", "SHGetNewLinkInfoA", 179),
    ("SHELL32.DLL", "SHFree", 195),
    ("SHELL32.DLL", "SHAlloc", 196),
    ("COMCTL32.DLL", "Alloc", 71),
    ("COMCTL32.DLL", "ReAlloc", 72),
    ("COMCTL32.DLL", "Free", 73),
    ("COMCTL32.DLL", "GetSize", 74),
    ("COMCTL32.DLL", "CreateMRUListA", 151),
    ("COMCTL32.DLL", "FreeMRUList", 152),
    ("COMCTL32.DLL", "AddMRUStringA", 153),
    ("COMCTL32.DLL", "EnumMRUListA", 154),
    ("COMCTL32.DLL", "FindMRUStringA", 155),
    ("COMCTL32.DLL", "DelMRUString", 156),
    ("COMCTL32.DLL", "CreateMRUListLazyA", 157),
    ("COMCTL32.DLL", "AddMRUData", 167),
    ("COMCTL32.DLL", "FindMRUData", 169),
    ("COMCTL32.DLL", "Str_GetPtrA", 233),
    ("COMCTL32.DLL", "Str_SetPtrA", 234),
    ("COMCTL32.DLL", "DSA_Create", 320),
    ("COMCTL32.DLL", "DSA_Destroy", 321),
    ("COMCTL32.DLL", "DSA_GetItem", 322),
    ("COMCTL32.DLL", "DSA_GetItemPtr", 323),
    ("COMCTL32.DLL", "DSA_InsertItem", 324),
    ("COMCTL32.DLL", "DSA_SetItem", 325),
    ("COMCTL32.DLL", "DSA_DeleteItem", 326),
    ("COMCTL32.DLL", "DSA_DeleteAllItems", 327),
    ("COMCTL32.DLL", "DPA_Create", 328),
    ("COMCTL32.DLL", "DPA_Destroy", 329),
    ("COMCTL32.DLL", "DPA_Grow", 330),
    ("COMCTL32.DLL", "DPA_Clone", 331),
    ("COMCTL32.DLL", "DPA_GetPtr", 332),
    ("COMCTL32.DLL", "DPA_GetPtrIndex", 333),
    ("COMCTL32.DLL", "DPA_InsertPtr", 334),
    ("COMCTL32.DLL", "DPA_SetPtr", 335),
    ("COMCTL32.DLL", "DPA_DeletePtr", 336),
    ("COMCTL32.DLL", "DPA_DeleteAllPtrs", 337),
    ("COMCTL32.DLL", "DPA_Sort", 338),
    ("COMCTL32.DLL", "DPA_Search", 339),
    ("COMCTL32.DLL", "DPA_CreateEx", 340),
    ("COMCTL32.DLL", "DPA_EnumCallback", 385),
    ("COMCTL32.DLL", "DPA_DestroyCallback", 386),
    ("COMCTL32.DLL", "DSA_EnumCallback", 387),
    ("COMCTL32.DLL", "DSA_DestroyCallback", 388),
];

#[test]
fn functions_windows_exports_by_ordinal_only_have_its_ordinals() {
    for &(dll_name, name, ordinal) in BY_ORDINAL_ONLY {
        let dll = DLLS.iter().find(|d| d.name == dll_name).unwrap();
        let win98 = win98(dll_name).unwrap();
        assert!(
            exports(dll).any(|e| e == (name, ordinal)),
            "{dll_name}: {name} isn't exported as #{ordinal}"
        );
        assert!(
            win98.unnamed.contains(&ordinal) && !win98.named.contains_key(name),
            "{dll_name}: Windows doesn't export #{ordinal} by ordinal only"
        );
    }
}
