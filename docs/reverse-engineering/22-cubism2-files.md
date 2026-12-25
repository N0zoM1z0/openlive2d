# Files of Cubism 2: `.moc`, `.model.json`, `.cmox`, and their conversion

Reference: Cubism 5.3 (5.3.05). Marks: **[code]** = read in the code, class or
method named; **[data]** = seen in a file that comes with the reference;
**[ran]** = classes of the reference were run headless and the result was looked
at or compared; **[unclear]** = open.

The jar still holds the old runtime (`jp.live2d.**`), the old editor
(`jp.noids.**`, `jp.live2d.cubism.**`) and the converters
(`com.live2d.cubism.doc.model.io.b`, here `io/b`: `c` ids, `d` pictures of a
`.cmox`, `e` `.cmox`, `f` `.moc`, `g` `.model.json`).

How the notes were checked (files: part 6):

- The old editor's classes wrote models as `.moc` of versions 7 to 11, `.cmox`
  and `.cmo`. The reference's reader read them back, and its runtime evaluated
  them at several poses.
- A small reader and evaluator of our own reads the same files without a byte left
  over (except the end mark of version 7, see 1.1) and gives the same values:
  positions within 2.7e-5 for the small model, within 0.004 for the model with
  long chains of deformers (coordinates in the thousands); all draw orders equal.
- An unpacker of our own turns the `.cmox` into the same XML that the old editor
  writes in the `.cmo` of the same model (516 elements, no difference).
- `crates/moc2` was written from this text alone. It reads all samples, and
  their conversion (`crates/edit/src/old_model.rs`) gives the positions that the
  old runtime gave.
- The `.moc` conversion was run on a model with warps, parts, parameters and
  textures. **Not run:** the conversion of meshes and of rotation deformers, and
  all of the `.cmox` conversion; those need classes that load the license code.
  They are [code].
- Everything marked [ran] is about files the reference's own old classes wrote.
- Six models that people made (versions 9, 10 and 11; 56 to 131 meshes) came later:
  all are read to the last byte, and their conversions move as part 2 says.

---

# Part 1. `.moc`: the bytes

## 1.1 Frame

| bytes | |
|---|---|
| 3 | `6D 6F 63` = `moc` |
| 1 | version |
| … | one object: the Model (class 136) |
| 4 | end mark `88 88 88 88` (i32 −2004318072) |

[code: `jp.live2d.d`, `jp.live2d.io`; ran] Nothing follows the end mark.

- The reader refuses versions above 11. It has no lower limit.
- The end mark is checked from version 8 on ("EOF not found"). The writer writes
  it in version 7 too, so do not complain about rest bytes in version 7.
- The export dialog of the old editor offers 9, 10 and 11; its settings call the
  targets "SDK 1.0", "SDK 2.0" and "SDK 2.1". Newest and default: 11 [code].
- There was an even older format, "V1" (`jp.noids.e.a`), without this frame. The
  runtime cannot read it; leave it out.

## 1.2 What changed between versions

| version | change |
|---|---|
| 7 | first one with the header |
| 8 | end mark checked; meshes have `optionFlag` (color composition, culling, extra color) |
| 9 | same bytes as 8 |
| 10 | deformers have opacities; rotation forms have two reflection flags |
| 11 | drawables have clipping ids |

[code; ran for all five]

Missing values in old files: composition 0, extra color none, culling on,
opacities of deformers 1, no reflection, no clipping.

## 1.3 Numbers

All numbers are big-endian.

| name | bytes |
|---|---|
| i32, f32, f64, i64, i16 | 4, 4, 8, 8, 2 |
| bool | 1, true if not 0 |
| **num** | 1 to 4 bytes, 7 bits each, most significant group first; bit 7 set = another byte follows. A fifth byte is an error, so the largest value is 2^28 − 1 |
| **text** | num = length in bytes, then UTF-8 |
| inline array | num = count, then the elements |
| **bit** | bits of a byte, most significant first |

After a run of bits, the next value of any other kind starts at a new byte; the
unused bits are dropped. Only PartsData uses bits.

Example: class number 136 is `81 08`.

## 1.4 Objects

An object is `num` class number, then its content without a length. So an unknown
class cannot be skipped: stop with an error.

**Class 33 is a reference**: i32 index into the list of all objects read so far.

The list has one rule that is easy to get wrong: an object enters the list
**when it is complete**, so children come before their parents. *Every* object
enters it: texts, ids, arrays, lists, and also null (class 0). References do not.

The writer makes a reference only for the identical object in memory (the second
null of a file is a reference to the first). Two equal ids can be written twice.
So files with the same content can differ in length: the sample has 2024 bytes
when exported directly and 2034 after a round trip through `.cmox` [ran].

## 1.5 Class numbers

General ones:

| no. | content |
|---|---|
| 0 | null |
| 1 | text |
| 10 | color, i32 ARGB |
| 11, 12, 21 | rectangle: 4 × f64, f32, i32 |
| 13, 14, 22 | point: 2 × f64, f32, i32 |
| 15 | list: num count, then objects |
| 16, 25 | int array: num count, i32 … |
| 17 | affine map: 6 × f64 |
| 26 | f64 array |
| 27 | f32 array |
| 33 | reference, see 1.4 |

