# PSD files: from layers to a modeling project, and importing again

Reference: Live2D Cubism Editor 5.3. How each statement is known:

- **[C]** read in code. The class and method are named. Classes whose names are
  shortened in the program are given by their original name, with the short one
  in brackets where it helps to find them.
- **[S]** seen in sample projects (`ren` = written by 5.3, `hiyori_*`, `simple` =
  older formats).
- **[M]** calculated from a sample and compared.
- **[?]** not settled. All of these are repeated in section 6.
- **Advice** marks a suggestion for our own code. It is not reference behaviour.

Contents: 1 reading, 2 objects, 3 layers to parts and meshes, 4 defaults,
5 importing again, 6 open questions.

---

## 1. Reading a PSD

### 1.1 The way in

[C] `AppCtrl_FileInputOutput` (`appCtrlImpl.O`) and `CEPsdImport_Gui` (`process.psd.a`):

1. `CPsdDocument.load(file, verbose = false, useAutoCleaning = false)` parses the file.
2. If the depth in the header is not 8, the import stops with "Failed to read
   PSD. Not compatible with non-8bit PSDs." (CUB3-2825).
3. `CLayeredImage(psdDocument, file, name)` is built. `name` is the file name
   **with** extension.
4. The user picks what to do with it (section 5.1).

There is no other check and no list of warnings for the user. Unsupported blend
modes, ignored masks or skipped layers only reach the log.

### 1.2 File structure

[C] classes in `com.live2d.graphics.psd`:

| Section | Behaviour |
| --- | --- |
| Header (`CPsdHeader`, `b.a`) | Signature `8BPS`, version must be 1 (so no PSB), color mode must be 3 (RGB). Otherwise an exception ends the import. Height and width are the canvas. |
| Color mode data | Skipped. |
| Image resources | Read and not used. The loop reads at least one block, so a file with an empty resource section fails with a signature error. No guides, no resolution, no color profile is used. |
| Layer info | The number of layers may be negative; the absolute value counts. |
| Global mask, extra blocks | Read and not used. Blocks `Layr`, `Lr16`, `Lr32` are parsed, but nothing takes layers from them. |
| Merged picture | Read (compression 0 or 1 only, else an exception) and not used. |

**Advice:** ignore the resource and merged picture sections completely, and
accept an empty resource section.

### 1.3 Channels and pixels

[C] `CChannelImageData.parse` (`layer.b$a`), `CRLE.unpack` (`d.c`), `CPsdLayer.setupLayer`
(`layer.o`):

- Compression per channel: 0 raw and 1 run length work. 2 ends the import with an
  exception. 3 is let through, but its data is only unpacked for 16-bit files,
  so an 8-bit file with zip channels fails.
- Every row of a run length channel has to give exactly `width` bytes.
- The mask channel (id -2) has the size of the mask rectangle, all others the size
  of the layer. Channel -3 is not treated specially.
- Color comes from the channels with ids 0, 1, 2, alpha from -1. The number of
  channels without the mask must be 3 (alpha is then 255) or 4. Anything else
  prints "Not supported channel" and the layer has no picture; building the
  `CLayer` then fails and the layer is left out silently.
- The result is straight (not premultiplied) ARGB, 8 bits. Colors below
  transparent pixels stay as they are in the file. No bleeding, no cleaning
  (`useAutoCleaning` is false in every caller of the import).
- The picture is the rectangle of the layer as it is in the file. It is not cropped to
  the visible pixels and not limited to the canvas; x and y can be negative.

### 1.4 Layer masks

[C] `CPsdLayer.setupLayer`, `CPsdLayer$CMaskAccess`, `CLayerMask` (`layer.l`): if the layer has a mask
record, the mask is multiplied into alpha for good: `alpha * mask / 255`, integer
division.

- Outside of the mask rectangle the mask counts as **0**. The default color of the
  mask (0 or 255) is read and not used.
- The flag "mask disabled" is not looked at: a disabled mask is applied too.
- The mask data is taken from the **last** channel, not from the one with id -2.
- With the parameter flag (bit 4 of the mask flags) the fields for density and
  feather are read, in a way that is wrong for some combinations, and not used.
- Vector masks (`vmsk`, `vsms`) are not used.
- Masks of groups are not used.

**Advice:** use channel -2, honor the default color and the disabled flag, and skip
the mask record by its size. This gives what Photoshop shows; it differs from the
reference only where the reference is wrong.

### 1.5 Layer record and extra blocks

[C] `CLayerRecords.parseLayerRecords` (`layer.m$a`), `ACAdditionalLayerInfo.parse` (`layer.a.a$a`):

| Item | Use |
| --- | --- |
| Rectangle | Position and size on the canvas. |
| Blend key | Looked up in `ACBlend`, see 3.6. |
| Opacity 0..255 | Kept as `opacity255`, becomes the opacity of the first form. |
| Fill opacity (`iOpa`) | Parsed, not used. |
| Clipping byte | 1 = clipping. Kept as `isClipping`, **no other use**: the import does not make clipping masks (3.5). |
| Flags | Visible when bit 1 (value 2) is 0. |
| Name | `luni` if present, else the short name (Shift-JIS, padded to 4). `luni` is all bytes after the length field as UTF-16BE. The characters U+0000–U+001F and U+0080–U+009F are removed from both. |
| `lyid` | Layer id. As text: the 4 bytes as upper case hex with dashes, `00-00-00-A4` [S]; as number: 164. Without the block: no text, number -1. |
| `lsct` | 1 or 2 = group, 3 = end of a group, 0 = normal layer. |
| `tsly` | Transparency shapes layer: first byte not 0. True without the block. |
| Everything else | Read or skipped, no effect: layer effects, text, adjustment and fill blocks, `lclr` colors, locks, `knko`, `clbl`, `infx`. |

Without `lsct`: a name of `</Layer group>` or `</Layer set>` ends a group; a layer
with a block `lsdk` starts a group.

Block lengths are rounded up to even; for some keys to more. **Advice:** round to
even, then skip up to 3 bytes until the next `8BIM` or `8B64`.

### 1.6 The tree

[C] constructor of `CLayeredImage` with a `CPsdDocument`: layers are walked from the top one
to the bottom one.

- Group: a `CLayerGroup` is added to the current group and becomes the current one.
- End of group: back to the parent.
- Normal layer with width or height 0: **skipped** (log "skip layer … (transparent?)").
  Layers that store no pixels, like empty ones and adjustments, drop out here.
- Other layers become a `CLayer`. Text, shape and smart object layers are just their pixels.
- An error in one layer is printed and the next layer follows.

So children are listed **front to back**, like in the layers palette. [S] ren.

