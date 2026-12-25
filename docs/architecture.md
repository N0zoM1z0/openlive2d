# Architecture

```
      l2d (CLI)     l2d mcp     l2d serve
              \        |        /
     l2d-edit: operations on projects and folders
        |            |                 |
  l2d-project --> l2d-eval -------> l2d-render
     |      \        |      \
  l2d-xml    \__ l2d-moc3    l2d-play: motions, physics
     |
  l2d-caff     l2d-psd, l2d-svg, l2d-moc2: what comes in
               l2d-mesh, l2d-net: triangles, networks
```

An arrow or line means "uses". `l2d-edit` and the tool on top of it use all the
others; `l2d-project` also uses `l2d-play`, for blinking, lip sync and motion sync.
`l2d-web` is `l2d-eval` and `l2d-play` as WebAssembly; `web/mascot.js` draws what it says
([web-page.md](web-page.md)).

**No window.** The reference is a canvas with 480 commands around it. Here
every command becomes an operation on a file, and the canvas becomes a
rendered PNG. Agents and scripts get the same functions.

**Formats know nothing else.** `l2d-caff`, `l2d-xml` and `l2d-moc3` only turn
bytes into data and back. Each is tested by writing real files back unchanged.

**Projects are edited in place.** A `.cmo3` holds hundreds of classes, many of
them irrelevant to a given edit. The object graph stays the source of truth;
typed views read and change parts of it. Whatever we do not understand is
written back as it was.

**Export goes one way.** `l2d-project` reads a project into plain structures,
prepares a copy (bakes curves, drops what is not exported, sorts) and writes
moc3 sections from it. The result lists everything that was left out.

**moc3 is a table of arrays.** The format has 167 sections in its latest
version. `sections.rs` lists them once; the reader, the writer and the length
checks all follow from that table.

**Own code where the vendor's does not run.** On Linux there is no vendor
library in the package. The evaluator and the renderer are ours; Cubism Core
is used only to test them. A small network of our own hears the vowels for motion
sync. The networks of the automatic functions are plain ONNX files; `l2d-net`
runs them, and users point to their own copy.
