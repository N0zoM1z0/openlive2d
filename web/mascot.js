// A Live2D model in the corner of a web page, on our own player. docs/web-page.md says how to use it.
const here = import.meta.url;

const VERTEX = `#version 300 es
in vec2 point; in vec2 uv; uniform vec4 view; out vec2 at;
void main() { at = uv; gl_Position = vec4(point * view.xy + view.zw, 0.0, 1.0); }`;
const FRAGMENT = `#version 300 es
precision mediump float;
in vec2 at; uniform sampler2D picture, mask; uniform vec2 size; uniform float opacity; uniform int masked;
uniform vec3 multiply, screen, high, low; out vec4 color;
void main() {
  color = texture(picture, at);
  color.rgb *= multiply;
  color.rgb += screen * color.a - color.rgb * screen;
  color.rgb *= mix(low, high, gl_FragCoord.y / size.y);
  if (masked != 0) { float m = texture(mask, gl_FragCoord.xy / size).a; color *= masked == 1 ? m : 1.0 - m; }
  color *= opacity;
}`;

const DAY = { high: [1, 1, 1], low: [1, 1, 1] };

const get = async (url) => {
  const answer = await fetch(url);
  if (!answer.ok) throw new Error(`${url}: ${answer.status}`);
  return answer;
};

const kept = new Map();
/** What `load` brings, once for each key. A failure is not kept, so the next try starts again. */
const once = (key, load) => {
  if (!kept.has(key)) kept.set(key, load().catch((e) => { kept.delete(key); throw e; }));
  return kept.get(key);
};

/** The model itself: files in, a picture for every step out. */
export class Puppet {
  /** Bring the files of a model, so that `load` finds them later. */
  static fetch(folder) {
    return once(String(folder), async () => {
      const file = (name) => new URL(name, folder);
      const facts = await get(file('model.json')).then((a) => a.json());
      const bytes = (name) => (name ? get(file(name)).then((a) => a.arrayBuffer()) : new ArrayBuffer(0));
      const [moc, physics, ...pictures] = await Promise.all([
        bytes(facts.moc), bytes(facts.physics), ...facts.textures.map((name) => get(file(name)).then((a) => a.blob())),
      ]);
      return { facts, moc, physics, pictures };
    });
  }

  static async load(canvas, folder) {
    const [code, { facts, moc, physics, pictures }] = await Promise.all([
      once('player', () => get(new URL('player.wasm', here)).then((a) => a.arrayBuffer()).then((b) => WebAssembly.compile(b))), Puppet.fetch(folder),
    ]);
    const [instance, ...maps] = await Promise.all([
      WebAssembly.instantiate(code, {}), ...pictures.map((b) => createImageBitmap(b, { premultiplyAlpha: 'premultiply' })),
    ]);
    const puppet = new Puppet(canvas, instance.exports, moc, physics, maps);
    for (const map of maps) map.close();
    puppet.learn(facts);
    return puppet;
  }

  constructor(canvas, core, moc, physics, pictures) {
    this.canvas = canvas;
    this.core = core;
    const put = (data) => {
      const at = core.room(data.byteLength);
      new Uint8Array(core.memory.buffer, at, data.byteLength).set(new Uint8Array(data));
      return [at, data.byteLength];
    };
    this.stage = core.open(...put(moc), ...put(physics), (Math.random() * 2 ** 32) >>> 0);
    if (!this.stage) throw new Error('the model cannot be read');
    const facts = JSON.parse(new TextDecoder().decode(this.part(0, Uint8Array)));
    this.size = facts.canvas;
    this.number = new Map(facts.parameters.map((id, i) => [id, i]));
    this.light = { high: [1, 1, 1], low: [1, 1, 1] }; // the light on her: a colour above and one below, 1 is as she was drawn
    this.meshes = [];
    const m = this.part(1, Int32Array);
    const masks = this.part(4, Int32Array);
    for (let i = 0; i < m.length; i += 10) {
      const [texture, first, vertices, index, indices, flags, mask, count, mode, uv] = m.subarray(i, i + 10);
      this.meshes.push({ texture, first, vertices, index, indices, flags, mode, uv, masks: [...masks.subarray(mask, mask + count)] });
    }
    const other = this.meshes.map((v) => v.mode).filter((v) => ![0, 1, 2, 3, 6, 10].includes(v));
    if (other.length || facts.offscreens) console.warn(`not drawn yet: blend modes ${other}, ${facts.offscreens} offscreens`);
    this.prepare(pictures);
  }