There are no rules for names: no marks for sketches, guides or ignored layers.
[C] `createPartsSource` always sets `isSketch` to false.

---

## 2. The objects of a project made from a PSD

Field names and values are those of the document (`main.xml`). *attr* means the
value is an attribute of the element, otherwise it is a child. Order as listed.
All of it is [S] in `ren` (5.3) and [C] where a class is named. "shared" means that
several places refer to the same object (`xs.ref`); identity matters where noted.

### 2.1 Prolog

Versions a new project without deformers and atlas needs [C: `setVersion` calls, S]:

```
CModelSource:15  CArtMeshSource:5  CPartSource:2  CPartForm:2
KeyformGridSource:1  CParameterGroup:4  CModelImage:3  CFloatColor:1
CLabelColor:0  SerializeFormatVersion:2
```

An atlas adds `com.live2d.cubism.doc.model.texture.textureAtlas.ModelImageEntry:2`.
Import lines: section 2.12.

### 2.2 Archive entries

[C] `CImageResource.serialize`, `CWritableImage.serialize`, `XmlWriter.writeFile`; [S]

| Entry name | Content | Tag | Method |
| --- | --- | --- | --- |
| `imageFileBuf.png` | pictures of layers, cached pictures, atlases | empty | 16 (stored) |
| `image.png` | icons | empty | 16 |
| `main.xml` | the document, last entry | `main_xml` | 33 |

- A name that is taken gets a number before the extension, counted per name:
  `imageFileBuf.png`, `imageFileBuf_0.png`, `imageFileBuf_1.png`, …
- Entries come in the order the objects are written.
- Pictures are PNG, 8 bits, RGBA, straight alpha.
- The header of the archive has no preview (format and color type 127).
- The document refers to an entry by name: `<file xs.n="…" path="image_3.png" />`.

### 2.3 CModelSource

[C] `CModelSource.serialize`:

| Field | New project |
| --- | --- |
| `isDefaultKeyformLocked` (attr) | `false` |
| `guid` `CModelGuid` | random |
| `name` `s` | file name of the PSD without extension |
| `editorEdition` `EditorEdition` | child `edition` `i`: a number for the edition of the program that saves; 15 in ren; 10 is the constant for "unknown" |
| `canvas` | 2.10 |
| `parameterSourceSet` | child `_sources`, 4.2 |
| `textureManager` | 2.4 |
| `useLegacyDrawOrder__testImpl` `b` | `false` |
| `drawableSourceSet` | child `_sources`: art meshes |
| `deformerSourceSet` | child `_sources`: empty; the root deformer is not stored |
| `affecterSourceSet` | child `_sources`: empty |
| `partSourceSet` | child `_sources`: root part first, then the others (3.3) |
| `physicsSettingsSourceSet` | `_sourceCubismPhysics` empty, `selectedCubismPhysics` null, `settingFPS` `i` 60 |
| `rootPart` | shared: the first one of `partSourceSet` |
| `parameterGroupSet` | child `_groups`: the root group only |
| `rootParameterGroup` | shared: the one of `parameterGroupSet` |
| `modelInfo` | 2.10 |
| `modelOptions` | empty `hash_map` |
| `_icon64`, `_icon32`, `_icon16` | `CImageIcon` with a rendering of the model, or null. The reference writes null itself when it has no graphics context [C `getIcon`]. |
| `gameMotionSet` | `gameMotions` and `gameMotionGroups` empty |
| `modelViewerSetting` | `trackCursorSettings` empty `array_list` (filled when the viewer is opened) |
| `guides` | `guidesModeling` empty |
| `targetVersionNo` `i` | `5030000` |
| `latestVersionOfLastModelerNo` `i` | `5030000` |
| `artPathBrushesSetting` | `brushes` empty |
| `randomPoseSetting` | 2.10 |
| `motionSyncSettingsSet` | `_settingSourceSetMotionSync` empty `linked_set` |

Empty lists are `<carray_list … count="0" />`. Empty maps are written with
`count="0" keyType="string"`. In a map whose keys are strings an entry is the value
with `xs.n` = key; otherwise there is an `entry` with `key` and `value`.

### 2.4 CTextureManager

[C] `CTextureManager`

| Field | New project |
| --- | --- |
| `textureList` `TextureImageGroup` | child `children` empty (legacy) |
| `_rawImages` | one `LayeredImageWrapper` per imported file |
| `_modelImageGroups` | one `CModelImageGroup` |
| `_textureAtlases` | empty |
| `isTextureInputModelImageMode` `b` | `true` |
| `previewReductionRatio` `i` | 1, 2, 4 or 8, see 4.4 |
| `artPathBrushUsingLayeredImageIds` | empty |

`LayeredImageWrapper`: `image` (the `CLayeredImage`, shared), `importedTimeMSec` `l` (now, ms
since 1970), `lastModifiedTimeMSec` `l` (time of the PSD file), `isReplaced` `b` false.

A project without an atlas is complete for the editor. The export leaves out meshes that are
not on an atlas, so the atlas is a separate step.

### 2.5 CLayeredImage, CLayerGroup, CLayer

[C] `CLayeredImage`, `ACLayerEntry`, `ACLayerGroup`, `CLayerGroup`, `CLayer`, `LayerSet`

`CLayeredImage` (shared):

| Field | Value |
| --- | --- |
| `name` | file name with extension |
| `memo` | empty |
| `width`, `height` `i` | size of the PSD |
| `psdFile` | `<file xs.n="psdFile">absolute path</file>`, the path is text here, not an attribute; null is allowed [S simple] |
| `description` | empty |
| `guid` `CLayeredImageGuid` (shared) | random |
| `psdBytes` | null |
| `psdFileLastModified` `l` | time of the file |
| `_rootLayer` | shared `CLayerGroup` |
| `layerSet` `LayerSet` | `_layeredImage` (back reference), `_layerEntryList`: root group, then all groups and layers front to back, a group before its content |
| `icon16`, `icon64` | null |

**Advice:** the path can carry a user name. Store the bare file name or null.

`CLayerGroup` → super `ACLayerGroup` → super `ACLayerEntry`; `CLayer` → super `ACImageLayer` → super
`ACLayerEntry`. `ACLayerEntry`:

| Field | Value |
| --- | --- |
| `name` | layer name; `root` for the root group |
| `memo` | empty |
| `isVisible`, `isClipping` `b` | from the layer record; root: true, false |
| `blend` | one object per blend class, shared, e.g. `<CBlend_Normal>` with child `<ACBlend xs.n="super" />`; `CBlend_NotSupported` also has `blendKey` |
| `guid` `CLayerGuid` | random |
| `group` | parent `CLayerGroup` (shared); null for the root |
| `opacity255` `i` | from the record; root 255 |
| `isTransparencyShapesLayer` `b` | from `tsly`, default true |
| `_optionOfIOption` | empty `hash_map` |
| `_layeredImage` | back reference (shared) |

