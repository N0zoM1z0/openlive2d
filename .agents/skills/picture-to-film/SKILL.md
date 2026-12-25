---
name: picture-to-film
description: Turn a finished picture of a character into a rigged Live2D model and a short film that looks like the picture. Use it for any request to animate an illustration, to cut a picture into layers, to rig a character with l2d, to add another outfit, to write the acting for a voice recording, or when a film looks monotonous and needs shots, profiles or close-ups.
---

# From a picture to a film

**The picture is the model.** Whatever can be seen in the finished picture (the master) is taken from
it, pixel for pixel. Other plates only supply what is hidden there: skin under the hair, the shirt under
the ribbon. Never draw the face again in SVG or in code, however simple it looks. A face drawn again is
another face, and everybody sees it at once. Only the inside of the open mouth is drawn.

The proof is a number: the model at rest, laid over the master, differs by about 2 to 3 of 255 on average,
and by more than 40 at less than 0.5 % of all pixels (the two finished outfits: 1.9 and 3.1; 0.20 % and
0.40 %). The whole picture hides small faults, so the face has its own limit: less than 1.2 % (finished
outfits: 0.97 % and 1.11 %; one with torn tips of the fringe: 1.73 %, while its whole picture had a good 0.35 %).
And no **area** may differ that you cannot explain; `look.py` lists them with their place.

## What is here

| File | What it does |
|---|---|
| `scripts/plates.py` | are the plates aligned, and drawn instead of cut out? enlargements with a grid to read coordinates from |
| `scripts/cutout.py` | the library that cuts: `Cutter`, one method for each part of the body |
| `scripts/view.py` | a model of one drawn view: a profile, a close-up, the head in the middle of a turn |
| `scripts/look.py` | the model at rest against the master, sheets of poses |
| `scripts/speech.py` | at which frames somebody speaks in a recording |
| `scripts/lips.py` | drawn mouths for known lines: which drawing in which frame |
| `scripts/light.py` | night: dark hair, dim cool skin, a bright rim towards the lights |
| `scripts/room.py` | a background out of focus, with soft light and dust, or a city of discs at night |
| `scripts/film.py` | renders the scene in parts, checks the mouth, adds glow, the last fade and the sound |
| `templates/cut.py` | all numbers of one character for the cutting, two outfits |
| `templates/rig.py` | all operations of the rig, numbers of the character in one block at the top |
| `templates/shots.py` | a film of several shots: which view, when, how large, what it does |
| `templates/build.sh` | plates → layers → model → physics → checks |
| `templates/fit.json`, `templates/acting.json` | motions that the physics is fitted to; the acting of a film |
| `references/lessons.md` | what went wrong before, how it looks, what helps. **Read it before you cut** |

They need Python with numpy, scipy and Pillow, `ffmpeg`, a release build of `l2d`, and the folder of the
networks in `L2D_NETWORKS` for `turn_face`. The numbers in the templates belong to a finished character.
Replace them, keep the structure.

## Shots come first

One view for the whole film looks like a puppet, however good the picture is. Decide on the shots before a
plate is drawn, since they say which pictures are needed at all.

- **Look at the original, or at films of that kind, and write a list**: from when to when, how large, from where, what
  she does, what she thinks. Cut where a sentence or a thought begins. 2 to 6 seconds each; the 19 seconds of the template have five.
- **A model does not turn into a profile.** `ParamAngleX` at its end is a slight turn, no more. Another view is another
  master. Do not force it with larger numbers, and do not fake it by mirroring or squeezing the front.
- **A turn of the head needs its way.** Two drawings swapped inside a blink still jump. Give `view.py` the points
  that belong together in both masters (`"turn"`, about 40: eye, ear, chin, tips of locks, and what stays). Then each
  drawing bends towards the other one, and they change in the middle, where they look alike: **from one frame to the
  next**. A dissolve of three frames shows two faces. Quick into the change (8 frames), slow out of it (14), eyes closed
  for the 6 frames around it. The body must be the same drawing in both: draw the second view from the first.