  part(what, Kind) {
    return new Kind(this.core.memory.buffer, this.core.at(this.stage, what), this.core.len(this.stage, what));
  }

  has(id) { return this.number.has(id); }
  /** Ask for a value; null gives it back to blinking, breathing and physics. */
  set(id, value) {
    const i = this.number.get(id);
    if (i !== undefined) this.part(8, Float32Array)[i] = value ?? NaN;
  }
  value(id) { return this.part(9, Float32Array)[this.number.get(id)]; }
  /** Put something on top of what motions and expressions say. */
  add(id, value) {
    const i = this.number.get(id);
    if (i !== undefined) this.part(10, Float32Array)[i] = value;
  }

  /** Motions and expressions by name, as the contents of their files. */
  learn({ motions = {}, expressions = {} }) {
    const keep = (files) => new Map(Object.entries(files).map(([name, file]) => {
      const data = new TextEncoder().encode(JSON.stringify(file));
      const at = this.core.room(data.length);
      new Uint8Array(this.core.memory.buffer, at, data.length).set(data);
      return [name, [at, data.length]];
    }));
    this.motions = keep(motions);
    this.expressions = keep(expressions);
  }
  play(name) { return this.motions.has(name) && !!this.core.motion(this.stage, ...this.motions.get(name), 0); }
  express(name) { return this.expressions.has(name) && !!this.core.expression(this.stage, ...this.expressions.get(name)); }
  get busy() { return !!this.core.busy(this.stage); }