`ACLayerGroup` adds `_children`; `CLayerGroup` adds `layerIdentifier` (null for the root).

`CLayer` (shared, **identity matters**: the editor compares it by reference) adds:

| Field | Value |
| --- | --- |
| `imageResource` | shared `CImageResource`, the picture of the layer |
| `boundsOnImageDoc` `CRect` | `x`, `y`, `width`, `height` `i` |
| `layerIdentifier` `CLayerIdentifier` | `layerName` `s`; `layerId` `s` like `00-00-00-A4` or null; `layerIdValue_testImpl` `i`, -1 without id |
| `icon16`, `icon64` `CImageIcon` | the picture fitted into 16 and 64 pixels |
| `layerInfo` | empty `linked_map` |
| `_optionOfIOption` | the **same** object as in `ACLayerEntry`, so it is shared, one per layer |

### 2.6 Pictures

`CImageResource` (shared): *attr* `width`, `height`, `type` = `INT_ARGB`, `imageFileBuf_size`
(bytes of the PNG), `previewFileBuf_size` = 0; child `imageFileBuf` `file`.

`CImageIcon`: child `image` `CWritableImage` with *attr* `width`, `height`, `type` `INT_ARGB` and child
`image` `file`. Icons are drawn at double size, centered with kept proportions, then
halved [C `CWritableImage.createFit`, `getThumbnail`].

One layer picture is one `CImageResource`. It is used by the layer, by the model image
(`_filteredImage`), by its cache and by the texture of the mesh, always as the same shared object,
so the PNG is stored once.

### 2.7 CModelImageGroup and CModelImage

[C] `CModelImageGroup`, `CModelImage`, `CEPsdImport_Import.addModelImages`

`CModelImageGroup` (shared): `memo` empty, `groupName` = PSD file name without extension,
`_linkedRawImageGuids` = [guid of the `CLayeredImage`], `_modelImages`.

There is one `CModelImage` per `CLayer`, front to back, hidden layers included:

| Field | Value |
| --- | --- |
| `modelImageVersion` (attr) | 0; counts up when the input changes |
| `guid` `CModelImageGuid` (shared) | random |
| `name` | layer name |
| `inputFilter` | `ModelImageFilterSet` (shared), 2.8 |
| `inputFilterEnv` | `ModelImageFilterEnv`, 2.8 |
| `_filteredImage` | the `CImageResource` of the layer (shared) |
| `icon16` | `CImageIcon` |
| `_materialLocalToCanvasTransform` `CAffine` | 1 0 x / 0 1 y, with x and y of the layer |
| `_group` | back reference |
| `linkedRawImageGuids` | [guid of the `CLayeredImage`] |
| `cachedImageManager` | below |
| `memo` | empty |

`CAffine` has the attributes `m00 m01 m02 m10 m11 m12`; `x' = m00 x + m01 y + m02`.

`CCachedImageManager`: `defaultCacheType` `CachedImageType` `v="SCALE_1"` (or 2, 4, 8: the preview
reduction), `rawImage` = the same `CImageResource`, `cachedImages`, `requiredMipmapLevel` 64.
`cachedImages` may be empty [S: all model images of simple, 83 of 84 of hiyori_free]; it is filled on
demand [C `CCachedImageManager.getCachedImage`]. If written, per entry `CCachedImage`:
`_cachedImageResource`, `isSharedImage`, `rawImageSize` `CSize`, `reductionRatio` r, `mipmapLevel` 64/r,
`hasMargin` false, `isCleaned` false, `transformRawImageToCachedImage`.

- r = 1: the picture itself (`isSharedImage` true), transform = scale(w / pad(w), h / pad(h)),
  pad(n) = n rounded up to a multiple of 64.
- r > 1: a smaller picture, size pad(ceil(n / r)) with multiples of 64/r, transform = scale(1/r).

### 2.8 The filter of a model image

[C] `CEPsdImport_Import.createRawImageToModelImageFilter`, `CLayerSelectorFilterDef`,
`CImageLayerFilterDef`, `ModelImageFilterEnv`; [S] ren.

Meaning: filter 0 picks, from a map "imported PSD → layer", the entry of the current PSD;
filter 1 returns the picture of that layer and the transform translate(x, y) · affine of the entry.

Ids are `FilterValueId` elements with attribute `idstr`, shared; equal content counts, not identity.

`ModelImageFilterSet` → super `FilterSet`:

- `filterMap` `linked_map`: `FilterInstanceId` `filter0` → instance 0, `filter1` → instance 1.
- `_externalInputs` `linked_map`: id → `EnvConnection` (`_envValueDef`, `filter`, `filterValueDef`)
  - `mi_input_layerInputData` → value of the environment, instance 0, `ilf_inputLayerData`
  - `mi_currentImageGuid` → value of the environment, instance 0, `ilf_currentImageGuid`
- `_externalOutputs` `linked_map`:
  - `mi_output_image` → instance 1, `ilf_outputImageRes`
  - `mi_output_transform` → instance 1, `ilf_outputTransform`

`FilterInstance` (shared):

| Field | Instance 0 | Instance 1 |
| --- | --- | --- |
| `filterName` (attr) | `CLayerSelector` | `CLayerFilter` |
| `filterDefGuid` `StaticFilterDefGuid` | `5e9fe1ea-0ec3-4d68-a5fa-018fc7abe301` | `4083cd1f-40ba-4eda-8400-379019d55ed8` |
| `filterDef` | null | null |
| `filterId` | `filter0` | `filter1` |
| `inputConnectors` `hash_map` | `ilf_inputLayerData` → `EnvValueConnector` (super `AValueConnector`, `envValueId` `mi_input_layerInputData`); `ilf_currentImageGuid` → `EnvValueConnector` (`mi_currentImageGuid`) | `ilf_inputLayer` → the connector X |
| `outputConnectors` | `ilf_outputLayerData` → the connector X | empty |
| `ownerFilterSet` | the filter set | the filter set |

X is one shared `FilterOutputValueConnector`: super `AValueConnector`, `instance` = instance 0, `id` =
`ilf_outputLayerData`, `valueDef`.

A value definition is a `FilterValue`: `name` `s`, `id`, `defaultValueInitializer` null. The names are only
labels in the language of the editor. (`ilf_inputLayer` appears only as an id, its definition is not
stored.) English labels:

| Id | Label |
| --- | --- |
| `mi_input_layerInputData` | Import Layer |
| `mi_currentImageGuid` | Current GUID |
| `mi_output_image` | Output image |
| `mi_output_transform` | LayerToCanvas変換 (not translated) |
| `ilf_inputLayerData` | Import Layer selection |
| `ilf_currentImageGuid` | GUID of Selected Source Image |
| `ilf_outputLayerData` | Select Layer |
| `ilf_outputImageRes` | Output Image (Resource Format) |
| `ilf_outputTransform` | LayerToCanvas変換 (not translated) |

`ModelImageFilterEnv` → super `FilterEnv`: `parentEnv` null, `envValues` `hash_map` with two entries, key = id,
value = `EnvValueSet` (`id`, `value`, `updateTimeMs` `l`):

- `mi_currentImageGuid`: value = the `CLayeredImageGuid`
- `mi_input_layerInputData`: value = `CLayerSelectorMap` with `_imageToLayerInput` `linked_map`:
  `CLayeredImageGuid` → `array_list` with exactly one `CLayerInputData`: `layer` (the shared `CLayer`),
  `affine` identity, `clippingOnTexturePx` null.

More than one layer per entry is an error in the reference.

### 2.9 CArtMeshSource, CPartSource

`CArtMeshSource` → super `ACDrawableSource` → super `ACParameterControllableSource`.
[C] `CEPsdImport_Import.createArtMesh`

`ACParameterControllableSource`:

| Field | Mesh | Part |
| --- | --- | --- |
| `localName` | layer name | group name |
| `isVisible` | visibility of the layer | 3.4 |
| `isLocked` | false | false |
| `parentGuid` `CPartGuid` | the part | the parent part; null for the root |
| `keyformGridSource` | one form, no parameters (below) | same |
| `keyformMorphTargetSet` `KeyFormMorphTargetSet` | `_morphTargets` empty; `blendWeightConstraintSet` `MorphTargetBlendWeightConstraintSet` with `_constraints` empty | same |
| `_extensions` | 3, below | empty |
| `internalColor_direct_argb` | null | null |
| `labelColor` `CLabelColor` | attr `customizedColorInt` -1; `labelType` `UNDEFINED` | same |

`KeyformGridSource`: `keyformsOnGrid` `array_list` with one `KeyformOnGrid`: `accessKey`
`KeyformGridAccessKey` with `_keyOnParameterList` empty `array_list`, `keyformGuid` = the form (shared);
`keyformBindings` empty `array_list`.

`ACDrawableSource`: `id` `CDrawableId` (attr `idstr`), `guid` `CDrawableGuid`, `targetDeformerGuid`
`71fae776-e218-4aee-873e-78e8ac0cb48a` (root deformer), `clipGuidList` empty, `invertClippingMask` false, `icon32`,
`icon16`.

`CArtMeshSource`: `indices` `int-array`, `keyforms` (1), `positions` and `uvs` `float-array`, `texture`,
`colorComposition` (3.6), `culling` false, `textureState` `MODEL_IMAGE`, `userData` empty, `alphaComposition` `OVER`.
Values of the mesh: 3.7.

`CArtMeshForm` → super `ACDrawableForm` → super `ACForm`:

- `ACForm`: `guid` `CFormGuid` (shared), `isAnimatedForm` false, `isLocalAnimatedForm` false, `_source` (the mesh),
  `name` null, `notes` empty.
- `ACDrawableForm`: `drawOrder` `i` 500, `opacity` `f` = opacity255 / 255, `multiplyColor` `CFloatColor` 1 1 1 1,
  `screenColor` 0 0 0 1 (attributes `red green blue alpha`), `coordType` `CoordType` with `coordName` `Canvas`.
- `positions`: a copy of the positions of the mesh.

Extensions, in this order, each with super `ACExtension` (`guid` `CExtensionGuid`, `_owner` = the mesh):

1. `CEditableMeshExtension`: `editableMesh` `GEditableMesh2` (3.7), `isLocked` false.
2. `CTextureInputExtension` (shared): `_textureInputs` with one `CTextureInput_ModelImage` (shared):
   super `ACTextureInput` (`optionalTransformOnCanvas` identity, `_owner` = this extension), `_modelImageGuid`;
   `currentTextureInputData` = the same input. A mesh on an atlas later gets a second input,
   `CTextureInput_TextureAtlasRegion`.
3. `CMeshGeneratorExtension`: `meshGenerateSetting` `MeshGenerateSetting`: `polygonOuterDensity` 100, `polygonInnerDensity` 100,
   `polygonMargin` 20, `polygonInnerMargin` 20, `polygonMinMargin` 5, `polygonMinBoundsPt` 5, `thresholdAlpha` 0 (all `i`).
   Only settings; no mesh is generated at import.

`texture` `GTexture2D` (shared) → super `GTexture`: `name` = name of the model image, `wrapMode` `CLAMP_TO_BORDER`,
`filterMode` `FilterMode` (`owner` = the texture, `minFilter` `LINEAR_MIPMAP_LINEAR`, `magFilter` `LINEAR`), `guid`
`GTextureGuid`, `anisotropy` `ON`. Then `srcImageResource` (the cached picture; with r = 1 the picture of the layer),
`transformImageResource01toLogical01` = scale(w / (r · cw), h / (r · ch)), where cw, ch are the padded sizes of 2.7,
`mipmapLevel` 64/r, `isPremultiplied` true.

`CPartSource` [C] `CEPsdImport_Import.createPartsSource`, `CPartSource.serialize`: `guid` (shared), `id` `CPartId`,
`keyforms` (1), `enableDrawOrderGroup` false, `defaultOrder_forEditor` 500, `isSketch` false, `partsEditColor` `<CColor />`
(a color is never written, so it is always empty), `_childGuids`, `useOffscreen` false, `clipGuidList` empty,
`invertClippingMask` false, `colorComposition` `NORMAL`, `alphaComposition` `OVER`.

`CPartForm`: super `ACForm` as above; `drawOrder` 500, `opacity` 1.0, `multiplyColor` 1 1 1 1, `screenColor` 0 0 0 1.

### 2.10 Small settings

- `CImageCanvas`: `pixelWidth`, `pixelHeight` = size of the PSD, `background` `<CColor />`.
- `CModelInfo`: `pixelsPerUnit` 1.0, `originInPixels` `CPoint` 0, 0, `_effectParameterGroups` `CEffectParameterGroups` with
  `_parameterGroups` empty map. Blinking and lip sync are not set up.
- `CRandomPoseSettingManager`: `_settings` `array_list` with one `CRandomPoseSetting`: `parameters.keys` (all `CParameterId`),
  `parameters.values` (`CRandomPoseParamData`, `isEnable` true), `groups.keys` (`CParameterGroupId`), `groups.values`
  (`CRandomPoseGroupData`, `isExpand` true). [C] `RandomPoseSettingUtils.updateSetting` completes it when a project is set
  up, so the four lists may be empty.