- **Compare the outlines at the change** (both models with `ParamTurn=0.5`, side by side). What only one of them has
  appears out of nothing; that is what feels broken, not the face. In a look back it is the hair on the far side of the
  face: `"lend"` in `"turn"` takes it from the other view and lets it slide out from behind the face before the change.
- **The drawing in between** is what films have there, and it costs one plate: head halfway, eyes closed, seen for three
  frames. First make the turn work without it. Then render both views at `ParamTurn=0.5` in daylight colors, without the
  ponytail: these are the pictures it is drawn over, so that eye, chin and body lie where they have to. In it the far
  eye is only a few lashes behind the bridge of the nose, and the nose still breaks the outline of the cheek.
  `plates.py between A.png B.png MIDDLE.png look.png` says whether it is nearer to both than they are to each other;
  if not, it makes the turn worse. Then `view.py` with `"is": 0.5`, and `BETWEEN = 1` in `shots.py`.
- **Who looks at us does not suddenly look away.** A cut to another direction needs the movement that leads there:
  let her turn back, and cut in the last third of that turn; the next shot begins with its end.
- **A close-up needs its own size.** One pixel of a plate may become 2 on the screen, 2.7 is soft, and an eye at 7
  is a blur. What a shot shows large has to be drawn large.
- Neighbours differ: other size, other direction, or somebody speaks and then nobody does. The same view, only
  larger, is no cut but a jump: let the camera go there in 2 to 3 seconds. Else it stands still or creeps by 4 to 8 %.
- **Between two moods a dissolve** of 12 to 16 frames, closed eyes over closed eyes. It needs `ParamShow` (made by
  `view.py` and `rig.py`): the opacity of a track lets the bare head shine through the hair.
- Not every word needs a mouth. The voice goes on over an eye, a hand, hair in the wind.

A view that does not turn needs few pictures and no `cut.py`. Have its master drawn first and look at it; then each
of the others with the master as input, "the same picture, only …":

| Picture | Shows |
|---|---|
| `V_master` | the view, finished |
| `V_bare` | the same without any hair, with the shadow of the hair on the face |
| `V_back_hair`, `V_front_hair` | ponytail alone; fringe and strands alone, complete |
| `V_eyes_closed` | bare, only the lids are closed. For a close-up also half closed |
| `V_mouth_half`, `V_mouth_open` | bare, only the mouth. In a profile lips and chin move with it |

```sh
python3 $S/plates.py check art/V_master.png art/V_bare.png art/V_*_hair.png
python3 $S/plates.py check --edits art/V_bare.png art/V_eyes_*.png art/V_mouth_*.png
python3 $S/view.py v.json v            # the description of v.json is at the top of the script
```

After a change of movements only, `view.py v.json v --rig` leaves out the cutting. Look at both pictures in `v/look/`. "MAKE THE BOX LARGER" means that a part of the chin or a lid stays behind.
Views that are seen in one shot (the turn, 1 second) can do without the plates of the hair.

**A drawn mouth needs the words**, not only the sound: write down what is said and let `lips.py` find the frames.
Without them (`"hold": 3` in `motion_sync`) it opens at rests of music between two words, and nobody believes the rest.
Drawn mouths are often too large for a soft voice: `"bend"` of a state in `view.py` makes the open one smaller.

Then `shots.py`: put in the two measures of every master and change the table. It says when a picture ends on the
screen, when it gets too soft, and when no view is seen. **One track for each view in each shot**, cut by
`start` and `length`: two shots on one track share their hair, which swings wildly after every cut.

```sh
python3 shots.py && $L2D new shots.can3 shots.json --replace
python3 $S/film.py shots.can3 draft.mp4 --width 640 --voice voice.wav --start 4 --mouth Side1,Side2,Front4
```

Render the draft before the pictures are final, with whatever model stands in for them. The rhythm shows at once.

## 1. Plates

**Every plate is a drawn picture.** Let the image generator draw it (or draw it by hand) with the master as
its input: "the same picture, but only the arms, complete". Never from a description alone. All have the size
and the pose of the master, on one flat green (about 125, 220, 138), and the same line width.