  prepare(pictures) {
    const gl = this.canvas.getContext('webgl2', { alpha: true, antialias: true, premultipliedAlpha: true });
    if (!gl) throw new Error('no WebGL2');
    this.gl = gl;
    const program = gl.createProgram();
    for (const [kind, text] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]]) {
      const shader = gl.createShader(kind);
      gl.shaderSource(shader, text);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(program));
    gl.useProgram(program);
    this.program = program;
    this.u = Object.fromEntries(['view', 'picture', 'mask', 'size', 'opacity', 'masked', 'multiply', 'screen', 'high', 'low']
      .map((n) => [n, gl.getUniformLocation(program, n)]));
    gl.uniform1i(this.u.picture, 0);
    gl.uniform1i(this.u.mask, 1);

    const points = this.part(5, Float32Array);
    const uv = new Float32Array(points.length);
    const from = this.part(2, Float32Array);
    const index = new Uint16Array(this.part(3, Uint16Array));
    for (const m of this.meshes) {
      uv.set(from.subarray(m.uv, m.uv + 2 * m.vertices), 2 * m.first);
      for (let i = m.index; i < m.index + m.indices; i++) index[i] += m.first;
    }
    this.buffers = [];
    const make = () => { const b = gl.createBuffer(); this.buffers.push(b); return b; };
    const attribute = (name, data, use) => {
      const buffer = make();
      gl.bindBuffer(gl.ARRAY_BUFFER, buffer);
      gl.bufferData(gl.ARRAY_BUFFER, data, use);
      const at = gl.getAttribLocation(program, name);
      gl.enableVertexAttribArray(at);
      gl.vertexAttribPointer(at, 2, gl.FLOAT, false, 0, 0);
      return buffer;
    };
    attribute('uv', uv, gl.STATIC_DRAW);
    this.points = attribute('point', points, gl.DYNAMIC_DRAW);
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, make());
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, index, gl.STATIC_DRAW);

    this.pictures = pictures.map((picture) => {
      const texture = gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, texture);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, picture);
      gl.generateMipmap(gl.TEXTURE_2D);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
      return texture;
    });
    this.maskPicture = gl.createTexture();
    this.maskPlace = gl.createFramebuffer();
    gl.enable(gl.BLEND);
  }

  /** Give everything back to the graphics card. The canvas can then show another model, or already does. */
  free() {
    const { gl } = this;
    for (const t of [...this.pictures, this.maskPicture]) gl.deleteTexture(t);
    for (const b of this.buffers) gl.deleteBuffer(b);
    gl.deleteFramebuffer(this.maskPlace);
    gl.deleteProgram(this.program);
  }

  /** `area`: x, y, width and height of what is seen, in pixels of the model's canvas. */
  resize(width, height, area = [0, 0, ...this.size]) {
    const { gl, canvas } = this;
    this.look(area);
    if (this.wide === width && this.high === height) return;
    [this.wide, this.high] = [width, height];
    canvas.width = width;
    canvas.height = height;
    gl.viewport(0, 0, width, height);
    gl.uniform2f(this.u.size, width, height);
    gl.activeTexture(gl.TEXTURE1);
    gl.bindTexture(gl.TEXTURE_2D, this.maskPicture);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, width, height, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    for (const side of [gl.TEXTURE_WRAP_S, gl.TEXTURE_WRAP_T]) gl.texParameteri(gl.TEXTURE_2D, side, gl.CLAMP_TO_EDGE);
    gl.bindFramebuffer(gl.FRAMEBUFFER, this.maskPlace);
    gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, this.maskPicture, 0);
    gl.bindFramebuffer(gl.FRAMEBUFFER, null);
  }

  /** Move the camera: the same `area` as for `resize`, cheap enough for every picture. */
  look(area) {
    this.area = area;
    const [x, y, w, h] = area;
    this.gl.uniform4f(this.u.view, 2 / w, -2 / h, -1 - (2 * x) / w, 1 + (2 * y) / h);
  }

  step(dt) { this.core.step(this.stage, dt); }

  draw() {
    const { gl, u } = this;
    gl.bindBuffer(gl.ARRAY_BUFFER, this.points);
    gl.bufferSubData(gl.ARRAY_BUFFER, 0, this.part(5, Float32Array));
    const looks = this.part(6, Float32Array);
    let bound = -1;
    gl.activeTexture(gl.TEXTURE1);
    const mesh = (i) => {
      const m = this.meshes[i];
      if (m.flags & 4) gl.disable(gl.CULL_FACE); else gl.enable(gl.CULL_FACE);
      if (m.texture !== bound) {
        bound = m.texture;
        gl.activeTexture(gl.TEXTURE0);
        gl.bindTexture(gl.TEXTURE_2D, this.pictures[bound]);
        gl.activeTexture(gl.TEXTURE1); // where the mask is
      }
      gl.drawElements(gl.TRIANGLES, m.indices, gl.UNSIGNED_SHORT, 2 * m.index);
    };
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT);
    let present = '';
    for (const i of this.part(7, Uint32Array)) {
      const m = this.meshes[i];
      const [seen, opacity, ...colors] = looks.subarray(8 * i, 8 * i + 8);
      if (!seen) continue;
      const masks = m.masks.filter((v) => v >= 0);
      if (masks.length && masks.join() !== present) {
        present = masks.join();
        gl.bindTexture(gl.TEXTURE_2D, null);
        gl.bindFramebuffer(gl.FRAMEBUFFER, this.maskPlace);
        gl.clear(gl.COLOR_BUFFER_BIT);
        gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
        gl.uniform1i(u.masked, 0);
        gl.uniform1f(u.opacity, 1);
        masks.forEach(mesh);
        gl.bindFramebuffer(gl.FRAMEBUFFER, null);
        gl.bindTexture(gl.TEXTURE_2D, this.maskPicture);
      }
      if (m.mode === 1) gl.blendFuncSeparate(gl.ONE, gl.ONE, gl.ZERO, gl.ONE);
      else if (m.mode === 2) gl.blendFuncSeparate(gl.DST_COLOR, gl.ONE_MINUS_SRC_ALPHA, gl.ZERO, gl.ONE);
      else if (m.mode === 3) gl.blendFunc(gl.ONE, gl.ONE); // add
      else if (m.mode === 6) gl.blendFuncSeparate(gl.DST_COLOR, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA); // multiply
      else if (m.mode === 10) gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_COLOR); // screen
      else gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
      gl.uniform1i(u.masked, masks.length ? (m.flags & 8 ? 2 : 1) : 0);
      gl.uniform1f(u.opacity, opacity);
      gl.uniform3f(u.multiply, ...colors.slice(0, 3));
      gl.uniform3f(u.screen, ...colors.slice(3));
      const { high, low } = m.mode === 2 || m.mode === 6 ? DAY : this.light; // a shadow has no light of its own
      gl.uniform3f(u.high, ...high);
      gl.uniform3f(u.low, ...low);
      mesh(i);
    }
  }
}