### 2.11 Minimal inventory for one layer

A PSD with one layer on the top level:

| Count | Object |
| ---: | --- |
| 1 | `CModelSource` with the settings of 2.3 and 2.10 |
| 27 | `CParameterSource`, all in the root group (4.2) |
| 1 | `CParameterGroup` (root) |
| 1 | `CPartSource` (root) with `CPartForm`, grid, morph target set, label color |
| 1 | `CTextureManager`, `LayeredImageWrapper`, `CLayeredImage` with guid, `LayerSet` |
| 1 | `CLayerGroup` (`root`) |
| 1 | `CLayer`, `CLayerIdentifier`, `CRect`, 1 blend object |
| 1 | `CImageResource` (PNG of the layer) |
| 1 | `CModelImageGroup` |
| 1 | `CModelImage` with guid, `CCachedImageManager`, `ModelImageFilterEnv`, `CLayerSelectorMap`, `CLayerInputData` |
| 1 | `ModelImageFilterSet`, 2 `FilterInstance`, 2 `FilterInstanceId`, 2 `EnvValueConnector`, 1 `FilterOutputValueConnector`, 4 `EnvConnection`, 10 `FilterValueId`, 9 `FilterValue` |
| 1 | `CArtMeshSource`, `CArtMeshForm`, `CDrawableGuid`, `CFormGuid`, grid, 3 extensions, `GEditableMesh2`, `CTextureInput_ModelImage`, `GTexture2D`, `CoordType` `Canvas` and `Basic Coord` |
| 6 | icons: layer 16 and 64, model image 16, mesh 32 and 16 (and 3 of the model) |

Objects met more than once, which go to `<shared>`: `CLayeredImage` and its guid, both `CLayerGroup`/`CLayer`, the layer's
option map, `CImageResource`, `CModelImageGroup`, `CModelImageGuid`, filter set, instances, their ids, connector X, repeated
`FilterValueId`, `CArtMeshSource`, `CDrawableGuid`, `CTextureInputExtension`, `CTextureInput_ModelImage`, `GTexture2D`, every
`CFormGuid`, every part and its guid, root `CParameterGroup`, its guid and id, every `CParameterGuid`.

Several layers in one import share further objects: value definitions, value ids, filter guids, connector names. In a
project that was loaded and saved they are split into copies [S], so sharing them is optional.

### 2.12 Classes for the import lines

```
com.live2d.cubism.doc.model.CModelSource, .CModelInfo, .CEffectParameterGroups, .CLabelColor, .CLabelColorType,
  .ACParameterControllableSource, .ACForm
…model.options.edition.EditorEdition
…model.param.CParameterSource, .CParameterSource$Type, .CParameterSourceSet, .group.CParameterGroup, .group.CParameterGroupSet
…model.id.CParameterId, .CParameterGroupId, .CPartId, .CDrawableId
…model.parts.CPartSource, .CPartForm, .CPartSourceSet
…model.drawable.ACDrawableSource, .ACDrawableForm, .CDrawableSourceSet, .ColorComposition, .AlphaComposition, .TextureState,
  .artMesh.CArtMeshSource, .artMesh.CArtMeshForm
…model.texture.CTextureManager, .TextureImageGroup, .LayeredImageWrapper, .modelImage.CModelImage, .modelImage.CModelImageGroup
…model.extension.textureInput.CTextureInputExtension, .ACTextureInput, .CTextureInput_ModelImage,
  .inputFilter.{CLayerInputData, CLayerSelectorMap, ModelImageFilterEnv, ModelImageFilterSet}
com.live2d.cubism.doc.resources.{CLayeredImage, LayerSet, CLayer, CLayerGroup, ACImageLayer, ACLayerEntry, ACLayerGroup, CLayerIdentifier}
com.live2d.graphics.{CImageCanvas, CImageResource, CWritableImage}
com.live2d.graphics.cachedImage.{CCachedImageManager, CCachedImage, CachedImageType}
com.live2d.graphics.filter.{FilterEnv, FilterEnv$EnvValueSet, FilterSet, FilterSet$EnvConnection, FilterValue, AValueConnector,
  concreteConnector.EnvValueConnector, concreteConnector.FilterOutputValueConnector, filterInstance.FilterInstance,
  id.FilterInstanceId, id.FilterValueId}
com.live2d.graphics.psd.blend.{ACBlend, CBlend_…}
com.live2d.graphics3d.editableMesh.GEditableMesh2
com.live2d.graphics3d.texture.{GTexture, GTexture$FilterMode, GTexture2D, Anisotropy, MagFilter, MinFilter, WrapMode}
com.live2d.type.{CAffine, CColor, CFloatColor, CImageIcon, CPoint, CRect, CSize, C…Guid, GEditableMeshGuid, GTextureGuid, StaticFilterDefGuid}
```

The full names of the remaining classes (extensions, interpolator, morph targets, random poses, physics, guides, viewer, brushes,
motion sync, `CoordType`) are best copied from the import lines of `ren_t01`, which uses all of them.

---

## 3. From layers to parts and meshes

[C] all in `CEPsdImport_Import` (process.psd), methods `importPsd`, `setupModelFromPsd`, `addModelImages`, `createArtMesh`,
`createPartsSource`.

### 3.1 Steps

1. New project: `CModelSource` (name = file name without extension), preview ratio (4.4), default parameters (4.2).
2. Set of used ids: ids of all parameters, parameter groups, parts, deformers, meshes, glues, aliases and brushes, **one
   common set** of strings [C `CModelSource.setupIdMap`, `IdMap_UniqueString`].
3. Model image group, then the wrapper with the PSD.
4. Model images for all layers, front to back.
5. Objects for the tree, front to back, a group before its content.
6. Everything on the top level goes to the root part, appended in order. Layers outside of groups go **directly into the
   root part** (constant `PSD_IMPORT_TOP_LAYER_AVAILABLE` is true; the other way, one part per layer, is not in use).
7. Canvas = size of the PSD.

### 3.2 Names and ids

- `localName` is the layer or group name, unchanged.
- A valid id [C `Cubism30IdValidator`]: only `0-9 a-z A-Z _ @`, not starting with a digit, at most 63 characters.
- Part: base = the group name if it is valid, else `Part`.
- Mesh: base = the layer name if it has only ASCII characters, else `ArtMesh`.
- Then a free id is searched [C `AIdMap.createFreeId`]:
  1. The base itself, if it is valid and not used.
  2. The base is split into a stem and the digits at its end. Without digits the count starts at 2, else at that number.
     Count up until `stem + number` is not used; leading zeros stay (`a09` → `a10`, `a99` → `a100`). Taken if valid.
  3. `ArtMesh`, `ArtMesh0`, `ArtMesh1`, … the first free one; for parts `id`, `id0`, `id1`, … (parts only get here when the
     number makes the id too long).

