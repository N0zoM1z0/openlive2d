package oracle;

import com.live2d.cubism.doc.animation.CAnimation;
import com.live2d.cubism.doc.model.ACParameterControllable;
import com.live2d.cubism.doc.model.ACParameterControllableHandler;
import com.live2d.cubism.doc.model.ACParameterControllableSource;
import com.live2d.cubism.doc.model.ACForm;
import com.live2d.cubism.doc.model.CModel;
import com.live2d.cubism.doc.model.CModelSource;
import com.live2d.cubism.doc.model.deformer.ACDeformerForm;
import com.live2d.cubism.doc.model.deformer.ACDeformerSource;
import com.live2d.cubism.doc.model.drawable.ACDrawableForm;
import com.live2d.cubism.doc.model.drawable.ACDrawableSource;
import com.live2d.cubism.doc.model.extension.ACExtension;
import com.live2d.cubism.doc.model.interpolator.KeyformGridSource;
import com.live2d.cubism.doc.model.param.CParameterSet;
import com.live2d.cubism.doc.model.param.CParameterSource;
import com.live2d.cubism.doc.selection.ACParameterControllableSelection;
import com.live2d.graphics.filter.CubismStaticFilterLibrary;
import com.live2d.serialize.CompressOption;
import com.live2d.serialize.XmlReader;
import com.live2d.serialize.XmlWriter;
import com.live2d.serialize.archiver.ArchiveFormat;
import com.live2d.serialize.archiver.ArchiveReader;
import com.live2d.serialize.impl.AClassSerializer;
import com.live2d.serialize.impl.SerializeManager;
import com.live2d.type.CArrayList;
import com.live2d.type.CIcon;
import com.live2d.type.CParameterGuid;
import java.io.*;
import java.lang.reflect.*;
import java.net.*;
import java.nio.charset.StandardCharsets;
import java.nio.file.*;
import java.util.*;
import kotlin.Unit;
import kotlin.jvm.functions.Function2;
import org.jdom.Attribute;
import org.jdom.Document;
import org.jdom.Element;
import org.jdom.ProcessingInstruction;

/**
 * Opens project files with the reference's own serializer and object model,
 * and writes them again with its own writer.
 *
 * Arguments: OUT_DIR FILE [EDIT...]. In OUT_DIR appear
 *   input.xml   the root document as it was stored
 *   setup.xml   written after reading and the first setup
 *   open.xml    written after the other steps of opening, setup and verify,
 *               and after the edits
 *   saved.cmo3  the last one as an archive, checked by the reference's writer
 * Animations are only read and written: input.xml, open.xml, saved.can3.
 *
 * The log of the reference goes to standard output, one line per message with
 * its level in front; lines of this program begin with "oracle:".
 *
 * What is not the reference's own work, and why: the license code must not run
 * here, and three things lead to it.
 *  - The edition object of the root (field `editorEdition`) asks for the edition
 *    in its constructor. It is never made; the stored element is carried over.
 *    The other fields of the root are therefore read and written one by one.
 *  - The static parts of the classes for meshes and rotation deformers load the
 *    application's settings, and these ask for the edition as well. Stand-ins
 *    take the place of these two, of their forms, and of the few classes that
 *    insist on them (controllers, points of a mesh). They extend the reference's
 *    base classes, so everything common to all objects (keys, grids, blend
 *    shapes, extensions, hierarchy) is read, checked and written by it.
 *  - Instances of a model need the settings too. So there is no setup of
 *    animations, and no function that needs a pose.
 * Nothing of the reference is replaced or changed. A guard ends the program if
 * anything asks for a class of the license code.
 */
public class ProjectOracle {
    static final PrintStream out = new PrintStream(new FileOutputStream(FileDescriptor.out), true, StandardCharsets.UTF_8);

    static void say(String format, Object... args) {
        out.println("oracle: " + String.format(Locale.ROOT, format, args));
        out.flush();
    }

    /** Loads the reference and this class; refuses the license code. */
    static final class Guard extends URLClassLoader {
        static final String[] REFUSED = {"com.live2d.c.", "com.reprisesoftware.", "com.live2d.cubism.setting.R"};

