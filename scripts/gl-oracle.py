"""Draw models with the reference's own shaders, in software and without a window.

    python -I scripts/gl-oracle.py SHADERS LIST.json...

SHADERS is the folder `values/shader` from the resources of the reference's
jar. Every LIST.json comes from `cargo run --release -p l2d-render --example
draw_list`; the picture goes next to it as LIST.rgba, where the renderer's
tests look for it, and as LIST.png on white. Needs moderngl, numpy and Pillow, and Mesa for EGL.
"""

import json
import os
import pathlib
import re
import sys

os.environ.pop("DISPLAY", None)
os.environ.pop("WAYLAND_DISPLAY", None)
os.environ.update(
    EGL_PLATFORM="surfaceless", LIBGL_ALWAYS_SOFTWARE="1", GALLIUM_DRIVER="llvmpipe",
    LP_NUM_THREADS="1",
)

import moderngl  # noqa: E402
import numpy as np  # noqa: E402
from PIL import Image  # noqa: E402

# The reference's numbers for the color and alpha modes, in the order of the files.
COLORS = [0, 1, 2, 3, 4, 6, 8, 9, 11, 16, 18, 19, 24, 26, 28, 31, 46, 50]
ALPHAS = [0, 2, 4, 10, 12]
OLD = {1: "1000", 2: "2000"}
IDENTITY = tuple(np.eye(4, dtype="f4").flatten())