So: names in Japanese give `ArtMesh`, `ArtMesh2`, `ArtMesh3`, … and `Part`, `Part2`, …; names like `Front Hair` (ASCII, not
valid) go through step 3 and give `ArtMesh`, `ArtMesh0`, `ArtMesh1`, …; `eye` twice gives `eye`, `eye2`. Ids are given in the
order of step 5 (group, then its content).

### 3.3 Order

- `_childGuids` of a part: front to back, the order of the layers. [S] ren.
- Order in the source sets [C `CPartSource.addChild`, `addPartChild`]: an object enters its set when it is put into its parent, and
  that happens after the whole content of the parent was made. So the content of inner groups comes before the outer groups:

  ```
  build(group):  items = [make(child) for child in group]      -- recursive
                 for item in items: append to part, append to its set
  ```

  Example: root with group A (a1, group B (b1), a2) and layer c gives parts `root, B, A` and meshes `b1, a1, a2, c`.
- Every draw order is 500 and parts are no draw order groups. What is in front follows from the order of the parts.

### 3.4 Groups

- A group becomes a part, nested like in the PSD.
- A group that has entries but no mesh below it (all skipped) makes no part. A group with no entry at all makes an empty part.
- `isVisible` of the part: false if the group is hidden **or its opacity is 0**. Other opacities of groups are lost.
- Blend mode, clipping, mask and pass-through of a group are lost.

**Advice:** 5.3 could keep opacity and blend mode of a group with `useOffscreen`. If we do that, make it an option.

### 3.5 What layers keep

| Layer | Mesh |
| --- | --- |
| hidden | the mesh is made, `isVisible` false |
| opacity | `opacity` of the form = opacity255 / 255 as float |
| blend mode | `colorComposition` |
| clipping to the layer below | **nothing**, `clipGuidList` stays empty |
| layer mask | already in the picture |

**Advice:** clipping is the one thing users expect. An option could fill `clipGuidList` with the guid of the next layer below that
does not clip (all parts of a group if that is a group).

### 3.6 Blend modes

[C] `convertToCubismColorComposition`. Left the key in the PSD and its class; middle for target version 5.3 and later; right for
earlier targets and for the menu choice "Blend mode before 5.3".

| Key | Class `CBlend_…` | 5.3 | before |
| --- | --- | --- | --- |
| `norm` | `Normal` | `NORMAL` | `NORMAL` |
| `lddg` | `LinearDodge` | `ADD_R2_TSL`; `ADD_R2` when `tsly` is 0 | `ADD` |
| `mul ` | `Multiply` | `MULTIPLY_R2` | `MULTIPLY` |
| `dark` | `Darken` | `DARKEN` | `NORMAL` |
| `idiv` | `ColorBurn` | `COLORBURN_TSL` | `NORMAL` |
| `lbrn` | `LinearBurn` | `LINEARBURN_TSL` | `NORMAL` |
| `lite` | `Lighten` | `LIGHTEN` | `NORMAL` |
| `scrn` | `Screen` | `SCREEN` | `NORMAL` |
| `div ` | `ColorDodge` | `COLORDODGE_TSL` | `NORMAL` |
| `over` | `Overray` (sic) | `OVERLAY` | `NORMAL` |
| `sLit` | `SoftLight` | `SOFTLIGHT` | `NORMAL` |
| `hLit` | `HardLight` | `HARDLIGHT` | `NORMAL` |
| `lLit` | `LinearLight` | `LINEARLIGHT_TSL` | `NORMAL` |
| `hue ` | `Hue` | `HSL_HUE` | `NORMAL` |
| `colr` | `Color` | `HSL_COLOR` | `NORMAL` |

`NORMAL` with a log line in both: `diss` Dissolve, `dkCl` DarkerColor, `lgCl` LighterColor, `vLit` VividLight, `pLit` PinLight, `hMix`
HardMix, `diff` Difference, `smud` Exclusion, `fsub` Subtract, `fdiv` Divide, `sat ` Saturation, `lum ` Luminosity. The layer still keeps its
own `CBlend_…` class. Any other key, also `pass` of groups, is `CBlend_NotSupported` with `blendKey` = the key.

`alphaComposition` is always `OVER`.

[S] ren: a linear dodge layer with `tsly` 0 has a mesh with `ADD_R2`, a color layer one with `HSL_COLOR`.

When layers are added to an existing model, its `targetVersionNo` decides; 5030000 and more takes the middle column.

### 3.7 The first mesh

[C] `GEditableMesh2.addRectPointsAndEdges`, `CTextureInputExtension.updateArtMeshSourceUvs`

With the rectangle x0, y0, x1 = x0 + w, y1 = y0 + h of the layer on the canvas and the margin m = **1.0** pixel (setting
`PsdImportSetting.margin`):

```
0: (x1 + m, y0 - m)    1: (x0 - m, y0 - m)
2: (x1 + m, y1 + m)    3: (x0 - m, y1 + m)
```

- `positions`, `point` and the positions of the form: these four points, x and y in turns, canvas pixels, y down.
  [M] ren `ArtMesh`: `5201 1431 -1 1431 5201 7702 -1 7702` for a layer from (0, 1432) to (5200, 7701); the same for all four
  rectangles of ren that were made by an import and not moved.
- `indices`: `1 0 2 2 3 1` [S, most rectangles of all samples]; twice the second triangle is written `1 2 3`. Two squares have
  `0 2 3 0 3 1`, the other diagonal. The choice is made by the triangulation; all have the same orientation.
- `GEditableMesh2`: attr `nextPointUid` 4, `useDelaunayTriangulation` true; `pointPriority` `byte-array` `10 10 10 10`; `edge`
  `short-array` `0 1 0 2 1 3 2 3 1 2` (the last pair is the diagonal); `edgePriority` `30 30 30 30 10` (30 = normal, 10 = made by
  the triangulation); `pointUid` `int-array` `0 1 2 3`; `meshGuid` `GEditableMeshGuid` random; `coordType` with `coordName` `Basic Coord`.
- `uvs`, for the padded sizes cw, ch and the reduction r of 2.7:

  ```
  u = (px - x0) / (r * cw)      cw = roundup(ceil(w / r), 64 / r)
  v = (py - y0) / (r * ch)      ch = roundup(ceil(h / r), 64 / r)
  ```

  In general `px - x0` stands for the inverse of `optionalTransformOnCanvas`, then the inverse of the layer transform. The margin makes
  the values slightly negative. [M] equal to all 201 meshes of ren (r = 2) within 2e-6, and to the 2 meshes of hiyori_pro that use model
  images (r = 1). One mesh of hiyori_free does not follow it (not looked into).