const near = (speed, dt) => 1 - Math.exp(-speed * dt);
const limit = (v) => Math.max(-1, Math.min(1, v));

const one = (list) => list[Math.floor(Math.random() * list.length)];
const between = (a, b) => a + Math.random() * (b - a);

/**
 * What a mascot does, by names of motions of its model. Names that a model does not have are passed over.
 * `idle` now and then of its own accord, `hello` at the start and after a long pause, `link` when the pointer
 * rests on a link, `touch` for each place that `where` knows, `enough` after five touches in five seconds,
 * `still` are motions with a head that must not follow the pointer. `moods` are expressions: `near` while the
 * pointer is over her, `alone` when nothing has happened for a minute, `calm` otherwise. `sway`: how much she
 * moves by herself, 1 is lively.
 */
const HABITS = {
  idle: [], hello: '', link: '', enough: '', still: [], touch: {}, moods: {}, sway: 1,
  area: null, // what is seen: x, y, width and height in pixels of the model's canvas; default: all of it
  eyes: null, // the point between the eyes, in the same pixels; default: a quarter from the top of the area
  where: () => 'body', // which place lies at x, y of the canvas; '' is none, there the page below gets the pointer
};

/** How she behaves: motions for what happens to her, and small movements in between. */
export class Mascot {
  constructor(puppet, habits = {}) {
    this.puppet = puppet;
    this.habits = { ...HABITS, ...habits };
    this.time = 0;
    this.goal = { x: 0, y: 0, age: 99 };
    this.eyes = { x: 0, y: 0 };
    this.head = { x: 0, y: 0 };
    this.free = 1; // how much of her looking around is her own, less while a motion plays
    this.calm = 1; // the same for swaying
    this.talk = { left: 0, now: 0, mouth: 0, wait: 0 };
    this.pokes = [];
    this.quiet = 0; // seconds without anything
    this.next = between(9, 15); // when she does something of her own accord
    this.last = '';
    this.near = false; // the pointer is over her
    this.mood = '';
  }

  look(x, y) {
    if (this.quiet > 45) this.act(this.habits.hello); // welcome back
    this.goal = { x: limit(x), y: limit(y), age: 0 };
    this.quiet = 0;
  }
  say(seconds) { this.talk.left = seconds; }
  act(name) {
    if (!this.puppet.play(name)) return false;
    this.last = name;
    this.quiet = 0;
    this.next = between(11, 22);
    return true;
  }
  /** Somebody touches her; answers what she does. */
  poke(where) {
    this.pokes = [...this.pokes.filter((t) => this.time - t < 5), this.time];
    const enough = this.pokes.length > 4 && this.act(this.habits.enough);
    if (enough) this.pokes = [];
    else this.act(this.other(this.habits.touch[where]));
    return this.last;
  }
  /** One of the motions that this model has, not the last one again. */
  other(list = []) {
    list = list.filter((v) => this.puppet.motions?.has(v));
    return one(list.length > 1 ? list.filter((v) => v !== this.last) : list);
  }

