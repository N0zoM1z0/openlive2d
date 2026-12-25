//! New objects as text, in the layout of version 5.3. Names in `xs.ref` stand
//! for objects that exist already.

/// Fields all objects start with, in the layout of version 5.3.
pub(crate) fn base(name: &str) -> String {
    format!(
        r#"<ACParameterControllableSource xs.n="super">
<s xs.n="localName">{}</s><b xs.n="isVisible">true</b><b xs.n="isLocked">false</b>
<null xs.n="parentGuid" />
<KeyformGridSource xs.n="keyformGridSource">
<array_list xs.n="keyformsOnGrid" count="1"><KeyformOnGrid>
<KeyformGridAccessKey xs.n="accessKey"><array_list xs.n="_keyOnParameterList" count="0" />
</KeyformGridAccessKey><CFormGuid xs.n="keyformGuid" xs.ref="form" />
</KeyformOnGrid></array_list>
<array_list xs.n="keyformBindings" count="0" />
</KeyformGridSource>
<KeyFormMorphTargetSet xs.n="keyformMorphTargetSet">
<carray_list xs.n="_morphTargets" count="0" />
<MorphTargetBlendWeightConstraintSet xs.n="blendWeightConstraintSet">
<carray_list xs.n="_constraints" count="0" />
</MorphTargetBlendWeightConstraintSet>
</KeyFormMorphTargetSet>
<carray_list xs.n="_extensions" count="0" />
<null xs.n="internalColor_direct_argb" />
<CLabelColor xs.n="labelColor" customizedColorInt="-1"><CLabelColorType xs.n="labelType" v="UNDEFINED" /></CLabelColor>
</ACParameterControllableSource>"#,
        escape(name)
    )
}

pub(crate) fn form_base(source: &str) -> String {
    format!(
        r#"<ACForm xs.n="super"><CFormGuid xs.n="guid" xs.ref="form" />
<b xs.n="isAnimatedForm">false</b><b xs.n="isLocalAnimatedForm">false</b>
<{source} xs.n="_source" xs.ref="owner" /><null xs.n="name" /><s xs.n="notes" /></ACForm>"#
    )
}

pub(crate) const LOOK: &str = r#"<f xs.n="opacity">1.0</f>
<CFloatColor xs.n="multiplyColor" red="1.0" green="1.0" blue="1.0" alpha="1.0" />
<CFloatColor xs.n="screenColor" red="0.0" green="0.0" blue="0.0" alpha="1.0" />"#;

pub(crate) fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;")
}