The writer also knows 2–9 (boxed Integer, Boolean, Float, Double, Long, Short,
Character, Byte), 16 as a map (num count, key and value objects), 20 (font), 23
(array of objects) and 71 (vector shape, 1.7). The runtime's reader refuses
2–9, 18, 19, 20, 23, 24 and 28; for unknown numbers from 48 on it prints a
message and takes null [code]. None of these occurs in a normal export.

Classes of the model:

| no. | class | no. | class |
|---|---|---|---|
| 50 | id of a drawable | 68 | rotation deformer (BDAffine) |
| 51 | id of a deformer | 69 | one form of it (AffineEnt) |
| 60 | id of a parameter | 70 | mesh (DDTexture) |
| 134 | id of a part | 131 | ParamDef |
| 65 | warp deformer (BDBoxGrid) | 133 | PartsData |
| 66 | PivotManager | 136 | Model |
| 67 | ParamPivots | 137 | ParamDefSet |
| | | 142 | avatar part, 1.7 |

## 1.6 Fields, in the order of the bytes

`obj X` = an object (class number first) that is an X. `[i32]`, `[f32]` = inline
arrays (count first, **no** class number). `≥10` = only from that version on.

**50, 51, 60, 134 ids:** text.

**136 Model:** obj ParamDefSet · obj list of PartsData · i32 canvas width · i32
canvas height.

**137 ParamDefSet:** obj list of ParamDef.

**131 ParamDef:** f32 minimum · f32 maximum · f32 default · obj id (60).

**133 PartsData:** bit locked · bit visible · obj id (134) · obj list of
deformers · obj list of drawables.

**66 PivotManager:** obj list of ParamPivots.

**67 ParamPivots:** obj id (60) · i32 number of keys · obj f32 array of the keys.

**65 warp:** obj own id (51) · obj target id (51) · i32 **rows** · i32 **columns** ·
obj PivotManager · obj list of f32 arrays, one per form · ≥10 `[f32]` opacities,
one per form.

- A form has (columns+1)·(rows+1) points as x, y pairs; the column runs fastest.

**68 rotation:** obj own id (51) · obj target id (51) · obj PivotManager · obj list
of 69, one per form · ≥10 `[f32]` opacities, one per form.

**69 form of a rotation:** f32 origin x · f32 origin y · f32 scale x · f32 scale y ·
f32 angle in degrees · ≥10 bool reflect x · ≥10 bool reflect y.

**70 mesh:**

| | |
|---|---|
| obj own id (50) | |
| obj target id (51) | the parent deformer |
| obj PivotManager | |
| i32 | average draw order, not needed |
| `[i32]` | draw orders, one per form |
| `[f32]` | opacities, one per form |
| ≥11 obj id (50) or null | clipping: one id object whose text is a list of ids joined by commas |
| i32 | texture number |
| i32 | number of points |
| i32 | number of triangles |
| obj int array | 3 indices per triangle |
| obj list of f32 arrays | points x, y per form |
| obj f32 array | u, v per point, 0 to 1, v downwards |
| ≥8 i32 | option flag |
| i32, if bit 0 of the flag | extra color, only used by one old product |

Option flag [code; ran]: bit 0 = extra color follows; bits 1–4 = color composition,
`(flag & 30) >> 1`; bit 5 (32) = culling **off**.

The target id `DST_BASE` means "no parent" (canvas).

A first piece of the sample file, to test with:

```
6D 6F 63 0B              moc, version 11
81 08                    class 136 Model
  81 09                    class 137 ParamDefSet
    0F 03                    class 15 list, 3 entries
      81 03                    class 131 ParamDef
        C1 F0 00 00  41 F0 00 00  00 00 00 00      -30, 30, 0
        3C 0D "PARAM_ANGLE_X"                      class 60
```

## 1.7 Rare classes [code]

**71 vector shape** (only with the export option for vectors; the runtime does not
know it): the fields of a drawable up to the clipping ids as in 70 · obj clip id ·
i32 number of points · obj list of f32 arrays (x, y, stroke width) · obj int array
fill colors · obj int array stroke colors · obj f32 array blur · obj int array
stroke orders · obj int array of corner bits, 32 per number · bool open · i32
option flag.

**142 avatar part** in files of its own: header `b k p` + version, i32 1, obj 142
(obj parts id · obj list of drawables · obj list of deformers), i32 number of
textures, end mark.

## 1.8 What the old exporter does to a model

This tells what a `.moc` no longer holds [code: `jp.live2d.cubism.format.a` and the
creators; ran where marked].

- Objects made invisible in the editor are left out. Invisible parts and sketch
  parts are left out only by options; by default sketch parts stay [ran]. The
  `.moc` does not tell that a part was a sketch.
- Only used textures are written, renumbered.
- u, v, triangles, option flag and clipping come from the first form.
- The lattice of a warp is sampled from the Bezier grid of the editor (part 5.6).
- Names, descriptions, groups, edit colors, layers are gone.

---

# Part 2. What the objects mean

## 2.1 Parameters

