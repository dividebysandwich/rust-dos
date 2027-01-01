//! OLEAUT32.DLL: the BSTR functions and VARIANTs' simplest ones, which
//! setup programs and OLE32's PROPVARIANTs use; type libraries
//! (typelib.rs), which controls register themselves with; error objects
//! (errorinfo.rs); changes of VARIANTs' types (variant.rs), DECIMALs
//! (decimal.rs) and numbers read from strings (numparse.rs); DispCallFunc
//! (dispcall.rs); OLE's standard font and picture objects (font.rs,
//! picture.rs) and their connection points (connpt.rs); the classes'
//! active objects in OLE32's Running Object Table (active.rs); and
//! OleTranslateColor. OLEPRO32 has the objects' functions and
//! OleTranslateColor too (olepro32.rs). A BSTR is a string of Unicode
//! characters whose length in bytes is in the 4 bytes before it, and a zero
//! after it, in a block of the task allocator, as Windows has it.

mod active;
mod connpt;
mod decimal;
mod desc;
mod dispcall;
mod errorinfo;
pub(crate) mod font;
mod hash;
mod invoke;
pub(crate) mod model;
mod msft;
mod numparse;
pub(crate) mod picture;
mod record;
pub(crate) mod safearray;
pub(crate) mod signature;
mod sltg;
pub(crate) mod stdole;
#[cfg(test)]
mod tests;
pub(crate) mod typelib;
pub(crate) mod variant;
mod varformat;
mod varmath;

use super::stubs::{Api, Conv, Dll, Vtable};
use crate::cpu::Cpu;
use crate::win32::task::{self, Next, Task};

pub static DLL: Dll = Dll {
    name: "OLEAUT32.DLL",
    base: 0xBFE6_0000,
    apis: APIS,
    vars: &[],
    init: None,
    term: None,
    vtables: VTABLES,
    resources: None,
};

const fn stdcall(
    name: &'static str,
    ordinal: u16,
    args: u8,
    handler: super::stubs::Handler,
) -> Api {
    Api {
        name,
        ordinal,
        args,
        conv: Conv::Stdcall,
        handler,
    }
}

