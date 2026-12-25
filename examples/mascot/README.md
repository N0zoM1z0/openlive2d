# The mascot

A cat in a hoodie, drawn as an SVG file and made into a model with the tools of
this repository only. Picture and scripts are our own.

```sh
examples/mascot/build.sh out
target/release/l2d motion out/runtime/mascot.model3.json hello.mp4 --motion hello --motion idle
```

| File | What it does |
|---|---|
| `mascot.svg` | 45 layers in five parts: body, head, both eyes, mouth |
| `1-deformers.json` | says what each layer shows; `build_deformers` makes the usual tree of deformers |
| `2-face.json` | turns the face with the networks of an installed reference |
| `2-face-plain.json` | does the same by turning a ball, when there are no networks |
| `3-rig.json` | eyes, mouth, gaze, brows, hair, ears, body, arms, tail |
| `4-physics.json` | pendulums for hair, ears and strings, with fitted scales |
| `motions.json` | an animation project with the scenes `idle` and `hello` |
| `runtime.json` | motions and expressions for the runtime folder |

The answers of each step name what was made. Between steps look at the project,
for instance

```sh
l2d render out/mascot.cmo3 look.png --area 300,100,1000,1150 --background FFFFFF \
    --pose ParamAngleX=-30 --pose ParamEyeLOpen=0,ParamEyeROpen=0 --pose ParamMouthOpenY=1
```
