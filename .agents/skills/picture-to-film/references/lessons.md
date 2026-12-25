# What went wrong before

Every line cost somebody a round. The library already does what is marked with (lib).

## Plates

| What you see | Why | What helps |
|---|---|---|
| Background beside the dress as soon as the body turns, up to 12 pixels in the film | the arms were cut out of the master and end where the dress begins | a drawn plate with arms that go on under the dress: 2 pixels are left, the outline |
| Tips of the fringe are missing, its edges are steps | cut out by color; boxes that protect eyes and brows cut the tips off | a drawn plate with the fringe alone |
| The tip of a ponytail looks glued on | the part behind the shoulder was filled with a polygon | the whole ponytail on the plate, down to its tips |
| A flat dark piece behind the ear, a point of light beside it | a filler of one color between side hair and ponytail | the hair behind the ear is drawn, 40 pixels under the front hair |
| `plates.py check` was content all the same | a copy of the master always fits the master | it reports "CUT OUT OF THE MASTER" now |
| White cloth is a flat patch with steps, gray on the hair beside it | a script changed colors in a box of the master, and saved over it, once for each run | keep the original, write new files, enlarge every place that a script has touched |

## Cutting

| What you see | Why | What helps |
|---|---|---|
| The film looks cheaper than the picture | the face was drawn again as vector shapes | cut the picture; draw only the inside of the mouth |
| Green or pale rims | color of the background mixed into the edge | `matte`: opacity from the green, color from the nearest outline (lib) |
| Pale glow between the strands | the generator lights the edges of hair | `glow` for the areas with hair on skin or on green |
| A step in the hair when the head turns | front and side hair were cut straight and turn in different warps | cut along a drawn strand from the crown down, 9 px hidden overlap, one common warp for the turn |
| A bald head shines out | the head is as large as the hair | trim the skull (`skull`), it is never seen |
| A slit below the chin when the head lifts | the neck ends where the picture ends | the neck goes on behind chin and collar (lib) |
| A bit of skin or hair at the corner of the collar | the hidden part of the neck has a corner there | it begins lower at the sides; the outline goes on (lib) |
| The outline of the ribbon stays on the shirt | half dark pixels beside it were left to the shirt | light cloth: `dark=100`; dark cloth: `dark=62` |
| White slivers beside a swinging ribbon | its shadow ends where the ribbon began | the shadow goes on under it (lib) |
| Holes in the hair behind the arm | the strands of the plate are not those of the master | `match(..., add=True)` |
| No line at the hem | hem read from the other outfit | `follow` finds the line on light cloth; on dark cloth read it off |
| Dirt on the skin around the mouth | the patch of the closed mouth has skin in it | the closed mouth is ink of one color with an opacity (lib) |
| The shadow of the fringe is gone | the plate without hair has none | `HairShade`, multiplied, clipped to the skin (lib) |
| The numbers are good and the face is not | 0.35 % of the whole picture were 1.73 % of the face | the limit for the face, and the list of areas |

What never helps: painting over a wrong place by hand. The next build brings it back.

## Rig

- The closed mouth of the picture stays visible up to `ParamMouthOpenY` 0.05 and is gone at 0.12; the drawn
  one appears in the same range, its teeth from 0.05 to 0.22. Both have the same line.
- Lashes that stick out (`LashFlick`) and the outer end (`LashTail`) are layers that fade while the lid
  closes. In one piece with the lash they are bent into hooks.
- The smile of the closed eye needs its own form (Open 0 and Smile 1): the outer end points down.
- Swaying hair needs fine lattices (front 10 x 8, sides 5 x 12), else the cut shows.
- Meshes of lashes, lips and the mouth line: narrow borders (10), or thin parts are distorted.
- Blush is cut twice as strong as in the picture and shown at half opacity, so it can also grow.

## Arms that rise

No finished model that was looked at bends a hanging arm up to the head. Each has a second drawing of the arm and
changes between them.

