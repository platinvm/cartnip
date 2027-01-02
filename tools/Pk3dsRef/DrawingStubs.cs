// Just enough of System.Drawing for pk3DS's BCLIM.cs to compile on Linux. Nothing here is called:
// only BCLIM's reading code runs. pk3DS (GPL) is not part of this repository.
using System;
using System.IO;
using pk3DS.Core.CTR;

namespace System.Drawing
{
    public struct Color
    {
        public byte A, R, G, B;
        public static Color FromArgb(int a, int r, int g, int b) => new Color { A = (byte)a, R = (byte)r, G = (byte)g, B = (byte)b };
    }

    public class Image
    {
        public static Image FromStream(Stream s) => throw new NotSupportedException();
    }

    public class Bitmap : Image
    {
        public int Width, Height;
        public Bitmap(Image i) => throw new NotSupportedException();
        public Color GetPixel(int x, int y) => throw new NotSupportedException();
        public void Save(string path) => throw new NotSupportedException();
    }
}

namespace System.Media
{
    public static class SystemSounds
    {
        public static readonly Beeper Beep = new Beeper();
        public class Beeper { public void Play() { } }
    }
}

namespace pk3DS.Core
{
    public static class ImageUtil
    {
        public static System.Drawing.Bitmap GetBitmap(this pk3DS.Core.CTR.Images.BXLIM b, bool crop = true) => throw new NotSupportedException();
        public static System.Drawing.Bitmap CropBMP(pk3DS.Core.CTR.Images.BXLIM b, System.Drawing.Bitmap m) => throw new NotSupportedException();
    }
}
