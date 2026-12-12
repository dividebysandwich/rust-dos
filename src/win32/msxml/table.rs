//! MSXML.DLL's functions and the vtables of its interfaces, in msxml.h's
//! order. The functions are only added to at the end (see `stubs`).

use super::*;
use crate::win32::stubs::{Api, Conv, Handler, Vtable};

const fn stdcall(name: &'static str, ordinal: u16, args: u8, handler: Handler) -> Api {
    Api {
        name,
        ordinal,
        args,
        conv: Conv::Stdcall,
        handler,
    }
}

/// A method: MSXML's own code, not exported. `args` counts `this`, and
/// a VARIANT passed by value as four.
const fn method(name: &'static str, args: u8, handler: Handler) -> Api {
    stdcall(name, 0, args, handler)
}

/// The methods every DOM node has, IXMLDOMNode's after IDispatch's.
macro_rules! node_methods {
    () => {
        [
            "Unknown_QueryInterface",
            "Unknown_AddRef",
            "Unknown_Release",
            "Dispatch_GetTypeInfoCount",
            "Dispatch_GetTypeInfo",
            "Dispatch_GetIDsOfNames",
            "Dispatch_Invoke",
            "Node_get_nodeName",
            "Node_get_nodeValue",
            "Node_put_nodeValue",
            "Node_get_nodeType",
            "Node_get_parentNode",
            "Node_get_childNodes",
            "Node_get_firstChild",
            "Node_get_lastChild",
            "Node_get_previousSibling",
            "Node_get_nextSibling",
            "Node_get_attributes",
            "Node_insertBefore",
            "Node_replaceChild",
            "Node_removeChild",
            "Node_appendChild",
            "Node_hasChildNodes",
            "Node_get_ownerDocument",
            "Node_cloneNode",
            "Node_get_nodeTypeString",
            "Node_get_text",
            "Node_put_text",
            "Node_get_specified",
            "Node_get_definition",
            "Node_get_nodeTypedValue",
            "Node_put_nodeTypedValue",
            "Node_get_dataType",
            "Node_put_dataType",
            "Node_get_xml",
            "Node_transformNode",
            "Node_selectNodes",
            "Node_selectSingleNode",
            "Node_get_parsed",
            "Node_get_namespaceURI",
            "Node_get_prefix",
            "Node_get_baseName",
            "Node_transformNodeToObject",
        ]
    };
}

/// IXMLDOMCharacterData's methods after IXMLDOMNode's.
macro_rules! character_methods {
    () => {
        [
            "Char_get_data",
            "Char_put_data",
            "Char_get_length",
            "Char_substringData",
            "Char_appendData",
            "Char_insertData",
            "Char_deleteData",
            "Char_replaceData",
        ]
    };
}

const NODE: [&str; 43] = node_methods!();
const CHARACTER: [&str; 8] = character_methods!();

