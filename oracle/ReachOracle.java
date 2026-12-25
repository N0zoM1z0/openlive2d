package oracle;

import com.live2d.cubism.doc.animation.paramCtrl.paramCtrlGroup.ParamCtrlGroupSet;
import com.live2d.cubism.doc.animation.paramCtrl.paramCtrlMarker.SinglePointParamCtrlMarkerSource;
import com.live2d.cubism.doc.animation.paramCtrl.paramCtrlPoint.AObjectParamCtrlPoint;
import com.live2d.cubism.doc.animation.paramCtrl.paramCtrlTargetAssessor.SinglePointPositionParamCtrlTargetAssessor;
import com.live2d.cubism.doc.animation.paramCtrl.track.IParamCtrlSupportedTrackSource;
import com.live2d.cubism.doc.model.id.CParameterControllableId;
import com.live2d.cubism.doc.model.id.CParameterId;
import com.live2d.cubism.doc.model.param.CParameter;
import com.live2d.cubism.doc.model.param.CParameterSet;
import com.live2d.cubism.doc.model.param.CParameterSource;
import com.live2d.graphics3d.type.GVector2;
import com.live2d.type.CParameterGuid;
import com.live2d.type.CSize;
import com.live2d.type.CTrackGuid;
import java.io.File;
import java.io.FileDescriptor;
import java.io.FileOutputStream;
import java.io.PrintStream;
import java.lang.reflect.Constructor;
import java.lang.reflect.Method;
import java.lang.reflect.Proxy;
import java.net.URL;
import java.net.URLClassLoader;
import java.nio.file.Files;
import java.nio.file.Path;
import java.util.*;

/**
 * Runs the reference's solver for animation targets on arms of our own: chains
 * of straight parts, each turned by one parameter. A line of the input is
 *   NAME WIDTH HEIGHT JOINTS (VALUE MIN MAX LENGTH TURN)... GOALS (PART X Y)...
 * and a line of the output the name and the values it ends with.
 */
public class ReachOracle {
    static final String BASE = "com.live2d.cubism.doc.animation.paramCtrl.";
    /** What the solver last wanted to see. */
    static CParameterSet shown;
    static float[] lengths, turns;
    static CParameterId[] ids;
    static float width, height;

    static float[] at(int part) {
        double angle = -90, x = width / 2, y = height * 0.8;
        for (int i = 0; i <= part; i++) {
            angle += shown.get(ids[i]).getValue() * turns[i];
            x += lengths[i] * Math.cos(Math.toRadians(angle));
            y += lengths[i] * Math.sin(Math.toRadians(angle));
        }
        return new float[] {(float) x, (float) y};
    }

    static final class Point extends AObjectParamCtrlPoint {
        final int part;
        Point(int part) { this.part = part; }
        @Override public GVector2 getReferenceLocalPos(com.live2d.cubism.doc.animation.paramCtrl.track.b track) {
            float[] p = at(part);
            return new GVector2(p[0], p[1]);
        }
        @Override public List<CParameterId> getDependentParameterGuids(IParamCtrlSupportedTrackSource s) { return List.of(ids).subList(0, part + 1); }
        @Override public HashMap<CParameterId, Set<Float>> getKeyMap(IParamCtrlSupportedTrackSource s) {
            HashMap<CParameterId, Set<Float>> all = new HashMap<>();
            for (int i = 0; i <= part; i++) all.put(ids[i], new LinkedHashSet<>());
            return all;
        }
        @Override public boolean isValid(IParamCtrlSupportedTrackSource s) { return true; }
        @Override public void recover(com.live2d.cubism.doc.animation.paramCtrl.track.b t) { }
        @Override public List<CParameterControllableId> getRelatedObjectSource(IParamCtrlSupportedTrackSource s) { return new ArrayList<>(); }
    }

    static Object make(String name, Object... args) throws Exception {
        for (Constructor<?> c : Class.forName(BASE + name).getConstructors()) {
            if (c.getParameterCount() != args.length) continue;
            boolean fits = true;
            for (int i = 0; i < args.length; i++) fits &= c.getParameterTypes()[i].isInstance(args[i]);
            if (fits) return c.newInstance(args);
        }
        throw new NoSuchMethodException(name);
    }

