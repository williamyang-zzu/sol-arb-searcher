#!/usr/bin/env python3
"""Generate bounded Rust decoding from the pinned IDL; never a runtime decoder.

No network or third-party Python modules. Check in the output and run Rust tests.
Changing an IDL requires the repository's separate protocol-pin review.
"""
import hashlib
import json
import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
IDL = ROOT / "idl/jupiter_aggregator.json"
EXPECTED = "11e04af55c8b102ac4230b55cb77df7ab1ce30295f18e5cdb2432d8279e7b981"
raw = IDL.read_bytes()
assert hashlib.sha256(raw).hexdigest() == EXPECTED, "review protocol pin before regenerating"
types = {t["name"]: t["type"] for t in json.loads(raw)["types"]}

def references(t):
    if isinstance(t, dict):
        if "defined" in t:
            yield t["defined"]["name"]
        for v in t.values():
            yield from references(v)
    elif isinstance(t, list):
        for v in t:
            yield from references(v)

names, pending = set(), ["Swap"]
while pending:
    name = pending.pop()
    if name not in names:
        names.add(name)
        pending.extend(references(types[name]))

def field_name(s):
    return re.sub(r"(?<!^)(?=[A-Z])", "_", s).lower()

def rust(t):
    if isinstance(t, str):
        return "Vec<u8>" if t == "bytes" else t
    if "defined" in t:
        return t["defined"]["name"]
    if "vec" in t:
        return "Vec<" + rust(t["vec"]) + ">"
    if "option" in t:
        return "Option<" + rust(t["option"]) + ">"
    if "array" in t:
        return "[" + rust(t["array"][0]) + "; " + str(t["array"][1]) + "]"
    raise ValueError(t)

lines = [
    "//! GENERATED from the hash-pinned on-chain IDL by tests/router-branches/generate-jupiter-schema.py.",
    "//! Typed syntax only: a decoded enum does not establish account binding or prediction support.",
    "#![allow(clippy::enum_variant_names, clippy::too_many_lines)]",
    "use super::{Decode, Error, Reader};",
    'pub const IDL_SHA256: &str = "' + EXPECTED + '";',
]
for name in sorted(names):
    t = types[name]
    lines.append("#[derive(Clone, Debug, Eq, PartialEq)]")
    if t["kind"] == "struct":
        lines.append("pub struct " + name + " {")
        for f in t["fields"]:
            lines.append("pub " + field_name(f["name"]) + ": " + rust(f["type"]) + ",")
        lines.extend(["}", "impl Decode for " + name + " {", "fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {", "Ok(Self {"])
        for f in t["fields"]:
            lines.append(field_name(f["name"]) + ": Decode::decode(r)?,")
        lines.extend(["})", "}", "}"])
    else:
        assert t["kind"] == "enum" and len(t["variants"]) <= 256
        lines.append("pub enum " + name + " {")
        for v in t["variants"]:
            fs = v.get("fields", [])
            assert all("name" in f for f in fs)
            lines.append(v["name"] + (" {" + ",".join(field_name(f["name"]) + ": " + rust(f["type"]) for f in fs) + "}" if fs else "") + ",")
        lines.extend(["}", "impl Decode for " + name + " {", "fn decode(r: &mut Reader<'_>) -> Result<Self, Error> {", "match u8::decode(r)? {"])
        for tag, v in enumerate(t["variants"]):
            fs = v.get("fields", [])
            lines.append(str(tag) + " => Ok(Self::" + v["name"] + (" {" + ",".join(field_name(f["name"]) + ": Decode::decode(r)?" for f in fs) + "}" if fs else "") + "),")
        lines.extend(["_ => Err(Error::UnknownVariant),", "}", "}", "}"])
        if name == "Swap":
            lines.extend(["impl Swap {", "#[must_use]", "pub const fn name(&self) -> &'static str {", "match self {"])
            for v in t["variants"]:
                pattern = " {..}" if v.get("fields") else ""
                lines.append('Self::' + v["name"] + pattern + ' => "' + v["name"] + '",')
            lines.extend(["}", "}", "}"])
(ROOT / "crates/protocol-adapters/src/router/route_v2/schema.rs").write_text("\n".join(lines) + "\n")