const fn concat<const A: usize, const B: usize, const C: usize>(
    a: [&'static str; A],
    b: [&'static str; B],
) -> [&'static str; C] {
    let mut out = [""; C];
    let mut i = 0;
    while i < A {
        out[i] = a[i];
        i += 1;
    }
    while i < C {
        out[i] = b[i - A];
        i += 1;
    }
    out
}

const DOCUMENT: [&str; 74] = concat(
    NODE,
    [
        "Document_get_doctype",
        "Document_get_implementation",
        "Document_get_documentElement",
        "Document_putref_documentElement",
        "Document_createElement",
        "Document_createDocumentFragment",
        "Document_createTextNode",
        "Document_createComment",
        "Document_createCDATASection",
        "Document_createProcessingInstruction",
        "Document_createAttribute",
        "Document_createEntityReference",
        "Document_getElementsByTagName",
        "Document_createNode",
        "Document_nodeFromID",
        "Document_load",
        "Document_get_readyState",
        "Document_get_parseError",
        "Document_get_url",
        "Document_get_async",
        "Document_put_async",
        "Document_abort",
        "Document_loadXML",
        "Document_save",
        "Document_get_validateOnParse",
        "Document_put_validateOnParse",
        "Document_get_resolveExternals",
        "Document_put_resolveExternals",
        "Document_get_preserveWhiteSpace",
        "Document_put_preserveWhiteSpace",
        "Document_put_onreadystatechange",
    ],
);
// put_ondataavailable and put_ontransformnode follow; `concat` takes
// two arrays, so they are added here.
const DOCUMENT_ALL: [&str; 76] = concat(
    DOCUMENT,
    [
        "Document_put_ondataavailable",
        "Document_put_ontransformnode",
    ],
);

const ELEMENT: [&str; 52] = concat(
    NODE,
    [
        "Element_get_tagName",
        "Element_getAttribute",
        "Element_setAttribute",
        "Element_removeAttribute",
        "Element_getAttributeNode",
        "Element_setAttributeNode",
        "Element_removeAttributeNode",
        "Element_getElementsByTagName",
        "Element_normalize",
    ],
);

const ATTRIBUTE: [&str; 46] = concat(
    NODE,
    [
        "Attribute_get_name",
        "Attribute_get_value",
        "Attribute_put_value",
    ],
);

const COMMENT: [&str; 51] = concat(NODE, CHARACTER);
const TEXT: [&str; 52] = concat(COMMENT, ["Text_splitText"]);

const PI: [&str; 46] = concat(NODE, ["PI_get_target", "PI_get_data", "PI_put_data"]);

const DOCTYPE: [&str; 46] = concat(
    NODE,
    [
        "DocumentType_get_name",
        "DocumentType_get_entities",
        "DocumentType_get_notations",
    ],
);

const DISPATCH: [&str; 7] = [
    "Unknown_QueryInterface",
    "Unknown_AddRef",
    "Unknown_Release",
    "Dispatch_GetTypeInfoCount",
    "Dispatch_GetTypeInfo",
    "Dispatch_GetIDsOfNames",
    "Dispatch_Invoke",
];

const NODE_LIST: [&str; 12] = concat(
    DISPATCH,
    [
        "List_get_item",
        "List_get_length",
        "List_nextNode",
        "List_reset",
        "List_get__newEnum",
    ],
);

const NAMED_NODE_MAP: [&str; 17] = concat(
    DISPATCH,
    [
        "Map_getNamedItem",
        "Map_setNamedItem",
        "Map_removeNamedItem",
        "Map_get_item",
        "Map_get_length",
        "Map_getQualifiedItem",
        "Map_removeQualifiedItem",
        "Map_nextNode",
        "Map_reset",
        "Map_get__newEnum",
    ],
);

const PARSE_ERROR: [&str; 14] = concat(
    DISPATCH,
    [
        "Error_get_errorCode",
        "Error_get_url",
        "Error_get_reason",
        "Error_get_srcText",
        "Error_get_line",
        "Error_get_linepos",
        "Error_get_filepos",
    ],
);

const IMPLEMENTATION: [&str; 8] = concat(DISPATCH, ["Implementation_hasFeature"]);

pub(super) static VTABLES: &[Vtable] = &[
    Vtable {
        name: "IXMLDOMDocument",
        methods: &DOCUMENT_ALL,
    },
    Vtable {
        name: "IXMLDOMElement",
        methods: &ELEMENT,
    },
    Vtable {
        name: "IXMLDOMAttribute",
        methods: &ATTRIBUTE,
    },
    Vtable {
        name: "IXMLDOMText",
        methods: &TEXT,
    },
    Vtable {
        name: "IXMLDOMCDATASection",
        methods: &TEXT,
    },
    Vtable {
        name: "IXMLDOMComment",
        methods: &COMMENT,
    },
    Vtable {
        name: "IXMLDOMProcessingInstruction",
        methods: &PI,
    },
    Vtable {
        name: "IXMLDOMDocumentType",
        methods: &DOCTYPE,
    },
    Vtable {
        name: "IXMLDOMNode",
        methods: &NODE,
    },
    Vtable {
        name: "IXMLDOMNodeList",
        methods: &NODE_LIST,
    },
    Vtable {
        name: "IXMLDOMNamedNodeMap",
        methods: &NAMED_NODE_MAP,
    },
    Vtable {
        name: "IXMLDOMParseError",
        methods: &PARSE_ERROR,
    },
    Vtable {
        name: "IXMLDOMImplementation",
        methods: &IMPLEMENTATION,
    },
];

/// The functions: the four a COM server exports, then the methods.
pub(super) static APIS: &[Api] = &[
    stdcall("DllCanUnloadNow", 1, 0, dll_can_unload_now),
    stdcall("DllGetClassObject", 2, 3, dll_get_class_object),
    stdcall("DllRegisterServer", 3, 0, dll_register_server),
    stdcall("DllUnregisterServer", 4, 0, dll_register_server),
    // IUnknown and IDispatch, of every interface.
    method("Unknown_QueryInterface", 3, query_interface),
    method("Unknown_AddRef", 1, add_ref),
    method("Unknown_Release", 1, release),
    method("Dispatch_GetTypeInfoCount", 2, get_type_info_count),
    method("Dispatch_GetTypeInfo", 4, get_type_info),
    method("Dispatch_GetIDsOfNames", 6, get_ids_of_names),
    method("Dispatch_Invoke", 9, invoke),
    // IXMLDOMNode.
    method("Node_get_nodeName", 2, node_get_node_name),
    method("Node_get_nodeValue", 2, node_get_node_value),
    method("Node_put_nodeValue", 5, node_put_node_value),
    method("Node_get_nodeType", 2, node_get_node_type),
    method("Node_get_parentNode", 2, node_get_parent_node),
    method("Node_get_childNodes", 2, node_get_child_nodes),
    method("Node_get_firstChild", 2, node_get_first_child),
    method("Node_get_lastChild", 2, node_get_last_child),
    method("Node_get_previousSibling", 2, node_get_previous_sibling),
    method("Node_get_nextSibling", 2, node_get_next_sibling),
    method("Node_get_attributes", 2, node_get_attributes),
    method("Node_insertBefore", 7, node_insert_before),
    method("Node_replaceChild", 4, node_replace_child),
    method("Node_removeChild", 3, node_remove_child),
    method("Node_appendChild", 3, node_append_child),
    method("Node_hasChildNodes", 2, node_has_child_nodes),
    method("Node_get_ownerDocument", 2, node_get_owner_document),
    method("Node_cloneNode", 3, node_clone_node),
    method("Node_get_nodeTypeString", 2, node_get_node_type_string),
    method("Node_get_text", 2, node_get_text),
    method("Node_put_text", 2, node_put_text),
    method("Node_get_specified", 2, node_get_specified),
    method("Node_get_definition", 2, node_get_definition),
    method("Node_get_nodeTypedValue", 2, node_get_node_typed_value),
    method("Node_put_nodeTypedValue", 5, node_put_node_typed_value),
    method("Node_get_dataType", 2, node_get_data_type),
    method("Node_put_dataType", 2, node_put_data_type),
    method("Node_get_xml", 2, node_get_xml),
    method("Node_transformNode", 3, node_transform_node),
    method("Node_selectNodes", 3, node_select_nodes),
    method("Node_selectSingleNode", 3, node_select_single_node),
    method("Node_get_parsed", 2, node_get_parsed),
    method("Node_get_namespaceURI", 2, node_get_namespace_uri),
    method("Node_get_prefix", 2, node_get_prefix),
    method("Node_get_baseName", 2, node_get_base_name),
    method(
        "Node_transformNodeToObject",
        6,
        node_transform_node_to_object,
    ),
    // IXMLDOMDocument.
    method("Document_get_doctype", 2, document_get_doctype),
    method(
        "Document_get_implementation",
        2,
        document_get_implementation,
    ),
    method(
        "Document_get_documentElement",
        2,
        document_get_document_element,
    ),
    method(
        "Document_putref_documentElement",
        2,
        document_putref_document_element,
    ),
    method("Document_createElement", 3, document_create_element),
    method(
        "Document_createDocumentFragment",
        2,
        document_create_document_fragment,
    ),
    method("Document_createTextNode", 3, document_create_text_node),
    method("Document_createComment", 3, document_create_comment),
    method(
        "Document_createCDATASection",
        3,
        document_create_cdata_section,
    ),
    method(
        "Document_createProcessingInstruction",
        4,
        document_create_pi,
    ),
    method("Document_createAttribute", 3, document_create_attribute),
    method(
        "Document_createEntityReference",
        3,
        document_create_entity_reference,
    ),
    method(
        "Document_getElementsByTagName",
        3,
        document_get_elements_by_tag_name,
    ),
    method("Document_createNode", 8, document_create_node),
    method("Document_nodeFromID", 3, document_node_from_id),
    method("Document_load", 6, document_load),
    method("Document_get_readyState", 2, document_get_ready_state),
    method("Document_get_parseError", 2, document_get_parse_error),
    method("Document_get_url", 2, document_get_url),
    method("Document_get_async", 2, document_get_async),
    method("Document_put_async", 2, document_put_async),
    method("Document_abort", 1, document_abort),
    method("Document_loadXML", 3, document_load_xml),
    method("Document_save", 5, document_save),
    method(
        "Document_get_validateOnParse",
        2,
        document_get_validate_on_parse,
    ),
    method(
        "Document_put_validateOnParse",
        2,
        document_put_validate_on_parse,
    ),
    method(
        "Document_get_resolveExternals",
        2,
        document_get_resolve_externals,
    ),
    method(
        "Document_put_resolveExternals",
        2,
        document_put_resolve_externals,
    ),
    method(
        "Document_get_preserveWhiteSpace",
        2,
        document_get_preserve_white_space,
    ),
    method(
        "Document_put_preserveWhiteSpace",
        2,
        document_put_preserve_white_space,
    ),
    method(
        "Document_put_onreadystatechange",
        5,
        document_put_onreadystatechange,
    ),
    method(
        "Document_put_ondataavailable",
        5,
        document_put_ondataavailable,
    ),
    method(
        "Document_put_ontransformnode",
        5,
        document_put_ontransformnode,
    ),
    // IXMLDOMElement.
    method("Element_get_tagName", 2, element_get_tag_name),
    method("Element_getAttribute", 3, element_get_attribute),
    method("Element_setAttribute", 6, element_set_attribute),
    method("Element_removeAttribute", 2, element_remove_attribute),
    method("Element_getAttributeNode", 3, element_get_attribute_node),
    method("Element_setAttributeNode", 3, element_set_attribute_node),
    method(
        "Element_removeAttributeNode",
        3,
        element_remove_attribute_node,
    ),
    method(
        "Element_getElementsByTagName",
        3,
        element_get_elements_by_tag_name,
    ),
    method("Element_normalize", 1, element_normalize),
    // IXMLDOMAttribute.
    method("Attribute_get_name", 2, node_get_node_name),
    method("Attribute_get_value", 2, node_get_node_value),
    method("Attribute_put_value", 5, node_put_node_value),
    // IXMLDOMCharacterData and IXMLDOMText.
    method("Char_get_data", 2, char_get_data),
    method("Char_put_data", 2, node_put_text),
    method("Char_get_length", 2, char_get_length),
    method("Char_substringData", 4, char_substring_data),
    method("Char_appendData", 2, char_append_data),
    method("Char_insertData", 3, char_insert_data),
    method("Char_deleteData", 3, char_delete_data),
    method("Char_replaceData", 4, char_replace_data),
    method("Text_splitText", 3, text_split_text),
    // IXMLDOMProcessingInstruction.
    method("PI_get_target", 2, node_get_node_name),
    method("PI_get_data", 2, char_get_data),
    method("PI_put_data", 2, node_put_text),
    // IXMLDOMDocumentType.
    method("DocumentType_get_name", 2, node_get_node_name),
    method("DocumentType_get_entities", 2, doctype_get_entities),
    method("DocumentType_get_notations", 2, doctype_get_notations),
    // IXMLDOMNodeList.
    method("List_get_item", 3, list_get_item),
    method("List_get_length", 2, list_get_length),
    method("List_nextNode", 2, list_next_node),
    method("List_reset", 1, list_reset),
    method("List_get__newEnum", 2, list_get_new_enum),
    // IXMLDOMNamedNodeMap.
    method("Map_getNamedItem", 3, map_get_named_item),
    method("Map_setNamedItem", 3, map_set_named_item),
    method("Map_removeNamedItem", 3, map_remove_named_item),
    method("Map_get_item", 3, list_get_item),
    method("Map_get_length", 2, list_get_length),
    method("Map_getQualifiedItem", 4, map_get_qualified_item),
    method("Map_removeQualifiedItem", 4, map_remove_qualified_item),
    method("Map_nextNode", 2, list_next_node),
    method("Map_reset", 1, list_reset),
    method("Map_get__newEnum", 2, list_get_new_enum),
    // IXMLDOMParseError.
    method("Error_get_errorCode", 2, error_get_error_code),
    method("Error_get_url", 2, error_get_url),
    method("Error_get_reason", 2, error_get_reason),
    method("Error_get_srcText", 2, error_get_src_text),
    method("Error_get_line", 2, error_get_line),
    method("Error_get_linepos", 2, error_get_linepos),
    method("Error_get_filepos", 2, error_get_filepos),
    // IXMLDOMImplementation.
    method("Implementation_hasFeature", 4, implementation_has_feature),
];
