// Pk3dsRef: prints what pk3DS's GARC and DARC code reads from a file, for tools/make_fixtures.py and
// for comparisons on local files.
//
//   Pk3dsRef garc-dump [--hash] FILE...   entries of GARCs
//   Pk3dsRef garc-pack VERSION PAD OUT DIR   writes a GARC with pk3DS's packer
//   Pk3dsRef darc-dump [--hash] FILE...   entries of DARCs
//
// With --hash the bytes of each file are an FNV-1a hash instead of hex.
using System;
using System.IO;
using System.Text;
using pk3DS.Core.CTR;

namespace pk3DS.Core
{
    // pk3DS compresses with its own LZSS. Not used here.
    public static class LZSS
    {
        public static void Decompress(string a, string b) => throw new NotSupportedException();
        public static void Decompress(Stream a, long n, Stream b) => throw new NotSupportedException();
        public static void Compress(string a, string b) => throw new NotSupportedException();
        public static void Compress(Stream a, long n, Stream b, bool original) => throw new NotSupportedException();
    }
}

static class Program
{
    static bool hash;

    static string Show(byte[] data, long offset, long length)
    {
        if (offset < 0 || length < 0 || offset + length > data.Length) return "outside";
        var bytes = new ReadOnlySpan<byte>(data, (int)offset, (int)length);
        if (!hash) return Convert.ToHexString(bytes).ToLowerInvariant();
        ulong h = 0xcbf29ce484222325;
        foreach (var b in bytes) h = (h ^ b) * 0x100000001b3;
        return h.ToString("x16");
    }

    static void GarcDump(string path)
    {
        var data = File.ReadAllBytes(path);
        var garc = GARC.UnpackGARC(path);
        var sb = new StringBuilder();
        sb.Append($"garc version {garc.Version:x} entries {garc.fato.EntryCount}\n");
        for (int i = 0; i < garc.fato.EntryCount; i++)
        {
            var e = garc.fatb.Entries[i];
            sb.Append($"entry {i} vector {e.Vector:x8}\n");
            for (int s = 0; s < 32; s++)
            {
                var sub = e.SubEntries[s];
                if (!sub.Exists) continue;
                long at = (long)garc.DataOffset + sub.Start;
                sb.Append($" file {s} offset {at} length {sub.Length} data {Show(data, at, sub.Length)}\n");
            }
        }
        Console.Out.Write(sb.ToString());
    }

    static void DarcDump(string path)
    {
        var data = File.ReadAllBytes(path);
        var darc = new DARC(data);
        if (darc.Entries == null) throw new Exception("not read");
        var sb = new StringBuilder();
        sb.Append($"darc entries {darc.Entries.Length}\n");
        for (int i = 0; i < darc.Entries.Length; i++)
        {
            var e = darc.Entries[i];
            var name = darc.FileNameTable[i].FileName;
            if (e.IsFolder)
                sb.Append($"dir {i} name {name} parent {e.DataOffset} end {e.DataLength}\n");
            else
                sb.Append($"file {i} name {name} offset {e.DataOffset} length {e.DataLength} data {Show(data, e.DataOffset, e.DataLength)}\n");
        }
        Console.Out.Write(sb.ToString());
    }

    static int Main(string[] args)
    {
        int i = 1;
        if (i < args.Length && args[i] == "--hash") { hash = true; i++; }
        switch (args[0])
        {
            case "garc-pack":
                GARC.PackGARC(args[4], args[3], Convert.ToInt32(args[1], 16), int.Parse(args[2]));
                return 0;
            case "garc-dump":
            case "darc-dump":
                for (; i < args.Length; i++)
                {
                    Console.Out.Write($"file {Path.GetFileName(args[i])}\n");
                    try { if (args[0] == "garc-dump") GarcDump(args[i]); else DarcDump(args[i]); }
                    catch (Exception) { Console.Out.Write("error\n"); }
                }
                return 0;
        }
        return 1;
    }
}