- The mesh is not clipped to the canvas.

---

## 4. Defaults of a new project

### 4.1 General

| Item | Value |
| --- | --- |
| Canvas | size of the PSD |
| `pixelsPerUnit` in `CModelInfo` | 1.0. The export has its own value in `modelOptions`, which is missing until the first export. |
| Root part | id `__RootPart__`, guid `6559ef49-287d-4b5d-a05c-e251af81b47f`, name `Root Part`, visible, order 500, no parent |
| Root deformer | only the guid `71fae776-e218-4aee-873e-78e8ac0cb48a`, id `__RootDeformer__`, never stored as an object |
| Root parameter group | id `ParamGroupRoot`, guid `e9fe6eff-953b-4ce2-be7c-4a7c3913686b`, name `Root Parameter Group`, `description` empty, `folderIsOpened` false, `parentGroupGuid` null, `labelColor` undefined |
| Target version | 5030000, for both version numbers |

[C] `CModelSource`, `CPartGuid`, `CDeformerGuid`, `CParameterGroupGuid`; guids also [S].

### 4.2 Parameters

[C] `CParameterSourceSet.setupDefaultParameterSet`. All 27 are direct children of the root group, in this order. There are no
other groups.

`CParameterSource`: `decimalPlaces` 3, `guid` random, `snapEpsilon` 0.001, `minValue`, `maxValue`, `defaultValue`, `isRepeat` false,
`id`, `paramType` `Type` `NORMAL`, `name`, `description`, `combined` false, `parentGroupGuid` = root group.

Names and descriptions are in the language of the editor; here in English:

| Id | Name | Min | Max | Default | Description |
| --- | --- | ---: | ---: | ---: | --- |
| `ParamAngleX` | Angle X | -30 | 30 | 0 | + causes it to face right side of screen |
| `ParamAngleY` | Angle Y | -30 | 30 | 0 | + causes it to face upper side of screen |
| `ParamAngleZ` | Angle Z | -30 | 30 | 0 | + causes it to face right side of screen |
| `ParamEyeLOpen` | EyeL Open | 0 | 1 | 1 | + causes eye to open |
| `ParamEyeLSmile` | EyeL Smile | 0 | 1 | 0 | + causes smiley eye |
| `ParamEyeROpen` | EyeR Open | 0 | 1 | 1 | + causes eye to open |
| `ParamEyeRSmile` | EyeR Smile | 0 | 1 | 0 | + causes smiley eye |
| `ParamEyeBallX` | Eyeball X | -1 | 1 | 0 | + causes it to look right |
| `ParamEyeBallY` | Eyeball Y | -1 | 1 | 0 | + causes it to look up |
| `ParamBrowLY` | BrowL Y | -1 | 1 | 0 | + raises eyebrow |
| `ParamBrowRY` | BrowR Y | -1 | 1 | 0 | + raises eyebrow |
| `ParamBrowLX` | BrowL X | -1 | 1 | 0 | - moves eyebrow to create frown |
| `ParamBrowRX` | BrowR X | -1 | 1 | 0 | - moves eyebrow to create frown |
| `ParamBrowLAngle` | BrowL Angle | -1 | 1 | 0 | - moves/deforms eyebrow to create scowl |
| `ParamBrowRAngle` | BrowR Angle | -1 | 1 | 0 | - moves/deforms eyebrow to create scowl |
| `ParamBrowLForm` | BrowL Form | -1 | 1 | 0 | - moves/deforms eyebrow to create scowl |
| `ParamBrowRForm` | BrowR Form | -1 | 1 | 0 | - moves/deforms eyebrow to create scowl |
| `ParamMouthForm` | Mouth Form | -1 | 1 | 0 | + causes smiling mouth, - causes scowling mouth |
| `ParamMouthOpenY` | Mouth Open | 0 | 1 | 0 | + causes mouth to open |
| `ParamCheek` | Cheek | 0 | 1 | 0 | + causes blush |
| `ParamBodyAngleX` | Body X | -10 | 10 | 0 | + causes it to face right side of screen |
| `ParamBodyAngleY` | Body Y | -10 | 10 | 0 | + causes moving it up on the screen |
| `ParamBodyAngleZ` | Body Z | -10 | 10 | 0 | + causes tilting it to the right of the screen |
| `ParamBreath` | Breath | 0 | 1 | 0 | + causes taking a breath |
| `ParamHairFront` | Hair Move Front | -1 | 1 | 0 | + causes it to move to the right side of the screen |
| `ParamHairSide` | Hair Move Side | -1 | 1 | 0 | + causes it to move to the right side of the screen |
| `ParamHairBack` | Hair Move Back | -1 | 1 | 0 | + causes it to move to the right side of the screen |

These names are taken for ids too: a layer called `ParamCheek` gives the mesh `ParamCheek2`.

### 4.3 New model without a PSD

[C] `CModelSource.createEmptyModel` or `createNewModel` (the two differ only in the default parts and parameters), `CPartSourceSet.setupDefaultPartSet`. Not used for a PSD. Name
`Untitled Model`, the same parameters, and 15 empty parts in the root (id, name, default order): `PartRough` Rough Design 500,
`PartFace` Face 500, `PartEye` Eye 600, `PartEyeBall` Eyeball 600, `PartBrow` Brows 600, `PartMouth` Mouth 600, `PartNose` Nose 600,
`PartEar` Ear 500, `PartHairFront` Bangs 700, `PartHairSide` Hair Side 500, `PartHairBack` Hair Back 300, `PartNeck` Neck 400,
`PartBody` Body 400, `PartBackground` Background 0, `PartSketch` [ Guide Image] 1000 with `isSketch` true. Canvas sizes are 16 to 30000.

### 4.4 Preview reduction

[C] `ModelingUiUtils.selectPreviewSize`: bytes = sum of w · h · 4 over all layers. Below 200 MiB (209,715,200): 1, without
asking. Otherwise the user chooses 1, 2, 4 or 8; suggested is the smallest r with bytes / r² below the limit, or 8. Cancel gives 1.
It changes only what the editor shows. **Advice:** always write 1; the pictures of the layers are complete either way.

---

## 5. Importing again

[C] `CEPsdImport_Gui` (`process.psd.a`), `CEPsdImport_Reimport` (`process.psd.i`).

### 5.1 Choices

First list, "Model settings / Select an action or a model to integrate PSD":

- `< Create new model from PSD file >`
- `< Create new model from PSD file (Blend mode before 5.3) >`: old blend modes (3.6); the target version still is 5.3
- every open model