        Guard(URL[] path) { super(path, ClassLoader.getPlatformClassLoader()); }

        @Override protected Class<?> loadClass(String name, boolean resolve) throws ClassNotFoundException {
            for (String r : REFUSED) {
                if (r.endsWith(".") ? name.startsWith(r) : name.equals(r)) {
                    say("stopped: something asked for %s", name);
                    for (StackTraceElement e : new Throwable().getStackTrace()) say("    at %s", e);
                    Runtime.getRuntime().halt(3);
                }
            }
            return super.loadClass(name, resolve);
        }
    }

    public static void main(String[] args) throws Exception {
        if (!(ProjectOracle.class.getClassLoader() instanceof URLClassLoader)) {
            List<URL> path = new ArrayList<>();
            for (String p : System.getProperty("java.class.path").split(File.pathSeparator)) path.add(new File(p).toURI().toURL());
            ClassLoader guard = new Guard(path.toArray(new URL[0]));
            Thread.currentThread().setContextClassLoader(guard);
            guard.loadClass("oracle.ProjectOracle").getMethod("main", String[].class).invoke(null, (Object) args);
            return;
        }
        int status = 1;
        try {
            run(Path.of(args[0]), new File(args[1]), Arrays.asList(args).subList(2, args.length));
            status = 0;
        } catch (Throwable e) {
            while (e instanceof InvocationTargetException && e.getCause() != null) e = e.getCause();
            say("failed: %s", e);
            StringWriter w = new StringWriter();
            e.printStackTrace(new PrintWriter(w));
            w.toString().lines().limit(40).forEach(l -> say("    %s", l.strip()));
        }
        out.flush();
        Runtime.getRuntime().halt(status);
    }

    // ---- reflection for names that Java source cannot spell

    static Object field(Object owner, String name) throws Exception {
        Class<?> c = owner instanceof Class ? (Class<?>) owner : owner.getClass();
        Field f = c.getDeclaredField(name);
        f.setAccessible(true);
        return f.get(owner instanceof Class ? null : owner);
    }

    static void set(Object owner, String name, Object value) throws Exception {
        Field f = owner.getClass().getDeclaredField(name);
        f.setAccessible(true);
        f.set(owner, value);
    }

    static Object call(Object target, String name, Class<?> result, Class<?>[] types, Object... args) throws Exception {
        for (Method m : target.getClass().getMethods()) {
            if (m.getName().equals(name) && (result == null || m.getReturnType() == result) && Arrays.equals(m.getParameterTypes(), types)) {
                m.setAccessible(true);
                return m.invoke(target, args);
            }
        }
        throw new NoSuchMethodException(target.getClass() + "." + name + Arrays.toString(types));
    }

    static Object single(String className) throws Exception { return field(Class.forName(className), "a"); }

    // ---- the root objects

    static final String EDITION = "editorEdition";
    static final Class<?> EDITION_CLASS = com.live2d.cubism.doc.model.options.edition.EditorEdition.class;
    static Element storedEdition;

    /**
     * Reads and writes the fields of a root object one by one. The class's own
     * functions insist on an edition object. Everything below the root goes
     * through the reference's serializer.
     */
    static final class Root extends AClassSerializer {
        final Class<?> type;
        final int version, oldest;
        final String[] fields;

        /** Fields: NAME, or NAME=FIELD where they differ, or @NAME for an attribute. */
        Root(Class<?> type, int version, int oldest, String... fields) {
            this.type = type;
            this.version = version;
            this.oldest = oldest;
            this.fields = fields;
        }

        void install() { SerializeManager.INSTANCE.getClassToSerializerMap().put(type, this); }

        public Object createInstance(Element e, XmlReader r) {
            try { return type.getConstructor().newInstance(); } catch (ReflectiveOperationException x) { throw new IllegalStateException(x); }
        }