  step(dt) {
    const p = this.puppet;
    const { moods, still: calmly, sway } = this.habits;
    const mood = (this.near ? moods.near : this.quiet > 60 ? moods.alone : moods.calm) ?? '';
    if (mood !== this.mood) { this.mood = mood; p.express(mood); }
    const t = (this.time += dt);
    this.goal.age += dt;
    this.quiet += dt;
    if (!p.busy && (this.next -= dt) < 0) {
      if (!this.act(this.other(this.habits.idle))) this.next = 10;
    }
    const near_ = this.goal.age < 3;
    const to = near_ ? this.goal : { x: Math.sin(t * 0.37) * 0.3 + Math.sin(t * 0.83 + 2) * 0.15, y: Math.sin(t * 0.29 + 1) * 0.18 };
    // First the eyes, then the head, then the body
    for (const axis of ['x', 'y']) {
      this.eyes[axis] += (to[axis] - this.eyes[axis]) * near(12, dt);
      this.head[axis] += (to[axis] - this.head[axis]) * near(near_ ? 4.5 : 2, dt);
    }
    const still = p.busy && calmly.includes(this.last);
    this.free += ((still ? 0 : p.busy ? 0.35 : 1) - this.free) * near(5, dt);
    this.calm += ((still ? 0.1 : sway) - this.calm) * near(5, dt);
    this.talk.left -= dt;
    // As drawn films do it: a few drawings of the mouth in turn, not one that glides. In between it is never seen for long
    if ((this.talk.wait -= dt) < 0) {
      this.talk.wait = between(0.09, 0.16);
      this.talk.mouth = this.talk.left > 0 ? one([0, 0.3, 0.5, 0.62].filter((v) => v !== this.talk.mouth)) : 0;
    }
    this.talk.now += (this.talk.mouth - this.talk.now) * near(45, dt);
    const { x, y } = this.head;
    const [f, c] = [this.free, this.calm];
    p.add('ParamEyeBallX', this.eyes.x * 0.9 * f);
    p.add('ParamEyeBallY', this.eyes.y * 0.8 * f);
    p.add('ParamAngleX', x * 26 * f);
    p.add('ParamAngleY', y * 20 * f + Math.sin(t * 1.1) * c);
    p.add('ParamAngleZ', -x * y * 8 * f + Math.sin(t * 0.73) * 2.2 * c);
    p.add('ParamBodyAngleX', x * 4 * f + Math.sin(t * 0.61) * c);
    p.add('ParamBodyAngleZ', x * 1.5 * f + Math.sin(t * 0.47 + 1) * 1.2 * c);
    p.add('ParamMouthOpenY', this.talk.now);
    p.add('ParamArmR', Math.sin(t * 0.9) * 0.8);
    p.add('ParamArmL', Math.sin(t * 0.9 + 1) * 0.8);
    // A light wind that comes and goes, for a model that has one
    p.add('ParamWind', 0.28 + 0.2 * Math.sin(t * 0.8) + 0.14 * Math.sin(t * 2.1 + 1) + 0.1 * Math.sin(t * 0.23));
    p.step(dt);
  }
}

const STYLE = `
:host { position: fixed; right: 8px; bottom: 0; width: var(--width); z-index: 50; pointer-events: none; user-select: none; }
canvas { display: block; width: 100%; transition: opacity .25s, translate .35s; }
.over canvas { pointer-events: auto; cursor: pointer; touch-action: pan-y; }
.gone canvas { opacity: 0; translate: 0 30%; pointer-events: none; }
p { position: absolute; left: 56%; bottom: 100%; translate: -50% 4px; margin: 0; padding: 8px 14px; max-width: 220px; width: max-content;
  box-sizing: border-box; font: 14px/1.5 system-ui, sans-serif; color: #40302c; background: #fffdf8; border: 1px solid #d9c9bd; border-radius: 14px;
  box-shadow: 0 4px 14px #0002; opacity: 0; transition: opacity .25s; }
p.on { opacity: 1; }
nav { position: absolute; right: calc(100% - 78px); bottom: 10px; display: grid; gap: 6px; justify-items: end; pointer-events: auto; }
button { font: 12px/1 system-ui, sans-serif; padding: 9px 12px; border: 1px solid #d9c9bd; border-radius: 9px; background: #fffdf8; color: #40302c; cursor: pointer; }
button:hover, button[aria-pressed=true], button[aria-expanded=true] { background: #7b2f45; border-color: #7b2f45; color: #fff; }
button[aria-busy=true] { background: linear-gradient(90deg, #7b2f45 40%, #b98a97 50%, #7b2f45 60%) 0 / 250% 100%; color: #fff; animation: wait 1s linear infinite; }
@keyframes wait { from { background-position: 100% 0; } to { background-position: -25% 0; } }
.list { display: grid; gap: 5px; max-height: min(60vh, 420px); overflow: auto; padding: 8px; border-radius: 13px; background: #fffdf8f2;
  border: 1px solid #d9c9bd; box-shadow: 0 4px 18px #0003; }
.list button { text-align: left; white-space: nowrap; }
.list[hidden], .gone .list, .gone .more { display: none; }
@media (max-width: 720px) { :host { width: calc(var(--width) * .57); right: 0; } p { font-size: 12px; } nav { right: calc(100% - 44px); bottom: 4px; } }`;

