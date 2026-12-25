import com.live2d.sdk.cubism.core.*;
import java.io.*;
import java.lang.reflect.*;
import java.nio.file.*;
import java.util.*;

/**
 * Plays scripts with the reference's own runtime classes and writes the
 * parameters of every frame. Their names are shortened in the reference, and
 * packages and classes share names, so everything goes through reflection.
 *
 * Arguments: folders with *.txt scripts from tools/re/play_scripts.py. The
 * result of NAME.txt is NAME.bin, little-endian: for every frame the
 * parameters, the part opacities, the model opacity and the number of events.
 * Paths in a script are relative to the folder ROOT (first argument).
 */
public class PlayOracle {
    static final String F = "com.live2d.sdk.cubism.a.";

    static Class<?> cls(String name) throws Exception { return Class.forName(F + name); }

    static Method method(Class<?> c, String name, Class<?>... types) throws Exception {
        for (Class<?> k = c; k != null; k = k.getSuperclass())
            for (Method m : k.getDeclaredMethods())
                if (m.getName().equals(name) && Arrays.equals(m.getParameterTypes(), types)) {
                    m.setAccessible(true);
                    return m;
                }
        throw new NoSuchMethodException(c + "." + name + Arrays.toString(types));
    }

    static Field field(Class<?> c, String name) throws Exception {
        for (Class<?> k = c; k != null; k = k.getSuperclass())
            for (Field f : k.getDeclaredFields())
                if (f.getName().equals(name)) { f.setAccessible(true); return f; }
        throw new NoSuchFieldException(c + "." + name);
    }

    static ByteArrayOutputStream out;

    static void f32(float v) {
        int i = Float.floatToRawIntBits(v);
        out.write(i); out.write(i >> 8); out.write(i >> 16); out.write(i >> 24);
    }

    static Path root;
    static byte[] file(String name) throws IOException { return Files.readAllBytes(root.resolve(name)); }

    static Object id(String s) throws Exception {
        Object manager = method(cls("b"), "c").invoke(null);
        return method(cls("c.b"), "b", String.class).invoke(manager, s);
    }

    static int events;

    public static void main(String[] args) throws Exception {
        root = Path.of(args[0]);
        method(cls("b"), "a", cls("b$a")).invoke(null, (Object) null);
        method(cls("b"), "a").invoke(null);
        File[] scripts = new File(args[1]).listFiles((d, n) -> n.endsWith(".txt"));
        Arrays.sort(scripts);
        for (File s : scripts) {
            out = new ByteArrayOutputStream(1 << 20);
            int frames = run(Files.readAllLines(s.toPath()));
            Path to = Path.of(s.getPath().replaceAll("\\.txt$", ".bin"));
            Files.write(to, out.toByteArray());
            System.out.println(s.getName() + ": " + frames + " frames");
        }
    }