**Never cut a plate out of the master with code.** A plate is there for what the master does *not* show: the
arm under the dress, the tip of a strand in front of an eye, the hair behind the ear. Masks, color thresholds
and copied pixels cannot know that. At rest such a model looks perfect, and the first movement opens slits.
Polygons and flat colors that fill the holes are seen as well. If you cannot generate pictures, stop and ask
for the plates.

| Plate | Shows | Complete means |
|---|---|---|
| `X_master` | the finished picture | everything that is seen comes from here |
| `X_bare_body` | no hair, no face, with ribbon | what hair hides; only needed for a ribbon that swings |
| `X_armless_torso` | the same without arms and ribbon | closed outlines at the sides, bare head, ears, neck |
| `X_arms_complete` | both arms alone, up to the shoulder | they go on at least 40 pixels under the clothes |
| `plate_front_hair` | fringe and side hair alone | every strand down to its thin tip, also over eyes and brows |
| `plate_back_hair` | the hair behind | 40 pixels under the front hair, behind the ears, tips behind the shoulders |

`plates.py check`, `cut.py` and `build.sh` want these names. Another outfit needs only its own four `X_` plates;
hair and face stay, so the numbers of the face do, too. Another hairstyle needs both hair plates again; give the
generator the old ones as input, so that a fringe that stays the same stays in its place.

Keep what the generator gave you. A script that retouches writes a new file and never over a plate or the
master: run twice, it would change them twice, and the original is gone.

```sh
export L2D=$PWD/target/release/l2d S=$PWD/.agents/skills/picture-to-film/scripts   # from the repository
python3 $S/plates.py check art/X_master.png art/X_*.png art/plate_*.png
```

"MOVED" or another size: generate that plate again or move it. Do not go on with a plate that does not
fit. The share that is equal depends on the clothes; it is only a warning when plates of one outfit differ.

"CUT OUT OF THE MASTER": the plate was made with code. Have it drawn. Do not blur the edges or add noise to get
past the check; the hidden parts would still be missing.

## 2. Cut

Make a folder outside of git (`re-cache/NAME/`), put the plates into `art/`, copy `templates/*` beside it.
Read the coordinates off enlargements and write them into `cut.py`:

```sh
python3 $S/plates.py zoom art/X_master.png 335,215,515,300 10 eyes.png
```

Order: outline of the lashes, white of the eyes and center of the irises first (polygons a bit larger than
the thing, the colors decide the edge); then parting and side hair, hem, ribbon, neck. Then

```sh
./build.sh X --cut                                     # about a minute
python3 $S/look.py X/model.cmo3 art/X_master.png X/layers X/look
```

Open **every** picture in `X/look/` and compare them with the master. White in the third column of
`rest-*.png` is a difference: a line is harmless, an area is a missing tip, a hole or a wrong layer. `look.py`
prints the place of every area; enlarge each one with `plates.py zoom` in the master and in the model
(`X/look/rest.png`; multiply the numbers by the `scale` of `cut.py`, 2). The finished outfits had 2 and 3: the ear that the hair
covers, and corners of the hem. Put single layers on a bright background too (magenta), since halos and
leftovers only show there. Go on when `import notes: []`, both `"ok": true`, the numbers above are reached
and every area is explained.

Another light (night, sunset): cut from the neutral plates, since the cutter finds skin and cloth by their
color, and send every finished layer and the master through the same function afterwards. For the night this is
`light.py` (`"grade": "light.py:night", "rim": 2.5` for `view.py`; the command itself for the layers of `cut.py`,
before the import). **Measure the original first**: skin, hair and cloth of a drawn night are much darker than one thinks
(skin 195,174,200 and hair 4,9,12 where a tinted day had 234,193,201 and 42,42,63). `room.py --bokeh 31` makes discs of
the lamps of a city, `film.py --glow 0.4` the shine around them.

## 3. Rig

`rig.py` writes the operations; change the block at its top: middle axis, brows, mouth, closed smiling
eyes, balls for the turns, waist, arms. `l2d operations model` explains every operation. Look at
`head.png`, `eyes.png` and `mouth.png` after each change. `report` lists places that open while the model
moves: hair that sways over clothes may be there, background that shows through (`"shows": null`) may not. A gap
at the end of a parameter is not "only extreme": the body turns and the wind blows in the film, and the same slit
opens there, only narrower. Close it with a more complete plate, not with a filler.

