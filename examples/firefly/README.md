# The firefly

A fox at a shrine sees a firefly, follows it with her eyes, says so, and it sits down on
her hand. Three models and a scene with a voice, made with the tools of this repository
only. Pictures and scripts are our own.

```sh
examples/firefly/build.sh out [VOICE.wav]
target/release/l2d motion out/scene.can3 firefly.mp4 --physics
```

| File | What it does |
|---|---|
| `draw.py` | draws the fox, the firefly and the night as SVG files with layers |
| `rig.py` | writes the scripts for `l2d edit`: deformers, keys, physics |
| `face-plain.json` | turns the face without the networks of an installed reference |
| `scene.py` | writes the scene: three models, a voice, and what moves when |
| `voice.py` | speaks the text, for those who have Open JTalk |

What to look at, besides the pictures:

- `look_at` moves eyes, head and body after the firefly.
- `set_controller` keeps her palm at the light from frame 142 on. Nobody set keys for the arm
  after that.
- `set_form` lets her fingers give way when it sits down, without a parameter.
- `motion_sync` forms the vowels of the voice.
- The sleeve hangs down in all poses of the arm, and the tail bends without a joint:
  `bend` with `by`.

Look at one frame in full size with `l2d motion out/scene.can3 frame.png --range 196,196`.
