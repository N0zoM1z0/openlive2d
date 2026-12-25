// Short scenes on a full page: a model before a painted background, with a camera, light, weather and subtitles.
// docs/web-page.md says how to use it.
import { Puppet, Mascot } from './mascot.js';

const ease = (t) => t * t * (3 - 2 * t);
const mix = (a, b, t) => (Array.isArray(a) ? a.map((v, i) => mix(v, b[i], t)) : a + (b - a) * t);
const between = (a, b) => a + Math.random() * (b - a);

/** What moves in the air. `back` is drawn behind her, `front` before her; both are 1600 wide and 900 high. */
const WEATHER = {
  snow() {
    const flakes = Array.from({ length: 170 }, () => ({ x: between(0, 1600), y: between(0, 900), far: Math.random(), turn: between(0, 9) }));
    return (t, dt, { back, front }) => {
      for (const f of flakes) {
        const near = f.far > 0.86;
        f.y += (22 + 60 * f.far) * dt;
        f.x += (Math.sin(t * 0.6 + f.turn) * 14 - 6) * dt * (0.4 + f.far);
        if (f.y > 910) Object.assign(f, { y: -10, x: between(0, 1650) });
        const to = near ? front : back;
        to.globalAlpha = near ? 0.55 : 0.35 + 0.5 * f.far;
        to.fillStyle = '#fff';
        to.beginPath();
        to.arc(f.x, f.y, near ? 3 + 5 * (f.far - 0.86) * 7 : 1 + 2.2 * f.far, 0, 7);
        to.fill();
      }
    };
  },
  dust() {
    const motes = Array.from({ length: 60 }, () => ({ x: between(0, 1600), y: between(0, 900), turn: between(0, 9), size: between(0.8, 2.4) }));
    return (t, dt, { back, front }) => {
      motes.forEach((m, i) => {
        m.x += Math.sin(t * 0.3 + m.turn) * 7 * dt;
        m.y -= (3 + 3 * Math.sin(t * 0.5 + m.turn * 2)) * dt;
        if (m.y < -5) m.y = 905;
        const to = i % 4 ? back : front;
        to.globalAlpha = 0.25 + 0.3 * Math.sin(t * 0.9 + m.turn * 3);
        to.fillStyle = '#ffe9b8';
        to.beginPath();
        to.arc(m.x, m.y, m.size, 0, 7);
        to.fill();
      });
    };
  },
  stars() {
    const stars = Array.from({ length: 70 }, () => ({ x: between(0, 1600), y: between(0, 330), turn: between(0, 9), size: between(0.6, 1.7) }));
    return (t, dt, { back }) => {
      for (const s of stars) {
        back.globalAlpha = Math.max(0, 0.35 + 0.4 * Math.sin(t * 1.4 + s.turn * 5));
        back.fillStyle = '#e8f0ff';
        back.beginPath();
        back.arc(s.x, s.y, s.size, 0, 7);
        back.fill();
      }
    };
  },
  // A shot may have `sky`: 0 is an empty sky, 2 begins with one large burst.
  fireworks() {
    const TURN = Math.PI * 2;
    const COLORS = [['#fff6c8', '#d79bff'], ['#ffffff', '#c58bff'], ['#fff0a8', '#ff9ad0'], ['#fff3b0', '#ffb45e'], ['#ffffff', '#8fc4ff']]; // near the middle, at the rim
    const bursts = [];
    let wait = 0.3, seen = -1;
    const burst = (x, y, size, [inner, outer], ring) => {
      // the rays of a ball seen from one side: many are short because they come towards us
      const rays = Array.from({ length: Math.round(110 + size * 0.5) }, () => {
        const [a, z] = [Math.random() * TURN, between(-1, 1)];
        const far = Math.sqrt(1 - z * z) * between(0.86, 1.04);
        return [Math.cos(a) * far, Math.sin(a) * far, between(0.8, 1)];
      });
      const beads = ring ? Array.from({ length: 34 }, (_, k) => [Math.cos((k / 34) * TURN) * 1.35, Math.sin((k / 34) * TURN) * 0.95]) : [];
      return { x, y, size, inner, outer, rays, beads, age: 0, life: between(2, 2.6) };
    };
    const disc = (to, x, y, r, stops) => {
      const g = to.createRadialGradient(x, y, 0, x, y, r);
      for (const [at, color] of stops) g.addColorStop(at, color);
      to.fillStyle = g;
      to.fillRect(x - r, y - r, 2 * r, 2 * r);
    };
    return (t, dt, { back, glow, shot, number }) => {
      const sky = shot.sky ?? 1;
      const large = sky === 2 && number !== seen;
      if (number !== seen && sky === 2) wait = 0;
      seen = number;
      if (sky && (wait -= dt) < 0) {
        wait = large ? 1.5 : between(0.6, 1.9);
        const left = !large && Math.random() < 0.4;
        const b = burst(large ? 1190 : left ? between(560, 760) : between(1000, 1480), large ? 270 : between(110, 300), large ? 330 : between(95, 215), COLORS[Math.floor(Math.random() * COLORS.length)], large || Math.random() < 0.25);
        bursts.push(b);
        glow(b.outer, large ? 0.6 : 0.4);
      }
      back.globalCompositeOperation = 'lighter';
      back.lineCap = 'round';
      for (let i = bursts.length - 1; i >= 0; i--) {
        const b = bursts[i];
        b.age += dt;
        if (b.age > b.life) { bursts.splice(i, 1); continue; }
        const [grown, tail] = [1 - Math.exp(-3.4 * b.age), 1 - Math.exp(-3.4 * Math.max(0, b.age - 0.1 - b.age * 0.45))];
        const [left, drop] = [Math.max(0, 1 - b.age / b.life), 16 * b.age * b.age];
        const fade = left ** 1.3;
        // the light in the middle, and the haze it lights up
        back.globalAlpha = Math.min(1, fade * 1.1) * Math.exp(-1.1 * b.age);
        disc(back, b.x, b.y + drop, b.size * (0.35 + 0.65 * grown), [[0, '#ffffff'], [0.28, `${b.inner}cc`], [0.62, `${b.outer}44`], [1, `${b.outer}00`]]);
        back.globalAlpha = 0.3 * fade;
        disc(back, b.x, b.y + drop, b.size * 1.7, [[0, `${b.outer}88`], [1, `${b.outer}00`]]);
        // the rays, all of one colour in one stroke
        for (const [from, to, color, width] of [[tail, grown, b.outer, 1.9], [tail * 0.9, tail + (grown - tail) * 0.55, b.inner, 1.7]]) {
          back.globalAlpha = fade;
          back.strokeStyle = color;
          back.lineWidth = width * (0.7 + b.size / 400);
          back.beginPath();
          for (const [u, v, long] of b.rays) {
            back.moveTo(b.x + u * from * b.size * long, b.y + v * from * b.size * long + drop * from);
            back.lineTo(b.x + u * to * b.size * long, b.y + v * to * b.size * long + drop);
          }
          back.stroke();
        }
        // sparks at the ends, which twinkle as they go out; with some bursts a ring of beads around it
        back.fillStyle = '#ffffff';
        b.rays.forEach(([u, v, long], k) => {
          back.globalAlpha = fade * (b.age > 0.7 ? 0.35 + 0.65 * Math.abs(Math.sin(t * 11 + k * 2.4)) : 0.9);
          back.fillRect(b.x + u * grown * b.size * long - 1.2, b.y + v * grown * b.size * long + drop - 1.2, 2.4, 2.4);
        });
        for (const [u, v] of b.beads) {
          back.globalAlpha = fade;
          disc(back, b.x + u * grown * b.size, b.y + v * grown * b.size + drop, 5 + b.size / 40, [[0, '#ffffff'], [0.4, b.outer], [1, `${b.outer}00`]]);
        }
        // in the water: upside down, long and broken by the waves
        for (let k = 0; k < 16; k++) {
          const y = 590 + k * 13;
          const wide = b.size * (0.75 - Math.abs(k - 6) * 0.05) * (0.7 + 0.3 * Math.sin(t * 4 + k * 1.9));
          if (b.x > 700 && wide > 0) { back.globalAlpha = fade * 0.13; back.fillStyle = k % 3 ? b.outer : b.inner; back.fillRect(b.x - wide / 2 + Math.sin(t * 3 + k * 2.3) * 9, y, wide, 3.2); }
        }
      }
      back.globalCompositeOperation = 'source-over';
    };
  },
};