Minimum, maximum, default. A value is limited to its range when it is set; NaN
becomes 0. A parameter that is used by an object but not defined gets default 0
and the range ±1e6 [code: `jp.live2d` ModelContext].

## 2.2 Tables of forms

The PivotManager of an object lists its parameters with their keys. The number of
forms is the product of the numbers of keys. **The first entry runs fastest**
[ran]:

form index = k0 + n0·(k1 + n1·(k2 + …))

An empty list means one form. The same rule holds for forms, draw orders and
opacities. It is also the rule of Cubism 3 and later (doc 05), so tables can be
copied without reordering.

## 2.3 Interpolation

[code; ran against our evaluator] As in doc 05, "Key forms", with these differences:

| | Cubism 2 | now |
|---|---|---|
| a value counts as "on a key" within | 1e-4 | 1e-3 |
| values between keys | product of linear weights | same |
| draw order, 1 to 4 parameters between keys | cut to a whole number **after every parameter**, first entry first | once at the end, after adding 0.001 |
| draw order, 5 and more | sum of the weights + 0.5, cut | same as above |
| parameters between keys at once | at most 6 | |

Outside the first or last key the object is not drawn, also when there is only a
single key. Reflection flags come from the first (lowest) form of the cell.

So the draw order of a converted model can differ by one or two between keys.

## 2.4 Parts

A part has an id, `visible`, `locked`, and its deformers and drawables. Parts have
**no hierarchy**. An invisible part gives its drawables opacity 0.

## 2.5 Opacity

mesh form × part (0 or 1, or the value the program set) × the opacities of all
deformers above. The call that draws a mesh is made even with opacity 0; the
OpenGL routine then skips values below 0.01.

## 2.6 Draw order and the drawing sequence

Smaller draw orders first. Equal ones keep the order of the file: parts in order,
in each part the drawables in order; later ones are on top. Compare part 3.5: the
converter reverses the lists because the new project counts from the top.

## 2.7 Coordinates

| parent | unit of the child's points |
|---|---|
| none (`DST_BASE`) | canvas pixels, origin top left, y down |
| rotation | canvas-like pixels relative to its origin, y down |
| warp | 0 to 1 across the lattice, both axes, y down |

The origin of a rotation and the lattice of a warp are given in the units of
*their* parent. These are the units of the `.cmo3` too.

## 2.8 Rotation deformers

With s = scale x of the form times the scales of **all rotations above, also
through warps** [ran], rx, ry = ±1 from the reflection flags, a = angle:

    x' = s·(cos a·rx·x − sin a·ry·y) + origin x
    y' = s·(sin a·rx·x + cos a·ry·y) + origin y

Scale y is in the file and is ignored.

Under a parent, the origin is mapped by the parent and the angle grows by the
turn of the upward direction, as in doc 05: the probe point is 10 units away
under a rotation, 0.1 under a warp. The old code has a slip of the sign when it
tries the opposite direction. That matters only where the first probe does not
move at all.

## 2.9 Warp deformers

As in doc 05, with one difference: the old runtime **always** uses two triangles
per cell, split along the diagonal from top right to bottom left; never the
bilinear cell. The new project has a switch for that (`isQuadTransform`), and the
converter sets it to false, so a converted model moves as before.

Beyond the square the lattice continues to −2 and 3 and then the affine map
applies, as in doc 05 [ran, with points outside].

Deformers may stand in any order in the file. The runtime sorts them so that
parents come first, and leaves out deformers whose parent does not exist [code].

## 2.10 Textures and color

- The texture number is an index into the list of textures that the program loads
  (for `.model.json`: the entry in `textures`). Negative numbers count as 1.
- Composition: 0 normal, 1 add, 2 multiply. The blend factors of the runtime in the
  jar [code], for textures with premultiplied alpha, which is its default setting:

| | color | alpha |
|---|---|---|
| 0 normal | ONE, 1 − source alpha | same |
| 1 add | source alpha, ONE | ZERO, ONE |
| 2 multiply | ZERO, source color | ZERO, ONE |

  With the setting for straight alpha, one of its two drawing routines takes source
  alpha instead of ONE for normal. In the default setting the opacity multiplies all
  four channels. Every other number is drawn as normal; the editor knew more (3.6).
  In the project these are the `ColorComposition` values of 3.6, drawn as doc 06 says.
- Clipping: the mesh shows only where the meshes in the list are. The runtime in
  the jar reads the list but does not draw clipping itself.

---

# Part 3. From `.moc` to a project

## 3.1 The way in

`CModelSource.Companion` chooses by the name: `cmo3`; `cmox` → `io/b/e`; `moc` and
names ending in `model.json` → `io/b/f` [code].

`f` first shows a message (in Japanese): loading from Moc is a test implementation
for debugging only; making a model from a finished atlas is officially supported
for cmox only. Then it converts. **So the reference itself treats this path as
unfinished**, and some of its results below are plainly mistakes. They are marked
"mistake", with a proposal. Whether the open dialog offers `.moc` is [unclear].

## 3.2 Finding the textures

For a `.moc`: the first folder beside the file whose name contains the name of the
file without extension; all files in it are textures, in the order the system
lists them [code; ran].