        public void setupInstance(Element e, Object value, XmlReader r) {
            Integer found = r.getVersion(type.getSimpleName());
            say("%s version %s, this reference writes %d", type.getSimpleName(), found, version);
            if (found == null || found < oldest) throw new IllegalStateException("too old for this program");
            Set<String> known = new HashSet<>();
            try {
                for (String f : fields) {
                    known.add(f.replaceAll("^@|=.*", ""));
                    read(e, f, value, r);
                }
            } catch (Exception x) {
                throw new IllegalStateException(x);
            }
            for (Object o : e.getChildren()) {
                String name = ((Element) o).getAttributeValue("xs.n");
                if (!known.contains(name)) say("root field not read: %s", name);
            }
        }

        void read(Element e, String f, Object value, XmlReader r) throws Exception {
            int at = f.indexOf('=');
            String name = at < 0 ? f : f.substring(0, at);
            if (f.startsWith("@")) {
                Boolean b = r.readBool(e, f.substring(1));
                set(value, f.substring(1), b != null && b);
                return;
            }
            boolean stored = false;
            for (Object o : e.getChildren()) {
                if (!name.equals(((Element) o).getAttributeValue("xs.n"))) continue;
                stored = true;
                if (f.equals(EDITION)) storedEdition = (Element) ((Element) o).clone();
            }
            if (!stored) {
                say("root field not in the file: %s", name);
                // The only one whose absence means something else than the default of a new object.
                if (name.equals("isSmoothCurveLegacyMode")) set(value, name, true);
            } else if (!f.equals(EDITION)) {
                Object v = r.readObject(e, name);
                if (f.endsWith("VersionNo") || f.endsWith("ModelerNo")) {
                    v = call(single("com.live2d.cubism.CETargetVersion$a"), "a", null, new Class<?>[] {int.class}, v);
                    set(value, f.substring(0, f.length() - 2), v);
                } else if (v != null || name.startsWith("_icon")) {
                    set(value, f.substring(at + 1), v);
                }
            }
        }

        public Element createElement(String name, Object value, XmlWriter w) {
            w.getWriteStack().add(new XmlWriter.b(name, type));
            try {
                Element e = new Element(w.getElementName$core(type));
                if (name != null) e.setAttribute("xs.n", name);
                w.setWritten$core(value, e);
                w.setVersion(type.getSimpleName(), version);
                for (String f : fields) write(e, f, value, w);
                return e;
            } catch (Exception x) {
                throw new IllegalStateException(x);
            } finally {
                w.getWriteStack().pop();
            }
        }

        void write(Element e, String f, Object value, XmlWriter w) throws Exception {
            if (f.equals(EDITION)) {
                if (storedEdition == null) return;
                Element copy = (Element) storedEdition.clone();
                w.getElementName$core(EDITION_CLASS);
                w.setWritten$core(new Object(), copy);
                e.addContent(copy);
            } else if (f.startsWith("@")) {
                w.writeBool(e, f.substring(1), (Boolean) field(value, f.substring(1)));
            } else if (f.equals("targetVersionNo")) {
                w.writeObject(e, f, call(field(value, "targetVersion"), "a", int.class, new Class<?>[0]));
            } else if (f.equals("latestVersionOfLastModelerNo")) {
                Object latest = call(single("com.live2d.cubism.CETargetVersion$a"), "b", null, new Class<?>[0]);
                w.writeObject(e, f, call(latest, "a", int.class, new Class<?>[0]));
            } else {
                int at = f.indexOf('=');
                w.writeObject(e, at < 0 ? f : f.substring(0, at), field(value, f.substring(at + 1)));
            }
        }
    }

    static final Root MODEL = new Root(CModelSource.class, 15, 10, "guid", "name", EDITION, "canvas", "parameterSourceSet",
        "textureManager", "useLegacyDrawOrder__testImpl", "drawableSourceSet", "deformerSourceSet", "affecterSourceSet",
        "partSourceSet", "physicsSettingsSourceSet", "rootPart", "parameterGroupSet", "rootParameterGroup", "modelInfo",
        "modelOptions", "_icon64", "_icon32", "_icon16", "gameMotionSet", "@isDefaultKeyformLocked", "modelViewerSetting",
        "guides", "targetVersionNo", "latestVersionOfLastModelerNo", "artPathBrushesSetting", "randomPoseSetting",
        "motionSyncSettingsSet=motionSyncSettingSourceSet");
    static final Root ANIMATION = new Root(CAnimation.class, 4, 2, "name", "file", "_scenes", "currentScene", "resourceManager",
        EDITION, "sceneBlendingSettings", "hideAbsolutePathIfLinkError", "targetVersion", "isSmoothCurveLegacyMode");

