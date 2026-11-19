import gg.vape.ui.font.SmoothFontRasterState;
import gg.vape.ui.font.stb.*;
import java.nio.file.*;
import java.io.*;

/**
 * Packs a font the way Vape's BufferedSmoothFontRenderer does (stb_truetype, 2x2 oversampling, pixel
 * height D * 0.6 / (H height / line height)), using Vape's own stb port. Args: font.ttf D out_prefix.
 * Writes out_prefix.txt (stbtt_packedchar per code point) and out_prefix.pgm (the atlas).
 */
public class Bake {
    public static void main(String[] a) throws Exception {
        byte[] font = Files.readAllBytes(Path.of(a[0]));
        int D = Integer.parseInt(a[1]);
        int n4 = 4096;
        StbTrueTypeFontInfo info = new StbTrueTypeFontInfo();
        if (SmoothFontRasterState.z(info, font, 0) == 0) throw new RuntimeException("init");
        int[] asc = new int[1], desc = new int[1], gap = new int[1];
        SmoothFontRasterState.x(info, asc, desc, gap);
        int[] x0 = new int[1], y0 = new int[1], x1 = new int[1], y1 = new int[1];
        SmoothFontRasterState.s(info, 72, x0, y0, x1, y1);
        float f = y1[0] - y0[0];
        float f2 = asc[0] - desc[0];
        float f3 = f / f2;
        float f5 = (float) D * (0.6f / f3);
        int[] cps = new int[95 + 96];
        int k = 0;
        for (int c = 32; c <= 126; c++) cps[k++] = c;
        for (int c = 160; c <= 255; c++) cps[k++] = c;
        byte[] bmp = new byte[n4 * n4];
        StbTrueTypePackContext pc = new StbTrueTypePackContext();
        if (SmoothFontRasterState.C(pc, bmp, n4, n4, 0, 1) == 0) throw new RuntimeException("pack");
        SmoothFontRasterState.n(pc, 2, 2);
        StbTrueTypePackedChar[] pcs = new StbTrueTypePackedChar[cps.length];
        for (int i = 0; i < pcs.length; i++) pcs[i] = new StbTrueTypePackedChar();
        StbTrueTypePackRange r = new StbTrueTypePackRange();
        r.E = f5; r.R = 0; r.N = cps; r.b = cps.length; r.M = pcs; r.i = 2; r.y = 2;
        SmoothFontRasterState.c(pc, font, 0, new StbTrueTypePackRange[]{r}, 1);
        SmoothFontRasterState.S(pc);
        float scale = SmoothFontRasterState.V(info, f5);
        int maxY = 0;
        try (PrintWriter w = new PrintWriter(a[2] + ".txt")) {
            w.printf("ascent %d scale %.9g f5 %.9g%n", asc[0], scale, f5);
            for (int i = 0; i < cps.length; i++) {
                StbTrueTypePackedChar p = pcs[i];
                // x0 y0 x1 y1 xoff yoff xadvance xoff2 yoff2 (stbtt_packedchar)
                w.printf("%d %d %d %d %d %.9g %.9g %.9g %.9g %.9g%n", cps[i], p.b, p.k, p.q, p.p, p.s, p.G, p.A, p.t, p.R);
                maxY = Math.max(maxY, p.p);
            }
        }
        try (OutputStream o = new BufferedOutputStream(new FileOutputStream(a[2] + ".pgm"))) {
            o.write(String.format("P5 %d %d 255\n", n4, maxY + 1).getBytes());
            o.write(bmp, 0, n4 * (maxY + 1));
        }
    }
}
