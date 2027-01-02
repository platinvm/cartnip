"""dump_cro.py CRO_PY FILE...: prints what wwylele's IDA loader for CRO files (IDA_plugin_CRO, cro.py, commit in the
pull request) reads from each file. The loader is Python 2 code for IDA: it is run here, not copied, with a stub
for `idaapi` that records what the loader would put in the database, and with three textual changes for Python 3
(`print`, and the strings read a byte at a time). Run by tools/make_fixtures.py and by hand on real files."""
import io, struct, sys, types

source = open(sys.argv[1], encoding="utf-8").read()
source = source.replace('print "Load OK"', "pass").replace("c == '\\0'", "c == b'\\0'").replace("name += c", "name += c.decode('latin-1')")
assert source.count("c == b'\\0'") == 3


class Reader(io.BytesIO):
    def file2base(self, *_):
        pass


def dump(path):
    out, segments = [], []
    ida = types.ModuleType("idaapi")
    ida.STT_VA = ida.SEG_CODE = 1
    ida.FIXUP_OFF32 = 0
    ida.enable_flags = lambda *a: None
    ida.get_long = lambda ea: 0
    ida.set_fixup = lambda *a: None
    ida.make_name_public = lambda *a: None
    ida.fixup_data_t = lambda: types.SimpleNamespace()

    def add_segm(_, start, end, name, kind):
        segments.append((start, end, kind))
        out.append(f"seg {name} {start - BASE:#x} {end - start:#x} {kind}")

    def segtype(ea):
        return ida.SEG_CODE if any(s <= ea < e and k == "CODE" for s, e, k in segments) else 2

    ida.add_segm = add_segm
    ida.segtype = segtype
    ida.patch_long = lambda ea, value: out.append(f"patch {ea - BASE:#x} {value & 0xFFFFFFFF:#x}")
    ida.do_name_anyway = lambda ea, name: out.append(f"name {ea - BASE:#x} {name}")
    ida.add_entry = lambda index, ea, name, code: out.append(f"entry {name} {ea - BASE:#x}")
    sys.modules["idaapi"] = ida
    module = {"__name__": "cro"}
    exec(compile(source, "cro.py", "exec"), module)
    data = open(path, "rb").read()
    module["load_cro"](Reader(data), False)
    return out


BASE = 0x00100000
for path in sys.argv[2:]:
    print("file", path)
    try:
        print("\n".join(dump(path)))
    except Exception as e:
        print("error", type(e).__name__, e)
