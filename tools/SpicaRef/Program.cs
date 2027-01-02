// SpicaRef: prints what SPICA (gdkchan, Unlicense) reads from CGFX and BCH files, for comparisons with
// cartnip-cgfx and cartnip-bch. SPICA is not part of this repository: give its checkout as -p:SpicaDir=...
//
//   SpicaRef dump FILE...     dictionaries (counts and names) and textures (size, format, mips, hash)
//   SpicaRef make OUTDIR      writes synthetic files with SPICA's own writers (see tools/make_fixtures.py)
//
// Textures are decoded by SPICA's own TextureConverter; the pixels, turned top row first, are reduced to the bits
// each format really has (so that the two ways of widening 5-bit values to 8 do not matter) and hashed with FNV-1a.
using System;
using System.Collections;
using System.IO;
using System.Linq;
using System.Text;
using SPICA.Formats.CtrGfx;
using SPICA.Formats.CtrGfx.Texture;
using SPICA.Formats.CtrH3D;
using SPICA.Formats.CtrH3D.Texture;
using SPICA.PICA.Commands;
using SPICA.PICA.Converters;


// Only the names of the objects and the whole textures: SPICA's full Gfx reader stops at the first
// model or animation it cannot read (most Pokemon X and Y files), and the dictionaries come first.
class Stub : SPICA.Formats.Common.INamed
{
    public uint TypeId;
    public GfxRevHeader Header;
    private string _Name;
    public string Name { get => _Name; set => _Name = value; }
}

class GfxLite
{
    public GfxDict<Stub> Models;
    public GfxDict<GfxTexture> Textures;
    public GfxDict<Stub> LUTs, Materials, Shaders, Cameras, Lights, Fogs, Scenes, SkeletalAnimations,
        MaterialAnimations, VisibilityAnimations, CameraAnimations, LightAnimations, FogAnimations, Emitters;
}

static class Program
{
    static string Hash(byte[] rgba, int w, int h, PICATextureFormat f)
    {
        ulong x = 0xcbf29ce484222325;
        void Put(int v) { x = (x ^ (uint)(v & 0xff)) * 0x100000001b3; }
        for (int y = h - 1; y >= 0; y--)
            for (int i = 0; i < w; i++)
            {
                int o = (y * w + i) * 4;
                int r = rgba[o], g = rgba[o + 1], b = rgba[o + 2], a = rgba[o + 3];
                switch (f)
                {
                    case PICATextureFormat.RGBA5551: r >>= 3; g >>= 3; b >>= 3; a >>= 7; break;
                    case PICATextureFormat.RGB565: r >>= 3; g >>= 2; b >>= 3; break;
                    case PICATextureFormat.RGBA4: r >>= 4; g >>= 4; b >>= 4; a >>= 4; break;
                    case PICATextureFormat.LA4: r >>= 4; g >>= 4; b >>= 4; a >>= 4; break;
                    case PICATextureFormat.L4: r >>= 4; g >>= 4; b >>= 4; break;
                    case PICATextureFormat.A4: a >>= 4; break;
                }
                Put(r); Put(g); Put(b); Put(a);
            }
        return x.ToString("x16");
    }

    static void Dict(StringBuilder sb, string kind, IEnumerable items)
    {
        var names = new StringBuilder(); int n = 0;
        foreach (SPICA.Formats.Common.INamed it in items) { if (n++ > 0) names.Append(','); names.Append(it.Name); }
        sb.Append($" dict {kind} {n} {names}\n");
        // The keys of the dictionary's own tree, which can differ from the objects' names.
        var flags = System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Instance;
        var tree = items.GetType().GetField("NameTree", flags)?.GetValue(items);
        if (tree != null)
        {
            // BCH: the names of the tree, without the root.
            var names2 = (IEnumerable)tree.GetType().GetField("Names", flags).GetValue(tree);
            var keys2 = new StringBuilder(); int k2 = 0;
            foreach (string nm in names2) { if (k2++ > 0) keys2.Append(','); keys2.Append(nm); }
            sb.Append($" keys {kind} {k2} {keys2}\n");
            return;
        }
        var contents = items.GetType().GetField("Contents", flags)?.GetValue(items);
        if (contents == null) return;
        var nodes = (IEnumerable)contents.GetType().GetField("Nodes", flags).GetValue(contents);
        var keys = new StringBuilder(); int k = 0;
        foreach (var node in nodes)
        {
            if (k++ == 0) continue;
            if (k > 2) keys.Append(',');
            keys.Append((string)node.GetType().GetProperty("Name").GetValue(node));
        }
        sb.Append($" keys {kind} {k - 1} {keys}\n");
    }

