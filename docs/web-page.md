# A model in a web page

A figure in the corner of a page: it breathes and blinks, follows the pointer with its eyes, does something when
it is touched and says a line, and can be sent away. It runs on our own player, compiled to WebAssembly; nothing
is loaded from anywhere else.

## Setting it up

```sh
rustup target add wasm32-unknown-unknown            # once
web/build.sh SITE/mascot                            # player.wasm and mascot.js
web/pack.py MODEL.model3.json SITE/mascot/winter    # one folder for each model; needs Pillow
```

```html
<script type="module">
import { attach } from './mascot/mascot.js';
const folder = (name) => new URL(`mascot/${name}/`, document.baseURI);
await attach({ Winter: folder('winter'), Summer: folder('summer') }, {
  habits: { idle: ['think'], hello: 'greet', touch: { body: ['laugh', 'shy'] }, area: [-80, 40, 1660, 1700] },
  words: { hello: 'Hello!', laugh: ['Haha.'], link: 'Read "%s"?' },
});
</script>
```

A page has to come from a server, `python3 -m http.server` is enough: browsers do not load modules from plain
files. The browser needs WebGL 2. Outfit and hiding are remembered in `localStorage`. With more than one name a
button "Outfits" opens a list; an outfit is fetched when the list opens. Both buttons are always there: an earlier version
showed them only near the figure, and with other clothes on nobody could reach them. Test them with a pointer that moves
slowly, in every outfit; one that jumps does not notice. When files fail to load she keeps what she wears and says `failed`.

`words` also has `outfits`, `hide`, `show`, `failed`, `names` (what the list shows) and `outfit` (what she says in it).
`me.speak(words)` changes all of them, for a page in several languages. `me.paused = true` stops her.

`habits` are described above `HABITS` in `web/mascot.js`, the texts above `attach`. In `where(x, y)` a page says
which place lies at a point of the canvas; everywhere else clicks go to the page below. `step(dt, me)` is
called for every picture; `me.mascot.act('wave')` starts a motion from anywhere.

## Scenes

`web/theatre.js` plays short scenes on the full page: a painted background, the model before it, a camera, light, weather
and subtitles.

```js
import { theatre } from './mascot/theatre.js';
const stage = theatre({
  river: { model: folder('summer'), back: 'river.webp', weather: 'dust', light: { high: [1, 0.95, 0.88], low: [0.98, 0.9, 0.84] },
    shots: [
      { view: [[1320, 1146, 2296], [1240, 1146, 2296]], seconds: 4.5, look: [0.6, 0.4] },
      { view: [964, 630, 850], act: 'laugh' },
    ] },
}, { words: { titles: { river: ['Summer', 'by the river'] }, lines: { river: ['It is hot.', 'Haha!'] } } });
stage.open('river');
```

- `view` is a point of the model's canvas in the middle of the frame, and how much of its height is seen. Two of them are a
  camera that moves. The background follows more slowly and is out of focus in close shots.
- `light` multiplies her colors, `high` at the top of the frame, `low` at the bottom. Without it she looks pasted into a night.
- `weather` is `snow`, `dust`, `stars` or `fireworks`; the last one also lights her face. With fireworks a shot may have
  `sky`: 0 leaves the sky empty, 2 begins the shot with one large burst.
- A motion with a thing in her hands only runs in a model that has it. The others are passed over.
- Pause the mascot while a scene is open: `opened: () => { me.paused = true; }`, `closed: () => { me.paused = false; }`.

## What the model should bring

- Motions, called like their files: `web/pack.py` puts all of them into `model.json`, and expressions, too.
- The page moves `ParamAngleX/Y/Z`, `ParamBodyAngleX/Z`, `ParamEyeBallX/Y`, `ParamMouthOpenY`, `ParamArmL/R` and
  `ParamWind` by adding to what motions say. A parameter that a model does not have is passed over.
- Every motion should have keys for all parameters that any of the motions uses, those that it does not need at their
  default. A touch interrupts a motion, and what the next one does not mention stays where it was: an arm that is
  up, eyes that smile.
- A motion that ends at rest gets `"fade_out": 0`. While it fades out it has less and less to say, and the values stop
  halfway to their rest. That is how the reference plays, too. The next motion fades in anyway.
- A raised arm is a second drawing. Let the value jump over the change with a key that steps, in the middle of a
  fast movement: `[12, 0.44, "step"], [13, 0.56]`. A page draws more pictures than the motion has frames and would
  show both arms in between.

## How it works

`crates/web` holds the evaluator and the player of motions, expressions, physics, blinking and breathing.
`Stage` is the safe part and has tests; `exports.rs` has the functions for a page, and only exists for WebAssembly:

| Function | |
|---|---|
| `room(bytes)` | memory for a file, which the page writes into; it is never given back, so a new model gets an instance of its own |
| `open(moc, …, physics, …, seed)` | a stage, 0 when the model cannot be read |
| `step(stage, seconds)` | goes on in time |
| `motion`, `expression` | start one from the contents of its file |
| `busy` | does a motion play? |
| `at(stage, part)`, `len(stage, part)` | where a list lies: names, meshes, points, colors, order, and the lists where the page writes values that it wants or adds |

`Player::added` in `crates/play` is what is put on top after motions and expressions and before physics, so that
hair swings when the head follows the pointer.

`Puppet` in `web/mascot.js` draws with WebGL 2: the modes normal, add, multiply and screen, masks (also
inverted), multiply and screen colors. The other blend modes and offscreens of version 5.3 are not drawn yet; the console says so.

## Checked

- `crates/web/tests/samples.rs`: the points are the same as those of the evaluator, a motion plays and ends, and
  what a page adds does not pile up.
- By eye and by script in a browser without a window, with three models of 62 meshes: 1 to 1.5 ms for the
  values and 1.5 to 3 ms for the picture, drawn by a processor alone on a machine that was busy. `player.wasm`
  has 280 KB, a model with a texture of 2048 pixels 0.6 to 0.7 MB.