    // ---- objects whose own classes cannot be used

    /** What a stand-in stores itself: the fields of the class it stands for, by name. */
    interface StandIn {
        LinkedHashMap<String, Object> fields();
    }

    public static final class Mesh extends ACDrawableSource implements StandIn {
        final LinkedHashMap<String, Object> fields = new LinkedHashMap<>();

        public LinkedHashMap<String, Object> fields() { return fields; }

        @SuppressWarnings("unchecked")
        @Override public CArrayList<ACDrawableForm> getKeyforms() { return (CArrayList<ACDrawableForm>) fields.get("keyforms"); }

        @Override public ACDrawableForm getDefaultKeyForm() { return getKeyforms().get(getKeyforms().size() / 2); }

        /** The reference's checks for all objects, then ours in place of those for meshes. */
        @Override public void verify(boolean recover, com.live2d.util.verify.a result) {
            super.verify(recover, result);
            int size = ((float[]) fields.get("positions")).length;
            if (((float[]) fields.get("uvs")).length != size) say("NOT ACCEPTED (own check): %s: uvs do not fit the points", getId());
            for (int i : (int[]) fields.get("indices")) {
                if (i < 0 || i * 2 >= size) { say("NOT ACCEPTED (own check): %s: no point %d", getId(), i); break; }
            }
            for (ACDrawableForm f : getKeyforms()) {
                if (((float[]) ((MeshForm) f).fields.get("positions")).length != size) say("NOT ACCEPTED (own check): %s: size of form %s", getId(), f.getGuid());
            }
        }

        @Override public String getTypeName() { return "ArtMesh"; }

        @Override public com.live2d.inspector.inspectorTree.c getTreeAccess() { return null; }

        @Override public ACParameterControllableHandler getHandler() { throw unsupported(); }

        @Override public ACParameterControllableSelection getSelection() { throw unsupported(); }

        @Override public ACParameterControllable createInstance(CModel model) { throw unsupported(); }
    }

    public static final class Rotation extends ACDeformerSource implements StandIn {
        final LinkedHashMap<String, Object> fields = new LinkedHashMap<>();

        public LinkedHashMap<String, Object> fields() { return fields; }

        @SuppressWarnings("unchecked")
        @Override public CArrayList<ACDeformerForm> getKeyforms() { return (CArrayList<ACDeformerForm>) fields.get("keyforms"); }

        @Override public ACDeformerForm getDefaultKeyForm() { return getKeyforms().get(getKeyforms().size() / 2); }

        @Override public String getTypeName() { return "RotationDeformer"; }

        @Override public boolean is01Transform() { return false; }

        @Override public com.live2d.inspector.inspectorTree.c getTreeAccess() { return null; }

        @Override public CIcon getIcon16() { return null; }

        @Override public CIcon getIcon32() { return null; }

        @Override public ACParameterControllableHandler getHandler() { throw unsupported(); }

        @Override public ACParameterControllableSelection getSelection() { throw unsupported(); }

        @Override public ACParameterControllable createInstance(CModel model) { throw unsupported(); }
    }

    /** Forms insist on an owner of the original class, so they need a stand-in too. */
    public static final class MeshForm extends ACDrawableForm implements StandIn {
        final LinkedHashMap<String, Object> fields = new LinkedHashMap<>();

        public LinkedHashMap<String, Object> fields() { return fields; }

        @Override public com.live2d.graphics3d.type.GRectF getBoundsRect() { throw unsupported(); }

        @Override protected void applyBlendingCoreForDrawable(ACForm a, float f, float[] g, com.live2d.cubism.doc.model.am m, ACForm b) { throw unsupported(); }