const STYLE = `
:host { position: fixed; inset: 0; z-index: 90; display: none; background: #08080c; user-select: none; }
:host(.open) { display: grid; place-items: center; }
.frame { position: relative; overflow: hidden; width: min(100vw, 177.78vh); aspect-ratio: 16 / 9; background: #111; opacity: 0; transition: opacity .7s; container-type: size; }
.frame.lit { opacity: 1; }
.frame > img, .frame > canvas { position: absolute; inset: 0; width: 100%; height: 100%; display: block; }
.frame > img, .back, .front { object-fit: cover; }
.frame > img { will-change: transform; }
.shade { position: absolute; inset: auto 0 0; height: 34%; background: linear-gradient(#0000, #0009); pointer-events: none; }
h2 { position: absolute; left: 5%; top: 6%; margin: 0; font: 600 4.6cqh/1.35 system-ui, "Hiragino Sans", "Noto Sans CJK JP", sans-serif; color: #fff; text-shadow: 0 1px 8px #000a; opacity: 0; transition: opacity .8s; }
h2 small { display: block; font-size: 2.6cqh; font-weight: 400; opacity: .85; }
p { position: absolute; left: 8%; right: 8%; bottom: 6.5%; margin: 0; text-align: center; font: 500 4.1cqh/1.45 system-ui, "Hiragino Sans", "Noto Sans CJK JP", sans-serif;
  color: #fff; text-shadow: 0 0 5px #000, 0 1px 3px #000; opacity: 0; transition: opacity .25s; text-wrap: balance; }
.on { opacity: 1 !important; }
nav { position: absolute; right: 2%; top: 3%; display: flex; gap: 6px; }
button { min-width: 40px; min-height: 40px; padding: 0 12px; border: 1px solid #fff5; border-radius: 10px; background: #0007; color: #fff; font: 14px/1 system-ui, sans-serif; cursor: pointer; }
button:hover, button:focus-visible { background: #7b2f45; }
@media (orientation: portrait) { .frame { width: 100vw; aspect-ratio: auto; height: min(100dvh, 150vw); } p { font-size: 5cqw; bottom: 5%; } h2 { font-size: 4.6cqw; top: 3%; right: 40%; } h2 small { font-size: 3.4cqw; } }`;