*Mistake:* that order is not sorted. On Linux, `texture_01.png` came before
`texture_00.png` [ran] and the meshes would get the wrong pictures. Sort by name,
or let the caller give the list.

For a `.model.json`: part 4.

## 3.3 Ids (`io/b/c`)

One converter object serves the whole model. For every old id it gives a pair of
new id and guid, and always the same pair for the same old id of the same kind.

New id = clean(old id) + suffix. The suffix is empty, then `__0`, `__1`, …; the
first one that is free wins. **All kinds share one table of names**: parameters,
deformers, drawables and parts. From the start the table holds `__RootPart__`,
`__RootDeformer__` and `__NotInitialized__` [code].

clean(id) [code: `com.live2d.core.id.c`; ran]:

1. If it starts with a digit, put `_` in front.
2. If it is not made only of `0-9 a-z A-Z _ @`, replace every ASCII character
   from space to `~` that is none of these by `_`.
3. Replace every character that is not ASCII by one `_`.
4. 64 characters and more: error, "ID exceeds the maximum length of 63 characters."

Control characters such as tab stay, and an empty id stays empty. Better refuse
or replace both.

Order in which ids are registered (it decides who gets the suffix): all
parameters; the deformers of all parts; the drawables of all parts; last the
parts, in reversed order.

The old id `DST_BASE` becomes the root deformer with its fixed guid.

Example [ran], in that order:

| kind | old | new |
|---|---|---|
| parameter | `PARAM_A` | `PARAM_A` |
| parameter | `PARAM.A` | `PARAM_A__0` |
| parameter | `PARAM A` | `PARAM_A__1` |
| parameter | `1PARAM` | `_1PARAM` |
| parameter | `PARAM@X` | `PARAM@X` |
| parameter | two Japanese characters | `__` |
| parameter | `__RootPart__` | `__RootPart____0` |
| deformer | `B_A`, when a parameter `B_A` exists | `B_A__0` |
| deformer | `B.A` | `B_A__1` |
| deformer | `PARAM_A` | `PARAM_A__2` |
| part | `B_A` | `B_A__2` |

Guids are random.

**The original id is kept in two places:** as the name of the object (`name` of a
parameter, `localName` of the others), and in the model option
`CompatibilityOption_Cubism21to30`, a `carray_list` `idSets` of

    IdSet: s idString21, s idType21, C…Guid guid30, C…Id id30

There is one entry per id, plus `DST_BASE` → root deformer
(71fae776-e218-4aee-873e-78e8ac0cb48a). `idType21` is the name of the old class.
The code recognises these:

| | |
|---|---|
| parameter | `jp.live2d.id.ParamID`, `jp.noids.framework.ID$Param` |
| deformer | `jp.live2d.id.BaseDataID`, `jp.noids.model3Dp.IDa$BaseData` |
| drawable | `jp.live2d.id.DrawDataID`, `jp.noids.model3Dp.IDa$DrawData` |
| part | `jp.live2d.id.PartsDataID`, `jp.noids.model3Dp.IDa$PartsData` |

*Mistake:* from a `.moc` this release writes the scrambled names of its classes
instead: `jp.live2d.h.d` (parameter), `h.a` (deformer), `h.b` (drawable), `h.e`
(part) [ran]. *Proposal:* write the first name of each row.

**The `.idmap` file.** The same option can be saved as XML beside the `.moc`, as
`NAME.moc.idmap`, and is read at the next conversion to give the same guids again.
*Mistake:* reading it fails in this release with "Duplicated Id String", because of
3.7; the error is printed and the conversion goes on with new guids [ran]. Leave
the file out, or make guids from the ids.

## 3.4 Model and parameters

| field | value |
|---|---|
| name | file name without extension |
| canvas | width and height of the file |
| `useLegacyDrawOrder` | false |
| parameters | in the order of the file: minimum, maximum, default, new id, name = old id, description empty |
| parameter groups | the root group with all parameters (`resetGroup`) |

At the end the reference calls `setup()` and `verify(true)`; the converted sample
passed [ran].

## 3.5 Parts

All parts become children of the root part, in **reversed** order. Of each:
`localName` = old id, visible and locked as in the file, `defaultOrder` 500, not a
sketch, default color; one form with draw order 500 and a key grid without
parameters.

Children of a part: first its deformers in the order of the file, then its
drawables in **reversed** order.

Where the objects are stored otherwise: doc 11 §3.1.

## 3.6 Meshes [code]

| field | value |
|---|---|
| `localName` | old id |
| target | guid of the parent deformer, or the root deformer |
| clipping | guids of the drawables in the list |
| u, v, triangles | copied |
| base positions | those of form number (number of forms / 2) |
| `ColorComposition` | by number, table below |
| texture state | `MODEL_IMAGE` |
| extensions | in this order: `CEditableMesh`, `CTextureInput`, `CMeshGenerator` |

- Forms: draw order, opacity, positions. The coordinate type is Canvas when the
  target is the root deformer, else DeformerLocal.
- The editable mesh has its points at (u · width, v · height) of the texture and
  its edges from the triangles.
- Each mesh gets a **model image of its own** that shows the whole texture (3.9),
  as the current input of its `CTextureInput`.

