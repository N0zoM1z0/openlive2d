# Rendering

The formulas were read from the reference's shaders, enum tables and drawing
classes. The result was compared pixel by pixel: `scripts/gl-oracle.py` draws
what `crates/render/examples/draw_list.rs` writes with the reference's own
shaders and blend states, in software OpenGL (Mesa, no window), and
`crates/render/tests/reference.rs` compares that with our pictures.

Measured on nine sample models in two poses each, and on six copies of one of
them with random blend modes and turned masks (all 18 color modes, all 5 alpha
modes, on meshes and on offscreens):

- With plain filtering of textures on both sides (tried once, on three of the
  models), fewer than 0.03 % of the pixels are off by more than 4 of 255 and
  practically none by more than 16.
- With anisotropic filtering, as the reference asks for, the mean difference is
  below 0.8 of 255, for one model with a strongly flattened circle 2.3. How that
  filter works is up to the graphics driver, so equality cannot be had.
- Linear light, hue and the like jump between black and white on almost grey
  pixels; there up to 0.3 % of the pixels differ.

## Pixels of a mesh

1. Sample the texture: linear, with smaller copies for reduction, as sharp
   along the short axis of a squeezed pixel as the driver allows (anisotropy at
   its maximum). Beyond the sides the last pixels go on, as in the editor; the
   viewer seems to repeat the texture there, which no sample can show.
2. Multiply color: c·m. Then screen color: c + s − c·s. Both on straight color.
3. Alpha is multiplied by the mesh's opacity and by the mask.
4. Blend with the picture below.

Texture coordinates in the file count from the top left. Meshes without the
"both sides" flag show only triangles that run clockwise on the screen
(seen in the samples: with the other choice, one model is empty).

Everything is computed with colors multiplied by alpha. A group with additive
meshes can be lighter than its alpha allows, even where alpha is 0. This glow
is kept by the three modes before version 6, except that a mask on the group
cuts it down to alpha. The newer modes divide by alpha: there the color goes
beyond 1, and light on pixels without alpha is lost.

In the newer modes the picture below is copied first and a stencil lets every
pixel through once, so where a mesh covers itself its first triangle shows. In
the three old modes later triangles are drawn over earlier ones.

## Masks

The mask of a mesh is the common area of its mask meshes: their texture alpha
drawn over each other, without their opacity. An inverted mask uses one minus
that. Offscreens have masks of the same kind.

Hidden meshes still work as masks. The reference's viewer would skip a mask
whose vertices are flagged as unchanged, but the library sets that flag on every
mesh at every update [measured], also outside the keys of the mesh.

## Blend modes

Before version 6 the mesh flags know normal, additive (cs·as + cd·ad) and
multiply (cd·ad·(cs·as + 1 − as)); the last two leave the alpha below alone.

Version 6 stores color mode + 256 · alpha mode.

| Color | Mode | Color | Mode | Color | Mode |
| ---: | --- | ---: | --- | ---: | --- |
| 0 | normal | 6 | multiply | 12 | overlay |
| 1 | additive as before 6 | 7 | color burn | 13 | soft light |
| 2 | multiply as before 6 | 8 | linear burn | 14 | hard light |
| 3 | add | 9 | lighten | 15 | linear light |
| 4 | add (glow) | 10 | screen | 16 | hue |
| 5 | darken | 11 | color dodge | 17 | color |

With source alpha as, destination alpha ad and mixed color B, the result is
B·x + cs·y + cd·z with alpha x + y + z:

| Alpha | Mode | x | y | z |
| ---: | --- | --- | --- | --- |
| 0 | over | as·ad | as(1 − ad) | ad(1 − as) |
| 1 | atop | as·ad | 0 | ad(1 − as) |
| 2 | out | 0 | 0 | ad(1 − as) |
| 3 | conjoint | min(as, ad) | max(as − ad, 0) | max(ad − as, 0) |
| 4 | disjoint | max(as + ad − 1, 0) | min(as, 1 − ad) | min(ad, 1 − as) |

Hue and color follow the W3C formulas for non-separable modes with luma
weights 0.30, 0.59, 0.11.

## Offscreens

An offscreen collects everything its part contains, then is drawn as one
picture with its own opacity, colors, mask and blend mode.

## Pose groups

The parts of a group in `pose3.json` replace each other. Before any motion
only the first part of each group shows; linked parts follow.

## Our renderer

Triangles are filled on a grid of 1/256 pixel with a top-left rule, so a pixel
on a shared edge is drawn once. The area a pixel sees in the texture is an
ellipse; it is taken as up to 16 round probes along the long axis. The picture
is drawn at twice the size and reduced.

A picture is made in bands of 32 rows, each with small layers and masks of its own that
stay in the caches of the processor. Threads take the next band when they are done with
one (`L2D_THREADS`, or a quarter of the processors, 4 at most); the pictures are the same
to the last bit with any number of them. Triangles over empty parts of a texture are
skipped, and the four channels of a pixel are computed at once (`quad.rs`).
*Measured on a busy machine with the scene of `examples/firefly`, 1920 x 1200: 6.2 seconds
for a frame before, 1.6 with one thread now, 0.7 with four.*