/// The functions, by OLEAUT32's ordinals. Append only (see `stubs`).
static APIS: &[Api] = &[
    stdcall("SysAllocString", 2, 1, sys_alloc_string),
    stdcall("SysReAllocString", 3, 2, sys_realloc_string),
    stdcall("SysAllocStringLen", 4, 2, sys_alloc_string_len),
    stdcall("SysReAllocStringLen", 5, 3, sys_realloc_string_len),
    stdcall("SysFreeString", 6, 1, sys_free_string),
    stdcall("SysStringLen", 7, 1, sys_string_len),
    stdcall("VariantInit", 8, 1, variant_init),
    stdcall("VariantClear", 9, 1, variant_clear),
    stdcall("SysStringByteLen", 149, 1, sys_string_byte_len),
    stdcall("SysAllocStringByteLen", 150, 2, sys_alloc_string_byte_len),
    stdcall("VariantCopy", 10, 2, variant::variant_copy),
    stdcall("VariantChangeType", 12, 4, variant::variant_change_type),
    stdcall("DispGetIDsOfNames", 29, 4, disp_get_ids_of_names),
    stdcall("VariantChangeTypeEx", 147, 5, variant::variant_change_type_ex),
    stdcall("LoadTypeLib", 161, 2, typelib::load_type_lib),
    stdcall("LoadRegTypeLib", 162, 5, typelib::load_reg_type_lib),
    stdcall("RegisterTypeLib", 163, 3, typelib::register_type_lib),
    stdcall(
        "QueryPathOfRegTypeLib",
        164,
        5,
        typelib::query_path_of_reg_type_lib,
    ),
    stdcall("LoadTypeLibEx", 183, 3, typelib::load_type_lib_ex),
    stdcall("UnRegisterTypeLib", 186, 5, typelib::unregister_type_lib),
    stdcall("GetErrorInfo", 200, 2, errorinfo::get_error_info),
    stdcall("SetErrorInfo", 201, 2, errorinfo::set_error_info),
    stdcall("CreateErrorInfo", 202, 1, errorinfo::create_error_info),
    stdcall("ITypeLib_QueryInterface", 0, 3, typelib::lib_query_interface),
    stdcall("ITypeLib_AddRef", 0, 1, typelib::lib_add_ref),
    stdcall("ITypeLib_Release", 0, 1, typelib::lib_release),
    stdcall("ITypeLib_GetTypeInfoCount", 0, 1, typelib::get_type_info_count),
    stdcall("ITypeLib_GetTypeInfo", 0, 3, typelib::get_type_info),
    stdcall("ITypeLib_GetTypeInfoType", 0, 3, typelib::get_type_info_type),
    stdcall("ITypeLib_GetTypeInfoOfGuid", 0, 3, typelib::get_type_info_of_guid),
    stdcall("ITypeLib_GetLibAttr", 0, 2, typelib::get_lib_attr),
    stdcall("ITypeLib_GetTypeComp", 0, 2, typelib::get_type_comp),
    stdcall("ITypeLib_GetDocumentation", 0, 6, typelib::lib_get_documentation),
    stdcall("ITypeLib_IsName", 0, 4, typelib::is_name),
    stdcall("ITypeLib_FindName", 0, 6, typelib::find_name),
    stdcall("ITypeLib_ReleaseTLibAttr", 0, 2, typelib::release_attr),
    stdcall("ITypeLib2_GetCustData", 0, 3, typelib::get_cust_data),
    stdcall("ITypeLib2_GetLibStatistics", 0, 3, typelib::get_lib_statistics),
    stdcall(
        "ITypeLib2_GetDocumentation2",
        0,
        6,
        typelib::lib_get_documentation2,
    ),
    stdcall("ITypeLib2_GetAllCustData", 0, 2, typelib::get_all_cust_data),
    stdcall("ITypeInfo_QueryInterface", 0, 3, typelib::info_query_interface),
    stdcall("ITypeInfo_AddRef", 0, 1, typelib::info_add_ref),
    stdcall("ITypeInfo_Release", 0, 1, typelib::info_release),
    stdcall("ITypeInfo_GetTypeAttr", 0, 2, typelib::get_type_attr),
    stdcall("ITypeInfo_GetTypeComp", 0, 2, typelib::get_type_comp),
    stdcall("ITypeInfo_GetFuncDesc", 0, 3, typelib::get_func_desc),
    stdcall("ITypeInfo_GetVarDesc", 0, 3, typelib::get_var_desc),
    stdcall("ITypeInfo_GetNames", 0, 5, typelib::get_names),
    stdcall(
        "ITypeInfo_GetRefTypeOfImplType",
        0,
        3,
        typelib::get_ref_type_of_impl_type,
    ),
    stdcall("ITypeInfo_GetImplTypeFlags", 0, 3, typelib::get_impl_type_flags),
    stdcall("ITypeInfo_GetIDsOfNames", 0, 4, typelib::get_ids_of_names),
    stdcall("ITypeInfo_Invoke", 0, 8, invoke::invoke),
    stdcall(
        "ITypeInfo_GetDocumentation",
        0,
        6,
        typelib::info_get_documentation,
    ),
    stdcall("ITypeInfo_GetDllEntry", 0, 6, typelib::get_dll_entry),
    stdcall("ITypeInfo_GetRefTypeInfo", 0, 3, typelib::get_ref_type_info),
    stdcall("ITypeInfo_AddressOfMember", 0, 4, typelib::not_yet),
    stdcall("ITypeInfo_CreateInstance", 0, 4, typelib::not_yet),
    stdcall("ITypeInfo_GetMops", 0, 3, typelib::get_mops),
    stdcall(
        "ITypeInfo_GetContainingTypeLib",
        0,
        3,
        typelib::get_containing_type_lib,
    ),
    stdcall("ITypeInfo_ReleaseTypeAttr", 0, 2, typelib::release_attr),
    stdcall("ITypeInfo_ReleaseFuncDesc", 0, 2, typelib::release_func_desc),
    stdcall("ITypeInfo_ReleaseVarDesc", 0, 2, typelib::release_var_desc),
    stdcall("ITypeInfo2_GetTypeKind", 0, 2, typelib::get_type_kind),
    stdcall("ITypeInfo2_GetTypeFlags", 0, 2, typelib::get_type_flags),
    stdcall(
        "ITypeInfo2_GetFuncIndexOfMemId",
        0,
        4,
        typelib::get_func_index_of_mem_id,
    ),
    stdcall(
        "ITypeInfo2_GetVarIndexOfMemId",
        0,
        3,
        typelib::get_var_index_of_mem_id,
    ),
    stdcall("ITypeInfo2_GetCustData", 0, 3, typelib::get_cust_data),
    stdcall("ITypeInfo2_GetFuncCustData", 0, 4, typelib::get_cust_data),
    stdcall("ITypeInfo2_GetParamCustData", 0, 5, typelib::get_cust_data),
    stdcall("ITypeInfo2_GetVarCustData", 0, 4, typelib::get_cust_data),
    stdcall("ITypeInfo2_GetImplTypeCustData", 0, 4, typelib::get_cust_data),
    stdcall(
        "ITypeInfo2_GetDocumentation2",
        0,
        6,
        typelib::info_get_documentation2,
    ),
    stdcall("ITypeInfo2_GetAllCustData", 0, 2, typelib::get_all_cust_data),
    stdcall("ITypeInfo2_GetAllFuncCustData", 0, 3, typelib::get_all_cust_data),
    stdcall("ITypeInfo2_GetAllParamCustData", 0, 4, typelib::get_all_cust_data),
    stdcall("ITypeInfo2_GetAllVarCustData", 0, 3, typelib::get_all_cust_data),
    stdcall(
        "ITypeInfo2_GetAllImplTypeCustData",
        0,
        3,
        typelib::get_all_cust_data,
    ),
    stdcall("IErrorInfo_QueryInterface", 0, 3, errorinfo::query_interface),
    stdcall("IErrorInfo_AddRef", 0, 1, errorinfo::method_add_ref),
    stdcall("IErrorInfo_Release", 0, 1, errorinfo::method_release),
    stdcall("ICreateErrorInfo_SetGUID", 0, 2, errorinfo::set_guid),
    stdcall("ICreateErrorInfo_SetSource", 0, 2, errorinfo::set_source),
    stdcall(
        "ICreateErrorInfo_SetDescription",
        0,
        2,
        errorinfo::set_description,
    ),
    stdcall("ICreateErrorInfo_SetHelpFile", 0, 2, errorinfo::set_help_file),
    stdcall(
        "ICreateErrorInfo_SetHelpContext",
        0,
        2,
        errorinfo::set_help_context,
    ),
    stdcall("IErrorInfo_GetGUID", 0, 2, errorinfo::get_guid),
    stdcall("IErrorInfo_GetSource", 0, 2, errorinfo::get_source),
    stdcall("IErrorInfo_GetDescription", 0, 2, errorinfo::get_description),
    stdcall("IErrorInfo_GetHelpFile", 0, 2, errorinfo::get_help_file),
    stdcall("IErrorInfo_GetHelpContext", 0, 2, errorinfo::get_help_context),
    stdcall("VarUI4FromStr", 277, 4, variant::var_ui4_from_str),
    stdcall("OleTranslateColor", 421, 3, super::olepro32::translate_color),
    stdcall("SafeArrayCreate", 15, 3, safearray::safe_array_create),
    stdcall("SafeArrayDestroy", 16, 1, safearray::safe_array_destroy),
    stdcall("SafeArrayGetDim", 17, 1, safearray::safe_array_get_dim),
    stdcall("SafeArrayGetElemsize", 18, 1, safearray::safe_array_get_elemsize),
    stdcall("SafeArrayGetUBound", 19, 3, safearray::safe_array_get_ubound),
    stdcall("SafeArrayGetLBound", 20, 3, safearray::safe_array_get_lbound),
    stdcall("SafeArrayLock", 21, 1, safearray::safe_array_lock),
    stdcall("SafeArrayUnlock", 22, 1, safearray::safe_array_unlock),
    stdcall("SafeArrayAccessData", 23, 2, safearray::safe_array_access_data),
    stdcall("SafeArrayUnaccessData", 24, 1, safearray::safe_array_unaccess_data),
    stdcall("SafeArrayGetElement", 25, 3, safearray::safe_array_get_element),
    stdcall("SafeArrayPutElement", 26, 3, safearray::safe_array_put_element),
    stdcall("SafeArrayCopy", 27, 2, safearray::safe_array_copy),
    stdcall(
        "SafeArrayAllocDescriptor",
        36,
        2,
        safearray::safe_array_alloc_descriptor,
    ),
    stdcall("SafeArrayAllocData", 37, 1, safearray::safe_array_alloc_data),
    stdcall(
        "SafeArrayDestroyDescriptor",
        38,
        1,
        safearray::safe_array_destroy_descriptor,
    ),
    stdcall("SafeArrayDestroyData", 39, 1, safearray::safe_array_destroy_data),
    stdcall("SafeArrayRedim", 40, 2, safearray::safe_array_redim),
    stdcall("SafeArrayGetVartype", 77, 2, safearray::safe_array_get_vartype),
    stdcall("SafeArrayPtrOfIndex", 148, 3, safearray::safe_array_ptr_of_index),
    stdcall("SafeArrayCreateVector", 411, 3, safearray::safe_array_create_vector),
    stdcall("VariantCopyInd", 11, 2, safearray::variant_copy_ind),
    stdcall("DispGetParam", 28, 5, invoke::disp_get_param),
    stdcall("OaBuildVersion", 170, 0, oa_build_version),
    stdcall("OleCreateFontIndirect", 420, 3, font::create_font_indirect),
    stdcall("IFont_QueryInterface", 0, 3, font::query_interface),
    stdcall("IFont_AddRef", 0, 1, font::method_add_ref),
    stdcall("IFont_Release", 0, 1, font::method_release),
    stdcall("IFont_get_Name", 0, 2, font::get_name),
    stdcall("IFont_put_Name", 0, 2, font::put_name),
    stdcall("IFont_get_Size", 0, 2, font::get_size),
    stdcall("IFont_put_Size", 0, 3, font::put_size),
    stdcall("IFont_get_Bold", 0, 2, font::get_bold),
    stdcall("IFont_put_Bold", 0, 2, font::put_bold),
    stdcall("IFont_get_Italic", 0, 2, font::get_italic),
    stdcall("IFont_put_Italic", 0, 2, font::put_italic),
    stdcall("IFont_get_Underline", 0, 2, font::get_underline),
    stdcall("IFont_put_Underline", 0, 2, font::put_underline),
    stdcall("IFont_get_Strikethrough", 0, 2, font::get_strikethrough),
    stdcall("IFont_put_Strikethrough", 0, 2, font::put_strikethrough),
    stdcall("IFont_get_Weight", 0, 2, font::get_weight),
    stdcall("IFont_put_Weight", 0, 2, font::put_weight),
    stdcall("IFont_get_Charset", 0, 2, font::get_charset),
    stdcall("IFont_put_Charset", 0, 2, font::put_charset),
    stdcall("IFont_get_hFont", 0, 2, font::get_hfont),
    stdcall("IFont_Clone", 0, 2, font::clone),
    stdcall("IFont_IsEqual", 0, 2, font::is_equal),
    stdcall("IFont_SetRatio", 0, 3, font::set_ratio),
    stdcall("IFont_QueryTextMetrics", 0, 2, font::query_text_metrics),
    stdcall("IFont_AddRefHfont", 0, 2, font::add_ref_hfont),
    stdcall("IFont_ReleaseHfont", 0, 2, font::release_hfont),
    stdcall("IFont_SetHdc", 0, 2, font::set_hdc),
    stdcall("IFontDisp_GetTypeInfoCount", 0, 2, font::get_type_info_count),
    stdcall("IFontDisp_GetTypeInfo", 0, 4, font::get_type_info),
    stdcall("IFontDisp_GetIDsOfNames", 0, 6, font::get_ids_of_names),
    stdcall("IFontDisp_Invoke", 0, 9, font::invoke),
    stdcall("IFont_GetClassID", 0, 2, font::get_class_id),
    stdcall("IFont_IsDirty", 0, 1, font::is_dirty),
    stdcall("IFont_Load", 0, 2, font::load),
    stdcall("IFont_Save", 0, 3, font::save),
    stdcall("IFont_GetSizeMax", 0, 2, font::get_size_max),
    stdcall(
        "IFont_EnumConnectionPoints",
        0,
        2,
        font::enum_connection_points,
    ),
    stdcall("IFont_FindConnectionPoint", 0, 3, font::find_connection_point),
    stdcall("IFont_InitNew", 0, 1, font::init_new),
    stdcall("IFont_LoadBag", 0, 3, font::bag_load),
    stdcall("IFont_SaveBag", 0, 4, font::bag_save),
    stdcall("IConnectionPoint_QueryInterface", 0, 3, connpt::query_interface),
    stdcall("IConnectionPoint_AddRef", 0, 1, connpt::method_add_ref),
    stdcall("IConnectionPoint_Release", 0, 1, connpt::method_release),
    stdcall(
        "IConnectionPoint_GetConnectionInterface",
        0,
        2,
        connpt::get_connection_interface,
    ),
    stdcall(
        "IConnectionPoint_GetConnectionPointContainer",
        0,
        2,
        connpt::get_connection_point_container,
    ),
    stdcall("IConnectionPoint_Advise", 0, 3, connpt::advise),
    stdcall("IConnectionPoint_Unadvise", 0, 2, connpt::unadvise),
    stdcall(
        "IConnectionPoint_EnumConnections",
        0,
        2,
        connpt::enum_connections,
    ),
    stdcall("OleLoadPicture", 418, 5, picture::load_picture),
    stdcall(
        "OleCreatePictureIndirect",
        419,
        4,
        picture::create_picture_indirect,
    ),
    stdcall("IPicture_QueryInterface", 0, 3, picture::query_interface),
    stdcall("IPicture_AddRef", 0, 1, picture::method_add_ref),
    stdcall("IPicture_Release", 0, 1, picture::method_release),
    stdcall("IPicture_get_Handle", 0, 2, picture::get_handle),
    stdcall("IPicture_get_hPal", 0, 2, picture::get_hpal),
    stdcall("IPicture_get_Type", 0, 2, picture::get_type),
    stdcall("IPicture_get_Width", 0, 2, picture::get_width),
    stdcall("IPicture_get_Height", 0, 2, picture::get_height),
    stdcall("IPicture_Render", 0, 11, picture::render),
    stdcall("IPicture_set_hPal", 0, 2, picture::set_hpal),
    stdcall("IPicture_get_CurDC", 0, 2, picture::get_cur_dc),
    stdcall("IPicture_SelectPicture", 0, 4, picture::select_picture),
    stdcall(
        "IPicture_get_KeepOriginalFormat",
        0,
        2,
        picture::get_keep_original_format,
    ),
    stdcall(
        "IPicture_put_KeepOriginalFormat",
        0,
        2,
        picture::put_keep_original_format,
    ),
    stdcall("IPicture_PictureChanged", 0, 1, picture::picture_changed),
    stdcall("IPicture_SaveAsFile", 0, 4, picture::save_as_file),
    stdcall("IPicture_get_Attributes", 0, 2, picture::get_attributes),
    stdcall(
        "IPictureDisp_GetTypeInfoCount",
        0,
        2,
        picture::get_type_info_count,
    ),
    stdcall("IPictureDisp_GetTypeInfo", 0, 4, picture::get_type_info),
    stdcall("IPictureDisp_GetIDsOfNames", 0, 6, picture::get_ids_of_names),
    stdcall("IPictureDisp_Invoke", 0, 9, picture::invoke),
    stdcall("IPicture_GetClassID", 0, 2, picture::get_class_id),
    stdcall("IPicture_IsDirty", 0, 1, picture::is_dirty),
    stdcall("IPicture_Load", 0, 2, picture::load),
    stdcall("IPicture_Save", 0, 3, picture::save),
    stdcall("IPicture_GetSizeMax", 0, 2, picture::get_size_max),
    stdcall(
        "IPicture_EnumConnectionPoints",
        0,
        2,
        font::enum_connection_points,
    ),
    stdcall(
        "IPicture_FindConnectionPoint",
        0,
        3,
        picture::find_connection_point,
    ),
    stdcall("VarI2FromStr", 54, 4, variant::var_i2_from_str),
    stdcall("VarI4FromR8", 61, 3, variant::var_i4_from_r8),
    stdcall("VarI4FromStr", 64, 4, variant::var_i4_from_str),
    stdcall("VarR4FromStr", 74, 4, variant::var_r4_from_str),
    stdcall("VarR8FromStr", 84, 4, variant::var_r8_from_str),
    stdcall("VarCyFromI4", 100, 2, variant::var_cy_from_i4),
    stdcall("VarCyFromStr", 104, 4, variant::var_cy_from_str),
    stdcall("VarBstrFromI2", 109, 4, variant::var_bstr_from_i2),
    stdcall("VarBstrFromI4", 110, 4, variant::var_bstr_from_i4),
    stdcall("VarBstrFromR4", 111, 4, variant::var_bstr_from_r4),
    stdcall("VarBstrFromR8", 112, 5, variant::var_bstr_from_r8),
    stdcall("VarBstrFromCy", 113, 5, variant::var_bstr_from_cy),
    stdcall("DispInvoke", 30, 8, disp_invoke),
    stdcall("OleIconToCursor", 415, 2, ole_icon_to_cursor),
    stdcall("LHashValOfNameSys", 165, 3, hash::lhash_val_of_name_sys),
    stdcall("LHashValOfNameSysA", 166, 3, hash::lhash_val_of_name_sys_a),
    // Setup Factory 7's runtime imports it by ordinal, and its UPX stub
    // exits when it is missing.
    stdcall(
        "VariantTimeToSystemTime",
        185,
        3,
        variant::variant_time_to_system_time,
    ),
    stdcall("DllRegisterServer", 320, 0, register_server),
    stdcall("DllUnregisterServer", 321, 0, register_server),
    // The Visual Basic 5 runtime looks these up at its start, and calls
    // VarParseNumFromStr's pointer for Val() without looking at it.
    stdcall("DispCallFunc", 146, 8, dispcall::disp_call_func),
    stdcall("CreateTypeLib2", 180, 3, create_type_lib2),
    stdcall("VarDateFromUdate", 330, 3, variant::var_date_from_udate),
    stdcall("VarUdateFromDate", 331, 4, variant::var_udate_from_date),
    stdcall("GetAltMonthNames", 332, 2, variant::get_alt_month_names),
    stdcall("VarNumFromParseNum", 47, 4, numparse::var_num_from_parse_num),
    stdcall("VarParseNumFromStr", 46, 5, numparse::var_parse_num_from_str),
    stdcall("VarDecFromR4", 193, 2, decimal::var_dec_from_r4),
    stdcall("VarDecFromR8", 194, 3, decimal::var_dec_from_r8),
    stdcall("VarDecFromDate", 195, 3, decimal::var_dec_from_date),
    stdcall("VarDecFromI4", 192, 2, decimal::var_dec_from_i4),
    stdcall("VarDecFromCy", 196, 3, decimal::var_dec_from_cy),
    stdcall("VarR4FromDec", 216, 2, decimal::var_r4_from_dec),
    stdcall("RegisterActiveObject", 33, 4, active::register_active_object),
    stdcall("RevokeActiveObject", 34, 2, active::revoke_active_object),
    stdcall("GetActiveObject", 35, 3, active::get_active_object),
    stdcall("DllGetClassObject", 1, 3, dll_get_class_object),
    // The Visual Basic 6 runtime looks up these, after the Visual Basic 5
    // runtime's above, in one chain that stops at the first missing.
    stdcall(
        "SafeArrayAllocDescriptorEx",
        41,
        3,
        safearray::safe_array_alloc_descriptor_ex,
    ),
    stdcall("SafeArrayCreateEx", 42, 4, safearray::safe_array_create_ex),
    stdcall("SafeArrayCopyData", 412, 2, safearray::safe_array_copy_data),
    stdcall("SafeArrayGetIID", 67, 2, safearray::safe_array_get_iid),
    stdcall("SafeArraySetIID", 57, 2, safearray::safe_array_set_iid),
    stdcall(
        "SafeArrayGetRecordInfo",
        45,
        2,
        safearray::safe_array_get_record_info,
    ),
    stdcall(
        "SafeArraySetRecordInfo",
        44,
        2,
        safearray::safe_array_set_record_info,
    ),
    stdcall(
        "GetRecordInfoFromTypeInfo",
        323,
        2,
        record::get_record_info_from_type_info,
    ),
    stdcall(
        "GetRecordInfoFromGuids",
        322,
        6,
        record::get_record_info_from_guids,
    ),
    stdcall("IRecordInfo_QueryInterface", 0, 3, record::query_interface),
    stdcall("IRecordInfo_AddRef", 0, 1, record::add_ref),
    stdcall("IRecordInfo_Release", 0, 1, record::release),
    stdcall("IRecordInfo_RecordInit", 0, 2, record::record_init),
    stdcall("IRecordInfo_RecordClear", 0, 2, record::record_clear),
    stdcall("IRecordInfo_RecordCopy", 0, 3, record::record_copy),
    stdcall("IRecordInfo_GetGuid", 0, 2, record::get_guid),
    stdcall("IRecordInfo_GetName", 0, 2, record::get_name),
    stdcall("IRecordInfo_GetSize", 0, 2, record::get_size),
    stdcall("IRecordInfo_GetTypeInfo", 0, 2, record::get_type_info),
    stdcall("IRecordInfo_GetField", 0, 4, record::get_field),
    stdcall("IRecordInfo_GetFieldNoCopy", 0, 5, record::get_field_no_copy),
    stdcall("IRecordInfo_PutField", 0, 5, record::put_field),
    stdcall("IRecordInfo_PutFieldNoCopy", 0, 5, record::put_field_no_copy),
    stdcall("IRecordInfo_GetFieldNames", 0, 3, record::get_field_names),
    stdcall("IRecordInfo_IsMatchingType", 0, 2, record::is_matching_type),
    stdcall("IRecordInfo_RecordCreate", 0, 1, record::record_create),
    stdcall("IRecordInfo_RecordCreateCopy", 0, 3, record::record_create_copy),
    stdcall("IRecordInfo_RecordDestroy", 0, 2, record::record_destroy),
    stdcall("VarFormat", 87, 6, varformat::var_format),
    stdcall("VarFormatDateTime", 97, 4, varformat::var_format_date_time),
    stdcall("VarFormatNumber", 107, 7, varformat::var_format_number),
    stdcall("VarFormatPercent", 117, 7, varformat::var_format_percent),
    stdcall("VarFormatCurrency", 127, 7, varformat::var_format_currency),
    stdcall("VarWeekdayName", 128, 5, varformat::var_weekday_name),
    stdcall("VarMonthName", 129, 4, varformat::var_month_name),
    stdcall("VarAdd", 141, 3, varmath::var_add),
    stdcall("VarAnd", 142, 3, varmath::var_and),
    stdcall("VarCat", 318, 3, varmath::var_cat),
    stdcall("VarDiv", 143, 3, varmath::var_div),
    stdcall("VarEqv", 152, 3, varmath::var_eqv),
    stdcall("VarIdiv", 153, 3, varmath::var_idiv),
    stdcall("VarImp", 154, 3, varmath::var_imp),
    stdcall("VarMod", 155, 3, varmath::var_mod),
    stdcall("VarMul", 156, 3, varmath::var_mul),
    stdcall("VarOr", 157, 3, varmath::var_or),
    stdcall("VarPow", 158, 3, varmath::var_pow),
    stdcall("VarSub", 159, 3, varmath::var_sub),
    stdcall("VarXor", 167, 3, varmath::var_xor),
    stdcall("VarAbs", 168, 2, varmath::var_abs),
    stdcall("VarFix", 169, 2, varmath::var_fix),
    stdcall("VarInt", 172, 2, varmath::var_int),
    stdcall("VarNeg", 173, 2, varmath::var_neg),
    stdcall("VarNot", 174, 2, varmath::var_not),
    stdcall("VarRound", 175, 3, varmath::var_round),
    stdcall("VarCmp", 176, 4, varmath::var_cmp),
    stdcall("VarDecAdd", 177, 3, varmath::var_dec_add),
    stdcall("VarDecCmp", 204, 2, varmath::var_dec_cmp),
    stdcall("VarBstrCat", 313, 3, varmath::var_bstr_cat),
    stdcall("VarCyMulI4", 304, 4, varmath::var_cy_mul_i4),
    stdcall("VarBstrCmp", 314, 4, varmath::var_bstr_cmp),
    stdcall("OleLoadPictureEx", 401, 8, picture::load_picture_ex),
    stdcall("VarTokenizeFormatString", 140, 7, varformat::var_tokenize_format_string),
    stdcall("VarFormatFromTokens", 139, 6, varformat::var_format_from_tokens),
    stdcall("VarBstrFromDate", 114, 5, varformat::var_bstr_from_date),
    stdcall("IEnumConnections_QueryInterface", 0, 3, connpt::enum_query_interface),
    stdcall("IEnumConnections_AddRef", 0, 1, connpt::enum_add_ref),
    stdcall("IEnumConnections_Release", 0, 1, connpt::enum_release),
    stdcall("IEnumConnections_Next", 0, 4, connpt::enum_next),
    stdcall("IEnumConnections_Skip", 0, 2, connpt::enum_skip),
    stdcall("IEnumConnections_Reset", 0, 1, connpt::enum_reset),
    stdcall("IEnumConnections_Clone", 0, 2, connpt::enum_clone),
    stdcall("VarBstrFromBool", 116, 4, variant::var_bstr_from_bool),
    stdcall("VarR8FromCy", 82, 3, variant::var_r8_from_cy),
    stdcall("VarR8FromDec", 220, 2, decimal::var_r8_from_dec),
    stdcall("VarI1FromI2", 245, 2, variant::var_i1_from_i2),
    stdcall("OleCreatePropertyFrame", 417, 11, ole_create_property_frame),
    stdcall("VarDateFromStr", 94, 4, variant::var_date_from_str),
];

