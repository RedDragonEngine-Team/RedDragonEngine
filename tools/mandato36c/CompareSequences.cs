using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Globalization;
using System.IO;
using System.Runtime.InteropServices;

public static class SequenceComparison
{
    public static int Main(string[] args)
    {
        if (args.Length != 3)
        {
            Console.Error.WriteLine("Usage: CompareSequences CPU_DIR GPU_DIR OUTPUT.csv");
            return 1;
        }
        string[] frames = Directory.GetFiles(args[0], "taa_skin_motion_*.png");
        if (frames.Length == 0) throw new ArgumentException("No character sequence frames found");
        Array.Sort(frames, StringComparer.Ordinal);
        using (StreamWriter output = new StreamWriter(args[2]))
        {
            output.WriteLine("frame,psnr_rgb_db,ssim_luma_8x8,changed_pixels");
            foreach (string cpu in frames)
            {
                string name = Path.GetFileName(cpu);
                double[] result = Compare(cpu, Path.Combine(args[1], name));
                output.WriteLine(string.Format(CultureInfo.InvariantCulture,
                    "{0},{1:R},{2:R},{3}", name, result[0], result[1], (int)result[2]));
            }
        }
        return 0;
    }

    private static byte[] ReadRgb(Bitmap bitmap, Rectangle bounds, out int stride)
    {
        using (Bitmap rgb = bitmap.Clone(bounds, PixelFormat.Format24bppRgb))
        {
            BitmapData data = rgb.LockBits(bounds, ImageLockMode.ReadOnly, PixelFormat.Format24bppRgb);
            try
            {
                stride = Math.Abs(data.Stride);
                byte[] bytes = new byte[stride * bounds.Height];
                for (int y = 0; y < bounds.Height; y++)
                    Marshal.Copy(IntPtr.Add(data.Scan0, y * data.Stride), bytes, y * stride, stride);
                return bytes;
            }
            finally { rgb.UnlockBits(data); }
        }
    }

    public static double[] Compare(string first, string second)
    {
        using (Bitmap a = new Bitmap(first))
        using (Bitmap b = new Bitmap(second))
        {
            if (a.Size != b.Size) throw new ArgumentException("Different frame extents");
            Rectangle bounds = new Rectangle(Point.Empty, a.Size);
            int strideA, strideB;
            byte[] x = ReadRgb(a, bounds, out strideA);
            byte[] y = ReadRgb(b, bounds, out strideB);
            double squaredError = 0, ssim = 0;
            int blocks = 0, changedPixels = 0;
            for (int top = 0; top < bounds.Height; top += 8)
            for (int left = 0; left < bounds.Width; left += 8)
            {
                double sumX = 0, sumY = 0, xx = 0, yy = 0, xy = 0;
                int n = 0;
                for (int row = top; row < Math.Min(top + 8, bounds.Height); row++)
                for (int col = left; col < Math.Min(left + 8, bounds.Width); col++)
                {
                    int i = row * strideA + col * 3, j = row * strideB + col * 3;
                    int db = x[i] - y[j], dg = x[i+1] - y[j+1], dr = x[i+2] - y[j+2];
                    changedPixels += (db != 0 || dg != 0 || dr != 0) ? 1 : 0;
                    squaredError += db * db + dg * dg + dr * dr;
                    double lx = 0.2126*x[i+2] + 0.7152*x[i+1] + 0.0722*x[i];
                    double ly = 0.2126*y[j+2] + 0.7152*y[j+1] + 0.0722*y[j];
                    sumX += lx; sumY += ly; xx += lx*lx; yy += ly*ly; xy += lx*ly;
                    n++;
                }
                double mx = sumX/n, my = sumY/n;
                const double c1 = 6.5025, c2 = 58.5225;
                ssim += (2*mx*my+c1)*(2*(xy/n-mx*my)+c2)
                    / ((mx*mx+my*my+c1)*(xx/n-mx*mx+yy/n-my*my+c2));
                blocks++;
            }
            double mse = squaredError / (bounds.Width * bounds.Height * 3);
            return new[] { 10 * Math.Log10(255*255 / mse), ssim / blocks, changedPixels };
        }
    }
}
