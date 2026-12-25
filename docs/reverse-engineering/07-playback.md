# Playback

How motions, expressions, physics and pose groups change parameters over time.
Read from the runtime classes and the viewer inside the reference, then
checked by running those classes: `scripts/play-oracle.sh` plays scripts with
them and `crates/play/tests/reference.rs` compares every frame. The scripts
cover every sample motion, mixtures of everything, and made-up files with
features no sample uses. All values are equal, bit for bit.

## Order in a frame

1. Load the saved parameters of the frame before.
2. Motions, if any is playing.
3. Save the parameters.
4. Eye blinking, only when no motion played.
5. Expressions.
6. Breathing.
7. Parameters held by the user.
8. Physics.
9. Pose groups.

Only motions build on their own results; the rest starts from the saved values
each time.

## Motions

A curve is a first point and segments: 0 linear, 1 Bezier, 2 stepped (value of
the point before), 3 inverse stepped (value of the next point). For Beziers
the curve parameter is the share of the time when `AreBeziersRestricted` is
set, else the root of the time polynomial.

A loop lasts one frame (1/Fps) longer than the motion. In that frame the curve
goes from its last point to its first one, by the kind of its last segment.
Every round fades in again.

Fades use e(x) = ½ − ½·cos(πx) on time / fade time; a fade time of 0 means at
once, a missing one 1 second. In and out are multiplied. A curve can have its
own times. The new value is old + (curve − old)·weight.

A new motion makes the others end after their own fade-out time.

Curves of the target `Model`:

- `Opacity` is the opacity of the model. The viewer stores it and never uses
  it; we make the finished picture more transparent.
- `EyeBlink` is a factor for the parameters of the group `EyeBlink`.
- `LipSync` is added to the parameters of the group `LipSync`.

Parameters of these groups without a curve of their own take the value itself.

`PartOpacity` curves do not touch parts. They set a parameter with the name of
the part, which only pose groups read.

An event fires when its time lies after the last check and not after now.

## Expressions

Each parameter has a sum (start 0), a factor (start 1) and a value (start: the
current one). Expressions mix their entry into these with their fade weight,
the first one without mixing. Result: (value + sum)·factor, mixed over the
current value by the sum of all fade-in weights, at most 1. When the newest
expression is fully there the older ones are removed.

## Physics

Each setting is a chain of points. Steps have length 1/Fps, or the frame time
if the file has no Fps. Unused time is kept; above 5 seconds it is dropped.
Between two frames the inputs move evenly, and outputs are mixed between the
last two steps.

Step: inputs are scaled from the parameter's range to the setting's range, in
two halves around the middle, multiplied by weight/100 and added to a shift
(X, Y) or an angle. The first point moves to the shift, turned by the angle.
Every other point: gravity (sin a, cos a)·acceleration; time factor
d = delay·dt·30; the string turns by the change of gravity / 5; then velocity·d
and force·d² are added and the string is brought back to its radius. A small x
(below 0.001 of the position range) becomes 0. Velocity is the way made / d,
times mobility.

The turning uses the new x for the new y, which is not a true rotation. We
keep that, results would differ otherwise.

Output `Angle` is the angle between a string and the one before it (straight
down for the first), times scale. For the outputs `X` and `Y` the runtime
never sets a scale, so they give 0. No sample has them.

## Pose groups

In a group the first part whose parameter of the same name is above 0.001
shows. Its opacity grows by dt / fade time (0.5 s if missing). The others get
at most 1 − x, where x is the opacity of the shown part, raised so that no more than
15 % of the background shines through. Linked parts copy the opacity. If no
part is on, all of the group vanish, except that the first part of the first
group shows.

## Blinking and breathing

Closing 0.1 s, closed 0.05 s, opening 0.15 s, then a wait of r·7 seconds with
random r. The viewer's breathing adds 0.5 + 0.5·sin(2πt / 3.2345) to
`ParamBreath`.

## Motions of Cubism 2

`.mtn` files are texts [data: 23 files that come with the reference]: `#` begins
a comment, `$fps=30` says how many values a second has, `$fadein=` and
`$fadeout=` are milliseconds for all, and with `:ID` behind the word for one
parameter. Every other line is `ID=v,v,v...` with one value for each frame, or a
single one for all; `VISIBLE:ID` is the opacity of a part. Ids change as in the
reference's own command for ids (11). `crates/play/src/old.rs` makes a
`motion3.json` of it, with straight lines between frames.

## What this project does differently

A sound opens the mouth: its level (19, 4.3) times 0.8 is added to the parameters
of the group `LipSync` after physics, for as long as it lasts. A model with a
`motionsync3.json` gets the shapes of the vowels instead (document 23), by the
setting that the motion names or else the first one. The viewer only plays the
sounds of motions [read].

## Not checked

Repeating parameters: no sample has any. The viewer has a switch for them; we
follow the flag in the model.