/// OleCreatePropertyFrame(...): a stand-in for the dialog with an
/// object's property pages. There is none here, so it shows nothing and
/// gives E_OUTOFMEMORY, an error that its documentation lists. Windows
/// Media Player 6.4's control calls it for its Options.
/// OLEPRO32 has the function too.
pub(super) fn ole_create_property_frame(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    let function = "OleCreatePropertyFrame";
    super::log_stand_in(cpu, "OLEAUT32.DLL", function, "shows no dialog and fails");
    Some(crate::win32::com::E_OUTOFMEMORY)
}

/// The classes whose objects CoCreateInstance and OleLoadFromStream
/// make: OLE's standard picture and font. Windows 98 SE registers both
/// with OLEAUT32.DLL as their in-process server, and a new one is empty:
/// a picture of no type yet (PICTYPE_UNINITIALIZED), a font of 8.25
/// point MS Serif. Visual Basic's runtime keeps the pictures of a form's
/// controls as such objects, saved with their CLSIDs before them.
pub static CLASSES: &[super::com::Class] = &[
    super::com::Class {
        clsid: picture::CLSID_STDPICTURE,
        dll: "OLEAUT32.DLL",
        name: "StdPicture",
        create: picture::create_object,
    },
    super::com::Class {
        clsid: font::CLSID_STDFONT,
        dll: "OLEAUT32.DLL",
        name: "StdFont",
        create: font::create_object,
    },
];

