# From a project to moc3

How the reference turns a modeling project into the file players load. Read
from its exporter and checked with four sample projects: the exported files are
equal to the shipped ones byte for byte (format versions 1, 3, 3 and 6).

## Preparation

1. Curved interpolation is baked: the project stores the extra keys and forms
   in an extension of the object; they replace the grid.
2. Line art is removed.
3. A part that is no draw order group gets one form with its default order.
4. Grids over repeating parameters get keys at both ends.
5. Canvas pixels become units: `(p - origin) / pixels per unit`. The reference
   moves everything on the root below a temporary rotation deformer and removes
   it again. So meshes, warps and rotations on the root are converted, and the
   scale of the topmost rotation deformers (also below warps) is divided by the
   pixels per unit. The subtraction is done in double precision, the rest in
   single precision.
6. Removed are meshes that are not on a texture atlas, and, unless asked for,
   hidden parts with everything inside, hidden meshes and sketch parts. A mesh
   takes its glues along. Children of a removed deformer get its movement
   baked in and move up.
7. Texture coordinates are computed anew from the positions in the project and
   the place on the atlas: `1/size * inverse(place) * inverse(extra)`. The
   placement is stored in single precision and used in double precision. The
   coordinates in the project belong to the texture the editor shows, which can
   be the model image instead of the atlas.

Without stored choices the origin is the middle of the canvas, and the shorter
side of the canvas is one unit.

## Order

- Parameters follow the parameter groups, depth first.
- Parts go level by level from the root part, which is left out itself.
- Deformers: all children of the root, then for each of them its children and
  so on.
- Meshes keep the order of the project.
- Glues are found by walking through the parts.
- Textures keep the order of the atlases; atlases without a mesh are left out.

## Tables

- **Bindings.** Every different pair of parameter and key list once, sorted by
  parameter; equal parameters stay in the order they were met in, going through
  meshes, deformers, glues and parts. Grid 0 is the empty grid, the others
  follow in the order they were met in. A parameter without a binding has the
  range (−1, 0); the ranges of the other parameter kind are (0, 0).
- **Keys.** Those of the bindings, then those of blend shapes, then a sorted
  list for every parameter. Older editors did not write the last ones below
  version 4.
- **Positions.** Padded with zeros to a multiple of 16 floats after each form.
- **Colors.** One multiply and one screen color per form of offscreens,
  deformers and meshes, in this order, whatever their value. Blend shapes only
  add colors from version 5.
- **Flags.** The additive and multiplying modes of version 6 count as normal in
  the old blend bits. Inverted masks need version 3; before it, an object with
  an inverted mask loses its masks.
- **Draw order.** The content of a group is listed back to front, that is, in
  the reverse order of the parts palette. Parts that are no groups are
  replaced by what they contain. Groups follow the root as: all groups of the
  root, then for each of them its groups and so on. The range of a group covers
  all forms of its items; from version 5 blend shapes widen it by the sum of
  what each blend parameter can add, limited to 0 to 1000.
- **Totals.** A group's total counts drawables; from version 6 an offscreen
  below it counts as one more.

## Blend shapes

Forms are stored as differences to the form at rest, which is the form of the
grid nearest to the default values. A key at zero is added when the project
has none; its form is the difference of the resting form to itself. The order
is warps, meshes, parts that are groups, rotations, glues, offscreens. Version
4 only has the first two.

Limits (a second parameter that scales a blend shape) are grouped by blend
parameter, then by limiting parameter; equal curves are stored once. No sample
has any, so this part is only read, not checked.

## Other versions

Every sample project was also exported for all six format versions
(`l2d export --target`, kept in `re-cache/samples/made`). The
reference's runtime loads the 24 files, and the evaluator agrees with it on all
of them at 8 poses each. In version 4, blend shapes do not change colors.

## What the exporter leaves to others

- Baking the movement of a removed deformer into children that stay. It takes
  a deformer inside a hidden or sketch part with a child outside. The reference
  adds no keys: it sets the parameters to each key of the child, the others to
  their current values, moves that one form through the removed deformers, and
  multiplies opacity and colors in. Movement by parameters the child has no
  keys on is lost. Rotation deformers below also get the ratio of the scales.
- Adding keys at the ends of repeating parameters. The editor does not let
  people remove these keys, so this is a safeguard in the reference too.
- Aliases. The reference collects them for version 6, but the format has no
  section for them. Nor has a project: see [11](11-editing.md), 8 of the open points.

The exporter in `l2d-project` refuses the first two. `l2d export` then lets
`l2d-edit` prepare a copy of the project (`compile.rs`), which does what the
reference does. In the same way line art becomes meshes there, which the
reference does not do. Aliases are left out, and the answer says so.
