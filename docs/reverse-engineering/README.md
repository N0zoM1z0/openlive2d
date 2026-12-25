# Reverse-engineering notes

How the reference (Live2D Cubism 5.3.05) stores and computes things, in our own
words. Every note says how its statements are known; the marks are explained at its
top. "Read" or "code" means the decompiled or disassembled class, "data" the sample
projects, "ran", "run" or "checked" that the reference's own classes ran and were compared.
Where a note ends with what this project does, that part describes our code.

| Note | Subject | Our code |
|---|---|---|
| [02](02-caff-container.md) | containers of `.cmo3`, `.can3`, `.cabr` | `crates/caff` |
| [03](03-object-graph.md) | `main.xml`: shared objects, numbers, order | `crates/xml` |
| [04](04-moc3.md) | sections of moc3, versions 1 to 6 | `crates/moc3` |
| [05](05-evaluation.md) | from parameter values to meshes | `crates/eval` |
| [06](06-rendering.md) | blend modes, masks, offscreens, texture filter | `crates/render` |
| [07](07-playback.md) | motions, expressions, physics, poses | `crates/play` |
| [08](08-moc3-export.md) | from a project to moc3 | `crates/project/src/export.rs` |
| [09](09-runtime-files.md) | textures, physics3, cdi3, userdata3, model3 | `crates/project/src/settings.rs`, `texture.rs` |
| [10](10-animation-projects.md) | `.can3` and motion3 | `crates/project/src/animation.rs`, `motion.rs` |
| [11](11-editing.md) | rules for changes: lists, ids, keys, objects, deformers | `crates/edit` |
| [12](12-psd-import.md) | PSD files as projects, and importing again | `crates/psd`, `crates/edit/src/import.rs`, `reimport.rs` |
| [13](13-curves.md) | curved interpolation of forms, handles of curves | `crates/project/src/curves.rs`, `crates/edit/src/animation/curves.rs` |
| [14](14-meshes-and-atlases.md) | automatic meshes, triangles, atlases | `crates/mesh`, `crates/edit/src/atlas.rs`, `layout.rs` |
| [15](15-project-oracle.md) | what the reference says about our projects | `scripts/project-oracle.sh` |
| [16](16-modeling-tools.md) | corners, mirroring, canvas, tables, copies | `mirror.rs`, `canvas.rs`, `tables.rs`, `copies.rs` |
| [17](17-glue-paths-physics.md) | glue, skinning, deform paths, physics | `glue.rs`, `skin.rs`, `paths.rs`, `physics.rs` |
| [18](18-mesh-editing-and-rotation.md) | mesh editing, shapes, turning in space, templates, networks | `mesh_edit.rs`, `shapes.rs`, `turn.rs`, `template.rs`, `auto.rs`, `face.rs` |
| [19](19-animation-editing.md) | scenes, tracks, keys, blinking, swinging, baking, video | `crates/edit/src/animation`, `sway.rs` |
| [20](20-line-art.md) | line art | `lines.rs`, `crates/mesh/src/stroke.rs` |
| [21](21-external-api-and-viewer-files.md) | the WebSocket interface; expressions, poses, model3 | `crates/cli/src/serve.rs`, `crates/edit/src/runtime.rs` |
| [22](22-cubism2-files.md) | `.moc`, `.model.json`, `.cmox` | `crates/moc2`, `crates/edit/src/old_model.rs` |
| [23](23-motion-sync.md) | motion sync, and our network for vowels | `crates/play/src/motion_sync.rs`, `speech.rs`, `tools/voice` |
| [24](24-animation-targets.md) | controllers that follow a target | `controllers.rs` and `reach.rs` in `crates/project` |
| [25](25-form-animation.md) | form animation | `crates/project/src/forms.rs`, `crates/edit/src/animation/forms.rs` |

File names without a folder are in `crates/edit/src`. The programs behind these
notes are in `re-cache/probes`, outside of the repository; see
[the local cache](../local-cache.md).