## 4. Act

For a model that lives in a web page instead of a film: `docs/web-page.md`, and "Arms that rise" and "A face with
room for a smile" in `references/lessons.md`.

The voice comes first, everything else is written around it:

```sh
python3 $S/speech.py voice.wav --start 4       # the frames of the words, and the value for "quiet"
python3 $S/lips.py voice.wav lines.txt --start 4   # drawn mouths: lips.json for shots.py
python3 $S/room.py room.png room               # room/room.cmo3
$L2D new acting.can3 acting.json --replace
$L2D motion acting.can3 sheet.png --frames 24 --physics
```

- One thought for each sentence: first the eyes go, 3 to 5 frames later the head, 5 to 10 later the body.
  Then **hold**. Movement without a reason looks like a machine.
- Accents of the head lie on stressed words: a small lift before, the nod on the word. **Small**: 3 of 30 in a
  drawn view, 4 to 6 in a front view. One nod for each phrase; a nod for each word is a toy on a dashboard.
- Blink with large movements of the eyes and between sentences, 2 to 6 s apart: 2 frames down, 2 closed,
  4 up. Never for the whole length at the same interval.
- `motion_sync` with `"quiet"` moves the mouth only while somebody speaks. Breath and noise leave it closed. The value
  is that of `speech.py` for this recording, not a habit: a voice cut out of a film has rests of music, which
  16 took for speech and 13 did not. Then lay the curve beside the loudness: open where it is loud, closed in pauses.
- In pauses: look away, breathe, smile. The mouth stays still, the face does not.
- The face fills about a third of the height of the picture. Nobody sees acting on a whole figure.
- Fit the physics to the acting: `$L2D export acting.can3 fit`, then `./build.sh X` again.

## 5. Film

```sh
python3 $S/film.py acting.can3 film.mp4 --voice voice.wav --start 4 --mouth Girl
```

It has to say `mouth while nobody speaks: at most 0.000` (with drawn mouths: `--lines lines.txt`). Look at `film-sheet.png`, then at single frames
in full size where the head turns farthest, where the eyes are half closed and where ribbon, hair or wind swing
most (`l2d motion acting.can3 one.png --range 100,100 --frames 1 --physics --width 3840`). Enlarge there the tips
of the fringe, both sides of the body beside the arms, the hair behind the ears and the tips of long hair. A dark
line beside the clothes is not an outline when it has the colors of the background.

## When somebody says that it feels wrong

"Unnatural", "broken", "does not fit": the feeling is right and the reason given is often not. Do not turn numbers until
it looks better, and do not order new pictures first. In this order:

1. **Find the same moment in the original** and look at every frame of it: how many drawings, how long each, when the eyes
   close, how wide the mouth is. If the recording comes from a film, that film also shows the mouth for these very words.
2. **Measure both in the same way**: `l2d motion scene.can3 curves.json --physics` for the values, differences from frame
   to frame for the picture, loudness for the voice. A fault is where the two differ, not what looks suspicious.
3. **Say whose fault it is.** Take the pictures out of the model and look at them alone. Good alone and bad in the film:
   the rig, the table or a script. New drawings help only where a view or a phase does not exist.
4. **Repair the first cause** and compare again with the same measure. Try a new kind of plate with a stand-in from what is
   there, before anybody draws it: the place where it goes has to work first.

`references/lessons.md` has a table from feelings to causes.

## Before you hand it over

1. `import notes: []`, `l2d check` ok, `report` read and every gap looked at.
2. `plates.py check` says nothing but the shares; every plate is drawn.
3. `look.py`: both numbers reached, whole and face, every area explained, every sheet looked at.
4. The film watched frame by frame around every blink, every turn and every cut, the places above enlarged.
   Side by side with the original: is it the same kind of shot, or the same bust again?
5. Say what you looked at and what is still not good: the number of the face, how many pixels wide a slit is
   (measured), and from which to which frame. Pictures and films do not go into git.