Plates for one pose: first the whole figure with the arm in its new place ("only the right arm changes, everything
else line for line"). When it is accepted, the parts of exactly that picture: the forearm with the hand, and the upper
arm, each **with a full round end at the elbow and a closed outline**. Then measure: at least 99 % of the ink of a part
has to be ink of the whole at the same place. Another outfit is an edit of its own master with the first picture as the pose.

- One parameter for each pose, 0 to 1.1. Write the way down as a table: elbow, wrist and direction of the hand at 0.5,
  0.62, 0.74, 0.87 and 1, with a smooth curve through them. One warp around the forearm and one around the upper arm get a
  key every 0.08 and are bent (`bend` with `line` and `to`) along shoulder, elbow and wrist of that value.
- Below 0.5 the hanging arm is bent to **the same** shoulder, elbow and wrist that the drawn arm has at 0.5. Then the
  drawings change on one skeleton, and nobody sees it.
- An arm that rises points at the viewer on its way: the forearm gets short, the hand goes up close to the body, almost
  straight, and turns last. Turned around the elbow in full length it is the wiper of a car.
- 1.1 is a little too far. The motion goes there and comes back to 1; without it the arm stops dead.
- The change is one frame, in the fastest part of the movement and in a blink. Keys for the opacity at 0.498 and
  0.5; closer ones are refused.
- The value jumps over the middle with a key that steps: `[12, 0.44, "step"], [13, 0.56]`.
- What is raised towards the face comes up in front of the body, not from the side. Its forearm lies in front of hair and
  face, the upper arm behind the collar, and once more, from below the collar on, before the body.
- Timing, measured in the series: up in 0.55 s, then 0.3 to 0.8 s until all is quiet. At 30 frames per second:
  `[0, 0], [3, 0.2], [5, 0.46, "step"], [6, 0.53], [9, 0.68], [12, 0.83], [15, 0.95], [18, 1.025], [21, 1.04], [29, 1]`.
  Down takes a little longer, 26 frames. The first 0.2 s must already show something: a slow start reads as a delay.
- The rest of the body takes part: it dips by 2 degrees before the arm leaves and gives way after it, the hand trails
  behind the wrist and swings back once, the other arm answers with 3 degrees.
- For a page, every motion has keys for the parameters of all others, too, at their default; `docs/web-page.md` says why.

| What you see | Why | What helps |
|---|---|---|
| Hundreds of forms for one arm | keys of all poses at the same mesh multiply | one warp around the arm for each pose, each with the opacity for its own parameter only |
| Both arms at once, for a moment | a page draws between two frames | the key that steps |
| Torn edges at elbows and cuffs while an instrument is lifted | the arms were cut out of one drawing by lines | upper arms, forearms and hands as three plates |
| The forearm sticks out below the hand on the way | it was drawn as far as into the hand, and turns over with the way | end it a little past the wrist; use the height of each wrist, they differ |
| The end of the forearm looks like a barrel over the upper arm | the closed ends of both drawings show while the arm still points down | a soft patch in the color of the skin or the cloth over the elbow, seen from 0.5 to about 0.7 |
| The upper arm is stretched at the beginning | it was drawn for the end of the way, foreshortened | until 0.8 the upper arm of another pose, bent to the same line |
| The forearm is a thin line for some frames | it was scaled in height, and the wrist passes the height of the elbow | bend it from the elbow to the wrist instead |
| A line like a bracelet at the wrist | the hand was drawn with a closed end | take that line away on bare arms; a cuff keeps it |
| A thing has to appear in the hands | nothing can hide it | let both hands bring it up from below the edge of the picture; another way to hold it takes over where the hands are at the same place |

## A face with room for a smile

"The smile is stiff" was not the smile: the model smiled at rest, with a mouth of 0.39 of the distance between the eyes and
high brows, so nothing was left to change. Measure the character in frames of the original, in shares of the distance
between the irises. For one calm girl:

| | Mouth, width | Its corners | Brows above the iris, inner / outer end | What else |
|---|---|---|---|---|
| at rest | 0.19 | flat | 0.25 / 0.36 | |
| soft smile | 0.30 | up by 0.02 | 0.43 / 0.31 | lines on the cheeks, the head tilts by 4 degrees |
| laugh | 0.48, 0.27 high | up | high | eyes shut, upper teeth |
| moved, shy | 0.10 to 0.13 | flat | flat | open eyes, lines on the cheeks |
| annoyed | 0.29 | one down | inner end almost on the lashes | eyes wide open, they face you |
| sulking | 0.13 | down | | eyes open by half, they look aside |

- The iris keeps its width in every mood, the lower lid hardly rises. A smile has eyes that are open or shut, not half.
- The mouth changes in one step. Three frames later a blink covers the tilt of the head, then the lines on the cheeks
  come. The face is then held for 1 to 4 seconds.
- Lines on the cheeks are a layer of their own with a parameter of their own.

## Acting and film

- A mouth that trembles in pauses: breath is sound, too. `"quiet"` in `motion_sync`, with the value of `speech.py`.
- `l2d motion --range` shows a part exactly as it is in the whole scene, physics included. Parts can be
  rendered at the same time and joined; `film.py` does it.
- Eyes that are half closed in a pause look tired, not thoughtful: not below 0.8.
- A sharp background, or light with sharp edges, competes with the face. `room.py` blurs both.
- `-shortest` in ffmpeg cuts off the last frames.

| What you see | Why | What helps |
|---|---|---|
| Clean pictures, a dull film | one front view for 19 seconds, the head within 16 degrees; the original has five shots | the list of shots, before the plates |
| Hair whips after a cut | the pose jumps on one track, and physics feels it | one track for each view in each shot, its pose set long before |
| The body jumps when the head turns | each view was drawn with a body of its own | draw the second view from the first: "only the head is turned" |
| Pale spots around a closed eye | only what differs strongly was replaced; the white of the eye is almost skin | `view.py` replaces the whole shape around it |
| The chin is cut when a profile speaks | the box of the mouth ends in the chin | everything that moves belongs in the box; `view.py` warns |
| Drawn mouths flicker | the value crosses a limit for one frame | `lips.py`, or `"hold": 3` in `motion_sync` |
| The mouth does not fit the words although sound and picture run in step | `quiet` was taken over from another recording: rests of music in a pause of half a second opened the mouth widest, loud syllables hardly | `lips.py` with the lines written down. Checked against the drawn original of the same recording: open and closed agree in 89 % of the frames instead of 77 % |
| A soft voice with the mouth of a cry | the plate "mouth open" is drawn at its widest | `"bend"` in `view.py`, and `lips.py --wide 0.75` |
| Hair does not react to a nod | the usual pendulums only hear `ParamAngleX` and `ParamAngleZ`; ways below 0.1 count as none | inputs for `ParamAngleY` with full weight, a pendulum of length 15 (`view.py`) |
| The mouth is gone at loud sounds, the outline is torn | an object is not drawn beyond its last key; the open mouth had keys up to 0.35 | keys up to the end of the parameter; look at the pose with the highest value, not at the value of the key. `add_keys` answers `only_seen_between` |
| A look back that jumps | the drawing changed in a blink, but nothing moved before or after | `"turn"` in `view.py`: both drawings bend along the way |
| It still feels broken with a way | three frames of dissolve show two faces; the hair of the far side appears at once | a cut in the middle, and `"lend"`: the hair slides out from behind the face before it |
| Background shines through the face in a dissolve | the view on top was the larger one | the smaller silhouette comes and goes, the larger one stays opaque below |
| A person pasted onto the night | lit like by day, black outlines before bright lights | `light.py`, and compare numbers with the original |
| A city like smeared paint | a Gaussian blur makes fog of lamps | `room.py --bokeh`: discs, in groups, with dark between them |
| Everybody bobs while speaking | nods of 9 on every word | 3, one for each phrase |
| The whole figure sinks and rises | the middle row of the grid of `distort` at a wrong place | rows and columns of `grid` have equal distances; look at `ParamBreath` 0 and 1 |
| A held place drifts | `xy` always glides through its keys | `"step"` for `xy`, or a track of its own |
- An old output is easily taken for a new one: look at the exit code and at the time of the file.

## From the feeling to the cause

What was said about films, what it was, and what showed it.

| What was said | What it was | What showed it |
|---|---|---|
| "The pictures are what I want, the film is not" | the film showed another face, drawn again by code | model at rest over the master |
| "The movement is lazy" | one front view for 19 seconds | the list of shots of the original beside ours |
| "The movement is not natural" | nods of 9 of 30 on every word, and a mouth that vanished when it was loud | curves of `ParamAngleY`; the frame of the loudest sound in full size |
| "The look back is abrupt" | no way between two drawings, then a dissolve that showed both | every frame of the turn on one sheet, ours and theirs |
| "It still feels broken" | the hair on the far side was there from one frame to the next | both views at the moment of the change, side by side: only the outline differed |
| "The smile looks odd" | the upper lip arched as soon as the mouth opened a little: a sausage. It hangs like the closed smile until a third open | the mouth alone, eight openings side by side, for the smile and for rest |
| "The mouth does not fit the words" | sound and picture ran in step; the mouth was widest in the pause and hardly open at the loud syllables | value of the mouth and loudness, printed frame by frame |

Numbers from a drawn film of the same scene, 24 frames per second, to compare with:

- A look back changes the drawing six times, every three frames, and never dissolves. Eyes are closed in one of the five
  drawings on the way (0.12 s). The steps were 6.5 to 10.5 of 255 around the head; a bent model with one change of the
  drawing had 8.8 there and less than 5 elsewhere.
- A mouth has three drawings that take turns, three frames each, eight a second, whatever the vowels are. It opens 0.1 to
  0.2 s before the voice is loud and closes 0.2 s after it. For a soft voice the widest one is by eye hardly larger than
  a plate that is called "half open".
- The body does not move at all while the head turns.