    static void Tex(StringBuilder sb, string name, int w, int h, PICATextureFormat f, int mips, byte[][] faces)
    {
        string hash;
        try
        {
            if (faces == null) hash = "cube";
            else if (w % 8 != 0 || h % 8 != 0 || w == 0 || h == 0) hash = "odd";
            else
            {
                // One hash for an image, and one for each face, after "cube", for a cube map.
                var parts = new System.Collections.Generic.List<string>();
                foreach (var buf in faces) parts.Add(Hash(TextureConverter.DecodeBuffer(buf, w, h, f), w, h, f));
                hash = faces.Length == 1 ? parts[0] : "cube:" + string.Join(":", parts);
            }
        }
        catch (Exception e) { hash = "error"; }
        sb.Append($" tex {name} {w}x{h} fmt {(int)f} mips {mips} {hash}\n");
    }

    static string DumpCgfx(byte[] data)
    {
        var sb = new StringBuilder();
        using (var ms = new MemoryStream(data))
        {
            var des = new SPICA.Serialization.BinaryDeserializer(ms, new SPICA.Serialization.SerializationOptions(
                SPICA.Serialization.LengthPos.BeforePtr, SPICA.Serialization.PointerType.SelfRelative));
            des.Deserialize<GfxHeader>();
            var g = des.Deserialize<GfxLite>();
            Dict(sb, "models", g.Models); Dict(sb, "textures", g.Textures); Dict(sb, "luts", g.LUTs);
            Dict(sb, "materials", g.Materials); Dict(sb, "shaders", g.Shaders); Dict(sb, "cameras", g.Cameras);
            Dict(sb, "lights", g.Lights); Dict(sb, "fogs", g.Fogs); Dict(sb, "scenes", g.Scenes);
            Dict(sb, "skeletal", g.SkeletalAnimations); Dict(sb, "material-anim", g.MaterialAnimations);
            Dict(sb, "visibility", g.VisibilityAnimations); Dict(sb, "camera-anim", g.CameraAnimations);
            Dict(sb, "light-anim", g.LightAnimations); Dict(sb, "fog-anim", g.FogAnimations); Dict(sb, "emitters", g.Emitters);
            foreach (GfxTexture t in g.Textures)
            {
                if (t is GfxTextureImage im) Tex(sb, t.Name, t.Width, t.Height, t.HwFormat, t.MipmapSize, new[] { im.Image.RawBuffer });
                else if (t is GfxTextureCube c) Tex(sb, t.Name, t.Width, t.Height, t.HwFormat, t.MipmapSize, null);
                else sb.Append($" tex {t.Name} reference\n");
            }
        }
        return sb.ToString();
    }

    static string DumpBch(byte[] data)
    {
        var sb = new StringBuilder();
        var h = H3D.Open(data);
        sb.Append($" version {h.BackwardCompatibility} {h.ForwardCompatibility} converter {h.ConverterVersion} flags {(int)h.Flags}\n");
        Dict(sb, "models", h.Models); Dict(sb, "materials", h.Materials); Dict(sb, "shaders", h.Shaders);
        Dict(sb, "textures", h.Textures); Dict(sb, "luts", h.LUTs); Dict(sb, "lights", h.Lights);
        Dict(sb, "cameras", h.Cameras); Dict(sb, "fogs", h.Fogs); Dict(sb, "skeletal", h.SkeletalAnimations);
        Dict(sb, "material-anim", h.MaterialAnimations); Dict(sb, "visibility", h.VisibilityAnimations);
        Dict(sb, "light-anim", h.LightAnimations); Dict(sb, "camera-anim", h.CameraAnimations);
        Dict(sb, "fog-anim", h.FogAnimations); Dict(sb, "scenes", h.Scenes);
        foreach (H3DTexture t in h.Textures)
            Tex(sb, t.Name, t.Width, t.Height, t.Format, t.MipmapSize, t.IsCubeTexture
                ? new[] { t.RawBufferXPos, t.RawBufferXNeg, t.RawBufferYPos, t.RawBufferYNeg, t.RawBufferZPos, t.RawBufferZNeg }
                : new[] { t.RawBuffer });
        return sb.ToString();
    }