/// DllGetClassObject(clsid, iid, out): the class object of one of
/// `CLASSES`.
fn dll_get_class_object(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(super::ole32::dll_get_class_object(cpu, DLL.name, args))
}

/// CreateTypeLib2(kind, file, out): a type library to write, which the
/// built-in OLEAUT32 doesn't make yet. The call does what a call of a
/// missing function does, failing with E_NOTIMPL for a program's own
/// code; Windows gives an ICreateTypeLib2.
fn create_type_lib2(cpu: &mut Cpu, _: &[u32]) -> Option<u32> {
    super::not_written(cpu, DLL.name, "CreateTypeLib2", super::com::E_NOTIMPL)
}

/// DllRegisterServer() and DllUnregisterServer(): S_OK, as the built-in
/// OLEPRO32 answers. The Visual Basic 6 runtime's setup, which Rockman
/// X8's runs, registers OLEAUT32 again after copying it, and fails when
/// the function isn't there.
fn register_server(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(S_OK)
}

/// The vtables, by their places in this list. ITypeLib's and ITypeInfo's
/// are ITypeLib2's and ITypeInfo2's, as Windows 98's objects have them.
static VTABLES: &[Vtable] = &[
    Vtable {
        name: "ITypeLib",
        methods: &[
            "ITypeLib_QueryInterface",
            "ITypeLib_AddRef",
            "ITypeLib_Release",
            "ITypeLib_GetTypeInfoCount",
            "ITypeLib_GetTypeInfo",
            "ITypeLib_GetTypeInfoType",
            "ITypeLib_GetTypeInfoOfGuid",
            "ITypeLib_GetLibAttr",
            "ITypeLib_GetTypeComp",
            "ITypeLib_GetDocumentation",
            "ITypeLib_IsName",
            "ITypeLib_FindName",
            "ITypeLib_ReleaseTLibAttr",
            "ITypeLib2_GetCustData",
            "ITypeLib2_GetLibStatistics",
            "ITypeLib2_GetDocumentation2",
            "ITypeLib2_GetAllCustData",
        ],
    },
    Vtable {
        name: "ITypeInfo",
        methods: &[
            "ITypeInfo_QueryInterface",
            "ITypeInfo_AddRef",
            "ITypeInfo_Release",
            "ITypeInfo_GetTypeAttr",
            "ITypeInfo_GetTypeComp",
            "ITypeInfo_GetFuncDesc",
            "ITypeInfo_GetVarDesc",
            "ITypeInfo_GetNames",
            "ITypeInfo_GetRefTypeOfImplType",
            "ITypeInfo_GetImplTypeFlags",
            "ITypeInfo_GetIDsOfNames",
            "ITypeInfo_Invoke",
            "ITypeInfo_GetDocumentation",
            "ITypeInfo_GetDllEntry",
            "ITypeInfo_GetRefTypeInfo",
            "ITypeInfo_AddressOfMember",
            "ITypeInfo_CreateInstance",
            "ITypeInfo_GetMops",
            "ITypeInfo_GetContainingTypeLib",
            "ITypeInfo_ReleaseTypeAttr",
            "ITypeInfo_ReleaseFuncDesc",
            "ITypeInfo_ReleaseVarDesc",
            "ITypeInfo2_GetTypeKind",
            "ITypeInfo2_GetTypeFlags",
            "ITypeInfo2_GetFuncIndexOfMemId",
            "ITypeInfo2_GetVarIndexOfMemId",
            "ITypeInfo2_GetCustData",
            "ITypeInfo2_GetFuncCustData",
            "ITypeInfo2_GetParamCustData",
            "ITypeInfo2_GetVarCustData",
            "ITypeInfo2_GetImplTypeCustData",
            "ITypeInfo2_GetDocumentation2",
            "ITypeInfo2_GetAllCustData",
            "ITypeInfo2_GetAllFuncCustData",
            "ITypeInfo2_GetAllParamCustData",
            "ITypeInfo2_GetAllVarCustData",
            "ITypeInfo2_GetAllImplTypeCustData",
        ],
    },
    Vtable {
        name: "ICreateErrorInfo",
        methods: &[
            "IErrorInfo_QueryInterface",
            "IErrorInfo_AddRef",
            "IErrorInfo_Release",
            "ICreateErrorInfo_SetGUID",
            "ICreateErrorInfo_SetSource",
            "ICreateErrorInfo_SetDescription",
            "ICreateErrorInfo_SetHelpFile",
            "ICreateErrorInfo_SetHelpContext",
        ],
    },
    Vtable {
        name: "IErrorInfo",
        methods: &[
            "IErrorInfo_QueryInterface",
            "IErrorInfo_AddRef",
            "IErrorInfo_Release",
            "IErrorInfo_GetGUID",
            "IErrorInfo_GetSource",
            "IErrorInfo_GetDescription",
            "IErrorInfo_GetHelpFile",
            "IErrorInfo_GetHelpContext",
        ],
    },
    Vtable {
        name: "IFont",
        methods: &[
            "IFont_QueryInterface",
            "IFont_AddRef",
            "IFont_Release",
            "IFont_get_Name",
            "IFont_put_Name",
            "IFont_get_Size",
            "IFont_put_Size",
            "IFont_get_Bold",
            "IFont_put_Bold",
            "IFont_get_Italic",
            "IFont_put_Italic",
            "IFont_get_Underline",
            "IFont_put_Underline",
            "IFont_get_Strikethrough",
            "IFont_put_Strikethrough",
            "IFont_get_Weight",
            "IFont_put_Weight",
            "IFont_get_Charset",
            "IFont_put_Charset",
            "IFont_get_hFont",
            "IFont_Clone",
            "IFont_IsEqual",
            "IFont_SetRatio",
            "IFont_QueryTextMetrics",
            "IFont_AddRefHfont",
            "IFont_ReleaseHfont",
            "IFont_SetHdc",
        ],
    },
    Vtable {
        name: "IFontDisp",
        methods: &[
            "IFont_QueryInterface",
            "IFont_AddRef",
            "IFont_Release",
            "IFontDisp_GetTypeInfoCount",
            "IFontDisp_GetTypeInfo",
            "IFontDisp_GetIDsOfNames",
            "IFontDisp_Invoke",
        ],
    },
    Vtable {
        name: "IFontPersistStream",
        methods: &[
            "IFont_QueryInterface",
            "IFont_AddRef",
            "IFont_Release",
            "IFont_GetClassID",
            "IFont_IsDirty",
            "IFont_Load",
            "IFont_Save",
            "IFont_GetSizeMax",
        ],
    },
    Vtable {
        name: "IFontConnectionPointContainer",
        methods: &[
            "IFont_QueryInterface",
            "IFont_AddRef",
            "IFont_Release",
            "IFont_EnumConnectionPoints",
            "IFont_FindConnectionPoint",
        ],
    },
    Vtable {
        name: "IFontPersistPropertyBag",
        methods: &[
            "IFont_QueryInterface",
            "IFont_AddRef",
            "IFont_Release",
            "IFont_GetClassID",
            "IFont_InitNew",
            "IFont_LoadBag",
            "IFont_SaveBag",
        ],
    },
    Vtable {
        name: "IConnectionPoint",
        methods: &[
            "IConnectionPoint_QueryInterface",
            "IConnectionPoint_AddRef",
            "IConnectionPoint_Release",
            "IConnectionPoint_GetConnectionInterface",
            "IConnectionPoint_GetConnectionPointContainer",
            "IConnectionPoint_Advise",
            "IConnectionPoint_Unadvise",
            "IConnectionPoint_EnumConnections",
        ],
    },
    Vtable {
        name: "IPicture",
        methods: &[
            "IPicture_QueryInterface",
            "IPicture_AddRef",
            "IPicture_Release",
            "IPicture_get_Handle",
            "IPicture_get_hPal",
            "IPicture_get_Type",
            "IPicture_get_Width",
            "IPicture_get_Height",
            "IPicture_Render",
            "IPicture_set_hPal",
            "IPicture_get_CurDC",
            "IPicture_SelectPicture",
            "IPicture_get_KeepOriginalFormat",
            "IPicture_put_KeepOriginalFormat",
            "IPicture_PictureChanged",
            "IPicture_SaveAsFile",
            "IPicture_get_Attributes",
        ],
    },
    Vtable {
        name: "IPictureDisp",
        methods: &[
            "IPicture_QueryInterface",
            "IPicture_AddRef",
            "IPicture_Release",
            "IPictureDisp_GetTypeInfoCount",
            "IPictureDisp_GetTypeInfo",
            "IPictureDisp_GetIDsOfNames",
            "IPictureDisp_Invoke",
        ],
    },
    Vtable {
        name: "IPicturePersistStream",
        methods: &[
            "IPicture_QueryInterface",
            "IPicture_AddRef",
            "IPicture_Release",
            "IPicture_GetClassID",
            "IPicture_IsDirty",
            "IPicture_Load",
            "IPicture_Save",
            "IPicture_GetSizeMax",
        ],
    },
    Vtable {
        name: "IPictureConnectionPointContainer",
        methods: &[
            "IPicture_QueryInterface",
            "IPicture_AddRef",
            "IPicture_Release",
            "IPicture_EnumConnectionPoints",
            "IPicture_FindConnectionPoint",
        ],
    },
    Vtable {
        name: "IRecordInfo",
        methods: &[
            "IRecordInfo_QueryInterface",
            "IRecordInfo_AddRef",
            "IRecordInfo_Release",
            "IRecordInfo_RecordInit",
            "IRecordInfo_RecordClear",
            "IRecordInfo_RecordCopy",
            "IRecordInfo_GetGuid",
            "IRecordInfo_GetName",
            "IRecordInfo_GetSize",
            "IRecordInfo_GetTypeInfo",
            "IRecordInfo_GetField",
            "IRecordInfo_GetFieldNoCopy",
            "IRecordInfo_PutField",
            "IRecordInfo_PutFieldNoCopy",
            "IRecordInfo_GetFieldNames",
            "IRecordInfo_IsMatchingType",
            "IRecordInfo_RecordCreate",
            "IRecordInfo_RecordCreateCopy",
            "IRecordInfo_RecordDestroy",
        ],
    },
    Vtable {
        name: "IEnumConnections",
        methods: &[
            "IEnumConnections_QueryInterface",
            "IEnumConnections_AddRef",
            "IEnumConnections_Release",
            "IEnumConnections_Next",
            "IEnumConnections_Skip",
            "IEnumConnections_Reset",
            "IEnumConnections_Clone",
        ],
    },
];