        @Override public List<com.live2d.doc.selection.IPointRef> getAllPointRef() { throw unsupported(); }

        @Override public List<com.live2d.doc.selection.IPointRefEx> getAllPointRefEx(com.live2d.doc.selection.ITransformBetweenLocalAndCanvas t) { throw unsupported(); }

        @Override public com.live2d.doc.selection.IPointRef getCompatiblePointRef(com.live2d.doc.selection.IPointRef p) { throw unsupported(); }

        @Override public com.live2d.doc.selection.IPointRefEx getCompatiblePointRefEx(com.live2d.doc.selection.IPointRef p, com.live2d.doc.selection.ITransformBetweenLocalAndCanvas t) { throw unsupported(); }

        @Override public void interpolate(KeyformGridSource g, List<com.live2d.cubism.doc.model.interpolator.A> l) { throw unsupported(); }

        @Override public com.live2d.inspector.inspectorTree.c getTreeAccess() { return null; }
    }

    public static final class RotationForm extends ACDeformerForm implements StandIn {
        final LinkedHashMap<String, Object> fields = new LinkedHashMap<>();

        public LinkedHashMap<String, Object> fields() { return fields; }

        @Override public void interpolate__testImpl(KeyformGridSource g, com.live2d.cubism.doc.model.param.CParameterSet p, com.live2d.cubism.doc.model.az a) { throw unsupported(); }

        @Override protected void applyBlendingCoreForDeformer(ACForm a, float f, float[] g, com.live2d.cubism.doc.model.am m, ACForm b) { throw unsupported(); }

        @Override public List<com.live2d.doc.selection.IPointRef> getAllPointRef() { throw unsupported(); }

        @Override public List<com.live2d.doc.selection.IPointRefEx> getAllPointRefEx(com.live2d.doc.selection.ITransformBetweenLocalAndCanvas t) { throw unsupported(); }

        @Override public com.live2d.doc.selection.IPointRef getCompatiblePointRef(com.live2d.doc.selection.IPointRef p) { throw unsupported(); }

        @Override public com.live2d.doc.selection.IPointRefEx getCompatiblePointRefEx(com.live2d.doc.selection.IPointRef p, com.live2d.doc.selection.ITransformBetweenLocalAndCanvas t) { throw unsupported(); }

        @Override public void blend(com.live2d.core.IBlendable a, float f) { throw unsupported(); }

        @Override public void interpolate(KeyformGridSource g, List<com.live2d.cubism.doc.model.interpolator.A> l) { throw unsupported(); }

        @Override public com.live2d.inspector.inspectorTree.c getTreeAccess() { return null; }
    }

    static UnsupportedOperationException unsupported() { return new UnsupportedOperationException("not possible with a stand-in"); }

    /** The deform path tool of a mesh; its own class insists on the original mesh class. */
    public static final class Controller extends ACExtension implements StandIn {
        final LinkedHashMap<String, Object> fields = new LinkedHashMap<>();

        public LinkedHashMap<String, Object> fields() { return fields; }

        @Override public boolean isCopyPasteAvailable() { return true; }

        @Override public boolean isSingleExtensionInObject() { return false; }

        @Override public void verify(boolean recover, com.live2d.util.verify.a result) { }

        @Override public com.live2d.inspector.inspectorTree.c getTreeAccess() { return null; }
    }

    /** Points of a mesh and parts of a controller: only carried along. */
    public static final class Plain implements StandIn {
        final LinkedHashMap<String, Object> fields = new LinkedHashMap<>();

        public LinkedHashMap<String, Object> fields() { return fields; }
    }

    /**
     * Reads and writes a stand-in under the name of the class it stands for.
     * The part of the base classes goes through the reference's serializer; so
     * do the values of the fields. Only the list of the fields is ours.
     */
    static final class StandInSerializer extends AClassSerializer {
        final String fullName, tag;
        final Class<? extends StandIn> type;
        final Class<?> base;
        final int version;

        StandInSerializer(String fullName, Class<? extends StandIn> type, int version) {
            this.fullName = fullName;
            this.tag = fullName.replaceAll(".*[.$]", "");
            this.type = type;
            this.base = type.getSuperclass() == Object.class ? null : type.getSuperclass();
            this.version = version;
        }