| no. | composition | no. | composition |
|---|---|---|---|
| 0 | NORMAL | 18 | SCREEN |
| 1 | ADD | 19 | COLORDODGE_TSL |
| 2 | MULTIPLY | 24 | OVERLAY |
| 3 | ADD_R2_TSL | 26 | SOFTLIGHT |
| 4 | ADD_R2 | 28 | HARDLIGHT |
| 6 | DARKEN | 31 | LINEARLIGHT_TSL |
| 8 | MULTIPLY_R2 | 46 | HSL_HUE |
| 9 | COLORBURN_TSL | 50 | HSL_COLOR |
| 11 | LINEARBURN_TSL | | |
| 16 | LIGHTEN | | |

The four bits of the option flag reach 15 only, so a `.moc` can hold just the
numbers up to 11. An unknown number is an error; errors are caught per mesh, and
the mesh is then missing.

Dropped: culling flag, extra color, average draw order. *Proposal:* keep
culling: the new mesh has a field `culling`, true when bit 5 is **not** set (that is
what `io/b/e` copies).

## 3.7 Keys

For each entry of the PivotManager, one binding: guid of the parameter, keys
copied, `LINEAR`, description = new id. The order stays. Form i gets the grid key
of cell i (first binding fastest) [code: `KeyformGridSource.importCubism21`; ran].
A parameter that does not exist is left out with a message.

*Mistake* [ran]: the parameter is looked up through a second table for ids of
another class, which gives out names anew in order of first use. When old
parameter ids clash after cleaning, the binding goes to the **wrong parameter**:
in the sample, a warp keyed on `PARAM A` was bound to `PARAM_A` instead of
`PARAM_A__1`. The table also adds a second entry per used parameter to `idSets`
(type `jp.noids.framework.ID$Param`, same new id, another guid), and those are the
duplicates of 3.3. Bind to the parameter of 3.3 and write one entry each. For ids
that do not clash the result is the same.

## 3.8 Deformers

**Warp** [ran]:

| field | value |
|---|---|
| columns, rows | copied |
| `localName` | old id |
| `isQuadTransform` | false |
| extensions | two `CWarpDeformerBezierExtension`: level 2 with 2 × 2, level 3 with 1 × 1 |
| forms | positions copied; Canvas or DeformerLocal as for meshes |

**Rotation** [code]: handle length 100. Forms: origin, reflection flags, angle,
scale = scale x.

For both the reference **drops the opacities** of the file; the forms keep 1
(for warps [ran]). *Mistake:* the new forms have an opacity, and `io/b/e` does copy
it. Copy it.

Scale y of rotations is dropped, which is right (2.8).

Other fields as for new deformers: doc 11 §4.

## 3.9 Pictures

No `CTextureAtlas` is made [ran]. For each texture file:

1. One `CLayeredImage`: name = file name without extension, no PSD file, size of
   the picture. It holds the picture as one `CLayer` whose identifier has the
   layer name = that name.
2. *Mistake* [ran]: a second, identical `CLayer` with an empty identifier. The
   first one is used. Write one.
3. One `CModelImageGroup` with the same name, linked to the layered image; one
   `LayeredImageWrapper` (−1, −1, not replaced).
4. One `CTextureImage` in the old list of textures.

Per mesh: one `CModelImage` in the group of its texture, named like the texture,
with the normal filter for one layer and identity placement. The fields of these
classes: doc 12 §2.4 to 2.8.

*Proposal:* one shared model image per texture is enough for the look and much
smaller; one per mesh is what the reference does. An atlas can be made afterwards,
doc 14 part B.

## 3.10 In short: what the reference loses

Opacities of deformers, culling, extra color, clean ids where they clash, stable
guids. All but the extra color can be kept without trouble.

---

# Part 4. `.model.json` of Cubism 2

The data class (`io/b/g`) has these fields [code]:

| key | content |
|---|---|
| `version` | text |
| `model` | path of the `.moc` |
| `textures` | list of paths; the index is the texture number |
| `motions` | group name → list of { `file`, `sound` } |
| `expressions` | list |
| `physics` | path |

The converter uses only `model` and `textures`, relative to the folder of the
`.model.json`. Text is UTF-8.

**The reference cannot open such a file in this release** [ran]: a general JSON
decoder looks for the names of the fields, and these are scrambled in the jar, so
nothing is ever filled. Three spellings of the keys were tried; the error is
printed and no model comes back. The path of the `.idmap` is also built wrongly
here [code]. An own reader takes the keys of the table and does what 3.2 to 3.9
say.

The old editor's writer [code: `jp.live2d.cubism.b.c`; ran] writes, with tabs and in
this order: `type` = "Live2D Model Setting", `name`, `model`, `textures`. File
name `NAME.model.json`, or `NAME.SIZE.model.json` when there are several sizes of
textures. Default path of a texture: `NAME.SIZE/texture_NN.png`, two digits:

```
{
	"type": "Live2D Model Setting",
	"name": "warps",
	"model": "warps.moc",
	"textures": [
		"warps.64/texture_00.png",
		"warps.64/texture_01.png"
	]
}
```

Real files from other tools may hold more keys (hit areas, layout, pose). The
reference has nothing about them in this class; skip unknown keys.

---