/// OLEAUT32's state: its objects, each kept with the process it belongs
/// to.
#[derive(Clone, Debug, Default)]
pub struct State {
    /// The type libraries and the ITypeInfos of their types, by their
    /// ids, and the libraries as the model has them.
    libs: Vec<Option<typelib::Lib>>,
    infos: Vec<Option<typelib::Info>>,
    parsed: typelib::Parsed,
    /// The error objects, by their ids, and each thread's: (process,
    /// thread, interface).
    errors: Vec<Option<errorinfo::ErrorObject>>,
    thread_errors: Vec<(u32, u32, u32)>,
    /// The standard font objects and their HFONTs, and the standard
    /// picture objects.
    fonts: font::Saved,
}

crate::state_fields!(State {
    libs,
    infos,
    parsed,
    errors,
    thread_errors,
    fonts
});

/// The address of OLEAUT32's function `name`, for a task to call.
pub(crate) fn address_of(name: &str) -> u32 {
    let index = APIS
        .iter()
        .position(|a| a.name == name)
        .unwrap_or_else(|| panic!("OLEAUT32 has no {}", name));
    super::stubs::stub_address(dll_index(), index)
}

fn dll_index() -> usize {
    super::stubs::DLLS
        .iter()
        .position(|d| d.name == DLL.name)
        .expect("OLEAUT32 is a built-in DLL")
}

