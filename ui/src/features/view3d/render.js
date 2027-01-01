// Draws the board with WebGL 2. Everything is opaque triangles in one program; which component a corner
// belongs to is a number, and a small texture says how that component is tinted. Selecting or marking a
// component changes that texture and nothing else.

import { MATERIALS } from './models.js';

const VERTEX = `#version 300 es
precision highp float;
layout(location = 0) in vec3 point;
layout(location = 1) in vec3 normal;
layout(location = 2) in uint material;
layout(location = 3) in uint owner;
uniform mat4 view;
uniform vec4 materials[${MATERIALS}];
uniform uint without;
uniform bool ghosts;
uniform highp sampler2D tints;
out vec3 at;
flat out vec4 look;
flat out vec4 tint;
out vec3 facing;
void main() {
  at = point;
  facing = normal;
  look = materials[material];
  tint = texelFetch(tints, ivec2(owner % 1024u, owner / 1024u), 0);
  // The upper half of the range marks what shows through others.
  float part = round(tint.a * 255.0);
  bool ghost = part >= 128.0;
  tint.a = (ghost ? part - 128.0 : part) / 127.0;
  // Outside the picture: every corner of a triangle has the same material and owner.
  bool out_ = (material < 32u && (without >> material & 1u) == 1u) || (ghosts && !ghost);
  gl_Position = out_ ? vec4(2.0, 2.0, 2.0, 1.0) : view * vec4(point, 1.0);
}`;

const FRAGMENT = `#version 300 es
precision highp float;
in vec3 at;
flat in vec4 look;
flat in vec4 tint;
in vec3 facing;
uniform vec3 eye;
uniform vec3 light;
uniform vec3 fill;
uniform bool ghosts;
out vec4 color;
void main() {
  vec3 n = normalize(facing) * (gl_FrontFacing ? 1.0 : -1.0);
  vec3 v = normalize(eye - at);
  float metal = look.a;
  vec3 base = mix(look.rgb, tint.rgb, tint.a);
  float main_ = max(dot(n, light), 0.0), side = max(dot(n, fill), 0.0);
  float shine = pow(max(dot(n, normalize(light + v)), 0.0), mix(28.0, 40.0, metal)) * mix(0.05, 0.45, metal) * (1.0 - 0.6 * tint.a);
  vec3 lit = base * (0.34 + 0.56 * main_ + 0.22 * side) + mix(vec3(1.0), base, metal * 0.6) * shine;
  color = vec4(pow(lit, vec3(1.0 / 2.2)), ghosts ? 0.7 : 1.0);
}`;

const linear = (v) => (v / 255) ** 2.2;

export class Renderer {
  /** Throws when there is no WebGL 2. */
  constructor(canvas) {
    const gl = canvas.getContext('webgl2', { antialias: true, alpha: false, powerPreference: 'high-performance' });
    if (!gl) throw new Error('The 3D view needs WebGL 2, which is not available here.');
    this.gl = gl;
    this.canvas = canvas;
    /** Name -> { vao, buffers, count } */
    this.meshes = new Map();
    this.setUp();
  }

  setUp() {
    const { gl } = this;
    this.meshes.clear();
    const program = gl.createProgram();
    for (const [type, text] of [[gl.VERTEX_SHADER, VERTEX], [gl.FRAGMENT_SHADER, FRAGMENT]]) {
      const shader = gl.createShader(type);
      gl.shaderSource(shader, text);
      gl.compileShader(shader);
      gl.attachShader(program, shader);
      if (!gl.getShaderParameter(shader, gl.COMPILE_STATUS) && !gl.isContextLost()) throw new Error(`3D view: ${gl.getShaderInfoLog(shader)}`);
    }
    gl.linkProgram(program);
    if (!gl.getProgramParameter(program, gl.LINK_STATUS) && !gl.isContextLost()) throw new Error(`3D view: ${gl.getProgramInfoLog(program)}`);
    this.program = program;
    this.at = Object.fromEntries(['view', 'materials', 'without', 'tints', 'eye', 'light', 'fill', 'ghosts'].map((n) => [n, gl.getUniformLocation(program, n)]));
    this.tints = gl.createTexture();
    gl.enable(gl.DEPTH_TEST);
    // Meshes without owners belong to the board. The value has to be a whole number, like the attribute.
    gl.vertexAttribI4ui(3, 0, 0, 0, 0);
    this.tint([]);
  }

