# openlive2d

A headless reimplementation of Live2D Cubism 5.3 in Rust, for Linux and for
agents: a library, a command-line tool and an MCP server. There is
no window. What a person would look at on the canvas is rendered to PNG.

It reads and writes the reference's own files, so work can move between the
two. It is not affiliated with Live2D Inc.

## Status

Nearly everything the reference does with files works. What is missing: form
animation (such projects stay intact, but it is not drawn), aliases, pictures of brushes on
line art, scenes inside of scenes.

| Area | State |
| --- | --- |
| `.cmo3`, `.can3`, `.cabr` containers | read and write |
| Object graph inside them (`main.xml`) | read and write, byte for byte |
| `.moc3` versions 1 to 6 | read and write; byte for byte on nine sample models (versions 1, 3, 5 and 6) |
| Model evaluation | equals the reference's runtime on nine models at 24 poses each, and on 24 files of our own |
| Project to runtime files | moc3 equal to the shipped ones byte for byte on four projects, for all format versions; textures, physics, names |
| Scenes to motion3 | equal to the shipped ones: 19 of 22 byte for byte, 3 are older than their projects |
| PSD files | read and written; a drawing becomes a project with parts, automatic meshes, a texture atlas, masks and blend modes, ready to export |
| Editing projects | parameters, keys, forms, parts, deformers, by a JSON script; an edit and its reverse give the same file |
| Line art | smooth lines with a width, color and opacity at each point, keys and deformers; an export makes meshes of them |
| Pictures as SVG | layers that an agent or a script can write itself, see [docs/svg-pictures.md](docs/svg-pictures.md) |
| Eyes and mouths | one operation closes an eye, with and without a smile; one gives a drawn mouth its six forms |
| Automatic deformers | the networks of an installed reference tell what layers show, build deformers for the figure, and make the face turn to all sides |
| Templates | a finished model gives its deformers, keys, masks and physics to the meshes of another drawing |
| Animating | new projects, scenes, tracks, keys, blinking, lip sync from a sound, baked physics, motion3 import; handles of all sample curves are computed to the same numbers |
| Scenes | several models, pictures, groups and sounds as a video, GIF or PNG files |
| Reaching for things | points of a model follow others, also of another model, or keys are set so that a hand is where it should be |
| Mouths that speak | motion sync: vowels of a voice are heard by a network of our own and become shapes of the mouth, in videos, keys and `motionsync3.json` |
| Rendering to PNG | masks, all blend modes, offscreens; compared with the reference's own shaders, pixel by pixel |
| Looking closer | canvas grid, meshes, deformers and names over a picture, other poses shining through, paths of objects |
| Motions, expressions, physics, pose groups | every value of 37,000 frames equals the reference's runtime |
| Agents | MCP server: describe, find, draw, play, animate, export, check |
| Cubism 2 | whole folders with models, motions, expressions, poses and physics become present ones; positions equal the old runtime's |
| Web pages | the player as WebAssembly, and a figure for the corner of a page that looks after the pointer, answers when it is touched, and changes clothes, see [docs/web-page.md](docs/web-page.md) |
| Other programs | the editor's WebSocket interface for face trackers and the like, with a picture that follows |
| Runtime folders | expressions, poses, motion lists, fade times and hit areas in `model3.json` |
| Movies | GIF, APNG, MP4, WebM, frame folders, contact sheets, parameter curves as JSON |

Projects written here are opened by the reference's own classes without a
complaint. What is left is at the top of [ROADMAP.md](ROADMAP.md).

## An example

<img src="examples/mascot/mascot.svg" alt="The picture the example starts from" width="320">

`examples/mascot/build.sh OUT` makes a whole model from an SVG file in about ten
seconds: 45 layers, automatic meshes, 50 deformers, physics, two motions, four
expressions. The steps are JSON scripts of `l2d edit`; read them in order.

`examples/firefly/build.sh OUT` makes a scene with three models: a fox at a shrine looks
after a firefly, and it sits down on her hand.

## Use