/// The place of the vtable `name` in `VTABLES`.
fn vtable(name: &str) -> usize {
    VTABLES
        .iter()
        .position(|v| v.name == name)
        .expect("a vtable of OLEAUT32's")
}

/// The id of a free slot of `table`, filled with `item`.
fn insert<T>(table: &mut Vec<Option<T>>, item: T) -> usize {
    match table.iter().position(Option::is_none) {
        Some(i) => {
            table[i] = Some(item);
            i
        }
        None => {
            table.push(Some(item));
            table.len() - 1
        }
    }
}

/// A process ended: its objects went with its heap.
pub fn process_ended(cpu: &mut Cpu, pid: u32) {
    typelib::process_ended(cpu, pid);
    errorinfo::process_ended(cpu, pid);
    font::process_ended(cpu, pid);
    picture::process_ended(cpu, pid);
}

/// The kinds of the tasks of the font and picture objects and of
/// DispCallFunc (`task::OLEAUT32_OBJECTS`), their first variable.
pub(super) const NOTIFY: u32 = 0;
pub(super) const FONT_LOAD: u32 = 1;
pub(super) const FONT_SAVE: u32 = 2;
pub(super) const ADVISE: u32 = 3;
pub(super) const PICTURE_LOAD: u32 = 4;
pub(super) const PICTURE_SAVE: u32 = 5;
/// DispCallFunc's call (dispcall.rs).
pub(super) const DISP_CALL: u32 = 6;
/// SafeArrayCreateEx's array of records (safearray.rs).
pub(super) const CREATE_RECORDS: u32 = 7;
/// VariantCopy's copy of a record of a program's IRecordInfo
/// (safearray.rs).
pub(super) const COPY_RECORD: u32 = 8;
/// A Variant operator's fetch of its objects' values (varmath.rs).
pub(super) const VAR_FETCH: u32 = 9;
/// VariantChangeType of an object's value (variant.rs).
pub(super) const CHANGE_DISPATCH: u32 = 10;
/// IFontDisp::Invoke's put of an object's value (font.rs).
pub(super) const FONT_PUT_DISPATCH: u32 = 11;