    // make OUTDIR: writes synthetic files with SPICA's own writers, one texture of each format in
    // (16x8, 32x24) sizes, and a few with several textures; random pixels from a fixed seed.
    static byte[] Random(Random rng, int w, int h, PICATextureFormat f)
    {
        var b = new byte[TextureConverter.CalculateLength(w, h, f)];
        rng.NextBytes(b);
        // ETC1 blocks in the individual mode, where implementations do not disagree on overflowing colours.
        if (f == PICATextureFormat.ETC1) for (int i = 4; i < b.Length; i += 8) b[i] &= 0xfd;
        if (f == PICATextureFormat.ETC1A4) for (int i = 12; i < b.Length; i += 16) b[i] &= 0xfd;
        return b;
    }

    static GfxTextureImage GfxTex(string name, int w, int h, PICATextureFormat f, int mips, byte[] data)
    {
        var t = new GfxTextureImage
        {
            Name = name, Width = w, Height = h, HwFormat = f, MipmapSize = mips,
            Image = new GfxTextureImageData { Width = w, Height = h, RawBuffer = data, BitsPerPixel = 0 }
        };
        // SPICA leaves the object's magic and revision empty; real files have TXOB and the file's revision.
        typeof(GfxObject).GetField("Header", System.Reflection.BindingFlags.NonPublic | System.Reflection.BindingFlags.Instance)
            .SetValue(t, new GfxRevHeader { MagicNumber = 0x424f5854, Revision = 0x05000000 });
        return t;
    }

    static void Make(string dir)
    {
        Directory.CreateDirectory(dir);
        var rng = new Random(20270102);
        var sizes = new[] { (16, 8), (32, 24) };
        var all = new Gfx(); var allBch = new H3D();
        foreach (PICATextureFormat f in Enum.GetValues(typeof(PICATextureFormat)))
            foreach (var (w, h) in sizes)
            {
                var data = Random(rng, w, h, f);
                string name = $"{f.ToString().ToLower()}_{w}x{h}";
                var g = new Gfx(); g.Textures.Add(GfxTex(name, w, h, f, 1, data));
                Gfx.Save(Path.Combine(dir, name + ".cgfx"), g);
                var b = new H3D(); b.Textures.Add(new H3DTexture { Name = name, Width = w, Height = h, Format = f, MipmapSize = 1, RawBuffer = data });
                H3D.Save(Path.Combine(dir, name + ".bch"), b);
                if (w == 16) { all.Textures.Add(GfxTex(name, w, h, f, 1, data)); allBch.Textures.Add(new H3DTexture { Name = name, Width = w, Height = h, Format = f, MipmapSize = 1, RawBuffer = data }); }
            }
        Gfx.Save(Path.Combine(dir, "many.cgfx"), all);
        H3D.Save(Path.Combine(dir, "many.bch"), allBch);
        // Mip levels: 16x16 RGB565 with a second level of 8x8 after it.
        var mip = Random(rng, 16, 16, PICATextureFormat.RGB565).Concat(Random(rng, 8, 8, PICATextureFormat.RGB565)).ToArray();
        var gm = new Gfx(); gm.Textures.Add(GfxTex("mips", 16, 16, PICATextureFormat.RGB565, 2, mip));
        Gfx.Save(Path.Combine(dir, "mips.cgfx"), gm);
        var bm = new H3D(); bm.Textures.Add(new H3DTexture { Name = "mips", Width = 16, Height = 16, Format = PICATextureFormat.RGB565, MipmapSize = 2, RawBuffer = mip });
        H3D.Save(Path.Combine(dir, "mips.bch"), bm);
        // The same textures as older versions of BCH: SPICA writes the header and the relocation table as they were.
        foreach (byte version in new byte[] { 7, 8, 0x20 })
        {
            allBch.BackwardCompatibility = version; allBch.ForwardCompatibility = version;
            H3D.Save(Path.Combine(dir, $"many_v{version:x}.bch"), allBch);
        }
        allBch.BackwardCompatibility = 0x21; allBch.ForwardCompatibility = 0x21;
        Gfx.Save(Path.Combine(dir, "empty.cgfx"), new Gfx());
        H3D.Save(Path.Combine(dir, "empty.bch"), new H3D());
    }

    static void Main(string[] args)
    {
        if (args[0] == "make") { Make(args[1]); return; }
        var o = new StreamWriter(Console.OpenStandardOutput());
        foreach (var path in args[1..])
        {
            o.Write("file " + Path.GetFileName(path) + "\n");
            try
            {
                var d = File.ReadAllBytes(path);
                o.Write(d.Length > 3 && d[0] == 'C' ? DumpCgfx(d) : DumpBch(d));
            }
            catch (Exception e) { o.Write("error\n"); Console.Error.WriteLine(Path.GetFileName(path) + ": " + e.GetType().Name + " " + e.Message); }
        }
        o.Flush();
    }
}
