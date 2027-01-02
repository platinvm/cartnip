// Stands in for what Switch-Toolbox's BCLAN.cs uses and that is not animation code: its reader (on BinaryReader, with
// the few Syroot.BinaryData calls BCLAN.cs makes), its writer (never run, only compiled), its interfaces and the base
// classes of a layout file. Strings are read as Latin-1 so that no byte is lost; the reader of the original decodes
// ASCII.
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.IO;
using System.Text;

namespace System.Drawing.Design { public class UITypeEditor { } }
namespace System.Windows.Forms { public class Form { public DockStyle Dock; } public enum DockStyle { Fill } }
namespace SharpYaml.Serialization { }
namespace Toolbox { }
namespace Syroot.BinaryData { public enum ByteOrder { BigEndian, LittleEndian } }

namespace Toolbox.Library
{
    public enum FileType { Layout }
    public class IFileInfo { }
    public enum TextFileType { Xml }
    public interface IFileFormat
    {
        FileType FileType { get; set; }
        bool CanSave { get; set; }
        string[] Description { get; set; }
        string[] Extension { get; set; }
        string FileName { get; set; }
        string FilePath { get; set; }
        IFileInfo IFileInfo { get; set; }
        bool Identify(Stream stream);
        Type[] Types { get; }
        void Load(Stream stream);
        void Unload();
        void Save(Stream stream);
    }
    public interface IEditorForm<T> { T OpenForm(); void FillEditor(System.Windows.Forms.Form control); }
    public interface IConvertableTextFormat
    {
        TextFileType TextFileType { get; }
        bool CanConvertBack { get; }
        string ConvertToString();
        void ConvertFromString(string text);
    }
}

namespace Toolbox.Library.IO
{
    public class FileReader : IDisposable
    {
        readonly Stream s;
        public Syroot.BinaryData.ByteOrder ByteOrder = Syroot.BinaryData.ByteOrder.LittleEndian;
        public FileReader(Stream stream, bool leaveOpen = false) { s = stream; s.Position = 0; }
        public Stream BaseStream => s;
        public void Dispose() { }
        public long Position { get => s.Position; set => s.Position = value; }
        bool Big => ByteOrder == Syroot.BinaryData.ByteOrder.BigEndian;
        public void SetByteOrder(bool big) => ByteOrder = big ? Syroot.BinaryData.ByteOrder.BigEndian : Syroot.BinaryData.ByteOrder.LittleEndian;
        public void CheckByteOrderMark(uint bom) => SetByteOrder(bom == 0xFEFF);
        public bool CheckSignature(int length, string id, long position = 0)
        {
            if (Position + length + position >= s.Length || position < 0) return false;
            Position = position; var t = ReadString(length, Encoding.ASCII); Position = 0; return t == id;
        }
        public string ReadSignature(int length, string expected, bool trimEnd = false)
        {
            var t = ReadString(length, Encoding.ASCII);
            if (trimEnd) t = t.TrimEnd(' ');
            if (t != expected) throw new Exception("Invalid signature " + t + "! Expected " + expected + ".");
            return t;
        }
        byte[] Take(int n)
        {
            var b = new byte[n]; int got = 0;
            while (got < n) { int r = s.Read(b, got, n - got); if (r == 0) throw new EndOfStreamException(); got += r; }
            if (Big) Array.Reverse(b);
            return b;
        }
        public byte ReadByte() => Take(1)[0];
        public bool ReadBoolean() => ReadByte() != 0;
        public ushort ReadUInt16() => BitConverter.ToUInt16(Take(2));
        public short ReadInt16() => BitConverter.ToInt16(Take(2));
        public uint ReadUInt32() => BitConverter.ToUInt32(Take(4));
        public float ReadSingle() => BitConverter.ToSingle(Take(4));
        public uint[] ReadUInt32s(int count)
        {
            if (count < 0) throw new ArgumentOutOfRangeException();
            var r = new uint[count]; for (int i = 0; i < count; i++) r[i] = ReadUInt32(); return r;
        }
        // BinaryReader.ReadBytes: fewer bytes at the end of the stream, an exception for a negative count.
        public byte[] ReadBytes(int count)
        {
            if (count < 0) throw new ArgumentOutOfRangeException();
            var b = new byte[count]; int got = 0;
            while (got < count) { int r = s.Read(b, got, count - got); if (r == 0) break; got += r; }
            if (got < count) Array.Resize(ref b, got);
            return b;
        }
        public string ReadString(int length, Encoding e) => Encoding.Latin1.GetString(ReadBytes(length));
        public string ReadString(int length, bool removeSpaces) => ReadString(length, Encoding.ASCII).Replace("\0", string.Empty);
        public string ReadZeroTerminatedString(Encoding e = null)
        {
            var l = new List<byte>();
            while (true) { int b = s.ReadByte(); if (b < 0) throw new EndOfStreamException(); if (b == 0) break; l.Add((byte)b); }
            return Encoding.Latin1.GetString(l.ToArray());
        }
        public T ReadEnum<T>(bool strict) where T : struct, IConvertible
        {
            var v = (T)Enum.ToObject(typeof(T), ReadByte());
            if (strict && !Enum.IsDefined(typeof(T), v)) throw new InvalidDataException("not a value of the enum");
            return v;
        }
        public void Seek(long offset, SeekOrigin origin = SeekOrigin.Current) => s.Seek(offset, origin);
        public void SeekBegin(long offset) => s.Seek(offset, SeekOrigin.Begin);
    }

    // Only compiled: the harness never writes.
    public class FileWriter
    {
        public long Position => 0;
        public Stream BaseStream => null;
        public FileWriter(Stream s) { }
        public void SetByteOrder(bool big) { }
        public void Write(object v) { }
        public void Write(object v, bool b) { }
        public void WriteSignature(string s) { }
        public void WriteString(string s) { }
        public void WriteString(string s, int n) { }
        public void WriteUint32Offset(long at, long rel) { }
        public void Align(int n) { }
        public void Seek(int n) { }
        public IDisposable TemporarySeek(long at, SeekOrigin o) => null;
    }
}

namespace LayoutBXLYT
{
    public class LayoutEditor : System.Windows.Forms.Form { public void LoadBxlan(BxlanHeader h) { } }
    public static class FLAN { public static BxlanHeader FromXml(string text) => null; }

    public class LayoutHeader
    {
        public bool IsBigEndian { get; set; }
        internal Toolbox.Library.IFileFormat FileInfo;
        internal uint Version;
        public uint VersionMajor { get; set; }
        public uint VersionMinor { get; set; }
        public uint VersionMicro { get; set; }
        public uint VersionMicro2 { get; set; }
        internal void SetVersionInfo()
        {
            VersionMajor = Version >> 24; VersionMinor = Version >> 16 & 0xFF; VersionMicro = Version >> 8 & 0xFF; VersionMicro2 = Version & 0xFF;
        }
        public static void WriteSection(Toolbox.Library.IO.FileWriter writer, string magic, SectionCommon section, Action WriteMethod = null) { }
    }

    public class BxlanHeader : LayoutHeader
    {
        public BxlanPAT1 AnimationTag;
        public BxlanPAI1 AnimationInfo;
        public virtual void Read(Toolbox.Library.IO.FileReader reader, BXLAN bflan) { }
        public virtual void Write(Toolbox.Library.IO.FileWriter writer) { }
    }
}
