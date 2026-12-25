# Feature inventory

State: ✔ done, ◐ partly, ✘ not started. "PRO" marks features the reference
limits to its paid edition.

| Area | Feature | PRO | Milestone | State |
| --- | --- | --- | --- | --- |
| Files | CAFF containers | | M1 | ✔ |
| Files | Object graph of `.cmo3` / `.can3` / `.cabr` | | M1 | ✔ |
| Files | moc3 versions 1 to 6 | | M1 | ✔ |
| Files | Settings files (JSON family) | | M1 | ✔ model3, motion3, exp3, physics3, pose3, motionsync3 are read and written; cdi3 and userdata3 are written |
| Files | Import of Cubism 2 models, projects and motions | | M8 | ✔ |
| Files | Layered pictures as SVG (not in the reference) | | M4 | ✔ |
| Viewer | Model evaluation | | M1 | ✔ |
| Viewer | Rendering with masks, blend modes, offscreens | | M1 | ✔ compared pixel by pixel |
| Viewer | Motions, expressions, physics, pose, blinking, breathing | | M1 | ✔ |
| Viewer | Expressions, poses, motion lists, fade times, hit areas | | M8 | ✔ |
| Viewer | Lip sync from audio | | M8 | ✔ |
| Viewer | Meshes, deformers, names, a grid, onion skins and paths over pictures | | M8 | ✔ |
| Viewer | A model in a web page (not in the reference) | | M1 | ◐ without the blend modes and offscreens of 5.3, see [web-page.md](web-page.md) |
| Viewer | Playback to GIF, APNG, video, sheets, JSON | | M1 | ✔ |
| Modeling | PSD import, re-import, export | | M4 | ✔ |
| Modeling | moc3 and settings export | | M2 | ✔ |
| Modeling | Automatic mesh | | M4 | ✔ |
| Modeling | Mesh editing, deform paths | | M6 | ✔ |
| Modeling | Texture atlases | | M4 | ✔ |
| Modeling | Warp and rotation deformers, key forms | | M3 | ✔ |
| Modeling | Parameters, parts, draw order, masks, blend modes | | M3 | ✔ |
| Modeling | Copies, mirroring, corners, canvas size, reports, CSV tables | | M3 | ✔ |
| Modeling | Glue, skinning | PRO | M6 | ✔ |
| Modeling | ArtPath | PRO | M6 | ✔ with brushes; lines also reach moc3 |
| Modeling | 3D rotation expression | PRO | M6 | ✔ |
| Modeling | Blend shapes, their limits, offscreen drawing | PRO | M6 | ✔ |
| Modeling | Automatic deformers and face motion | PRO | M6 | ✔ |
| Modeling | Physics, multiple atlases | PRO | M4, M6 | ✔ |
| Modeling | Templates | PRO | M6 | ✔ |
| Modeling | Eyes that close, mouths that speak, in one step each (not in the reference) | | M8 | ✔ |
| Modeling | Aliases | | M3 | ✔ nothing to do: the reference cannot save them; `duplicate` does the same |
| Animation | Scenes, tracks, curves | | M7 | ✔ |
| Animation | Lip sync, blinking, swinging, baked physics | | M7 | ✔ |
| Animation | Targets: points and lines that follow others | PRO | M7 | ✔ |
| Animation | Models that look at something that moves (not in the reference) | | M7 | ✔ |
| Animation | Form animation | PRO | M7 | ✔ but not for line art |
| Animation | Motion export | | M2 | ✔ |
| Animation | Scenes inside of scenes, image sequences | | M7 | ✔ |
| Animation | Video, GIF and picture export | | M7 | ✔ |
| Animation | Motion sync | PRO | M7 | ✔ |
| Agents | Command line | | M1 | ✔ |
| Agents | MCP server | | M5 | ✔ |
| Agents | External application API | | M5 | ✔ |

The PRO column follows the vendor's public comparison from memory and is
informative only: nothing depends on it. `tools/re/commands.py` maps every
command of the reference to an item of the [roadmap](../ROADMAP.md), which has
the details and the order.
