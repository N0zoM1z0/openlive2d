//! The section table of the format.
//!
//! Every section is one array. Its length is one of the counts of section 0.

/// Element type of a section.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// Section 0 and 1 have their own layouts.
    Counts,
    Canvas,
    /// Zeroed room for pointers the vendor's runtime fills in, 8 bytes each.
    Pointers,
    /// 64-byte, zero-padded identifiers.
    Ids,
    I32,
    F32,
    I16,
    U8,
}

/// Index into the count table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(usize)]
pub enum Count {
    Parts,
    Deformers,
    Warps,
    Rotations,
    Meshes,
    Parameters,
    PartForms,
    WarpForms,
    RotationForms,
    MeshForms,
    Positions,
    BindingIndices,
    Grids,
    Bindings,
    Keys,
    Uvs,
    Indices,
    Masks,
    OrderGroups,
    OrderItems,
    Glues,
    GlueVertices,
    GlueForms,
    // version 4
    MultiplyColors,
    ScreenColors,
    BlendBindings,
    BlendGrids,
    BlendWarps,
    BlendMeshes,
    LimitIndices,
    Limits,
    LimitKeys,
    // version 5
    BlendParts,
    BlendRotations,
    BlendGlues,
    // version 6
    Offscreens,
    OffscreenForms,
    BlendOffscreens,
}

impl Count {
    /// Number of counts a format version stores.
    pub fn stored(version: u8) -> usize {
        match version {
            0..=3 => 23,
            4 => 32,
            5 => 35,
            _ => 38,
        }
    }
}

macro_rules! sections {
    ($($id:ident $since:literal $kind:ident $count:ident;)*) => {
        /// Section numbers.
        #[allow(non_camel_case_types, clippy::upper_case_acronyms)]
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        #[repr(usize)]
        pub enum Sec { $($id),* }

        /// All sections in file order: name, first version, type, length.
        pub const SECTIONS: &[(Sec, u8, Kind, Count)] =
            &[$((Sec::$id, $since, Kind::$kind, Count::$count)),*];
    };
}