/// A step of a task of the font and picture objects or of DispCallFunc.
pub fn objects_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match t.var(0) {
        NOTIFY => connpt::notify_step(cpu, t),
        FONT_LOAD => font::load_step(cpu, t, value),
        FONT_SAVE => font::save_step(cpu, t, value),
        ADVISE => connpt::advise_step(cpu, t, value),
        PICTURE_SAVE => picture::save_step(cpu, t, value),
        DISP_CALL => dispcall::step(cpu, t, value),
        CREATE_RECORDS => safearray::create_records_step(cpu, t),
        COPY_RECORD => safearray::copy_record_step(cpu, t),
        VAR_FETCH => varmath::fetch_step(cpu, t, value),
        CHANGE_DISPATCH => variant::change_dispatch_step(cpu, t, value),
        FONT_PUT_DISPATCH => font::put_dispatch_step(cpu, t, value),
        _ => picture::load_step(cpu, t, value),
    }
}

/// A new BSTR of the string `s`, or 0 when memory is out.
fn bstr(cpu: &mut Cpu, s: &str) -> u32 {
    let units: Vec<u16> = s.encode_utf16().collect();
    let at = alloc(cpu, 0, 2 * units.len() as u32);
    if at != 0 {
        for (i, u) in units.iter().enumerate() {
            cpu.bus.guest_write_16(at + 2 * i as u32, *u);
        }
    }
    at
}

/// The Unicode string at `at`, None for NULL.
fn wide_string(cpu: &mut Cpu, at: u32) -> Option<String> {
    if at == 0 {
        return None;
    }
    let n = wide_len(cpu, at);
    let units: Vec<u16> = (0..n).map(|i| cpu.bus.guest_read_16(at + 2 * i)).collect();
    Some(String::from_utf16_lossy(&units))
}

/// `s` in the code page `page`.
fn ansi(page: super::nls::CodePage, s: &str) -> Vec<u8> {
    let units: Vec<u16> = s.encode_utf16().collect();
    page.encode(&units)
}

/// The Unicode path `s` as KERNEL32's functions take a path: in the
/// system's ANSI code page.
fn path_of(cpu: &Cpu, s: &str) -> String {
    crate::dosstr::from_bytes(&ansi(super::nls::ansi(cpu), s))
}

/// DispGetIDsOfNames(type, names, count, ids): the type's GetIDsOfNames.
fn disp_get_ids_of_names(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[info, names, count, ids] = args else {
        unreachable!()
    };
    // One of these ITypeInfos: its method takes the same arguments.
    if typelib::info_of(cpu, info).is_some() {
        return typelib::get_ids_of_names(cpu, args);
    }
    // An ITypeInfo of the program's own.
    let Some(method) = super::ole32::method(cpu, info, 10) else {
        return Some(super::com::E_INVALIDARG);
    };
    task::start(cpu, task::OLEAUT32, vec![method, info, names, count, ids], 0)
}

/// DispInvoke(this, info, member, flags, params, result, excepinfo,
/// arg_err): ITypeInfo::Invoke of `info` with the same arguments, as
/// Windows makes it.
fn disp_invoke(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    // ITypeInfo::Invoke takes the type before the object, and the rest
    // as they are.
    let (this, info) = (args[0], args[1]);
    let mut invoke_args = [0; 8];
    invoke_args[0] = info;
    invoke_args[1] = this;
    invoke_args[2..].copy_from_slice(&args[2..]);
    if typelib::info_of(cpu, info).is_some() {
        return invoke::invoke(cpu, &invoke_args);
    }
    let Some(method) = super::ole32::method(cpu, info, 11) else {
        return Some(super::com::E_INVALIDARG);
    };
    let mut vars = vec![method];
    vars.extend_from_slice(&invoke_args);
    task::start(cpu, task::OLEAUT32, vars, 0)
}

/// OleIconToCursor(instance, icon): a copy of the icon, as CopyCursor
/// makes one, which is what Wine gives.
pub(crate) fn ole_icon_to_cursor(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    super::user32::resource::copy_icon(cpu, &args[1..])
}

/// The task of the functions that call into the program:
/// DispGetIDsOfNames and DispInvoke call the type's method, its address
/// the first variable and its arguments the others, and return what it
/// does.
pub fn step(_: &mut Cpu, t: &mut Task, value: u32) -> Next {
    match t.step {
        0 => Next::call(t.var(0), &t.vars[1..], 1),
        _ => Next::Done(value),
    }
}

/// ITypeInfo::Invoke's task (invoke.rs).
pub fn invoke_step(cpu: &mut Cpu, t: &mut Task, value: u32) -> Next {
    invoke::step(cpu, t, value)
}