# Part 5. `.cmox`

## 5.1 Container [code; ran]

| bytes | |
|---|---|
| 4 | `94 84 F2 97` |
| rest | a ZIP file, every third byte scrambled |

Bytes 0, 3, 6, … of the ZIP are XORed with the low byte of successive numbers of
Java's `Random`, seeded with the length of the ZIP:

    s = (length XOR 0x5DEECE66D) mod 2^48
    each step:  s = (s · 0x5DEECE66D + 11) mod 2^48;   byte = (s >> 16) & 255

Entries: `main.b` (the tree) and pictures such as `main/image.png`,
`main/image0.png`; `…_preview.png` may be there as well.

Relatives: `.cmo` and `.mo` are plain ZIP files with `main.xml` instead of
`main.b`; `.model` is that XML alone. A reader for the tree reads all of them.

## 5.2 `main.b` [ran]

Numbers, num and text as in 1.3. M = i32 `12345678` (hexadecimal).

    i32 62732430
    i32 count, count × f32 array    M        array = num n, then values
    i32 count, count × f64 array    M
    i32 count, count × i32 array    M
    i32 count, count × text         M
    i32 length of the tree, tree

The tree is a run of codes:

| code | then | |
|---|---|---|
| 1 | num text | an element begins, with its name |
| 2 | | it ends |
| 3 | num text, num text | attribute: name, value |
| 4 | num text | text content |
| 6, 7, 8 | num array | int, f32, f64 array as content |

## 5.3 The XML of objects

    <xdoc version="1001"> <Model n="root" ver="1012" …> … </Model> </xdoc>

- `n` = name of the field. `ver` = version of the class; missing = 0.
- An object that is used more than once has `xid`; later uses are `<ref xid="…"/>`.
  Documents before version 1000 call it `id`. References must be resolved across
  the whole document.
- The fields of a base class are inside a child element `<super>`.

| tag | content |
|---|---|
| `s i d f b l` | text, int, f64, f32, boolean, long |
| `n` | null |
| `Color` | 8 hexadecimal digits ARGB |
| `pt pt.d pt.f`, `rect rect.d rect.f` | numbers with commas |
| `array` | attribute `type`; children |
| `array.i array.d array.f` | numbers with commas, or a typed array; `~` = empty |
| `array.b` | base64; `~` = empty |
| `ArrayList` | children |
| `HashMap` | children `ent`, with attributes `key`, `v`, or two children |
| `AffineTransform` | 6 numbers |
| `BufferedImage` | path of the picture in the ZIP |
| `Enum` | attribute `class`; name |
| `Shape Font File URL` | not needed |
| `ID.Param`, `IDa.DrawData`, `IDa.BaseData`, `IDa.PartsData`, `IDa.PartsDef` | the id as text |

Other elements have the short name of a class, or its full name with `-` for `$`.

- In documents before version 1001, "MOUSE" in parameter ids means "MOUTH".
- Quirk: typed arrays inside lists are written, but the reference reads them back
  as null [code].

## 5.4 Classes

Field names as in the file. "≥ n" = since that version of the class; without it
the default is named or obvious. Marked * = needed for a conversion.

**The model**

| class (newest version) | fields |
|---|---|
| Model* (1012) | textureManager* ≥1007, name* ≥1003, paramDefSet*, partsList*, canvas* ≥1004 (before: 400 × 400), modelProfile ≥1012, visibleGroups, lockGroups, selectedVisibleGroup, selectedLockGroup ≥1008, exportTarget ≥1009, avatarColorDefList ≥1011, CUBISM_VERSION |
| ParamDefSet* | paramDefList |
| ParamDef* (1002) | minValue, maxValue, defaultValue, id, name, mergeWithNext ≥1001, description ≥1002 |
| ParamDefColor (1001) | defaultValue, id, name, description |
| ImageCanvas* | width, height, resoDPI, unitType, colorType, background |
| PartsData* (1010) | partsID*, partsDefID, baseCreator* (array), drawData* (array), partsShortName ≥1004, partsLocked*, partsVisible* ≥1005, localName* ≥1006, defaultOrder_forEditor* ≥1007, isSketch* ≥1008, partsEditColor* ≥1010, lockedID* ≥1002, invisibleID* ≥1009, drawOrder (null) |
| PartsGroup | groupName, list |

**Forms**

| class | fields |
|---|---|
| Range* (1001) | targetParamID, pivots (the forms, or further Ranges), bounds (f64 array of keys), includeStart, includeEnd |
| DrawDataCreator* (1002) | drawDataID, pivots, targetBaseDataID ≥1000, localName ≥1001, options ≥1002 (with the source region) |
| AbstractBaseDataCreator* (1001), base of the next two | targetBaseID, createID, pivots, localName ≥1001 (empty: the id) |
| BDAffineCreator* (1001), BDTransformCreator* | only the base |
| base of the forms* (1001) | createID, opacity ≥1001 |
| BDAffineCreatorEnt* (1002) | rotate, scaleX, scaleY, origin.x, origin.y, handleLengthOnDst, reflectX, reflectY ≥1002 |
| BDTransformCreatorEnt* (1001) | grid, srcBounds, transformCol, transformRow ≥1001 (before: 8) |
| BezierGrid* (1001) | pt (array of **columns**, each an array of BezierPt), transformCol, transformRow |
| BezierPt* (1001) | attributes `an` (the point), `cn cs cw ce` (its handles up, down, left, right), each "x,y" or empty |

