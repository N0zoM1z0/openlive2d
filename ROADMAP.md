# Roadmap

Goal: everything Live2D Cubism 5.3 does, without its window, as a library, a
command line and an MCP server. Formats and algorithms are read from the
reference, built as libraries, and each one is compared with the reference by a
tool.

This list is complete: `tools/re/commands.py` takes the 620 commands of the
reference's menus, palettes and dialogs and fails when one of them belongs to
no item here. Item names in `code` are the ones that script uses.

## What is left

Nothing: every item below is done, or closed with a reason.

## How to work through it

- Order: the milestones below, top to bottom. Within a milestone, first what
  the others need, then what gives the most for the least work.
- An item is done when it has a function in a library crate, a command in
  `l2d`, a test, and notes in `docs/`. The best test there is, in this order:
  files the reference wrote; its own classes or runtime library run headless;
  a property that has to hold (what was not edited stays byte for byte, a
  round trip changes nothing); a rendering looked at.
- Push after every finished step.
- When something cannot be checked or is not worth its cost now, refuse it with
  a clear message, write down what is known, and go on with the next item.

Decided, so nobody has to ask again:

| Question | Decision |
| --- | --- |
| Interface | No GUI. Commands print JSON; pictures are files. |
| Paid features | Ordinary features. The license code is never opened. |
| Vendor libraries | Only to test. What ships is our own code. |
| Motion sync (CRI) | Own analysis: a small network hears the vowels (`tools/voice`). |
| Networks | Users point to the ONNX files of their own installation. |
| Projects written | Always in the newest format, version 5.3. |
| Older inputs | Cubism 2 files are read, never written. |
| Unknown data in projects | Kept as it is. |
| Undo | None. A command writes a new file, or replaces one when told to. |

## M1 — Formats, evaluation, rendering, playback ✔

- [x] CAFF containers, object graphs, moc3 versions 1 to 6: byte for byte.
- [x] Evaluator: equals the reference's runtime on 9 models of the vendor and 24 of our own.
- [x] Renderer: masks, blend modes, culling, offscreens.
- [x] Motions, expressions, physics, poses, blinking, breathing: every value of 37,000 frames.
- [x] `l2d info`, `check`, `extract`, `render`, `motion`.

## M2 — Projects to runtime files ✔

- [x] Typed view of modeling projects, moc3 for all versions: byte for byte on four projects.
- [x] `export.runtime`: textures, physics, display info, user data, model settings.
- [x] `anim.export`: `.can3` scenes to `motion3.json`. *Gate: the 22 motions shipped with the samples; 19 are equal byte for byte, 3 are older than their projects.*
- [x] Reduced textures.

## M3 — Editing projects ✔

- [x] Object graph behind the documents (`l2d_xml::Objects`): the eight sample
      projects are rebuilt from it byte for byte, prolog and numbering included.
- [x] Edit layer (`l2d-edit`, `l2d edit`): operations as JSON, new identifiers,
      everything else as it was. *Gate: an
      edit and its reverse give the same file.*
- [x] `project.query`: `l2d list` finds objects by name, kind, part, deformer, key value, visibility.
- [x] `project.report`: statistics, checks of deformers and masks (`l2d report`), ids and ranges as CSV (`l2d table`).
- [x] `project.objects`: parts, order, draw order, visibility, locks, masks, blend modes, deletion, empty objects.
- [x] Copies of objects. *They lie on their originals in every pose; deleting them gives the old file.*
- [x] Objects from another project, also of another version. *They lie where they were; the old ones do not move.*
- [x] Aliases. *Closed: the reference shows them in its window but cannot save them, neither in
      projects nor in runtime files. `duplicate` gives the same picture.*
- [x] `project.settings`: names, canvas size, id conversion.
- [x] `project.file`: new projects (from a PSD), scripts of several edits in one run.
- [x] `param.edit`: parameters and groups, ranges, defaults, repeat, pairs.
- [x] `param.keys`: add, delete, move, reverse keys, move them to another parameter; two and three keys; blend shape keys.
- [x] `param.effects`: blinking and lip sync groups.
- [x] `param.pose`: poses are arguments of `render`, `motion` and `change_forms`.
- [x] `param.synthesize`: four corners, mirrored movement, objects turned over. *A
      sample model turned over is the mirror image of itself in every pose.*
- [x] `param.curved`: curved interpolation, computed for the export.
- [x] `deform.remove`: with its children, keeping their place, or applied to them.
- [x] The same for hidden deformers in the moc3 export, and keys at the ends of repeating parameters.

## M4 — Pictures ✔

- [x] `image.psd`: read PSD and PSB (8 and 16 bits, groups, masks, clipping, blend modes), import as a new project.
- [x] Import a changed PSD again into its project (`l2d import --into`), or add
      another one to it. *Meshes and keys stay, only the pictures change.*
- [x] `image.atlas`: several atlases, automatic layout, redraw. *The stored atlas
      of the newest sample comes out equal in all 8.2 million visible pixels.*
- [x] Manual places on an atlas (`atlas_places`, `place_on_atlas`).
- [x] `image.svg`: layered pictures as SVG files, which agents can write by themselves (not in the reference).
- [x] `image.export`: a model as PNG (`l2d render`) or PSD (`l2d psd`).
- [x] `mesh.auto`: automatic meshes, equal to a generated one of a sample, and
      the same triangles for all 201 meshes stored there. *Gate: a PSD becomes a
      project that exports and renders, and the reference's own classes open it
      without a complaint (`scripts/project-oracle.sh`).* ✔

