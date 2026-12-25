# Evaluation

How parameter values become meshes. The rules were read from the reference's
editor code. The result was compared with its runtime library (Cubism Core
6.0.513) on nine sample models of versions 1, 3, 5 and 6, each at 24 parameter
settings: defaults, minimums, maximums and 21 random ones with random part
opacities. 24 exports of our own, four projects in all six versions, were
compared in the same way at 8 settings, and so were converted models of Cubism 2.
Positions differ by at most 2e-5 units; opacity, visibility, draw
order, render order, colors and offscreen values are equal within 1e-5.

`scripts/core-oracle.sh` makes the reference results,
`crates/eval/tests/core.rs` compares.

A model of our own with keys for half of a range on a mesh and on a warp
deformer gives the same visibility and positions, too. A hidden mesh keeps the
positions it had when it was last seen; ours takes those of the nearest key,
which matters only if it is a mask.

Not covered: repeating parameters, and blend shapes on glues and offscreens.

## Key forms

1. A value is limited to its parameter's range, or wrapped into it when the
   parameter repeats.
2. In every key binding the value lies on a key or between two. It is on a key
   within 10^-d, where d is the number of decimals of the parameter: 0.001 for
   the usual 3, but 0.1 for one with a single decimal, which then jumps
   visibly [measured]. Outside the first or last key by more than that, the
   object is not drawn. For blend shapes it is always 0.001 at most [measured].
3. The forms of an object are the cells of its key grid, first binding
   fastest. The weights of up to 2^n forms are products of the n linear weights.
4. All properties of a form are interpolated linearly. Draw orders are then cut
   to a whole number after adding 0.001. The reflection flags of a rotation
   deformer come from the first of the forms.

## Blend shapes

Their forms are differences from the neutral form, one per key, including a
zero one for the neutral key. Each is added with its linear weight times the
smallest of its limit weights. A limit is a piecewise linear function of
another parameter, constant beyond its ends. Afterwards, and only for objects
that have active blend shapes, values return to their ranges: opacity, colors
and glue strength 0 to 1, draw order 0 to 1000, angle ±3600, scale 1e-4 to 100.

## Deformers

Parents are evaluated before their children. A child's own points are mapped
by the parent, whose points are already in canvas space.

**Rotation.** p ↦ R(angle + base angle) · S(±scale, ±scale) · p + origin. Scale
is the product along all parents; warps count as 1. Under a parent, the origin
is mapped by it, and the angle grows by the amount the parent turns the upward
direction there: a probe point 10 units away under a rotation, 0.1 under a
warp. If the probe does not move, the opposite direction is tried, then steps
ten times shorter, ten times in all.

**Warp.** Points inside the unit square fall into a lattice cell. The cell is
bilinear when the deformer says so (version 2 and later) and otherwise split
into two triangles along the diagonal from top right to bottom left. Beyond the
square, the lattice continues to −2 and 3 on both axes with cells whose outer
corners lie on an affine map, split the same way. Farther out the affine map
applies alone. Its axes are the means of opposite edges of the lattice, its
center the mean of the four corners.

**Opacity and color** multiply along the parents; screen colors combine as
a + b − ab.

## Meshes

Points, opacity and colors go through the parent deformer. Part opacities
multiply down the part tree and into the meshes. A part with an offscreen passes
on 1 instead: its opacity belongs to the offscreen. A mesh with opacity 0 is
reported as not visible.

**Glue** then pulls vertex pairs together: a += (b − a)·wa·s and
b += (a − b)·wb·s, both from the old positions. Glues apply one after another.

Finally y changes sign, unless the canvas flag is set.

## Drawing sequence

Each draw order group sorts its items by draw order; equal ones keep their
order in the file. A part that is a group of its own is replaced by its items.
An offscreen takes a place directly before the items of its part.