    static int run(List<String> lines) throws Exception {
        Class<?> M = cls("e.b"), MOTION = cls("f.a"), QUEUE = cls("f.l");
        Method load = method(M, "e"), save = method(M, "f");
        Method play = method(cls("f.j"), "a", M, float.class), idle = method(QUEUE, "a");
        Method start = method(QUEUE, "a", MOTION), express = method(cls("f.d"), "a", M, float.class);
        Method blinkM = method(cls("a.b"), "a", M, float.class), breathM = method(cls("a.a"), "a", M, float.class);
        Method physicsM = method(cls("g.a"), "a", M, float.class), poseM = method(cls("a.d"), "a", M, float.class);
        Field blinkState = field(cls("a.b"), "a"), blinkNext = field(cls("a.b"), "d");
        Field blinkTime = field(cls("a.b"), "j"), blinkMean = field(cls("a.b"), "f"), opacity = field(M, "n");
        Class<?> LISTENER = cls("f.n");
        Object listener = Proxy.newProxyInstance(PlayOracle.class.getClassLoader(), new Class<?>[] {LISTENER},
            (p, m, a) -> { events++; return null; });

        Object moc = null, model = null, motions = null, expressions = null;
        Object blink = null, breath = null, physics = null, pose = null;
        List<Object> eyes = new ArrayList<>(), lips = new ArrayList<>();
        int frames = 0;
        for (String line : lines) {
            String[] w = line.split("\t");
            switch (w[0]) {
                case "model" -> moc = method(cls("e.a"), "a", byte[].class, boolean.class).invoke(null, file(w[1]), true);
                case "begin" -> {
                    model = method(cls("e.a"), "a").invoke(moc);
                    method(M, "a", boolean.class).invoke(model, false);
                    save.invoke(model);
                    motions = cls("f.j").getConstructor().newInstance();
                    method(QUEUE, "a", LISTENER, Object.class).invoke(motions, listener, null);
                    expressions = cls("f.d").getConstructor().newInstance();
                    blink = breath = physics = pose = null;
                    eyes.clear();
                    lips.clear();
                }
                case "physics" -> physics = method(cls("g.a"), "a", byte[].class).invoke(null, (Object) file(w[1]));
                case "pose" -> pose = method(cls("a.d"), "a", byte[].class).invoke(null, (Object) file(w[1]));
                case "breath" -> {
                    breath = method(cls("a.a"), "a").invoke(null);
                    Constructor<?> c = cls("a.a$a").getConstructors()[0];
                    method(cls("a.a"), "a", List.class).invoke(breath,
                        new ArrayList<>(List.of(c.newInstance(id("ParamBreath"), 0.5f, 0.5f, 3.2345f, 1f))));
                }
                case "eyes" -> { for (int i = 1; i < w.length; i++) eyes.add(id(w[i])); }
                case "lips" -> { for (int i = 1; i < w.length; i++) lips.add(id(w[i])); }
                case "blink" -> {
                    blink = method(cls("a.b"), "a", cls("e")).invoke(null, (Object) null);
                    field(cls("a.b"), "b").set(blink, new ArrayList<>(eyes));
                }
                case "motion" -> {
                    Object m = method(cls("f.e"), "a", byte[].class).invoke(null, (Object) file(w[1]));
                    ((List<Object>) field(m.getClass(), "u").get(m)).addAll(eyes);
                    ((List<Object>) field(m.getClass(), "v").get(m)).addAll(lips);
                    method(MOTION, "a", boolean.class).invoke(m, w[2].equals("loop"));
                    if (Float.parseFloat(w[3]) >= 0) method(MOTION, "a", float.class).invoke(m, Float.parseFloat(w[3]));
                    if (Float.parseFloat(w[4]) >= 0) method(MOTION, "b", float.class).invoke(m, Float.parseFloat(w[4]));
                    start.invoke(motions, m);
                }
                case "expression" -> start.invoke(expressions, method(cls("f.b"), "a", byte[].class).invoke(null, (Object) file(w[1])));
                case "step" -> {
                    float dt = Float.parseFloat(w[1]);
                    for (int k = Integer.parseInt(w[2]); k > 0; k--, frames++) {
                        events = 0;
                        // The order of the reference's viewer.
                        load.invoke(model);
                        boolean moving = !(Boolean) idle.invoke(motions);
                        if (moving) play.invoke(motions, model, dt);
                        save.invoke(model);
                        if (blink != null && !moving) {
                            Object before = blinkState.get(blink);
                            blinkM.invoke(blink, model, dt);
                            // Waiting times are random; use 0.25 for the number.
                            if (blinkState.get(blink) != before && ((Enum<?>) blinkState.get(blink)).ordinal() == 1)
                                blinkNext.setFloat(blink, blinkTime.getFloat(blink) + 0.25f * (2 * blinkMean.getFloat(blink) - 1));
                        }
                        express.invoke(expressions, model, dt);
                        if (breath != null) breathM.invoke(breath, model, dt);
                        if (physics != null) physicsM.invoke(physics, model, dt);
                        if (pose != null) poseM.invoke(pose, model, dt);
                        CubismModel core = (CubismModel) method(M, "g").invoke(model);
                        for (float v : core.getParameters().getValues()) f32(v);
                        for (float v : core.getParts().getOpacities()) f32(v);
                        f32(opacity.getFloat(model));
                        f32(events);
                    }
                }
                default -> throw new IllegalArgumentException(line);
            }
        }
        return frames;
    }
}
