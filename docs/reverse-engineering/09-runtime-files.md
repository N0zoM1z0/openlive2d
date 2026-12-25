# The files next to a moc3

What the reference writes when it exports a model, read from its exporter and
checked with the files shipped with four sample projects.

| File | Content | Checked |
| --- | --- | --- |
| `NAME.WIDTH/texture_NN.png` | texture atlases | one sample, every pixel |
| `NAME.physics3.json` | pendulums | three samples, whole text |
| `NAME.cdi3.json` | names for people | four samples, whole text |
| `NAME.userdata3.json` | notes on meshes | three of the runtime samples have one, no project sample |
| `NAME.model3.json` | list of the files, parameter groups | groups of four samples |

Two shipped files differ from their projects in content: the physics names of
two samples are Japanese in the files and English in the projects, and the part
list of one sample still has a sketch part that was deleted later. The test
allows exactly that.

## Text

JSON with tabs and no newline at the end. Numbers of the physics file have at
most three decimals. Empty lists and missing values are left out.

## Display info

It covers the whole project: hidden and sketch parts are listed even when the
moc3 file does not have them. The root group and the root part are not listed;
their members have an empty group. A parameter marked as combined forms a pair
with the parameter after it.

## Physics

- Pendulums are numbered again from `PhysicsSetting1` in their order.
- Outputs are dropped when they name vertex 0 or one that does not exist, and
  inputs and outputs when their parameter does not exist. A pendulum without
  outputs is dropped, and the file when none is left.
- Gravity is stored downwards as (0, 1) and written as (0, -1). Projects do not
  store gravity or wind, so these are always the same.
- `Scale` of an output is the x, y or angle scale, depending on its type.
- `Fps` is only written when the project has a rate.

## Parameter groups

`EyeBlink` and `LipSync` come from the effect groups of the project. Older
editors wrote them in the other order. Motions, expressions, poses and hit
areas are not in the project; the viewer adds them (document 21), here
`l2d edit MODEL.model3.json`.

## Textures

The project keeps the finished picture of every atlas as a PNG. Before writing
it, the reference gives transparent pixels the colors around them:

1. Pixels with alpha 0 become gray (128). Pixels with alpha above 8 are solid.
2. In rounds, every other pixel takes the color of the nearest solid pixel in
   its row, or in its column if that is nearer. Colors that arrive in one round
   are sources of the next. The largest distance is 1 in the first round and
   grows by half each time.
3. The number of rounds is the logarithm of the longer side to base 1.5.
   Alpha is put back at the end.

With this the texture of the newest sample is equal in all 16.8 million pixels.
The textures of the three older samples come from older editors and differ, also
in some visible pixels (at most 11 of 255 after multiplying with alpha).

`exportTextureScale` divides the size of the textures before this: a pixel is
the mean of a square of pixels, colors weighted with alpha, in whole numbers.
The folder is named after the reduced width.

## Not done

- The reference has a simpler way to color the border, for projects in which
  extending the edges is turned off. We always extend them.