    static String run(String line) throws Exception {
        Scanner in = new Scanner(line).useLocale(Locale.ROOT);
        String name = in.next();
        width = in.nextFloat();
        height = in.nextFloat();
        int n = in.nextInt();
        CParameterSet set = new CParameterSet();
        ids = new CParameterId[n];
        lengths = new float[n];
        turns = new float[n];
        for (int i = 0; i < n; i++) {
            float value = in.nextFloat(), min = in.nextFloat(), max = in.nextFloat();
            lengths[i] = in.nextFloat();
            turns[i] = in.nextFloat();
            ids[i] = new CParameterId("Param" + i);
            CParameterSource source = new CParameterSource(ids[i], "p" + i, min, max, min, "", new CParameterGuid(), CParameterSource.Type.NORMAL);
            CParameter p = new CParameter(source);
            set.unaryPlus(p);
            p.setValue(value);
        }
        shown = set;
        ClassLoader loader = ReachOracle.class.getClassLoader();
        CSize size = CSize.class.getConstructor(int.class, int.class).newInstance((int) width, (int) height);
        Object source = Proxy.newProxyInstance(loader, new Class<?>[] {IParamCtrlSupportedTrackSource.class}, (p, m, a) -> switch (m.getName()) {
            case "getModelCanvasSize" -> size;
            case "getRelatedObjectIdList", "getKeyformParameterIdList" -> new ArrayList<>();
            case "isResourceFileExists" -> true;
            case "hashCode" -> 1;
            default -> throw new UnsupportedOperationException(m.toString());
        });
        Object track = Proxy.newProxyInstance(loader, new Class<?>[] {Class.forName(BASE + "track.b")}, (p, m, a) -> switch (m.getName()) {
            case "getControllableTrackSource" -> source;
            case "getParameterSet" -> set;
            case "minimumUpdateModel" -> { shown = (CParameterSet) a[0]; yield null; }
            default -> throw new UnsupportedOperationException(m.toString());
        });
        Object solver = make("d");
        Method add = null, solve = null;
        for (Method m : solver.getClass().getMethods()) {
            if (m.getName().equals("a") && m.getParameterCount() == 5) add = m;
            if (m.getName().equals("a") && m.getParameterCount() == 1 && m.getReturnType() == CParameterSet.class) solve = m;
        }
        int goals = in.nextInt();
        for (int g = 0; g < goals; g++) {
            Point point = new Point(in.nextInt());
            GVector2 want = new GVector2(in.nextFloat(), in.nextFloat());
            ParamCtrlGroupSet groups = new ParamCtrlGroupSet((IParamCtrlSupportedTrackSource) source);
            groups.getParamCtrlPointList().add(point);
            var marker = new SinglePointParamCtrlMarkerSource(new CTrackGuid(), point, "point");
            marker.getControlParamIds().addAll(List.of(ids));
            marker.updateParameterKeyListFromWeightMap(groups);
            Object effector = make("paramCtrlMarker.a.c", marker, point);
            Object target = make("paramCtrlMarker.b.c", marker, point);
            for (Method m : target.getClass().getMethods())
                if (m.getName().equals("a") && m.getParameterCount() == 1 && m.getParameterTypes()[0] == List.class) m.invoke(target, List.of(want));
            add.invoke(solver, track, new SinglePointPositionParamCtrlTargetAssessor(marker, marker), effector, target, false);
        }
        CParameterSet result = (CParameterSet) solve.invoke(solver, track);
        StringBuilder out = new StringBuilder(name);
        for (CParameterId id : ids) out.append(' ').append(result.get(id).getValue());
        return out.toString();
    }

    public static void main(String[] args) throws Exception {
        // Nothing here may ask for the license code.
        if (!(ReachOracle.class.getClassLoader() instanceof URLClassLoader)) {
            List<URL> path = new ArrayList<>();
            for (String p : System.getProperty("java.class.path").split(File.pathSeparator)) path.add(new File(p).toURI().toURL());
            ClassLoader guard = new ProjectOracle.Guard(path.toArray(new URL[0]));
            Thread.currentThread().setContextClassLoader(guard);
            guard.loadClass("oracle.ReachOracle").getMethod("main", String[].class).invoke(null, (Object) args);
            return;
        }
        PrintStream out = new PrintStream(new FileOutputStream(FileDescriptor.out), true, "UTF-8");
        int status = 0;
        for (String line : Files.readAllLines(Path.of(args[0]))) {
            if (line.isBlank()) continue;
            try {
                out.println(run(line));
            } catch (Throwable e) {
                Throwable c = e;
                while (c.getCause() != null) c = c.getCause();
                out.println("failed " + line.split(" ")[0] + " " + c);
                c.printStackTrace(out);
                status = 1;
                break;
            }
        }
        out.flush();
        Runtime.getRuntime().halt(status);
    }
}