/**
 * Put a mascot in the corner of the page. `outfits`: { name: folder }, each made with `web/pack.py`.
 * `habits`: see above. `words`: texts for `hello`, `link` (with %s for its text), `hide`, `show`, `outfits` (the button that
 * opens the list), `names` and `outfit` by name (what the list shows, what she says in it), `failed`, and a list for
 * each motion. `me.speak(words)` changes them later, for another language. `width` in pixels, `memory`: where the browser keeps outfit and hiding.
 * `step(dt, me)` is called for every picture, for what a page wants to add.
 */
export async function attach(outfits, { habits = {}, words = {}, width = 290, memory = 'mascot', step } = {}) {
  const store = (() => { try { return JSON.parse(localStorage.getItem(memory)) ?? {}; } catch { return {}; } })();
  const remember = (more) => { Object.assign(store, more); try { localStorage.setItem(memory, JSON.stringify(store)); } catch { /* private window */ } };
  const host = document.createElement('div');
  const root = host.attachShadow({ mode: 'open' });
  root.innerHTML = `<style>:host { --width: ${width}px; } ${STYLE}</style><div class="all"><p role="status"></p><div class="place"></div><nav></nav></div>`;
  const [all, bubble, place, nav] = ['.all', 'p', '.place', 'nav'].map((v) => root.querySelector(v));
  document.body.append(host);
  const me = { puppet: null, mascot: null, host, layer: all, spent: [], outfit: '', paused: false };
  const names = Object.keys(outfits);
  const canvas = document.createElement('canvas'); // one for all outfits: browsers only allow a few contexts at a time
  canvas.setAttribute('aria-hidden', 'true');
  place.append(canvas);
  let area;

  const fit = () => {
    const width = canvas.clientWidth;
    const ratio = Math.min(devicePixelRatio, 2);
    canvas.style.height = `${(width * area[3]) / area[2]}px`;
    me.puppet.resize(Math.round(width * ratio), Math.round((width * ratio * area[3]) / area[2]), area);
  };
  addEventListener('resize', () => me.puppet && fit());

  let quiet;
  me.say = (text) => {
    if (!text || store.hidden) return;
    if (Array.isArray(text)) text = one(text);
    bubble.textContent = text;
    bubble.classList.add('on');
    me.mascot.say(Math.min(0.4 + text.length * 0.12, 2.5));
    clearTimeout(quiet);
    quiet = setTimeout(() => bubble.classList.remove('on'), 3500);
  };

  let wanted = '';
  /** Change the outfit. Whoever asks last gets it, however long the files take. Says whether it happened. */
  me.wear = async (name) => {
    wanted = name;
    label();
    try {
      await Puppet.fetch(outfits[name]);
      if (wanted !== name) return false;
      const puppet = await Puppet.load(canvas, outfits[name]);
      const old = me.puppet;
      area = habits.area ?? [0, 0, ...puppet.size];
      me.puppet = puppet;
      old?.free();
      if (me.mascot) Object.assign(me.mascot, { puppet, mood: '' }); else me.mascot = new Mascot(puppet, habits);
      me.outfit = name;
      fit();
      for (let i = 0; i < 30; i++) puppet.step(1 / 30); // hair and clothes come to rest before she is seen
      if (wanted !== name) return false;
      remember({ outfit: name });
      return true;
    } catch (e) {
      if (wanted === name) wanted = me.outfit;
      if (!me.puppet) throw e;
      console.error(e);
      me.say(words.failed ?? '…');
      return false;
    } finally { label(); }
  };

  const button = (more) => Object.assign(document.createElement('button'), { type: 'button', ...more });
  const list = Object.assign(document.createElement('div'), { className: 'list', hidden: true });
  const more = button({ className: 'more', hidden: names.length < 2 });
  const hide = button({ className: 'hide' });
  for (const name of names) {
    const b = button({ onclick: () => me.wear(name).then((done) => { if (done) { me.mascot.act(me.mascot.habits.link); me.say(words.outfit?.[name]); } }) });
    b.dataset.name = name;
    b.addEventListener('pointerenter', () => Puppet.fetch(outfits[name]).catch(() => {}));
    list.append(b);
  }
  more.onclick = async () => {
    list.hidden = !list.hidden;
    label();
    for (const name of names) if (!list.hidden) await Puppet.fetch(outfits[name]).catch(() => {}); // one after another, while she reads the list
  };
  nav.append(list, more, hide);
  /** Texts and marks of all buttons, after whatever has changed. */
  const label = () => {
    more.textContent = words.outfits ?? 'Outfits';
    more.setAttribute('aria-expanded', !list.hidden);
    hide.textContent = store.hidden ? (words.show ?? 'Show') : (words.hide ?? 'Hide');
    for (const b of list.children) {
      const { name } = b.dataset;
      b.textContent = words.names?.[name] ?? name;
      b.setAttribute('aria-pressed', name === me.outfit && name === wanted);
      b.setAttribute('aria-busy', name === wanted && name !== me.outfit);
    }
  };
  me.speak = (other) => { words = other; label(); };
  const show = (seen) => {
    remember({ hidden: !seen });
    all.classList.toggle('gone', !seen);
    if (!seen) bubble.classList.remove('on');
    label();
  };
  hide.onclick = () => { show(!!store.hidden); if (!store.hidden) { me.mascot.act(me.mascot.habits.hello); me.say(words.hello); } };

  const under = (e) => {
    const r = me.puppet.canvas.getBoundingClientRect();
    return me.mascot.habits.where(area[0] + ((e.clientX - r.left) / r.width) * area[2], area[1] + ((e.clientY - r.top) / r.height) * area[3]);
  };
  await me.wear(outfits[store.outfit] ? store.outfit : names[0]);
  show(!store.hidden);
  addEventListener('pointermove', (e) => {
    const r = me.puppet.canvas.getBoundingClientRect();
    const [x, y] = habits.eyes ?? [area[0] + area[2] / 2, area[1] + area[3] / 4];
    const eye = { x: r.left + (r.width * (x - area[0])) / area[2], y: r.top + (r.height * (y - area[1])) / area[3] };
    me.mascot.look((e.clientX - eye.x) / (innerWidth * 0.45), (eye.y - e.clientY) / (innerHeight * 0.4));
    me.mascot.near = !store.hidden && !!under(e);
    all.classList.toggle('over', me.mascot.near); // elsewhere the page below gets the pointer
  }, { passive: true });
  place.addEventListener('click', (e) => {
    const where = under(e);
    if (where) me.say(one(words[me.mascot.poke(where)] ?? ['♪']));
  });
  document.addEventListener('pointerover', (e) => {
    const link = e.target.closest?.('a[href]');
    if (!link || !words.link || link === me.link) return;
    me.link = link;
    if (!me.puppet.busy) me.mascot.act(me.mascot.habits.link);
    me.say(words.link.replace('%s', link.textContent.trim().slice(0, 24)));
  });

  let last = performance.now();
  const frame = (now) => {
    const dt = Math.min((now - last) / 1000, 0.1);
    last = now;
    if (!store.hidden && !me.paused) {
      const begin = performance.now();
      me.mascot.step(dt);
      step?.(dt, me);
      const middle = performance.now();
      me.puppet.draw();
      me.spent.push([middle - begin, performance.now() - middle]);
      if (me.spent.length > 300) me.spent.shift();
    }
    requestAnimationFrame(frame); // does not run while the tab is hidden
  };
  requestAnimationFrame(frame);
  if (!store.hidden) { me.mascot.act(me.mascot.habits.hello); me.say(words.hello); }
  return me;
}