class Painter:
    def __init__(self, shaders, size):
        self.gl = moderngl.create_context(standalone=True, backend="egl", require=330)
        self.shaders = pathlib.Path(shaders)
        self.size = size
        self.programs = {}
        self.pool = []

    def program(self, path, **macros):
        key = (path, tuple(sorted(macros.items())))
        if key not in self.programs:
            text = (self.shaders / path).read_text(encoding="utf-8")
            parts = [re.search(rf"<{p}><!\[CDATA\[(.*?)\]\]>", text, re.S)[1].strip() for p in ("vertex", "fragment")]
            for name, value in macros.items():
                parts[1] = parts[1].replace("${%s}" % name, str(value))
            parts[1] = re.sub(
                r'#pragma cubism: import\("values/shader/(.*?)"\)',
                lambda m: (self.shaders / m[1]).read_text(encoding="utf-8"),
                parts[1],
            )
            self.programs[key] = self.gl.program(vertex_shader=parts[0], fragment_shader=parts[1])
        return self.programs[key]

    def target(self, components=4):
        color = self.gl.texture(self.size, components)
        color.filter = (moderngl.NEAREST, moderngl.NEAREST)
        frame = self.gl.framebuffer([color])
        frame.clear()
        return frame, color

    def texture(self, path):
        image = np.asarray(Image.open(path).convert("RGBA")).astype(np.uint32)
        alpha = image[..., 3:]
        image = np.concatenate([(image[..., :3] * alpha + 127) // 255, alpha], axis=2).astype(np.uint8)
        t = self.gl.texture((image.shape[1], image.shape[0]), 4, image.tobytes())
        t.build_mipmaps()
        t.filter = (moderngl.LINEAR_MIPMAP_LINEAR, moderngl.LINEAR)
        t.anisotropy = float(os.environ.get("ANISOTROPY", self.gl.max_anisotropy))
        t.repeat_x = t.repeat_y = False
        return t


class Model(Painter):
    def __init__(self, shaders, plan, folder):
        super().__init__(shaders, tuple(map(int, plan["size"])))
        self.plan = plan
        self.textures = [self.texture(folder / t) for t in plan["textures"]]
        self.meshes = plan["meshes"]
        self.masks = {}
        w, h = self.size
        for m in self.meshes:
            if not m["indices"]:
                m["visible"] = False
                continue
            p = np.array(m["points"], dtype="f4").reshape(-1, 2)
            xy = np.stack([p[:, 0] * 2 / w - 1, 1 - p[:, 1] * 2 / h], axis=1)
            uv = np.array(m["uv"], dtype="f4").reshape(-1, 2)
            zw = np.tile(np.array([[0, 1]], dtype="f4"), (len(p), 1))
            m["vertices"] = self.gl.buffer(np.hstack([xy, zw, uv]).astype("f4").tobytes())
            m["index"] = self.gl.buffer(np.array(m["indices"], dtype="i4").tobytes())

    def draw(self, program, mesh, frame, blend, both_sides, **uniforms):
        for name, value in dict(
            worldToCameraMatrix=IDENTITY, projectionMatrix=IDENTITY, localToWorldMatrix=IDENTITY, **uniforms
        ).items():
            if name in program:
                program[name].value = value
        frame.use()
        self.gl.viewport = (0, 0, *self.size)
        self.gl.enable_only(moderngl.BLEND | (moderngl.NOTHING if both_sides else moderngl.CULL_FACE))
        self.gl.front_face = "cw"
        self.gl.cull_face = "back"
        self.gl.blend_func = blend
        names = [("positions", "4f"), ("uvs", "2f")]
        layout = " ".join(f if n in program else f[0] + "x4" for n, f in names)
        vao = self.gl.vertex_array(
            program, [(mesh["vertices"], layout, *(n for n, _ in names if n in program))], mesh["index"], index_element_size=4
        )
        vao.render(moderngl.TRIANGLES)
        vao.release()

    def mask(self, item):
        key = tuple(item["masks"])
        if not key:
            return None
        if key not in self.masks:
            frame, color = self.target(1)
            program = self.program("basicShader/shader_maskSetup.xml")
            one, rest = moderngl.ONE, moderngl.ONE_MINUS_SRC_ALPHA
            for m in (self.meshes[i] for i in key if self.meshes[i]["indices"]):
                self.textures[m["texture"]].use(0)
                self.draw(program, m, frame, (one, rest, one, rest), m["both_sides"], _MainTex=0)
            self.masks[key] = color
        return self.masks[key]

    def put(self, item, geometry, texture, frame, color, both_sides, kind):
        """Draw a mesh or the picture of a group."""
        mask = self.mask(item)
        mode, alpha = item["color"], item["alpha"]
        opacity = item["opacity"]
        uniforms = dict(
            _MainTex=0,
            _MainTex_Scale=(1.0, 1.0),
            _MainTex_Offset=(0.0, 0.0),
            baseColor=(opacity,) * 4,
            groupColor=(1.0,) * 4,
            multiplyColor=(*item["multiply"], 1.0),
            screenColor=(*item["screen"], 1.0),
            testColor=(0.0,) * 4,
        )
        texture.use(0)
        if mask:
            mask.use(1)
            uniforms.update(
                _ClippingMaskTex=1,
                clippingMaskOffset=(0.0, 0.0),
                clippingMaskScale=(1 / self.size[0], 1 / self.size[1]),
                clippingMaskMin=0.0,
                invertClippingMask=float(item["inverted"]),
            )
        gl = moderngl
        plain = mode in OLD or (mode, alpha) == (0, 0)
        if plain:
            program = self.program(f"setting/shader_{kind}_{'masked' if mask else 'normal'}.xml")
            blend = {
                0: (gl.ONE, gl.ONE_MINUS_SRC_ALPHA, gl.ONE, gl.ONE_MINUS_SRC_ALPHA),
                1: (gl.ONE, gl.ONE, gl.ZERO, gl.ONE),
                2: (gl.DST_COLOR, gl.ONE_MINUS_SRC_ALPHA, gl.ZERO, gl.ONE),
            }[mode]
            self.draw(program, geometry, frame, blend, both_sides, **uniforms)
            return
        # The other modes read a copy of the picture below and touch each
        # pixel once per mesh; the reference uses the stencil buffer for that.
        # These triangles replace what they cover, so drawing the last one
        # first leaves the same picture.
        program = self.program(
            f"setting/shader_{kind}_blend.xml",
            BLEND_FUNC_ID=COLORS[mode],
            OVERLAP_FUNC_ID=ALPHAS[alpha],
            STRAIGHT_TO_PREMULTIPLIED_FLAG=0,
            CLIPPING_MASK_FLAG=int(bool(mask)),
        )
        copy, below = self.target()
        self.gl.copy_framebuffer(below, frame)
        below.use(2)
        uniforms.update(
            _FramebufferTex=2,
            _FramebufferTex_Offset=(0.0, 0.0),
            _FramebufferTex_Scale=(1 / self.size[0], 1 / self.size[1]),
        )
        last_first = np.frombuffer(geometry["index"].read(), dtype="i4").reshape(-1, 3)[::-1]
        turned = dict(geometry, index=self.gl.buffer(last_first.tobytes()))
        self.draw(program, turned, frame, (gl.ONE, gl.ZERO, gl.ONE, gl.ZERO), both_sides, **uniforms)
        copy.release()
        below.release()

    def group(self, parent):
        """The picture of everything directly in an offscreen (-1: the model)."""
        frame, color = self.target()
        items = [(m["order"], 0, m) for m in self.meshes if m["parent"] == parent]
        items += [(o["order"], 1, dict(o, number=i)) for i, o in enumerate(self.plan["offscreens"]) if o["parent"] == parent]
        for _, is_group, item in sorted(items, key=lambda i: i[0]):
            if is_group:
                _, picture = self.group(item["number"])
                square = np.array(
                    [[-1, 1, 0, 1, 0, 1], [1, 1, 0, 1, 1, 1], [1, -1, 0, 1, 1, 0], [-1, -1, 0, 1, 0, 0]], dtype="f4"
                )
                geometry = dict(
                    vertices=self.gl.buffer(square.tobytes()),
                    index=self.gl.buffer(np.array([0, 2, 1, 0, 3, 2], dtype="i4").tobytes()),
                )
                self.put(item, geometry, picture, frame, color, True, "part")
            elif item["visible"]:
                self.put(item, item, self.textures[item["texture"]], frame, color, item["both_sides"], "artMesh")
        return frame, color


def main():
    shaders, *lists = sys.argv[1:]
    for path in map(pathlib.Path, lists):
        plan = json.loads(path.read_text())
        model = Model(shaders, plan, pathlib.Path(plan["folder"]))
        frame, _ = model.group(-1)
        data = np.frombuffer(frame.read(components=4), dtype=np.uint8).reshape(model.size[1], model.size[0], 4)[::-1]
        # The bytes stay multiplied with alpha: nothing must be lost.
        path.with_suffix(".rgba").write_bytes(data.tobytes())
        rgb = data.astype(np.uint32)
        shown = (rgb[..., :3] + (255 - rgb[..., 3:]) * 255 // 255).clip(0, 255).astype(np.uint8)
        Image.fromarray(shown).save(path.with_suffix(".png"))
        print(path.name, model.size, model.gl.info["GL_RENDERER"])
        model.gl.release()


main()