  /** Put a mesh in the place of the one with this name. `owners` has a number for every point. */
  load(name, mesh, owners = null) {
    const { gl } = this;
    this.drop(name);
    if (!mesh?.triangles.length) return;
    const vao = gl.createVertexArray();
    gl.bindVertexArray(vao);
    const buffers = [];
    const buffer = (target, data) => {
      const b = gl.createBuffer();
      buffers.push(b);
      gl.bindBuffer(target, b);
      gl.bufferData(target, data, gl.STATIC_DRAW);
    };
    buffer(gl.ARRAY_BUFFER, mesh.points);
    gl.enableVertexAttribArray(0);
    gl.vertexAttribPointer(0, 3, gl.FLOAT, false, 0, 0);
    buffer(gl.ARRAY_BUFFER, mesh.looks);
    gl.enableVertexAttribArray(1);
    gl.vertexAttribPointer(1, 3, gl.BYTE, true, 4, 0);
    gl.enableVertexAttribArray(2);
    gl.vertexAttribIPointer(2, 1, gl.UNSIGNED_BYTE, 4, 3);
    if (owners) {
      buffer(gl.ARRAY_BUFFER, owners);
      gl.enableVertexAttribArray(3);
      gl.vertexAttribIPointer(3, 1, gl.UNSIGNED_INT, 0, 0);
    }
    buffer(gl.ELEMENT_ARRAY_BUFFER, mesh.triangles);
    gl.bindVertexArray(null);
    this.meshes.set(name, { vao, buffers, count: mesh.triangles.length });
  }

  drop(name) {
    const old = this.meshes.get(name);
    if (!old) return;
    old.buffers.forEach((b) => this.gl.deleteBuffer(b));
    this.gl.deleteVertexArray(old.vao);
    this.meshes.delete(name);
  }

  /**
   * Tints by owner, { color: [red, green, blue], part: 0 to 1, ghost? } or null. Owner 0 is the board.
   * A ghost shows through what stands in front of it.
   */
  tint(list) {
    const { gl } = this;
    const rows = Math.max(1, Math.ceil(list.length / 1024));
    const data = new Uint8Array(rows * 1024 * 4);
    list.forEach((t, i) => t && data.set([...t.color.map((v) => Math.round(linear(v) * 255)), Math.round(t.part * 127) + (t.ghost ? 128 : 0)], i * 4));
    this.haunted = list.some((t) => t?.ghost);
    gl.bindTexture(gl.TEXTURE_2D, this.tints);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, 1024, rows, 0, gl.RGBA, gl.UNSIGNED_BYTE, data);
    for (const p of [gl.TEXTURE_MIN_FILTER, gl.TEXTURE_MAG_FILTER]) gl.texParameteri(gl.TEXTURE_2D, p, gl.NEAREST);
  }

  /**
   * Paint `names` as the camera sees them. `materials` are the core's, { color, metal }; those whose
   * number, below 32, is in `without` stay out. `background` is [red, green, blue].
   */
  draw(camera, names, materials, without, background) {
    const { gl, canvas, at } = this;
    const scale = Math.min(globalThis.devicePixelRatio || 1, 2);
    const [w, h] = [Math.max(1, Math.round(camera.width * scale)), Math.max(1, Math.round(camera.height * scale))];
    if (canvas.width !== w || canvas.height !== h) Object.assign(canvas, { width: w, height: h });
    gl.viewport(0, 0, w, h);
    gl.clearColor(...background.map((v) => v / 255), 1);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    if (!materials?.length) return;
    gl.useProgram(this.program);
    gl.uniformMatrix4fv(at.view, false, camera.matrix());
    gl.uniform4fv(at.materials, materials.flatMap((m) => [...m.color.map(linear), m.metal ? 1 : 0]));
    gl.uniform1ui(at.without, without.reduce((n, i) => n | (1 << i), 0));
    gl.uniform3fv(at.eye, camera.eye());
    // The lamps go with the eye, so that both sides of the board are lit alike.
    const { right, up, back } = camera.axes();
    const lamp = (a, b, c) => { const v = [0, 1, 2].map((k) => right[k] * a + up[k] * b + back[k] * c), l = Math.hypot(...v); return v.map((x) => x / l); };
    gl.uniform3fv(at.light, lamp(-0.35, 0.55, 0.9));
    gl.uniform3fv(at.fill, lamp(0.9, -0.2, 0.35));
    gl.activeTexture(gl.TEXTURE0);
    gl.bindTexture(gl.TEXTURE_2D, this.tints);
    gl.uniform1i(at.tints, 0);
    const mesh = (name) => {
      const m = this.meshes.get(name);
      if (!m) return;
      gl.bindVertexArray(m.vao);
      gl.drawElements(gl.TRIANGLES, m.count, gl.UNSIGNED_INT, 0);
    };
    gl.uniform1i(at.ghosts, 0);
    names.forEach(mesh);
    if (this.haunted && names.includes('parts')) {
      // Once more, only the ghosts, only where something is in front of them.
      gl.uniform1i(at.ghosts, 1);
      gl.enable(gl.BLEND);
      gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
      gl.depthMask(false);
      gl.depthFunc(gl.GREATER);
      mesh('parts');
      gl.depthFunc(gl.LESS);
      gl.depthMask(true);
      gl.disable(gl.BLEND);
    }
    gl.bindVertexArray(null);
  }
}