        public Object createInstance(Element e, XmlReader r) {
            try {
                StandIn s = type.getConstructor().newInstance();
                standsFor.put(s, this);
                return s;
            } catch (ReflectiveOperationException x) {
                throw new IllegalStateException(x);
            }
        }

        public void setupInstance(Element e, Object value, XmlReader r) {
            LinkedHashMap<String, Object> fields = ((StandIn) value).fields();
            for (Object o : e.getAttributes()) {
                Attribute a = (Attribute) o;
                if (a.getName().startsWith("xs.")) continue;
                boolean flag = a.getValue().equals("true") || a.getValue().equals("false");
                fields.put("@" + a.getName(), base == null ? a.getValue() : flag ? (Object) r.readBool(e, a.getName()) : r.readFloat(e, a.getName()));
            }
            for (Object o : e.getChildren()) {
                Element c = (Element) o;
                String name = c.getAttributeValue("xs.n");
                if ("super".equals(name) && base != null) SerializeManager.INSTANCE.findOrBuildObjectSerializer(base, r).setupInstance(c, value, r);
                else fields.put(name, r.createObjectFromElement(c));
            }
        }

        public Element createElement(String name, Object value, XmlWriter w) {
            StandInSerializer own = standsFor.get(value);
            if (own != this) return own.createElement(name, value, w);
            w.getWriteStack().add(new XmlWriter.b(name, type));
            try {
                // Loaded, but not initialized: the name is all that is needed.
                Element e = new Element(w.getElementName$core(Class.forName(fullName, false, type.getClassLoader())));
                if (name != null) e.setAttribute("xs.n", name);
                // The part of a superclass is no object of its own.
                if (!"super".equals(name)) w.setWritten$core(value, e);
                if (base != null) e.addContent(SerializeManager.INSTANCE.findOrBuildObjectSerializer(base, w).createElement("super", value, w));
                if (version > 0) w.setVersion(tag, version);
                ((StandIn) value).fields().forEach((k, v) -> {
                    if (v instanceof Float && k.startsWith("@")) w.writeFloat(e, k.substring(1), (Float) v);
                    else if (v instanceof Boolean && k.startsWith("@")) w.writeBool(e, k.substring(1), (Boolean) v);
                    else if (k.startsWith("@")) e.setAttribute(k.substring(1), (String) v);
                    else if (k.equals("super")) e.addContent(createElement(k, v, w));
                    else w.writeObject(e, k, v);
                });
                return e;
            } catch (ClassNotFoundException x) {
                throw new IllegalStateException(x);
            } finally {
                w.getWriteStack().pop();
            }
        }
    }

    static final IdentityHashMap<Object, StandInSerializer> standsFor = new IdentityHashMap<>();

    static final StandInSerializer[] STAND_INS;

    static {
        String model = "com.live2d.cubism.doc.model.", mesh = model + "drawable.artMesh.", controller = model + "extension.controller.CController";
        List<StandInSerializer> l = new ArrayList<>(List.of(
            new StandInSerializer(mesh + "CArtMeshSource", Mesh.class, 5),
            new StandInSerializer(model + "deformer.rotation.CRotationDeformerSource", Rotation.class, 0),
            new StandInSerializer(mesh + "CArtMeshForm", MeshForm.class, 0),
            new StandInSerializer(model + "deformer.rotation.CRotationDeformerForm", RotationForm.class, 1),
            new StandInSerializer(controller + "Extension", Controller.class, 0)));
        for (String n : new String[] {mesh + "MeshPointRef", mesh + "MeshPointRefEx", mesh + "PointInTriangle", mesh + "PointInTriangleD",
            controller + "Point", controller + "Curve", controller + "Extension$TargetPoint", controller + "Extension$Effect",
            controller + "Extension$PointOnCurve"}) l.add(new StandInSerializer(n, Plain.class, 0));
        STAND_INS = l.toArray(new StandInSerializer[0]);
    }

    // ---- files

