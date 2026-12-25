# The local cache

`re-cache/` holds everything that must not be in the repository: files of the
vendor, output of the decompiler, sample models, results of the reference. Git
ignores it. Without it the code builds and all tests pass (tried), but those that
compare with samples or with the reference do nothing then.

About 0.5 GB. All but the last rows of the table can be made again.

| In `re-cache/` | Content | Needed by | How to make it again |
|---|---|---|---|
| `Live2D_Cubism.jar`, `jar-res/`, `tools/vineflower.jar` | the program, its texts and shaders, the decompiler | oracles, `tools/re` | `scripts/re-dump.sh` |
| `src-model/`, `src-anim/`, `src-viewer/`, `src-more/` | decompiled classes | reading | `scripts/re-dump.sh`; single classes: `tools/dec.sh` |
| `samples/proj/`, `samples/simple/` | Hiyori, Ren and the simple model with projects and runtime files | most tests | sample data of the vendor's site: `hiyori_en.zip`, `ren_en.zip`, `simple_ja.zip` |
| `samples/native/` | eight runtime models | evaluator, player, renderer | `Samples/Resources` of the vendor's CubismNativeSamples |
| `samples/made/` | exports of our own in all versions | evaluator | `l2d export --target` on the four projects |
| `samples/cubism2/` | `.moc` files, and where the old runtime puts their points | `crates/moc2`, `crates/edit` | programs in `probes/cubism2` |
| `samples/cubism2-models/` | five whole models of Cubism 2, for trials of `l2d convert` | nothing | npm packages `live2d-widget-model-*` 1.0.5 |
| `work/` | projects unpacked with `l2d extract` | `crates/xml`, `crates/mesh` | `l2d extract PROJECT re-cache/work/NAME` |
| `ai/` | the three networks and results of onnxruntime | `crates/net`, `crates/edit` | copy `data/AI/*.onnx` of the installation, `scripts/net-oracle.py` |
| `oracle/out/` | meshes from the reference's runtime | `crates/eval` | `scripts/core-oracle.sh` |
| `oracle/play/` | played frames | `crates/play` | `tools/re/play_scripts.py`, `scripts/play-oracle.sh` |
| `oracle/gl/` | pictures of the reference's shaders | `crates/render` | `draw_list` example, `scripts/gl-oracle.py` |
| `oracle/reach/` | arms bent by the reference's solver | `crates/project` | `scripts/reach-oracle.sh` |
| `oracle/motionsync/`, `oracle/speech/` | files of the reference's writer; sounds with known vowels | `crates/play` | programs in `probes/motionsync` |
| `probes/` | small programs behind the notes, with a `README.md` | reading | keep it |
| `report/` | pictures of what the tools can do | – | – |
| `tmp/` | scratch; may be emptied at any time | – | – |
| `ship.sh`, `test-and-ship.sh` | checks, commit and push in one step | see `AGENTS.md` | keep them |

## Programs from outside

- A JDK 17 or later (`javac`, `javap`), `python3`, `ffmpeg` for videos.
- The installed reference; `CUBISM_DIR` names its folder. Its bundled Windows Java runs
  from WSL, always with `-Djava.awt.headless=true`.
- For `scripts/net-oracle.py`: numpy 2.5, onnxruntime 1.32.
- For `scripts/gl-oracle.py`: numpy 2.5, Pillow 13, moderngl 5.13, Mesa with EGL.
- For `tools/voice`: see its `README.md`.

Virtual environments for the last three were deleted after use. Make them in
`re-cache/tmp/`.