For an open model a second list, "Re-import settings / Select an action or an existing PSD file to replace"; more than one line can
be selected:

- `< Add all layers as new ArtMesh >`
- `< Register PSD file without adding ArtMeshes >`
- `Replace [ name ] (date Update)` for each PSD of the model, newest first; replaced ones are marked "# Replacement completed #".
  PSDs that belong to brushes are not listed.

If "Register" is among the selected lines it wins, then "Add all".

There is no choice about how layers are matched or what happens to layers that are gone.

### 5.2 Register

Only a new `LayeredImageWrapper` at the end of `_rawImages`.

### 5.3 Add all layers

1. New wrapper as above.
2. Group for model images: the first one linked to the new guid, which is never the case, so a new one named like the file.
3. Everything of section 3 for the PSD, but in one new part. Its name is that of the `CLayeredImage` (file name with extension), its
   id follows 3.2, and it is put **first** in the root part (in front of all).

The canvas does not change.

### 5.4 Replace

1. New wrapper at the end of `_rawImages`. The selected old ones get `isReplaced` true. They are **not removed**, nor are their layers
   and pictures.
2. Pairs of old and new layers are found (5.5). Only `CLayer` counts, no groups.
3. For every model image of the model that has an entry for one of the selected PSDs (the first of them in the order of the list) and
   whose layer has a partner:
   - `_imageToLayerInput` gets a second entry: guid of the new PSD → [`CLayerInputData`(new layer, copy of the old `affine`, null)];
   - `mi_currentImageGuid` becomes the new guid;
   - `_filteredImage`, icon, transform and cache are made again; `modelImageVersion` goes up by 1.
4. New layers without a partner are added like in 5.3, into one new part at the front of the root part, named
   `<file name> (Corresponding layer not found)`. Their model images go into the group that belongs to the old PSD (first group linked
   to a selected PSD, else a new one). No part is made when every layer has a partner, unless the PSD has groups without entries.
5. `linkedRawImageGuids` of all model images and `_linkedRawImageGuids` of all groups are set to the keys that are in use.
6. The model is switched to show model images (`isTextureInputModelImageMode` true, `textureState` and texture of each mesh), `uvs` are
   calculated again (3.7), atlases are drawn again, icons are made again.

What stays as it was:

- meshes: positions, forms, points, id, name, blend mode, opacity, visibility, order, parts. Only `uvs` and the picture change. If a
  layer grew, the mesh does not grow with it;
- names of model images;
- old layers without a partner: their model image keeps the old PSD as current one, their meshes stay;
- the canvas, also if the PSD has another size. Layers keep their distance to the upper left corner;
- atlas places: an entry keeps its transform atlas → canvas, and the new picture is drawn at its place on the canvas. A picture that
  grew can cover its neighbours.

### 5.5 Finding partners

Score of a pair = area of the intersection of both rectangles / area of the rectangle around both. A pair needs a score above
0.1 (`MIN_INTERSECTION`). A perfect fit is a score of at least 0.95 (`PERFECT_FIT_LEVEL`).

Old layers are all layers of all selected PSDs. Two lists of pairs are made, one entry of the new PSD after the other:

```
by id:    if the layer has an id and old layers have it:
              a pair with each of them that has a score above 0.1; done with this layer
          else by the name: the only old layer with this name, or the one with the best score; above 0.1

by name:  if old layers have this name:
              exactly one: a pair if above 0.1; done with this layer
              several: the best one if above 0.1; done with this layer when it is
          then by the id, like above
```

Names are the names in `CLayerIdentifier`, compared exactly, without the path of groups. Ids are the text form.

Which list is used: the share of perfect fits among the pairs of a list is calculated. Of the lists with a share above 0.5 the one with
the highest share wins; if there is none, the one with the highest mean score. Equal values: by id.

Quirks:

- The area of the intersection is width · height. For rectangles that are apart in both directions both are negative, the product is
  positive, and the pair gets a score. **Advice:** clamp at 0.
- If two new layers match the same old one, the last one is used. The other counts as matched, so it is neither used nor added.
  **Advice:** add it.
- A mean of no pairs is not a number and compares as the highest value, so an empty id list can win over a filled name list.
  **Advice:** treat it as 0.

### 5.6 What `l2d import --into` does differently

- The three quirks of 5.5 are repaired as advised.
- All files that the same model image has shown count as states of one picture. A new file is compared with the layers of all of
  them, so a layer that was gone for a while finds its mesh again. The state it shows now goes first. A file name is needed only
  when a project has several pictures.
- Meshes with a new picture keep using their atlas, which is drawn again. New layers get meshes, and an atlas of their own if the
  project has one.
- An atlas with a locked picture is left alone.

Checked with a sample drawing of 80 layers in other colors, one layer renamed and one added: 79 layers found (the file had no
layer ids, so the renamed one counts as new), all positions unchanged, and the reference's own classes open the result without a
complaint. With two pictures in one project only the one that changes gets new pictures (`crates/edit/tests/reimport.rs`).

### 5.7 Notes about torn layers

The reference has nothing like it. `l2d import` looks at the pictures of new meshes (`crates/edit/src/torn.rs`) and notes

- *specks*: pieces of less than 100 pixels and less than a thousandth of the largest piece (alpha of 8 or more, corners touch);
- *torn pieces*: pieces of 24 pixels or more that are on their own at alpha 128, but hang together at alpha 8. Layers that are
  faint nearly everywhere, like a blush, are left out.

These limits are our own choice. *Measured: four sample projects (379 meshes) have 14 specks and no torn piece; another program
counts the same (13, one picture is used twice). The two examples of this repository have neither.*
A strand that fades out until nothing is left is not found.

---

## 6. Open

- [?] Whether the reference loads a project with null icons on layers, model images and meshes. The code makes missing icons of model
  images and meshes itself and checks for null at layers; not tried.
- [?] `edition` in `EditorEdition`: nothing that depends on it when loading was looked for.
- [?] The rule for the diagonal of the first rectangle and the order of its triangles. Seen in samples only, see 3.7. It has no effect
  on the picture.
- [?] `hiyori_free` has one mesh with a model image whose `uvs` do not follow 3.7. Older format.
- [?] 16-bit files: the parser has parts for them (zip, `Lr16`), without undoing the prediction. Not reachable from the import.
- [?] Order of entries inside `hash_map`; the reader does not need one, so it was not worked out.
- [?] The exact texts of errors for other color modes; the English table has no line for it.
- Not covered: importing PNG files (one layer, same objects, `layerId` null), and how the reference makes a PSD from a project.
  `l2d psd` writes one in its own way: one layer per mesh, in the pose that is asked for.
