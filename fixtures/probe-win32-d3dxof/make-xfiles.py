"""Write the synthetic binary templates and text objects."""
from pathlib import Path
import struct
import sys
import uuid

base = Path(sys.argv[1])
vec_id = "84cbf201-a0b1-42b9-9d0c-526a63a10001"
leaf_id = "84cbf201-a0b1-42b9-9d0c-526a63a10002"
scene_id = "84cbf201-a0b1-42b9-9d0c-526a63a10003"
header_id = "84cbf201-a0b1-42b9-9d0c-526a63a10004"
note_id = "84cbf201-a0b1-42b9-9d0c-526a63a10005"

def tok(*codes):
    return struct.pack("<" + "H" * len(codes), *codes)

def name(word):
    raw = word.encode("ascii")
    return struct.pack("<HI", 1, len(raw)) + raw

def guid(value):
    return tok(5) + uuid.UUID(value).bytes_le

def template(type_name, type_id, body):
    return tok(31) + name(type_name) + tok(10) + guid(type_id) + body + tok(11)

def primitive(kind, field):
    return tok(kind) + name(field) + tok(20)

def ref(kind, field):
    return name(kind) + name(field) + tok(20)

def array(kind, field, count):
    return tok(52) + name(kind) + name(field) + tok(14) + name(count) + tok(15, 20)

binary = b"xof 0302bin 0064"
binary += template("ProbeVec", vec_id, primitive(42, "x") + primitive(42, "y"))
binary += template("ProbeLeaf", leaf_id, primitive(41, "id") + ref("ProbeVec", "pos"))
binary += template(
    "ProbeScene",
    scene_id,
    primitive(41, "tag") + primitive(41, "count")
    + array("ProbeVec", "points", "count") + tok(14, 18, 18, 18, 15),
)
binary += template("ProbeHeader", header_id, primitive(40, "major")
    + primitive(40, "minor") + primitive(41, "flags"))
binary += template("ProbeNote", note_id, primitive(49, "label"))
(base / "TMPL.X").write_bytes(binary)

header = "xof 0302txt 0064"
text_templates = f"""
template ProbeVec {{ <{vec_id}> FLOAT x; FLOAT y; }}
template ProbeLeaf {{ <{leaf_id}> DWORD id; ProbeVec pos; }}
template ProbeScene {{
 <{scene_id}>
 DWORD tag;
 DWORD count;
 array ProbeVec points[count];
 [...]
}}
template ProbeHeader {{
 <{header_id}>
 WORD major; WORD minor; DWORD flags;
}}
template ProbeNote {{ <{note_id}> STRING label; }}
"""
objects = """
 ProbeLeaf Shared { <84cbf201-a0b1-42b9-9d0c-526a63a100c0>
 287454020;
 1.25;-2.5;;
}
ProbeScene Scene {
 4660;
 2;
 1.25;-2.5;,
 3.75;4.5;;
 ProbeLeaf Embedded { 287454021; 0.5;-1.0;; }
 { Shared }
}
ProbeLeaf {
 3;
 9.0;8.0;;
}
ProbeHeader Version { 4660; 22136; 2309737967; }
ProbeNote Comment { "alpha"; }
"""
(base / "TREE.X").write_text(header + objects, encoding="ascii")
(base / "INLINE.X").write_text(header + text_templates + objects, encoding="ascii")
(base / "BAD.X").write_text(header + "\nProbeLeaf Invalid { 3;\n", encoding="ascii")
(base / "BADHDR.X").write_text("bad 0302txt 0064" + objects, encoding="ascii")

# Same payload as the first text object, using the documented list records.
binary_object = b"xof 0302bin 0032"
binary_object += name("ProbeLeaf") + name("Packed") + tok(10)
binary_object += tok(6) + struct.pack("<II", 1, 287454020)
binary_object += tok(7) + struct.pack("<Iff", 2, 1.25, -2.5)
binary_object += tok(11)
(base / "BINARY.X").write_bytes(binary_object)

# Shapes that exporters of the late 1990s wrote: a name with a hyphen, a
# template whose member has a type no template defines, and a stray
# value inside an array.
(base / "HYPHEN.X").write_text(header + """
ProbeLeaf frm-Leaf { 5; 1.0;2.0;; }
ProbeScene Holder { 6; 0; ; { frm-Leaf } }
""", encoding="ascii")
odd_id = "84cbf201-a0b1-42b9-9d0c-526a63a10006"
after = "ProbeLeaf After { 7; 3.0;4.0;; }\n"
# A registered template declared again, with an undefined member type.
(base / "REDECL.X").write_text(header + f"""
template ProbeLeaf {{ <{leaf_id}> DWORD id; Pr0beVec pos; }}
""" + after, encoding="ascii")
# A new template with an undefined member type that no object uses.
(base / "UNUSED.X").write_text(header + f"""
template ProbeOdd {{ <{odd_id}> DWORD a; MissingType b; }}
""" + after, encoding="ascii")
# The same template, used by an object.
(base / "USED.X").write_text(header + f"""
template ProbeOdd {{ <{odd_id}> DWORD a; MissingType b; }}
ProbeOdd Odd {{ 1; 2; }}
""" + after, encoding="ascii")
# The binary form of REDECL.X.
redecl = b"xof 0302bin 0032"
redecl += template("ProbeLeaf", leaf_id, primitive(41, "id") + ref("probeVector", "pos"))
redecl += name("ProbeLeaf") + name("After") + tok(10)
redecl += tok(6) + struct.pack("<II", 1, 7)
redecl += tok(7) + struct.pack("<Iff", 2, 3.0, 4.0)
redecl += tok(11)
(base / "REDECLB.X").write_bytes(redecl)
# A stray integer after a comma between two array elements.
(base / "STRAY.X").write_text(header + """
ProbeScene Stray { 8; 3; 1.0;2.0;, 3.0;4.0;,1
 5.0;6.0;; }
""" + after, encoding="ascii")
