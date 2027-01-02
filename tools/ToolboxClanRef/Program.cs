// ToolboxClanRef FILE...: prints what Switch-Toolbox's CLAN reader (BCLAN.cs, see ToolboxClanRef.csproj) reads from each
// file, one line per item, floats as their bits, names as hex. `error` ends a file that the reader cannot take. Not a
// library: its output is what tests/files.rs of cartnip-bclan compares with.
using System;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Text;
using LayoutBXLYT;

static class Program
{
    static string Hex(string s) => string.Concat(s.Select(c => ((int)c & 0xFF).ToString("x2")));
    static string Hex(byte[] b) => b == null ? "" : Convert.ToHexString(b).ToLowerInvariant();
    static string Bits(float f) => BitConverter.SingleToUInt32Bits(f).ToString("x8");

    static void Dump(string path, StringBuilder o)
    {
        var bclan = new BCLAN();
        try
        {
            using var ms = new MemoryStream(File.ReadAllBytes(path));
            bclan.Load(ms);
        }
        catch (Exception e) { o.Append($"error {e.GetType().Name}\n"); return; }
        var h = bclan.BxlanHeader;
        o.Append($"version {h.VersionMajor:x2}{h.VersionMinor:x2}{h.VersionMicro:x2}{h.VersionMicro2:x2}\n");
        var bf = BindingFlags.NonPublic | BindingFlags.Public | BindingFlags.Instance;
        var unknown = (System.Collections.IEnumerable)typeof(BCLAN.Header).GetField("UnknownSections", bf).GetValue(h);
        foreach (SectionCommon s in unknown)
            o.Append($"other {s.Signature} {s.SectionSize} {(s.Data == null ? 0 : s.Data.Length)}\n");
        var p = h.AnimationTag;
        o.Append($"pat1 order {p.AnimationOrder} groups {p.Groups.Count} start {p.StartFrame} end {p.EndFrame} child {(p.ChildBinding ? 1 : 0)} name {Hex(p.Name)}\n");
        var pad = (byte[])typeof(BCLAN.PAT1).GetField("UnknownData", bf).GetValue(p);
        o.Append($"pat1 between {Hex(pad)}\n");
        for (int i = 0; i < p.Groups.Count; i++) o.Append($"group {i} {Hex(p.Groups[i])}\n");
        var a = h.AnimationInfo;
        o.Append($"pai1 frames {a.FrameSize} loop {(a.Loop ? 1 : 0)} textures {a.Textures.Count} entries {a.Entries.Count}\n");
        for (int i = 0; i < a.Textures.Count; i++) o.Append($"texture {i} {Hex(a.Textures[i])}\n");
        for (int i = 0; i < a.Entries.Count; i++)
        {
            var e = a.Entries[i];
            o.Append($"entry {i} name {Hex(e.Name)} target {(byte)e.Target} tags {e.Tags.Count}\n");
            for (int j = 0; j < e.Tags.Count; j++)
            {
                var t = e.Tags[j];
                o.Append($" tag {j} {Hex(t.Tag)} curves {t.Entries.Count}\n");
                for (int k = 0; k < t.Entries.Count; k++)
                {
                    var c = t.Entries[k];
                    o.Append($"  curve {k} index {c.Index} target {c.AnimationTarget} type {(byte)c.CurveType} keys {c.KeyFrames.Count}\n");
                    for (int m = 0; m < c.KeyFrames.Count; m++)
                    {
                        var f = c.KeyFrames[m];
                        o.Append($"   key {m} frame {Bits(f.Frame)} value {Bits(f.Value)} slope {Bits(f.Slope)}\n");
                    }
                }
            }
        }
    }

    static int Main(string[] args)
    {
        var o = new StringBuilder();
        foreach (var path in args)
        {
            o.Append($"file {Path.GetFileName(path)}\n");
            Dump(path, o);
        }
        var stdout = Console.OpenStandardOutput();
        var bytes = Encoding.UTF8.GetBytes(o.ToString());
        stdout.Write(bytes, 0, bytes.Length);
        return 0;
    }
}
