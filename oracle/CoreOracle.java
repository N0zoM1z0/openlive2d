import com.live2d.sdk.cubism.core.*;
import java.io.*;
import java.nio.*;
import java.nio.file.*;
import java.util.*;

/**
 * Evaluates a moc3 file with Cubism Core and writes what it computed.
 *
 * Arguments: OUT_FILE MOC3_FILE POSES. Pose 0 has the default values, pose 1
 * the minimums, pose 2 the maximums; the others are random, partly on keys.
 * Output is little-endian; see crates/eval/tests/core.rs for the reader.
 */
public class CoreOracle {
    static final ByteArrayOutputStream out = new ByteArrayOutputStream(1 << 20);

    static void i32(int v) {
        out.write(v); out.write(v >> 8); out.write(v >> 16); out.write(v >> 24);
    }

    static void f32(float v) { i32(Float.floatToRawIntBits(v)); }

    static void floats(float[] v) { for (float x : v) f32(x); }

    public static void main(String[] args) throws Exception {
        CubismMoc moc = CubismMoc.instantiate(Files.readAllBytes(Path.of(args[1])));
        CubismModel model = moc.instantiateModel();
        int poses = Integer.parseInt(args[2]);
        Random random = new Random(20260101);
        CubismParameters p = model.getParameters();
        CubismDrawables d = model.getDrawables();
        CubismParts parts = model.getParts();
        CubismOffscreenRendering off = model.getOffscreenRendering();
        int offscreens = off == null ? 0 : off.getCount();
        out.write("L2DO".getBytes());
        i32(1);
        i32(poses);
        i32(p.getCount());
        i32(parts.getCount());
        i32(d.getCount());
        i32(offscreens);
        for (int n : d.getVertexCounts()) i32(n);
        for (int k = 0; k < poses; k++) {
            float[] v = p.getValues();
            for (int i = 0; i < v.length; i++) {
                float lo = p.getMinimumValues()[i], hi = p.getMaximumValues()[i];
                float[] keys = p.getKeyValues()[i];
                if (k == 0) v[i] = p.getDefaultValues()[i];
                else if (k == 1) v[i] = lo;
                else if (k == 2) v[i] = hi;
                else if (keys.length > 0 && random.nextInt(4) == 0) v[i] = keys[random.nextInt(keys.length)];
                else v[i] = lo + (hi - lo) * random.nextFloat();
            }
            float[] po = parts.getOpacities();
            for (int i = 0; i < po.length; i++) po[i] = k < 3 || random.nextInt(4) > 0 ? 1 : random.nextFloat();
            floats(v);
            floats(po);
            model.update();
            floats(d.getOpacities());
            for (int x : d.getDrawOrders()) i32(x);
            for (int x : model.getRenderOrders()) i32(x);
            i32(model.getRenderOrders().length);
            for (byte x : d.getDynamicFlags()) i32(x);
            for (float[] c : d.getMultiplyColors()) floats(c);
            for (float[] c : d.getScreenColors()) floats(c);
            for (float[] c : d.getVertexPositions()) floats(c);
            if (offscreens > 0) {
                floats(off.getOpacities());
                for (float[] c : off.getMultiplyColors()) floats(c);
                for (float[] c : off.getScreenColors()) floats(c);
            }
        }
        Files.write(Path.of(args[0]), out.toByteArray());
        System.out.println("core " + Live2DCubismCore.getVersion() + " moc " + moc.getMocVersion() + " bytes " + out.size()
            + " multiply " + (d.getCount() > 0 ? d.getMultiplyColors()[0].length : 0) + " renderOrders " + model.getRenderOrders().length + " offscreens " + offscreens);
        model.close();
        moc.close();
    }
}
