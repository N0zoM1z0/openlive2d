# Drawing a model as an SVG file

`l2d import picture.svg project.cmo3` takes an SVG file in place of a PSD file.
An agent or a script can write one without a drawing program.

## Layers

- An element with an `id` is a layer, with everything inside it. The id becomes
  the name of the mesh.
- A group in which everything has an id, and at least one thing is a group
  again, is a part.
- In files of Inkscape its layers count instead: `inkscape:groupmode="layer"`.
- What comes later in the file is in front.
- Things without an id at the top become a layer named `Shape`.

| Attribute | Meaning |
|---|---|
| `data-name` | another name than the id; `inkscape:label` does the same |
| `data-clip="1"` | only seen where the layer below it is, like clipping in a PSD |
| `data-hidden="1"` | the layer comes in hidden |
| `style="mix-blend-mode: multiply"` | the blend mode of the layer |

The size of the canvas is `width` and `height`; `viewBox` scales. Gradients,
transparency, clip paths, masks, filters such as blurs, and `<image>` with
pictures of other files (paths from the folder of the SVG file) are drawn as
they are. Texts are left out: turn them into paths.

## What makes a drawing good for a model

- Draw what is hidden behind other layers too: the face goes on below the
  hair, the white of the eye below the lid.
- One layer for each thing that moves by itself. For an eye: white, iris
  (`data-clip="1"` above the white), upper lashes, lower lashes, lid.
- Give both sides their own layers: `EyeL` is the eye of the character's left
  side, on the right of the picture.

## A small example

```xml
<svg xmlns="http://www.w3.org/2000/svg" width="1000" height="1000">
  <g id="Face">
    <g id="Skin"><circle cx="500" cy="500" r="300" fill="#ffe3cf"/></g>
    <g id="EyeWhiteL"><ellipse cx="610" cy="480" rx="60" ry="75" fill="white"/></g>
    <g id="IrisL" data-clip="1"><circle cx="610" cy="490" r="45" fill="#36c"/></g>
  </g>
</svg>
```