## M5 — Agents ✔

- [x] `agent.mcp`: `l2d mcp`, a server over the same functions, with pictures in the answers. *Gate: an agent changes a sample model and proves it with a rendering.*
- [x] `agent.websocket`: the reference's API for external applications (`l2d serve`).
      *Order of checks, errors and versions as measured on the reference.*

## M6 — Modeling ✔

- [x] `mesh.edit`: points, edges, subdivision, strokes. *A refined mesh lies on the old one in every pose.*
- [x] `mesh.hit`: hit areas.
- [x] `deform.create`: warp and rotation deformers around objects.
- [x] Forms at keys: move, turn, scale on the canvas, opacity, colors, order, points.
- [x] `deform.shape`: copy, paste, restore, resize, reshape forms; other divisions of warps. *Division: the numbers of the reference's classes.*
- [x] `deform.handles`: scale, rotate, perspective, warp and path handles, brushes.
- [x] `glue` and `skinning`: pairs, weights, chains of rotation deformers along a line, meshes cut along them.
- [x] `deform.path`: bending along a line (`bend`); stored paths. *Curves and bindings equal the stored ones of a sample.*
- [x] `blendshape`: shapes, weight limits.
- [x] `artpath`: line art, its meshes, lines around meshes. *The curve has the numbers of the reference; the reference opens a project with new lines. Lines become meshes at export, which the reference cannot do. Brushes paint them, those of a
      project and new ones from .png files.*
- [x] `physics.edit`: pendulums, presets, import and export.
- [x] `physics.fit`: output scales from a simulation of motions.
- [x] `template`: apply a finished model to new pictures. *The drawing of a sample alone,
      with the sample as its template, moves like the sample (2e-3 of the canvas).*
- [x] `deform.networks`: automatic deformers and face motion with the ONNX files.
      *Networks equal onnxruntime to 5e-6; 78 of 80 layers of a sample get the right part.*
- [x] `deform.rotate3d`: movement from a drawing turned in space, with a ball for the depth. *Numbers of the reference's classes.*

*Gate: a script turns a PSD into a moving model without a window.*

## M7 — Animation ✔

- [x] `anim.scene`: scenes, tracks, sizes, frame rates, import from other projects.
      *A new track has the same curves as one of the reference for the same model.*
- [x] `anim.model`: replace models, freeze attributes.
- [x] Generated swinging (`sway`). *Equal to forms the reference made in a sample.*
- [x] `anim.keys`: keys, curves, fades, markers, motion3 import.
      *Handles of all sample curves come out equal; an exported motion comes back equal.*
- [x] `anim.render`: scenes with all tracks as video with sound, GIF, frames.
      *Scenes inside of scenes and image sequences, too; the reference reads both.*
- [x] `anim.bake`: physics and lip sync into curves.
      *Baked physics equals played physics.*
- [x] `anim.targets`: controllers that move parameters towards a point.
      *Ends as the reference's solver on 205 arms; it reads our controllers without a difference.*
- [x] `anim.form`: form animation, meshes, deformers and parts. *A form at a frame shows what the same
      change in the keys of the model shows; the reference opens it without a complaint.*
- [x] `anim.sync`: motion sync with our own analysis of the sound, and `motionsync3.json`.
      *From weights to values as the reference's engine; the vowels are heard by a network of ours.*

## M8 — Viewer and views ✔

- [x] `viewer.expression`, `viewer.pose`, `viewer.model3`: write expressions, poses and full model settings.
      *Hit areas as in all samples.*
- [x] `view.camera`: areas, scales, backgrounds.
- [x] `view.overlay`: meshes, deformers, points, a grid, selection on renderings (`--show`, `--of`).
- [x] `view.onion`: onion skins and motion paths (`--onion`, `--ghosts`, `--trace`).
- [x] Renderings compared with the reference pixel by pixel.
      *Its shaders run in software OpenGL without a window: `scripts/gl-oracle.py`.*
- [x] Lip sync from sound during playback (`--sound`, and sounds of motions).
- [x] Motions of Cubism 2 (`.mtn`): played, taken into projects and folders, `l2d convert`.
- [x] Models of Cubism 2: `l2d convert` makes a project and a runtime folder of a `.moc` or a
      `.model.json` with all that belongs to it.
- [x] `.cmox` projects of Cubism 2.
      *Equal to the `.moc` that the old editor's classes make of the same project. No file made by
      hand was at hand.*

## Not planned

Commands that have no meaning without the window or that belong to the vendor:
window layout and shortcuts, timeline display, help pages, license, debugging.
The script lists them under names that start with a dash.

## At the very end

- [x] Make a model from nothing with these tools only: own layered picture, meshes, deformers,
  parameters, physics, motions, export, rendering. Fix what gets in the way, judge the result.
  *`examples/mascot`: ten seconds from an SVG file to a model. Closing eyes and forming a
  mouth became one operation each because of it.*
- [x] The same again with several models, a voice and a hand that reaches for something.
  *`examples/firefly`: a fox sees a firefly, speaks, and it sits down on her hand. Because of it
  there are `look_at`, bending by an angle, and pictures are drawn nine times as fast.*
- [x] What a first trial by others showed.
  *`l2d report` finds gaps between layers at the ends of parameters and shows them, `import` notes
  torn layers, closed eyes are one smooth bow, a motion sync setting always opens the mouth, `.json`
  values have physics, movies say which colors they have.*