Ranges are nested, one level per parameter. For the table of part 2.2 the
**innermost Range is the first entry** (runs fastest), the outermost the last
[ran].

**Drawables**

| class | fields |
|---|---|
| AbstractDrawData* (1004), base | drawDataID, targetBaseDataID, clipDataIDList ≥1004 (before: clipDataID), drawOrder ≥1003, opacity ≥1002 |
| DDMorph* (1004), mesh | srcTextureImage, srcMapping, dstMapping, optionFlag ≥1001 (as in 1.6), optionData_barcodeKanojoColor if bit 0 |
| BasicMorph* (1002) | f_points, i_lines, i_polygons, isStaticPolygon |
| DDImage* (1001), a picture as a rectangle | srcImageRef, pointOrigin, pointX, pointY, type |
| DDPointShapeFill (1007), vector shape | paint, pShape, blurWidth, strokeIColor, strokeDrawOrder, strokeOpacity, shadowID, isShadow |
| DDDeformPath* (1001; old tag DDGuide), based on it | guideTarget, guideEnable |
| PointShape (1001) | curve, capType, joinType, miterlimit |
| PointCurve (1001) | pt, isOpen, type, hints |
| CurvePt (1002) | attributes x, y, w, corner, line |

`srcMapping` = points in the texture, 0 to 1 (DDMorph before 1002: pixels),
`dstMapping` = the points of the form. All forms share source points and triangles
of the first one.

**Pictures**

| class | fields |
|---|---|
| TextureManager* (1003) | textureList, sourceList |
| TextureImage* (1002) | textureName, image, exportList, sourceRegions, options |
| LDImage* | width, height, type, path, preview_path |
| SourceImage_PSD* (1002) | relativePSDPath, psdPath, psdBytes, sourceRegions, transform |
| SourceRegion_PSDLayer* (1001) | layerImage, layerIdentifier, layerBoundsOnPSD, layerOnPSDToTexture01, sourceImagePSD, textureSize (1024) |
| MyLayerIdentifier* (1001) | layerName, layerNamePath, layerIDStr |

`layerOnPSDToTexture01` maps PSD pixels to 0–1 in the texture.

Not needed: ExportTarget, TextureExport, TextureExportEnt, ColorGroup, ColorConvert….

The field lists are [code]; those of the model, parameters, parts, both deformers,
meshes and textures were also seen in the sample [ran]. PSD sources, DDImage, deform paths and
avatar colors have never been seen in a file. The one project inside the jar
(part 6) is [data] for the vector shapes only.

## 5.5 What `io/b/e` and `io/b/d` do beyond `io/b/f` [code]

| | |
|---|---|
| parameters | names and descriptions |
| parameter groups | **not** converted, only the root group |
| parts | name, visible, locked, default order, sketch, edit color |
| objects | their local names, visible and locked per object |
| deformers | opacities; handle length of a rotation from its first form |
| warps | Bezier extensions with the grid's own columns and rows (level 2) and 1 × 1 (level 3) |
| meshes | culling; base form = the one nearest to the default values |
| DDImage | becomes a mesh of one rectangle, id from "Sketch", NORMAL, no clipping |
| DDDeformPath | becomes a deform path (`CControllerExtension`) |
| vector shapes | not supported, a warning |

Pictures:

1. Every texture becomes a `CTextureImage` and a `CTextureAtlas` with a fixed
   picture.
2. Every PSD source becomes a `CLayeredImage` read from `psdBytes` (none: an empty
   picture of the size of the canvas), with a group named like the file. Every
   source region (in reversed order) becomes a layer and a model image, named like
   the layer or "untitled layer".
3. A mesh **with** a source region uses that model image, and an atlas region as
   its current input.
4. Meshes **without** one are grouped: take the first, add every later mesh (from the
   end of the list) on the same texture whose rectangle in the texture overlaps the
   first one's by more than half of the *first one's* area; repeat with the rest. Each
   group gets one model image, named `TEXTURE_ID` after its first mesh: the whole
   texture, clipped by the meshes of the group, placed in the atlas where it was.
5. Triangles come from the editable mesh, or from the file if that has none. Base
   positions = u, v times the size of the texture.

## 5.6 From Bezier grid to lattice

A form of a warp holds a grid of Bezier points; the runtime lattice has
transformCol × transformRow cells. Point (i, j) is the value of the grid at
(i / transformCol, j / transformRow); all Bezier cells are equally wide. In one cell
with the corners nw, ne, sw, se and local s, t from 0 to 1
[code: `jp.noids.grid.bezierGrid`]:

1. L = cubic Bezier nw, nw.cs, sw.cn, sw at t; R = the same with ne, se.
2. f = |L R| / ((1−t)·|nw ne| + t·|sw se|).
3. a = f · mix(nw.ce − nw, sw.ce − sw, t); b = f · mix(ne.cw − ne, se.cw − se, t).
4. The value is the cubic Bezier L, L + a, R + b, R at s.

