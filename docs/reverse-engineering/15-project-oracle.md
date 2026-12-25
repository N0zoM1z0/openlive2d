# Oracle for project files

`scripts/project-oracle.sh` with `oracle/ProjectOracle.java`: does the
reference accept a `.cmo3` that we wrote, what does it complain about, what does
it change, and does it write the same thing again?

    CUBISM_DIR=... scripts/project-oracle.sh FILE.cmo3 [EDIT...]
    CUBISM_DIR=... scripts/project-oracle.sh FILE.can3
    scripts/project-oracle.sh --compare A.xml B.xml

Exit code 0: no complaint. 1: a complaint, or the run failed. 3: stopped at the
license code. Output in `re-cache/tmp/oracle/out/NAME`. 10 s for `simple_t01`,
30 to 60 s for `ren_t01`.

## What it does

The steps are those of the program when a project is opened and saved, with its
own classes [code: CModelSource, UUSerialize, appCtrlImpl.O, doc.a.b.b]:

1. Its archive reader reads every entry. If one fails, this is reported, and the
   bytes that came before the failure are used, so that one fault does not hide
   the next.
2. Its XML reader builds the object model.
3. `setup`, then written as `setup.xml`.
4. `setup` again and `verify` with repairs allowed, then written as `open.xml`.
5. Its archive writer writes `saved.cmo3` and checks it.

Its assertions are switched on by default. They make `verify` strict: links
between grids, forms, parameters, owners, parents. With `RECOVER=1` they are off
as in the installed program, and it repairs instead (messages `Recovered`).

The comparison walks two documents side by side along the references. It ignores
the numbers of shared objects, the order of `<shared>`, the order of hash maps
(it changes from run to run) and the value of new guids.

## What is not the reference's own work

The license code must not run, and it is closer than one would think: the
edition object of the root asks it in its constructor, and so does the settings
class of the application, which the static parts of `CArtMeshSource` and
`CRotationDeformerSource` load. Of the 277 classes in the eight samples only
these three lead there (measured by creating each of them).

- The root's fields are read and written one by one by our code; the edition
  element is carried over untouched.
- Meshes, rotation deformers and their forms are *stand-ins*: our subclasses of
  the reference's base classes. Everything common to all objects is still read,
  checked and written by the reference (ids, hierarchy, grids, bindings, form
  base values, blend shapes, extensions). Fields of these four classes
  themselves (points, uvs, indices, texture, angle, origin, ...) go through its
  value readers and writers, but not through its class code. Our own checks of
  the array sizes replace its checks for meshes (`own check` in the output).
- Controllers (deform paths) and the point references in them are carried along.
- Nothing that needs a model instance (a pose) is possible.
- Nothing of the reference is replaced or patched. A guard in the class loader
  ends the program when a class of the license code is asked for (exit 3).

So a pass means: the archive, the document, the graph and all common structures
are accepted. It does not prove that the mesh class itself is content, nor that
the picture on the screen is right.

## Results

### Unedited samples

No complaint about any of them, strict mode included. `verify` changes nothing:
`open.xml` equals `setup.xml` byte for byte in all four. The rewrite differs from
the stored document only by the newer format:

| project | format, model version | differences |
| --- | --- | --- |
| `ren_t01` | 503000004, 15 | one new field, `exportArtMeshNameOnDisplayInfo` = false in the export settings; the format number in the root element |
| `hiyori_pro_t11` | 402030000, 14 | 24 kinds |
| `hiyori_free_t08` | 401000004, 13 | 36 kinds |
| `simple_t01` | 400050002, 13 | 37 kinds |

This program writes 503050001 and model version 15. The kinds in the older files
are all additions with default values or renamed fields: label colors
instead of `visibilityColor...`, empty blend shape sets, multiply and screen
colors of forms, blend modes, clipping and offscreen of parts, inner and outer
polygon density (both get the old `polygonDensity`), random pose, motion sync,
new export settings, `CBlend_Normal_Original` -> `CBlend_Normal`, and
`targetDeformerGuid` of parts is dropped. No value of an existing field changes,
except `latestVersionOfLastModelerNo` (5030000).

For `ren_t01` the text is the same line by line, apart from the two lines in the
table and hash map order: numbers, ids, order and floats included.

### Files written by `l2d edit`

The first run found that none of them could be opened: the 16 bytes behind the
packed data were missing (see note 02), which our own reader did not notice. It
does now. A second one found that projects made from nothing had no class
versions. Both are repaired.

There is no complaint and no correction in any of them, in strict
mode:

| file | what was done | rewrite |
| --- | --- | --- |
| project from a PSD | 80 layers, generated meshes, an atlas | new default field of poses, last digits of printed numbers |
| the same, edited | warp, joint, keys, curve, part, new meshes | same, and the forms of the curve |
| `h.cmo3` (from `hiyori_free_t08`) | new parameter with keys | as for the unedited sample |
| `ren-group` | new group, new parameter in it | as the unedited `ren_t01` |
| `ren-keys` | keys on 3 meshes and 2 warps; new and present bindings | same |
| `ren-delparam` | `ParamAngleX` deleted | same |
| `ren-blend` | blend shape keys on a mesh and a warp, one form moved | same |
| `ren-keyops` | reverse, change, move, remove keys | same |
| `ren-objects` | new warp, rotation, part; moves; a mesh deleted | same, and pictures renumbered |
| `free-keys` | group, parameter, keys, deletion in an older format | as for the unedited sample |

`ren-objects`: our archive keeps `image_*.png` of the deleted mesh, two entries
that nothing refers to. The reference does not mind; its own file has 1009
entries instead of 1011 and numbers the pictures anew.

### The reference's edits against ours

The same edits on `ren_t01`, once with the reference's functions on the loaded
model, once with `l2d edit`; both then written by the reference:

- add keys (one binding, two bindings, a new binding, on a part), reverse, move,
  remove one key, remove all keys: **equal** apart from the random guids of 12
  new forms.
- change keys, delete two parameters: one difference. The reference's function
  leaves the parameters in the random pose settings; ours removes them. The
  reference drops them itself at the next opening, and then both documents are
  **equal byte for byte**.

Not possible here: new forms on meshes and rotation deformers, blend shape keys,
the refresh of a deformer's original shape before the first key (all need an
instance or the class itself), creating parameters through dialogs' commands.

### Does it notice damage?

Tried on `simple_t01`, one change each: a grid cell that names a form of another
object (`ERROR Keyform In KeyformGridSource ... does not exist`), a child listed
twice and another one missing (`WARN Recovered`, `WARN Part ... removed`), a form
with opacity 3 (`WARN ... Clamping`, changed to 1), a reference to nothing
(`ERROR ... object not found`, and the tree falls apart). All were reported.

### Animations

All that is possible is reading and writing without `setup` and `verify`. The
path of the linked model is lost on the way, because its reader needs the
application's window; this gives one error in every file with a model track
(`ACResource_File`, `Illegal state`) and therefore exit code 1. The rest is
written again with additions of newer versions only.

## Safety

Headless, no native library, no network code in the class path; the user's
profile, temporary folder and `AppData` point to `re-cache/tmp/oracle-home`; the
preferences factory does not exist, so the registry cannot be written. After all
runs there was no new file in the installation, none of ours in the profile, and
the replacement home was empty.