/**
 * `scenes`: { name: { model, back, light: { high, low }, weather, shots } }. `model` is a folder of `web/pack.py`, `back` a
 * picture. Each shot has `view` ([x, y, height] of the model's canvas in the middle of the frame, or two of them for a moving camera),
 * and may have `act` (a motion), `mood` (an expression), `look` ([x, y], -1 to 1), `seconds` and `line` (does she say something?).
 * `words`: `titles` and `lines` by scene (a list with a text or '' for every shot), `again`, `next`, `close`.
 * `step(dt, me)` is called for every picture, `closed()` when the visitor leaves.
 */
export function theatre(scenes, { words = {}, step, closed, opened } = {}) {
  const host = document.createElement('div');
  const root = host.attachShadow({ mode: 'open' });
  root.innerHTML = `<style>${STYLE}</style><div class="frame" role="dialog" aria-modal="true"><img alt=""><canvas class="back"></canvas><canvas class="her"></canvas>
    <canvas class="front"></canvas><div class="shade"></div><h2></h2><p role="status"></p><nav></nav></div>`;
  const [frame, image, back, her, front, title, text, nav] = ['.frame', 'img', '.back', '.her', '.front', 'h2', 'p', 'nav'].map((v) => root.querySelector(v));
  document.body.append(host);
  const names = Object.keys(scenes);
  const me = { name: '', puppet: null, mascot: null, layer: frame, shot: -1, over: false, spent: [] };
  const flat = [back, front].map((c) => { [c.width, c.height] = [1600, 900]; return c.getContext('2d'); });
  let run = 0;
  let scene, weather, clock, begun, flash, last, before;

  // a phone held upright shows a narrow part of the same shot: she then stands nearer to its middle
  const place = ([x, y, h]) => { const wide = frame.clientWidth / frame.clientHeight || 16 / 9, w = h * wide; x = 864 + (x - 864) * Math.min(1, (wide * 9) / 16); return [x - w / 2, Math.min(y, 2296 - h / 2) - h / 2, w, h]; };
  const views = (shot) => { const v = shot.view ?? [864, 1150, 2200]; return Array.isArray(v[0]) ? v : [v, v]; };
  const start = (i) => {
    me.shot = i;
    begun = clock;
    const shot = scene.shots[i];
    if (shot.mood !== undefined) me.puppet.express(shot.mood);
    if (shot.act) { me.puppet.play(shot.act); me.mascot.last = shot.act; }
    const line = words.lines?.[me.name]?.[i] ?? '';
    text.classList.toggle('on', !!line);
    if (line) { text.textContent = line; if (shot.line !== false) me.mascot.say(Math.min(0.4 + line.length * 0.1, 3)); }
    title.classList.toggle('on', i === 0);
    const near = 2200 / views(shot)[1][2] - 1; // close to her the place behind is out of focus
    image.style.filter = near > 0.3 ? `blur(${(near * 1.3).toFixed(1)}px)` : '';
  };
  const picture = (now, id) => {
    if (id !== run) return;
    const dt = Math.min((now - last) / 1000, 0.1);
    last = now;
    clock += dt;
    const begin = performance.now();
    const shot = scene.shots[me.shot];
    const since = clock - begun;
    const long = shot.seconds ?? 3;
    if (since >= long && !(shot.act && me.puppet.busy)) {
      if (me.shot + 1 < scene.shots.length) return start(me.shot + 1), requestAnimationFrame((t) => picture(t, id));
      if (!me.over) { me.over = true; text.classList.remove('on'); nav.querySelector('.again').focus({ preventScroll: true }); }
    }
    if (shot.look) me.mascot.look(...shot.look);
    me.mascot.quiet = 0;
    me.mascot.next = 99; // nothing of her own accord
    me.mascot.step(dt);
    // the camera, and the background that follows it by less
    const [from, to] = views(shot);
    const v = mix(from, to, ease(Math.min(since / long, 1)));
    const area = place(v);
    const ratio = Math.min(devicePixelRatio, 2);
    me.puppet.resize(Math.round(her.clientWidth * ratio), Math.round(her.clientHeight * ratio), area);
    const zoom = 1.04 + Math.max(0, 2200 / v[2] - 1) * 0.38;
    const room = (zoom - 1) / 2; // how far it can go before its edge shows
    const limit = (n) => Math.max(-room, Math.min(room, n));
    const [ox, oy] = [limit(((864 - v[0]) / area[2]) * 0.6), limit(((1000 - (area[1] + area[3] / 2)) / area[3]) * 0.22)];
    image.style.transform = back.style.transform = `translate(${ox * 100}%, ${oy * 100}%) scale(${zoom})`;
    // light: that of the place, and for a moment that of a firework
    flash.left *= Math.exp(-2.2 * dt);
    const { high, low } = scene.light ?? { high: [1, 1, 1], low: [1, 1, 1] };
    me.puppet.light = { high: high.map((c, i) => c + flash.color[i] * flash.left), low: low.map((c, i) => c + flash.color[i] * flash.left * 0.4) };
    for (const c of flat) c.clearRect(0, 0, 1600, 900);
    weather?.(clock, dt, { back: flat[0], front: flat[1], shot, number: me.shot, glow: (color, power) => { flash = { color: [1, 3, 5].map((k) => parseInt(color.slice(k, k + 2), 16) / 255), left: power }; } });
    step?.(dt, me);
    me.puppet.draw();
    me.spent.push(performance.now() - begin);
    if (me.spent.length > 300) me.spent.shift();
    requestAnimationFrame((t) => picture(t, id));
  };

  /** Show one scene. The last one asked for wins. */
  me.open = async (name) => {
    const id = ++run;
    if (!host.classList.contains('open')) { before = document.activeElement; host.classList.add('open'); document.documentElement.style.overflow = 'hidden'; opened?.(me); }
    frame.classList.remove('lit');
    try {
      const chosen = scenes[name];
      const picture_ = new Image();
      picture_.src = chosen.back;
      const [puppet] = await Promise.all([Puppet.fetch(chosen.model).then(() => (id === run ? Puppet.load(her, chosen.model) : null)), picture_.decode(), new Promise((r) => setTimeout(r, 500))]);
      if (id !== run) return puppet?.free(), false;
      me.puppet?.free();
      puppet.wide = 0; // the canvas belongs to a new one
      Object.assign(me, { name, puppet, over: false, mascot: new Mascot(puppet, { sway: 0.5, still: ['trumpet', 'cover'] }) });
      scene = chosen;
      image.src = chosen.back;
      weather = WEATHER[chosen.weather]?.();
      flash = { color: [0, 0, 0], left: 0 };
      clock = 0;
      const [heading, below] = [words.titles?.[name]].flat();
      title.textContent = heading ?? '';
      if (below) title.append(Object.assign(document.createElement('small'), { textContent: below }));
      for (let i = 0; i < 40; i++) puppet.step(1 / 30);
      start(0);
      last = performance.now();
      picture(last, id);
      frame.classList.add('lit');
      nav.querySelector('.close').focus({ preventScroll: true });
      return true;
    } catch (e) {
      if (id === run) me.close();
      throw e;
    }
  };
  me.close = () => {
    run++;
    me.puppet?.free();
    me.puppet = null;
    host.classList.remove('open');
    document.documentElement.style.overflow = '';
    before?.focus?.({ preventScroll: true });
    closed?.();
  };
  const go = (by) => me.open(names[(names.indexOf(me.name) + by + names.length) % names.length]);
  for (const [name, sign, act] of [['again', '↻', () => me.open(me.name)], ['next', '→', () => go(1)], ['close', '✕', () => me.close()]]) {
    const b = Object.assign(document.createElement('button'), { type: 'button', className: name, textContent: sign, onclick: act });
    nav.append(b);
  }
  me.speak = (other) => {
    words = other;
    for (const b of nav.children) { b.title = words[b.className] ?? b.className; b.setAttribute('aria-label', b.title); }
    if (me.puppet && me.shot >= 0) text.textContent = words.lines?.[me.name]?.[me.shot] ?? '';
  };
  me.speak(words);
  addEventListener('keydown', (e) => {
    if (!host.classList.contains('open')) return;
    if (e.key === 'Escape') me.close(); else if (e.key === 'ArrowRight') go(1); else if (e.key === 'ArrowLeft') go(-1); else return;
    e.preventDefault();
  });
  return me;
}