The old editor does not evaluate this everywhere. It cuts the cell into n × m
pieces and maps inside each piece by two triangles. n comes from the upper and
lower edge, m from the left and right one: h = the largest distance of a handle
from the straight edge, divided by the edge's length;
n = 2^⌊ln(10·h) + 5⌋ (natural logarithm; the exponent is cut towards 0), at least
8, at most 128.

Checked with the sample [ran]: with the pieces the lattice equals the exported one
within 1e-5; the exact formula is off by 0.013 at most, on warps in canvas pixels.
The exact one is good enough. (Six grids of 2 × 2 Bezier cells, 3 columns.)

## 5.7 How much work

| piece | size |
|---|---|
| container and `main.b` | small, about 100 lines |
| XML tree with references and the classes marked * (about 25, with version switches) | medium |
| parameters, parts, deformers, meshes | small once the `.moc` conversion exists: flatten the Ranges, sample or copy the grids |
| pictures: PSD sources, regions, groups, atlases | the largest piece, and nothing to test it with |
| DDImage, deform paths | small each, can wait |

A first version can treat every texture as in 3.9 and skip the PSD sources. It
gives a model that looks and moves the same, without its layers.

---

# Part 6. Writer and samples

The jar holds a complete writer for `.moc` (`jp.live2d.cubism.format.a` with
`jp.noids.e.b.b`) and for `.cmox` (`jp.noids.model3Dp.Model.write`). It holds no
`.moc` and no `.cmox` as a resource; the only project is
`jp/noids/model3Dp/picts/file_not_found.mo`, with vector shapes only [data].

Programs that use these classes made the samples in `re-cache/samples/cubism2/`:
a small model in the versions 7 to 11, a model with all combinations of
deformers, and for each the draw calls of the old runtime at several poses
(`*.draw.txt`): points, opacity, texture, composition, draw orders. The files
`real-*.draw.txt` were computed by an evaluator of our own from part 2.

---

# Part 7. The other files of a model folder

The jar has no reader for these. What is said here was seen in the files of
three models [data]; the rules for `calc` are those that make sense of the
numbers, and were not measured.

**Expression** (`.exp.json`): `type` "Live2D Expression", `fade_in`, `fade_out` in
milliseconds, `params`: list of `id`, `val`, and maybe `def` and `calc` ("mult";
missing: add). `def` always equals the default of the parameter in the model: a value
to add counts from there, a factor is relative to it.

**Pose** (`.pose.json`): `type` "Live2D Pose", maybe `fade_in`, `parts_visible`: list of
`group`, each a list of `id` and maybe `link` (parts that go along).

**Physics** (`.physics.json`): `type` "Live2D Physics", `physics_hair`: list of `comment` or
`label`, `setup` (`length` in meters, `regist`, `mass`), `src` and `targets`: lists of `id`, `ptype`
("x", "y", "angle"), `scale`, `weight`.

**More keys of `.model.json`:** `name`, `pose`, `expressions` (`name`, `file`), `layout`,
`hit_areas` (`name`, `id` of a drawable); motions with `fade_in`, `fade_out`, `sound`. A group
of motions can have the empty name.

**Motions** (doc 21): some files end their lines with a single return (0D).

---

# Part 8. What `l2d convert` does

As part 3 with its proposals, and:

| | |
|---|---|
| ids of parameters and parts | `PARAM_ANGLE_X` becomes `ParamAngleX`, `PARTS_01_CORE` becomes `Part01Core`, the same way as for motions; `--keep-ids` leaves them |
| ids that clash | every object is bound to its own parameter |
| pictures | each mesh gets what it shows cut out as a layer; meshes share one when most of the smaller lies in the other. The atlas is the old texture, fixed |
| base points of a mesh | its places on the texture, so picture and mesh fit |
| parameters nobody defined | are made, with the range of their keys |
| hidden parts | stay hidden, unless the pose or a motion shows them |
| blinking, lip sync | the usual parameters are entered as effects |
| physics | a pendulum for each entry, fitted to reach the ends of its parameters. The old formula is not known here, so it swings alike and not the same |

A difference that remains: players of today take a value within 0.001 of a key as
the key, the old one within 0.0001. A fast rotation can be off by a third of a
pixel there.

## What this project does with projects of the old editor

`crates/moc2/src/project.rs` reads `.cmox`, `.cmo` and `.mo` as in part 5 and makes
the same model of them that a `.moc` holds; the rest is the conversion above.
Names, descriptions, drafts, and what was hidden or locked alone are kept.

- The project that the old editor's classes wrote gives the same model as the `.moc`
  they export from it, number by number; only the lattices of curved warps differ,
  by less than 0.02 pixels, because we do not cut curves into flat pieces (5.6).
- Textures are cut into layers as for a `.moc`. The layers of the PSD files inside are
  not used, nor are DDImage, deform paths and vector shapes; the notes name what was
  left out.

# Open

- Conversion of meshes and rotation deformers, and all of `.cmox` → project: read,
  not run.
- Whether the open dialog offers `.moc`.
- Files made by real versions of Cubism 2 below 9, and `.cmox` projects: none
  was at hand.