    static Object names() throws Exception { return single("com.live2d.cubism.h"); }

    static int formatVersion() throws Exception { return (Integer) call(names(), "d", int.class, new Class<?>[0]); }

    /**
     * The content of an entry. Where the reference's reader fails, this says so
     * and returns what came before the failure, so that the rest can be checked.
     */
    static byte[] entry(ArchiveReader archive, String name) {
        ByteArrayOutputStream all = new ByteArrayOutputStream();
        try {
            archive.readFileByFilePath(name, stream -> {
                byte[] part = new byte[1 << 16];
                try {
                    for (int n; (n = stream.read(part)) >= 0; ) all.write(part, 0, n);
                } catch (IOException x) {
                    throw new UncheckedIOException(x);
                }
                return Unit.INSTANCE;
            });
        } catch (Throwable x) {
            say("NOT ACCEPTED: entry %s: %s after %d bytes", name, x, all.size());
        }
        return all.toByteArray();
    }

    static boolean isAnimation(File file) { return file.getName().toLowerCase(Locale.ROOT).endsWith(".can3"); }

    static Object read(File file, Path input) throws Exception {
        ArchiveReader archive = new ArchiveReader(file);
        String[] main = archive.getTaggedFilePath(ArchiveFormat.INSTANCE.getTAG_MAIN_XML());
        if (main.length != 1) say("NOT ACCEPTED: %d root documents", main.length);
        byte[] bytes = null;
        int entries = 0;
        for (Object name : ((Map<?, ?>) field(archive, "pathToFileInfoMap")).keySet()) {
            byte[] b = entry(archive, (String) name);
            if (name.equals(main[0])) bytes = b;
            entries++;
        }
        say("%d archive entries", entries);
        Files.write(input, bytes);
        Document doc = (Document) call(single("com.live2d.util.aL"), "a", Document.class, new Class<?>[] {byte[].class}, bytes);
        say("format version %s, this reference writes %d", doc.getRootElement().getAttributeValue("fileFormatVersion"), formatVersion());
        XmlReader reader = new XmlReader(archive, new HashMap<>());
        CArrayList<String> missing = new CArrayList<>();
        // An animation has no meshes; its own classes take their points as they are.
        if (!isAnimation(file)) for (StandInSerializer i : STAND_INS) reader.getSerializeReaderCache$core().put(i.tag, i);
        for (Object o : doc.getContent()) {
            if (!(o instanceof ProcessingInstruction)) continue;
            // The import would run the static part of the class.
            String data = ((ProcessingInstruction) o).getData().trim();
            if (isAnimation(file) || Arrays.stream(STAND_INS).noneMatch(i -> i.fullName.equals(data))) reader.parse_ProcessingInstruction((ProcessingInstruction) o, missing);
        }
        for (String m : missing) say("unknown class: %s", m);
        Object root = reader.readRootObject(doc.getRootElement());
        archive.close();
        return root;
    }

    static XmlWriter write(Object root, Path xml) throws Exception {
        XmlWriter w = new XmlWriter(true, new char[] {'-', '-', '-', '-'}, new int[3], new HashMap<>());
        Document doc = new Document();
        doc.setRootElement(w.writeRootElement(root));
        w.setupOptionInfo$core(doc);
        doc.getRootElement().setAttribute("fileFormatVersion", String.valueOf(formatVersion()));
        String text = (String) call(single("com.live2d.util.aL"), "a", String.class,
            new Class<?>[] {Document.class, String.class, boolean.class}, doc, "", true);
        byte[] bytes = text.getBytes(StandardCharsets.UTF_8);
        Files.write(xml, bytes);
        Function2<String, OutputStream, Unit> body = (name, stream) -> {
            try { stream.write(bytes); } catch (IOException x) { throw new UncheckedIOException(x); }
            return Unit.INSTANCE;
        };
        w.getFileWriter().addFileEntry("main.xml", ArchiveFormat.INSTANCE.getTAG_MAIN_XML(), CompressOption.FAST, body);
        return w;
    }