/// A project without any object: root part, root group, empty tables.
pub(crate) fn project(name: &str, width: usize, height: usize) -> String {
    let part = part("Root Part", "__RootPart__", true)
        .replacen("<CPartSource>", r##"<CPartSource xs.id="#owner">"##, 1)
        .replace("xs.ref=\"", "xs.ref=\"#");
    let model = crate::random_uuid();
    let form = crate::random_uuid();
    format!(
        r##"<?xml version="1.0" encoding="UTF-8"?>
<?version SerializeFormatVersion:2?>
<root fileFormatVersion="503000004">
<shared>
{part}
<CFormGuid uuid="{form}" note="(no debug info)" xs.id="#form" />
<CPartGuid uuid="6559ef49-287d-4b5d-a05c-e251af81b47f" note="Root Part" xs.id="#guid" />
<CParameterGroupGuid uuid="e9fe6eff-953b-4ce2-be7c-4a7c3913686b" note="Root Parameter Group" xs.id="#groupGuid" />
<CParameterGroup xs.id="#group"><s xs.n="name">Root Parameter Group</s><s xs.n="description" />
<b xs.n="folderIsOpened">false</b><CParameterGroupGuid xs.n="guid" xs.ref="#groupGuid" />
<null xs.n="parentGroupGuid" /><carray_list xs.n="_childGuids" count="0" />
<CParameterGroupId xs.n="id" idstr="ParamGroupRoot" />
<CLabelColor xs.n="labelColor" customizedColorInt="-1"><CLabelColorType xs.n="labelType" v="UNDEFINED" /></CLabelColor>
</CParameterGroup>
</shared>
<main>
<CModelSource isDefaultKeyformLocked="false">
<CModelGuid xs.n="guid" uuid="{model}" note="(no debug info)" />
<s xs.n="name">{}</s>
<EditorEdition xs.n="editorEdition"><i xs.n="edition">15</i></EditorEdition>
<CImageCanvas xs.n="canvas"><i xs.n="pixelWidth">{width}</i><i xs.n="pixelHeight">{height}</i><CColor xs.n="background" /></CImageCanvas>
<CParameterSourceSet xs.n="parameterSourceSet"><carray_list xs.n="_sources" count="0" /></CParameterSourceSet>
<CTextureManager xs.n="textureManager">
<TextureImageGroup xs.n="textureList"><carray_list xs.n="children" count="0" /></TextureImageGroup>
<carray_list xs.n="_rawImages" count="0" /><carray_list xs.n="_modelImageGroups" count="0" />
<carray_list xs.n="_textureAtlases" count="0" /><b xs.n="isTextureInputModelImageMode">true</b>
<i xs.n="previewReductionRatio">1</i><carray_list xs.n="artPathBrushUsingLayeredImageIds" count="0" />
</CTextureManager>
<b xs.n="useLegacyDrawOrder__testImpl">false</b>
<CDrawableSourceSet xs.n="drawableSourceSet"><carray_list xs.n="_sources" count="0" /></CDrawableSourceSet>
<CDeformerSourceSet xs.n="deformerSourceSet"><carray_list xs.n="_sources" count="0" /></CDeformerSourceSet>
<CAffecterSourceSet xs.n="affecterSourceSet"><carray_list xs.n="_sources" count="0" /></CAffecterSourceSet>
<CPartSourceSet xs.n="partSourceSet"><carray_list xs.n="_sources" count="1"><CPartSource xs.ref="#owner" /></carray_list></CPartSourceSet>
<CPhysicsSettingsSourceSet xs.n="physicsSettingsSourceSet"><carray_list xs.n="_sourceCubismPhysics" count="0" />
<null xs.n="selectedCubismPhysics" /><i xs.n="settingFPS">60</i></CPhysicsSettingsSourceSet>
<CPartSource xs.n="rootPart" xs.ref="#owner" />
<CParameterGroupSet xs.n="parameterGroupSet"><carray_list xs.n="_groups" count="1"><CParameterGroup xs.ref="#group" /></carray_list></CParameterGroupSet>
<CParameterGroup xs.n="rootParameterGroup" xs.ref="#group" />
<CModelInfo xs.n="modelInfo"><f xs.n="pixelsPerUnit">1.0</f>
<CPoint xs.n="originInPixels"><i xs.n="x">0</i><i xs.n="y">0</i></CPoint>
<CEffectParameterGroups xs.n="_effectParameterGroups"><hash_map xs.n="_parameterGroups" count="0" keyType="string" /></CEffectParameterGroups>
</CModelInfo>
<hash_map xs.n="modelOptions" count="0" keyType="string" />
<null xs.n="_icon64" /><null xs.n="_icon32" /><null xs.n="_icon16" />
<CGameMotionSet xs.n="gameMotionSet"><carray_list xs.n="gameMotions" count="0" /><carray_list xs.n="gameMotionGroups" count="0" /></CGameMotionSet>
<ModelViewerSetting xs.n="modelViewerSetting"><array_list xs.n="trackCursorSettings" count="0" /></ModelViewerSetting>
<CGuidesSetting xs.n="guides"><carray_list xs.n="guidesModeling" count="0" /></CGuidesSetting>
<i xs.n="targetVersionNo">5030000</i><i xs.n="latestVersionOfLastModelerNo">5030000</i>
<CArtPathBrushSetting xs.n="artPathBrushesSetting"><carray_list xs.n="brushes" count="0" /></CArtPathBrushSetting>
<CRandomPoseSettingManager xs.n="randomPoseSetting"><array_list xs.n="_settings" count="1"><CRandomPoseSetting>
<array_list xs.n="parameters.keys" count="0" /><array_list xs.n="parameters.values" count="0" />
<array_list xs.n="groups.keys" count="0" /><array_list xs.n="groups.values" count="0" />
</CRandomPoseSetting></array_list><i xs.n="currentIndex">0</i></CRandomPoseSettingManager>
<CMotionSyncSettingSourceSet xs.n="motionSyncSettingsSet"><linked_set xs.n="_settingSourceSetMotionSync" count="0" /></CMotionSyncSettingSourceSet>
</CModelSource>
</main>
</root>

"##,
        escape(name)
    )
}

/// Wants `form`, `guid` and `owner`.
pub(crate) fn part(name: &str, id: &str, visible: bool) -> String {
    let base = base(name).replace(
        r#"<b xs.n="isVisible">true</b>"#,
        &format!(r#"<b xs.n="isVisible">{visible}</b>"#),
    );
    format!(
        r#"<CPartSource>{base}<CPartGuid xs.n="guid" xs.ref="guid" /><CPartId xs.n="id" idstr="{id}" />
<carray_list xs.n="keyforms" count="1"><CPartForm>{}<i xs.n="drawOrder">500</i>{LOOK}</CPartForm></carray_list>
<b xs.n="enableDrawOrderGroup">false</b><i xs.n="defaultOrder_forEditor">500</i><b xs.n="isSketch">false</b>
<CColor xs.n="partsEditColor" /><carray_list xs.n="_childGuids" count="0" />
<b xs.n="useOffscreen">false</b><carray_list xs.n="clipGuidList" count="0" />
<b xs.n="invertClippingMask">false</b><ColorComposition xs.n="colorComposition" v="NORMAL" />
<AlphaComposition xs.n="alphaComposition" v="OVER" /></CPartSource>"#,
        form_base("CPartSource"),
    )
}
