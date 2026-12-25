# Working on this repository

Read this first, then `ROADMAP.md` (what is left is at its top) and
`docs/architecture.md`.

## Rules

- Code, comments, documentation and commit messages are in English.
- Commit messages have no trailers and do not mention any assistant or tool.
- Clean room: vendor files, decompiler output, sample models and anything
  derived from them stay in `re-cache/`, which git ignores. Notes under
  `docs/reverse-engineering/` are written in our own words. No pictures in git.
- Do not open, decompile or describe the reference's license code
  (`com.live2d.c.**`, RLM). Paid features are implemented as normal features.
- No personal data (user names, home paths, keys) in the repository, and nothing of it
  in requests to other services.
- Do not guess behaviour. Read it from the reference or measure it, and say in
  the notes which of the two it was.
- Projects keep what we do not understand, byte for byte.

## The machine

It is shared with other work. Run one heavy job at a time, at low priority:
`CARGO_BUILD_JOBS=1 nice -n 19 cargo build --release`. Build release only.
Never open a window on the desktop: the reference's parts run headless
(`java -Djava.awt.headless=true`) or under wine without a display.

`re-cache/` holds samples, decompiled classes and results of the reference;
`docs/local-cache.md` says what is what and how to make it again. Scratch files go to
`re-cache/tmp/`, which may be emptied at any time. `target/` can be deleted, too.

## Checks

```sh
CARGO_BUILD_JOBS=1 nice -n 19 cargo test --release --workspace
target/release/l2d check $(find re-cache/samples -name '*.moc3' -o -name '*.cmo3' -o -name '*.can3')
```

To commit and push, use the script outside of the repository; the message comes on
standard input:

```sh
re-cache/test-and-ship.sh <<'E'
What changes for the user, in one line

Why, and how it was checked.
E
```

It formats, runs clippy (no warnings allowed) and all tests, looks for forbidden words, home
paths and pictures, then commits **everything** in the working tree and pushes. It takes 5 to
25 minutes. Do not edit files while it runs. If a check fails, nothing is committed.

Oracles let the reference itself say what is right. They need
`CUBISM_DIR="/path/to/Live2D Cubism 5.3"`; results land in `re-cache/oracle/`, where the
tests find them.

**All tests also pass without `re-cache/`**, with the same count (247 on 2026-12-24): those that
compare with samples or the reference then do nothing. Some say "skipped", which cargo only shows with
`-- --nocapture`. So a green run proves something only while `re-cache/samples`,
`re-cache/oracle`, `re-cache/work` and `re-cache/ai` are there.

| Script | Question |
|---|---|
| `scripts/project-oracle.sh FILE.cmo3` or `.can3` | do its classes open, verify and rewrite our project? Run it on whatever a new operation writes |
| `scripts/core-oracle.sh` | where is every point of a model? |
| `scripts/play-oracle.sh` | which values has every frame of motions, physics, expressions? |
| `scripts/gl-oracle.py` | which color has every pixel? |
| `scripts/net-oracle.py` | what do the networks answer? |
| `scripts/reach-oracle.sh` | how does its solver bend an arm? |

A good answer of the project oracle is "Verify after save : SUCCESS" and "archive check of
the writer: true". For every `.can3` with a model it also reports `Illegal state` of
`ACResource_File` and ends with exit code 1: the path of the model gets lost without the
window. For files made on Linux only the two values with that path may differ. For
every line of line art it reports icons that it cannot find or write (`ArtPath-Colored_…`),
also with exit code 1.

`re-cache/tools/dec.sh com/live2d/…/Class` decompiles single classes. Methods that the
decompiler drops: `javap -p -c -cp re-cache/Live2D_Cubism.jar NAME`.

## Layout

- `crates/caff`, `crates/xml`, `crates/moc3`, `crates/psd`: file formats, no
  other concerns.
- `crates/moc2`: reads the models of Cubism 2; `crates/edit/src/old_model.rs` makes
  projects of them.
- `crates/svg`: SVG files as layered pictures, for whoever has no drawing program.
- `crates/eval`: parameter values to meshes. Its test compares with the
  reference's runtime library.
- `crates/project`: typed views of modeling and animation projects and the
  export to runtime files. Its tests compare with the files shipped with the
  samples, and the solver for animation targets with that of the reference.
- `crates/edit`: changes to modeling projects, animation projects (`animation/`)
  and runtime folders (`runtime.rs`), and the lists of operations for scripts and
  agents (`ops.rs`, `animation/ops.rs`). Its tests check what has to hold: an
  edit and its reverse give the same document, new keys do not move anything.
- `crates/mesh`: automatic meshes and triangulation, nothing but geometry.
- `crates/net`: runs the networks of the reference. The files are never part of
  the repository.
- `crates/render`: meshes and textures to a picture, on the CPU. Its test compares
  with pictures of the reference's shaders, made from the lists of
  `crates/render/examples/draw_list.rs`.
- `crates/play`: motions, expressions, physics, pose groups, motion sync over time. Its
  test compares with the reference's runtime classes, frame by frame.
- `crates/cli`: the `l2d` tool with the MCP server (`mcp.rs`) and the WebSocket interface
  (`serve.rs`). Commands print JSON and return 0 on success, 1 on failure, 2 on wrong usage.
- `crates/web`, `web/`: a model in a web page. `web/build.sh FOLDER` compiles the player (needs the target
  `wasm32-unknown-unknown`), `web/pack.py` makes a folder of a model. How to use both: `docs/web-page.md`.
- `tools/re`: scripts that extract facts from the reference. `tools/voice`: how the network
  for vowels was trained.
- `examples/mascot`: a whole model from an SVG file; `examples/firefly`: a scene with three
  models. Good trials after larger changes.
- `.agents/skills/picture-to-film`: how a finished picture becomes a rigged model and a
  film, with the scripts for cutting, rigging, acting and checking. Start there for such a task.
- `docs/`: `feature-inventory.md` is the status, `reverse-engineering/README.md` connects
  every note with its code.

## Good to know

- A new operation needs: the function in `crates/edit`, its entry with all arguments in the
  list of operations (the tool, the MCP server and the help take it from there), a test, a
  run of the project oracle, a line in the notes.
- Classes that we write into projects have to be declared in `crates/edit/src/classes.txt`
  or `crates/edit/src/animation/classes.txt`, also the classes of ids and guids. The
  reference takes a missing version for a very old file.
- An object that is used twice is stored once and referred to. Equal guids are not enough:
  where the reference shares the object, share the node.
- `l2d edit` and `l2d new` refuse to overwrite a file without `--replace`. Look at the exit
  code; an old output is easily taken for a new one.
- `create_scene` counts its length in frames. `set_keys` takes
  `"keys": {"ParamAngleX": [[frame, value], …]}`.
- Some files shipped with the samples are older than their projects. A difference is not
  always ours; the notes list the known ones.
- Look at the picture. `l2d render` and `l2d motion … sheet.png` show at once what numbers hide.