    static void open(Object root) throws Exception {
        Class<?>[] verify = {boolean.class, Class.forName("com.live2d.util.verify.a")};
        call(root, "setup", null, new Class<?>[0]);
        call(root, "verify", null, verify, true, verify[1].getConstructor().newInstance());
    }

    // ---- edits

    static CParameterGuid parameter(CModelSource model, String id) {
        for (CParameterSource p : model.getParameterSourceSet().getSources()) {
            if (p.getId().getIdString().equals(id)) return p.getGuid();
        }
        throw new IllegalArgumentException("no parameter " + id);
    }

    /** All parameters at their defaults. */
    static CParameterSet defaults(CModelSource model) {
        CParameterSet set = new CParameterSet();
        for (CParameterSource p : model.getParameterSourceSet().getSources()) set.add(p.createInstace_testImpl(), -1);
        return set;
    }

    static List<Float> values(String text) {
        List<Float> l = new ArrayList<>();
        for (String v : text.split("/")) l.add(Float.parseFloat(v));
        return l;
    }

    /**
     * One of the reference's own functions on the loaded model, written as
     * NAME:OBJECT:PARAMETER:VALUES with values separated by a slash. Meshes and
     * rotation deformers are stand-ins here, so new forms cannot be made on them.
     */
    static void edit(CModelSource model, String text) throws Exception {
        say("edit %s", text);
        String[] a = text.split(":");
        if (a[0].equals("delete_parameter")) {
            Class<?>[] types = {CParameterGuid.class, CParameterSet.class, boolean.class};
            call(model.getHandler(), "a", null, types, parameter(model, a[1]), defaults(model), true);
            return;
        }
        ACParameterControllableSource object = model.getObject(a[1], true);
        KeyformGridSource grid = object.getKeyformGridSource();
        CParameterGuid p = parameter(model, a[2]);
        switch (a[0]) {
            case "add_keys": for (float v : values(a[3])) grid.addKey(v, p); break;
            case "remove_keys": for (float v : values(a[3])) grid.removeKey(v, p); break;
            case "remove_all_keys": grid.removeAllKey(defaults(model), p); break;
            case "reverse_keys": grid.reverseKeyformsOnParameter(p); break;
            case "change_keys": grid.rearrangeKeyformsOnParameter(p, values(a[3]), values(a[4])); break;
            case "move_keys": grid.changeKeyformsOnParameter(p, parameter(model, a[3])); break;
            default: throw new IllegalArgumentException("unknown edit " + a[0]);
        }
    }

    static void run(Path dir, File file, List<String> edits) throws Exception {
        Files.createDirectories(dir);
        System.setOut(out);
        System.setErr(out);
        call(single("com.live2d.util.log.a"), "a", void.class, new Class<?>[] {String.class, String.class}, dir.toString(), "unused.txt");
        for (StandInSerializer i : STAND_INS) SerializeManager.INSTANCE.getClassToSerializerMap().put(i.type, i);
        MODEL.install();
        ANIMATION.install();
        CubismStaticFilterLibrary.INSTANCE.initFilter();
        say("read");
        Object root = read(file, dir.resolve("input.xml"));
        if (root == null) throw new IllegalStateException("nothing was read");
        say("root object %s", root.getClass().getSimpleName());
        XmlWriter w;
        if (isAnimation(file)) {
            // The setup of an animation makes model instances, and these need
            // the settings that ask for the edition.
            say("write as read; setup and verify are not possible for animations");
            w = write(root, dir.resolve("open.xml"));
        } else {
            say("setup");
            call(root, "setup", null, new Class<?>[0]);
            say("write as set up");
            write(root, dir.resolve("setup.xml"));
            say("setup again and verify");
            open(root);
            for (String e : edits) edit((CModelSource) root, e);
            say(edits.isEmpty() ? "write as opened" : "write as edited");
            w = write(root, dir.resolve("open.xml"));
        }
        File saved = dir.resolve("saved." + (root instanceof CModelSource ? "cmo3" : "can3")).toFile();
        w.getFileWriter().write(saved);
        say("archive check of the writer: %s", w.getFileWriter().verifyAfterWrite(saved));
        say("done");
    }
}