// `begin` / `len` pairs select a range of another section. A "grid" is the
// key grid of an object: the list of parameter bindings that span its forms.
sections! {
    Counts 1 Counts Parts;
    Canvas 1 Canvas Parts;
    PartPtr 1 Pointers Parts;
    PartId 1 Ids Parts;
    PartGrid 1 I32 Parts;
    PartFormBegin 1 I32 Parts;
    PartFormLen 1 I32 Parts;
    PartVisible 1 I32 Parts;
    PartEnabled 1 I32 Parts;
    PartParent 1 I32 Parts;
    DeformerPtr 1 Pointers Deformers;
    DeformerId 1 Ids Deformers;
    DeformerGrid 1 I32 Deformers;
    DeformerVisible 1 I32 Deformers;
    DeformerEnabled 1 I32 Deformers;
    DeformerPart 1 I32 Deformers;
    DeformerParent 1 I32 Deformers;
    DeformerKind 1 I32 Deformers;
    DeformerIndex 1 I32 Deformers;
    WarpGrid 1 I32 Warps;
    WarpFormBegin 1 I32 Warps;
    WarpFormLen 1 I32 Warps;
    WarpPointLen 1 I32 Warps;
    WarpRows 1 I32 Warps;
    WarpCols 1 I32 Warps;
    RotationGrid 1 I32 Rotations;
    RotationFormBegin 1 I32 Rotations;
    RotationFormLen 1 I32 Rotations;
    RotationBaseAngle 1 F32 Rotations;
    MeshPtr0 1 Pointers Meshes;
    MeshPtr1 1 Pointers Meshes;
    MeshPtr2 1 Pointers Meshes;
    MeshPtr3 1 Pointers Meshes;
    MeshId 1 Ids Meshes;
    MeshGrid 1 I32 Meshes;
    MeshFormBegin 1 I32 Meshes;
    MeshFormLen 1 I32 Meshes;
    MeshVisible 1 I32 Meshes;
    MeshEnabled 1 I32 Meshes;
    MeshPart 1 I32 Meshes;
    MeshDeformer 1 I32 Meshes;
    MeshTexture 1 I32 Meshes;
    MeshFlags 1 U8 Meshes;
    MeshVertexLen 1 I32 Meshes;
    MeshUvBegin 1 I32 Meshes;
    MeshIndexBegin 1 I32 Meshes;
    MeshIndexLen 1 I32 Meshes;
    MeshMaskBegin 1 I32 Meshes;
    MeshMaskLen 1 I32 Meshes;
    ParameterPtr 1 Pointers Parameters;
    ParameterId 1 Ids Parameters;
    ParameterMax 1 F32 Parameters;
    ParameterMin 1 F32 Parameters;
    ParameterDefault 1 F32 Parameters;
    ParameterRepeat 1 I32 Parameters;
    ParameterDecimals 1 I32 Parameters;
    ParameterBindingBegin 1 I32 Parameters;
    ParameterBindingLen 1 I32 Parameters;
    PartFormOrder 1 F32 PartForms;
    WarpFormOpacity 1 F32 WarpForms;
    WarpFormPosition 1 I32 WarpForms;
    RotationFormOpacity 1 F32 RotationForms;
    RotationFormAngle 1 F32 RotationForms;
    RotationFormX 1 F32 RotationForms;
    RotationFormY 1 F32 RotationForms;
    RotationFormScale 1 F32 RotationForms;
    RotationFormReflectX 1 I32 RotationForms;
    RotationFormReflectY 1 I32 RotationForms;
    MeshFormOpacity 1 F32 MeshForms;
    MeshFormOrder 1 F32 MeshForms;
    MeshFormPosition 1 I32 MeshForms;
    Position 1 F32 Positions;
    BindingIndex 1 I32 BindingIndices;
    GridBegin 1 I32 Grids;
    GridLen 1 I32 Grids;
    BindingKeyBegin 1 I32 Bindings;
    BindingKeyLen 1 I32 Bindings;
    Key 1 F32 Keys;
    Uv 1 F32 Uvs;
    Index 1 I16 Indices;
    Mask 1 I32 Masks;
    OrderGroupBegin 1 I32 OrderGroups;
    OrderGroupLen 1 I32 OrderGroups;
    OrderGroupTotal 1 I32 OrderGroups;
    OrderGroupMax 1 I32 OrderGroups;
    OrderGroupMin 1 I32 OrderGroups;
    OrderItemKind 1 I32 OrderItems;
    OrderItemIndex 1 I32 OrderItems;
    OrderItemGroup 1 I32 OrderItems;
    GluePtr 1 Pointers Glues;
    GlueId 1 Ids Glues;
    GlueGrid 1 I32 Glues;
    GlueFormBegin 1 I32 Glues;
    GlueFormLen 1 I32 Glues;
    GlueMeshA 1 I32 Glues;
    GlueMeshB 1 I32 Glues;
    GlueVertexBegin 1 I32 Glues;
    GlueVertexLen 1 I32 Glues;
    GlueWeight 1 F32 GlueVertices;
    GlueVertex 1 I16 GlueVertices;
    GlueFormIntensity 1 F32 GlueForms;
    WarpQuad 2 I32 Warps;
    ParameterExtPtr 4 Pointers Parameters;
    ParameterKeyBegin 4 I32 Parameters;
    ParameterKeyLen 4 I32 Parameters;
    WarpColorBegin 4 I32 Warps;
    RotationColorBegin 4 I32 Rotations;
    MeshColorBegin 4 I32 Meshes;
    MultiplyR 4 F32 MultiplyColors;
    MultiplyG 4 F32 MultiplyColors;
    MultiplyB 4 F32 MultiplyColors;
    ScreenR 4 F32 ScreenColors;
    ScreenG 4 F32 ScreenColors;
    ScreenB 4 F32 ScreenColors;
    ParameterKind 4 I32 Parameters;
    ParameterBlendBegin 4 I32 Parameters;
    ParameterBlendLen 4 I32 Parameters;
    BlendBindingKeyBegin 4 I32 BlendBindings;
    BlendBindingKeyLen 4 I32 BlendBindings;
    BlendBindingBaseKey 4 I32 BlendBindings;
    BlendGridBinding 4 I32 BlendGrids;
    BlendGridFormBegin 4 I32 BlendGrids;
    BlendGridFormLen 4 I32 BlendGrids;
    BlendGridLimitBegin 4 I32 BlendGrids;
    BlendGridLimitLen 4 I32 BlendGrids;
    BlendWarpTarget 4 I32 BlendWarps;
    BlendWarpGridBegin 4 I32 BlendWarps;
    BlendWarpGridLen 4 I32 BlendWarps;
    BlendMeshTarget 4 I32 BlendMeshes;
    BlendMeshGridBegin 4 I32 BlendMeshes;
    BlendMeshGridLen 4 I32 BlendMeshes;
    LimitIndex 4 I32 LimitIndices;
    LimitParameter 4 I32 Limits;
    LimitKeyBegin 4 I32 Limits;
    LimitKeyLen 4 I32 Limits;
    LimitKey 4 F32 LimitKeys;
    LimitWeight 4 F32 LimitKeys;
    WarpFormMultiply 5 I32 WarpForms;
    WarpFormScreen 5 I32 WarpForms;
    RotationFormMultiply 5 I32 RotationForms;
    RotationFormScreen 5 I32 RotationForms;
    MeshFormMultiply 5 I32 MeshForms;
    MeshFormScreen 5 I32 MeshForms;
    BlendPartTarget 5 I32 BlendParts;
    BlendPartGridBegin 5 I32 BlendParts;
    BlendPartGridLen 5 I32 BlendParts;
    BlendRotationTarget 5 I32 BlendRotations;
    BlendRotationGridBegin 5 I32 BlendRotations;
    BlendRotationGridLen 5 I32 BlendRotations;
    BlendGlueTarget 5 I32 BlendGlues;
    BlendGlueGridBegin 5 I32 BlendGlues;
    BlendGlueGridLen 5 I32 BlendGlues;
    PartOffscreen 6 I32 Parts;
    MeshBlendMode 6 I32 Meshes;
    OffscreenPtr 6 Pointers Offscreens;
    OffscreenOwner 6 I32 Offscreens;
    OffscreenFlags 6 U8 Offscreens;
    OffscreenBlendMode 6 I32 Offscreens;
    OffscreenMaskBegin 6 I32 Offscreens;
    OffscreenMaskLen 6 I32 Offscreens;
    PartFormOffscreen 6 I32 PartForms;
    OffscreenFormOpacity 6 F32 OffscreenForms;
    OffscreenFormMultiply 6 I32 OffscreenForms;
    OffscreenFormScreen 6 I32 OffscreenForms;
    BlendOffscreenTarget 6 I32 BlendOffscreens;
    BlendOffscreenGridBegin 6 I32 BlendOffscreens;
    BlendOffscreenGridLen 6 I32 BlendOffscreens;
}

/// Number of sections a format version has.
pub fn section_count(version: u8) -> usize {
    SECTIONS.iter().take_while(|s| s.1 <= version).count()
}
