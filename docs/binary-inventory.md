# Binary inventory

The reference is Live2D Cubism 5.3.05 for Windows (build 503050001,
2026-11-17), installed size 413 MB. Everything in this repository that says
"the reference" means this build.

## Processes

| Launcher | Main class | Role |
| --- | --- | --- |
| `CubismEditor5.exe` / `.bat` | `com.live2d.cubism.CECubismEditorApp` | Editor: modeling, animation, form animation |
| `CubismViewer5.exe` / `.bat` | `…modeling.ui.viewerForOriginalWorkflow.OWViewerDropFrame` | Viewer for exported models |

Both are Kotlin/Java programs on a bundled OpenJDK 17.0.3.1: Swing with
FlatLaf for the UI, JOGL (OpenGL 3.3 or later) for the canvas.

## Vendor components

| File | Size | SHA-256 (first 16) | Role |
| --- | ---: | --- | --- |
| `app/lib/Live2D_Cubism.jar` | 42.2 MB | `8017d699d5fb77c5` | The application: 17 088 classes, 10 402 PNG icons, string tables, shaders |
| `app/dll64/Live2DCubismCoreJNI.dll` | 138 KB | `71d5757025cd31c6` | Cubism Core 6.0.513: evaluates moc3 models, moc versions 1 to 6 |
| `app/dll64/Live2DCubismMotionSyncEngine_CRI.dll` | 545 KB | `676fd3a8cd5abe99` | Audio to mouth shapes (CRI Middleware) |
| `app/dll64/Live2DCubismPFUtilsJNI.dll` | 24 KB | `a074b6bfe85d6f19` | Platform helpers |
| `app/dll64/CubismNatives.dll` | 8 KB | `a7db0c2b160c7864` | Proxy setting of the license client; not studied |
| `app/dll64/rlm1603.dll`, `app/lib/rlm1603.jar` | 896 KB | – | License manager; not studied |
| `data/AI/*.onnx` | 106 MB | – | Three networks: deformer classification, face deformer (X/Y and corners) |
| `data/mtn/` | – | – | Cubism 2 sample motions (`.mtn`) |

## Third-party components

ONNX Runtime 1.13.1, FFmpeg (separate process) with OpenH264 and LAME,
Java-WebSocket 1.5.4 (external application API), JPen 2 (pen pressure),
jsvg 1.2.0, opencsv 5.9, mp3spi / vorbisspi / jorbis (audio decoding),
Log4j 2.17.1.

## Obfuscation

Class names are shortened for about 11 000 of the 17 088 classes. Names are
kept where the program needs them at run time: the classes and fields written
to project files (in all classes sampled so far), and UI classes named in the
`.cx` layout files. Resources and string tables are plain text.