```sh
cargo build --release
target/release/l2d info  model.moc3 project.cmo3   # what is in a file
target/release/l2d check model.moc3 project.cmo3   # read, write, compare
target/release/l2d extract project.cmo3 out/       # unpack a container
target/release/l2d import drawing.psd project.cmo3 # a new project from layers
target/release/l2d import drawing.svg project.cmo3 # the same: elements with an id are layers
target/release/l2d import drawing2.psd new.cmo3 --into project.cmo3 # the drawing has changed
target/release/l2d report project.cmo3 --picture gaps.png # numbers, and what may go wrong: gaps, masks, ...
target/release/l2d export project.cmo3 out/        # make the files players load
target/release/l2d export project.can3 out/        # its scenes as motion3.json
target/release/l2d render model.model3.json out.png --width 800 --param ParamAngleX=30
target/release/l2d info model.model3.json          # its motions, expressions, parameters
target/release/l2d motion model.model3.json out.gif --motion Idle/0 --expression F01
target/release/l2d motion model.model3.json sheet.png --motion Idle/0 --area figure
target/release/l2d motion model.model3.json talk.mp4 --sound speech.wav    # the mouth follows
target/release/l2d render project.cmo3 look.png --show grid,deformers,names
target/release/l2d render project.cmo3 poses.png --pose ParamAngleX=-30 --pose ParamAngleX=30,ParamAngleY=20
target/release/l2d convert old/haru.model.json new/ # a model of Cubism 2
target/release/l2d render project.cmo3 way.png --onion ParamAngleX=-30,0,30 --trace Nose
```

`render` and `motion` also take a `.cmo3` file. For agents, `l2d mcp` serves the
same functions over the Model Context Protocol on standard input and output,
and sends pictures along:

```json
{ "mcpServers": { "l2d": { "command": "/path/to/l2d", "args": ["mcp"] } } }
```

A drawing whose face turns, with nothing done by hand. The networks come
with the Cubism editor, in its folder `data/AI`:

```sh
export L2D_NETWORKS="/path/to/Live2D Cubism 5.3/data/AI"
target/release/l2d import drawing.psd plain.cmo3
target/release/l2d edit plain.cmo3 turning.cmo3 --do '[{"do": "build_deformers"}, {"do": "turn_face"}]'
target/release/l2d render turning.cmo3 left.png --param ParamAngleX=30
```

A drawing that moves like a finished model, and an expression for the result:

```sh
target/release/l2d import drawing.psd plain.cmo3
target/release/l2d edit plain.cmo3 moving.cmo3 --do '{"do": "apply_template", "template": "finished.cmo3"}'
target/release/l2d export moving.cmo3 out/
target/release/l2d edit out/moving.model3.json out/moving.model3.json --replace \
  --do '{"do": "set_expression", "name": "Smile", "parameters": {"ParamMouthForm": 1}}'
```

A script of operations edits a project. This one makes an arm rise with a new
parameter (`l2d operations` lists what there is):

```json
[
  { "do": "create_parameter", "id": "ParamWave", "min": 0, "max": 1, "default": 0 },
  { "do": "add_keys", "object": "Rotation4", "parameter": "ParamWave", "count": 2 },
  { "do": "change_forms", "object": "Rotation4", "at": { "ParamWave": 1 }, "rotate": 35 }
]
```

```sh
target/release/l2d edit project.cmo3 new.cmo3 script.json
target/release/l2d render new.cmo3 out.png --param ParamWave=1
```

Animations work the same way (`l2d operations animation`). This makes a scene in
which somebody looks around, blinks and talks, and shows it with the swinging of
the hair:

```json
[
  { "do": "create_scene", "name": "talk", "model": "project.cmo3", "length": 150 },
  { "do": "set_keys", "keys": { "ParamAngleX": [[0, 0], [40, 20], [90, -15], [149, 0]] } },
  { "do": "blink" },
  { "do": "add_sound", "file": "voice.wav" },
  { "do": "lip_sync" }
]
```

```sh
target/release/l2d new talk.can3 script.json
target/release/l2d motion talk.can3 talk.mp4 --physics
target/release/l2d export talk.can3 out/
```

Run `l2d` without arguments for all options. Every command prints JSON.

## Documentation

- [Architecture](docs/architecture.md)
- [Feature inventory](docs/feature-inventory.md)
- [Binary inventory of the reference](docs/binary-inventory.md)
- [Pictures as SVG files](docs/svg-pictures.md)
- [Reverse-engineering notes](docs/reverse-engineering/README.md), with the code that follows from each
- [The local cache](docs/local-cache.md): samples and results of the reference, which are not in the repository
- [AGENTS.md](AGENTS.md): rules and checks for whoever works on this

## Ground rules

This is a reimplementation from observed behaviour and formats, not a
reconstruction of the vendor's source. No vendor file is part of this
repository. License checks of the reference are neither studied nor
reproduced; features of its paid edition are ordinary features here.

MIT license, see [LICENSE](LICENSE).