const S_OK: u32 = 0;

/// A new BSTR of `len` bytes, copied from `from` if it isn't 0: its
/// address, or 0 when memory is out.
fn alloc(cpu: &mut Cpu, from: u32, len: u32) -> u32 {
    let Some(size) = len.checked_add(6) else {
        return 0;
    };
    let block = super::ole32::task_alloc(cpu, size);
    if block == 0 {
        return 0;
    }
    let mut bytes = vec![0u8; size as usize];
    bytes[..4].copy_from_slice(&len.to_le_bytes());
    if from != 0 && cpu.bus.guest_probe(from, len as usize, false) {
        cpu.bus
            .guest_read_bytes(from, &mut bytes[4..4 + len as usize]);
    }
    cpu.bus.guest_write_bytes(block, &bytes);
    block + 4
}

/// A new BSTR of `text`, for a built-in object's method that gives one
/// (IVideoWindow::get_Caption): its address, or 0 when memory is out.
pub fn new_bstr(cpu: &mut Cpu, text: &str) -> u32 {
    let units: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let at = alloc(cpu, 0, units.len() as u32);
    if at != 0 {
        cpu.bus.guest_write_bytes(at, &units);
    }
    at
}

/// The length in characters of the Unicode string at `at`.
fn wide_len(cpu: &mut Cpu, at: u32) -> u32 {
    let mut n = 0;
    while cpu.bus.guest_probe(at + 2 * n, 2, false) && cpu.bus.guest_read_16(at + 2 * n) != 0 {
        n += 1;
    }
    n
}

/// The length in bytes of the BSTR `s`.
fn byte_len(cpu: &mut Cpu, s: u32) -> u32 {
    if s < 4 || !cpu.bus.guest_probe(s - 4, 4, false) {
        return 0;
    }
    cpu.bus.guest_read_32(s - 4)
}

/// OaBuildVersion(): Windows 98 SE's OLEAUT32.DLL, 2.40.4275, as the
/// minor version in the high word and the build in the low one. The
/// Visual Basic 5 runtime asks for it at start-up.
fn oa_build_version(_: &mut Cpu, _: &[u32]) -> Option<u32> {
    Some(40 << 16 | 4275)
}

/// SysAllocString(text): NULL for NULL.
fn sys_alloc_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let text = args[0];
    if text == 0 {
        return Some(0);
    }
    let n = wide_len(cpu, text);
    Some(alloc(cpu, text, 2 * n))
}

/// SysAllocStringLen(text, characters): uninitialized when text is NULL.
fn sys_alloc_string_len(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[text, n] = args else { unreachable!() };
    if n >= 0x8000_0000 / 2 {
        return Some(0);
    }
    Some(alloc(cpu, text, 2 * n))
}

/// SysAllocStringByteLen(bytes, length).
fn sys_alloc_string_byte_len(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[text, n] = args else { unreachable!() };
    if n >= 0x8000_0000 {
        return Some(0);
    }
    Some(alloc(cpu, text, n))
}

/// SysReAllocString(place, text): a new BSTR at `place`, the old freed.
/// With no text (NULL) it leaves none there
/// (`fixtures/probe-bstr-realloc`).
fn sys_realloc_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[place, text] = args else { unreachable!() };
    if text == 0 && place != 0 && cpu.bus.guest_probe(place, 4, true) {
        let old = cpu.bus.guest_read_32(place);
        cpu.bus.guest_write_32(place, 0);
        free(cpu, old);
        return Some(1);
    }
    let n = wide_len(cpu, text);
    realloc(cpu, place, text, n)
}

/// SysReAllocStringLen(place, text, characters). With no text (NULL), the
/// string keeps its own, as far as the new length goes
/// (`fixtures/probe-bstr-realloc`): Visual Basic 5 shortens the value of an
/// environment variable that way, and its setup program asked for the free
/// space of a drive without a letter (#4356).
fn sys_realloc_string_len(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let &[place, text, n] = args else {
        unreachable!()
    };
    if n >= 0x8000_0000 / 2 {
        return Some(0);
    }
    realloc(cpu, place, text, n)
}

fn realloc(cpu: &mut Cpu, place: u32, text: u32, n: u32) -> Option<u32> {
    if place == 0 || !cpu.bus.guest_probe(place, 4, true) {
        return Some(0);
    }
    let old = cpu.bus.guest_read_32(place);
    let mut kept = Vec::new();
    if text == 0 && old != 0 {
        let len = byte_len(cpu, old).min(2 * n) as usize;
        if !cpu.bus.guest_probe(old, len, false) {
            return None;
        }
        kept.resize(len, 0);
        cpu.bus.guest_read_bytes(old, &mut kept);
    }
    let new = alloc(cpu, text, 2 * n);
    if new == 0 {
        return Some(0);
    }
    cpu.bus.guest_write_bytes(new, &kept);
    cpu.bus.guest_write_32(place, new);
    // A page the system has to bring in makes the call run again, which
    // has to find the old string at `place`: it is freed only once every
    // page was there.
    if cpu.bus.guest_faulted() {
        free(cpu, new);
        return None;
    }
    free(cpu, old);
    Some(1)
}

fn free(cpu: &mut Cpu, s: u32) {
    if s >= 4 {
        super::ole32::task_free(cpu, s - 4);
    }
}

/// SysFreeString's work, for the other DLLs.
pub(crate) fn free_bstr(cpu: &mut Cpu, s: u32) {
    free(cpu, s);
}

/// A new BSTR holding `bytes`, its length in bytes theirs: its address,
/// or 0 when memory is out.
pub(crate) fn bstr_of_bytes(cpu: &mut Cpu, bytes: &[u8]) -> u32 {
    let at = alloc(cpu, 0, bytes.len() as u32);
    if at != 0 {
        cpu.bus.guest_write_bytes(at, bytes);
    }
    at
}

/// A copy of the BSTR `s` (0 for 0), or 0 when memory is out.
pub(crate) fn copy_bstr(cpu: &mut Cpu, s: u32) -> u32 {
    if s == 0 {
        return 0;
    }
    let n = byte_len(cpu, s);
    alloc(cpu, s, n)
}

fn sys_free_string(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    free(cpu, args[0]);
    Some(0)
}

fn sys_string_len(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(byte_len(cpu, args[0]) / 2)
}

fn sys_string_byte_len(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    Some(byte_len(cpu, args[0]))
}

/// VariantInit(variant): VT_EMPTY.
fn variant_init(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    if cpu.bus.guest_probe(args[0], 2, true) {
        cpu.bus.guest_write_16(args[0], 0);
    }
    Some(0)
}

/// VariantClear(variant): a BSTR is freed, an interface released, an
/// array (VT_ARRAY) destroyed with what its elements hold.
fn variant_clear(cpu: &mut Cpu, args: &[u32]) -> Option<u32> {
    let at = args[0];
    if !cpu.bus.guest_probe(at, 16, true) {
        return Some(S_OK);
    }
    if !variant::valid_type(cpu.bus.guest_read_16(at)) {
        return Some(variant::DISP_E_BADVARTYPE);
    }
    let mut calls = Vec::new();
    safearray::clear_variant(cpu, at, &mut calls);
    super::ole32::call_list(cpu, S_OK, &calls)
}
