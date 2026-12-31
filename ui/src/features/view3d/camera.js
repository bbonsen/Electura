// Where one looks from. Millimetres, x to the right and y up on the board, z up from it.
//
// The camera goes round a point like a turntable: `turn` about the upright axis, `tilt` from -90° (from
// below) to 90° (from above). The board never tips over sideways.

const RAD = Math.PI / 180;
/** The opening of the lens from bottom to top. */
const LENS = 28 * RAD;
export const FROM = { above: { turn: 0, tilt: 90 }, below: { turn: 180, tilt: -90 }, angle: { turn: -28, tilt: 42 } };

const add = (a, b, k = 1) => [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k];
const dot = (a, b) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));

export class Camera {
  constructor() {
    Object.assign(this, { target: [0, 0, 0], ...FROM.angle, distance: 100, width: 1, height: 1, box: [[-1, -1, -1], [1, 1, 1]] });
  }

  /** The directions of the screen: to the right, up, and out of it towards the eye. */
  axes() {
    const [st, ct, sp, cp] = [Math.sin(this.turn * RAD), Math.cos(this.turn * RAD), Math.sin(this.tilt * RAD), Math.cos(this.tilt * RAD)];
    return { right: [ct, st, 0], up: [-sp * st, sp * ct, cp], back: [cp * st, -cp * ct, sp] };
  }

  eye() { return add(this.target, this.axes().back, this.distance); }

  /** The size of one pixel at the distance of the target. */
  pixel() { return (2 * this.distance * Math.tan(LENS / 2)) / this.height; }

  /** The matrix from the board to the screen, column by column as WebGL wants it. */
  matrix() {
    const { right, up, back } = this.axes();
    const eye = this.eye();
    // As close around what there is to see as possible: that keeps thin layers apart.
    let near = Infinity, far = 0;
    for (let i = 0; i < 8; i++) {
      const p = [0, 1, 2].map((k) => this.box[(i >> k) & 1][k]);
      const d = this.distance - dot(add(p, this.target, -1), back);
      near = Math.min(near, d);
      far = Math.max(far, d);
    }
    far = Math.max(far * 1.01, this.distance * 0.02);
    near = clamp(near * 0.99, Math.max(this.distance * 0.01, far * 0.0005), far * 0.99);
    const f = 1 / Math.tan(LENS / 2), a = f * (this.height / this.width);
    const z = (far + near) / (near - far), w = (2 * far * near) / (near - far);
    const [x0, y0, z0] = [-dot(right, eye), -dot(up, eye), -dot(back, eye)];
    return new Float32Array([
      a * right[0], f * up[0], z * back[0], -back[0],
      a * right[1], f * up[1], z * back[1], -back[1],
      a * right[2], f * up[2], z * back[2], -back[2],
      a * x0, f * y0, z * z0 + w, -z0,
    ]);
  }

  /** Where a point is on the screen, in pixels from the top left; null behind the eye. */
  project(p) {
    const { right, up, back } = this.axes();
    const d = add(p, this.eye(), -1);
    const depth = -dot(d, back);
    if (depth <= 0) return null;
    const k = this.height / (2 * Math.tan(LENS / 2) * depth);
    return [this.width / 2 + dot(d, right) * k, this.height / 2 - dot(d, up) * k];
  }

  /** The line of sight through a pixel. */
  ray(x, y) {
    const { right, up, back } = this.axes();
    const k = (2 * Math.tan(LENS / 2)) / this.height;
    const dir = add(add(back.map((v) => -v), right, (x - this.width / 2) * k), up, (this.height / 2 - y) * k);
    return { from: this.eye(), dir };
  }

  orbit(dx, dy) {
    this.turn = (this.turn - dx * 0.4) % 360;
    this.tilt = clamp(this.tilt + dy * 0.4, -90, 90);
  }

  pan(dx, dy) {
    const { right, up } = this.axes();
    const k = this.pixel();
    this.target = add(add(this.target, right, -dx * k), up, dy * k);
  }

  /** Come closer (`factor` below 1) or go away, with what is under the pixel staying there. */
  zoom(factor, x = this.width / 2, y = this.height / 2) {
    const size = Math.hypot(...add(this.box[1], this.box[0], -1));
    const distance = clamp(this.distance * factor, Math.max(size * 0.01, 1), size * 20);
    const k = this.pixel() * (1 - distance / this.distance);
    const { right, up } = this.axes();
    this.target = add(add(this.target, right, (x - this.width / 2) * k), up, (this.height / 2 - y) * k);
    this.distance = distance;
  }

  /** The place from which a box fills the window, looking from `from`. */
  fitting(box, from = this, room = 0.86) {
    const c = Object.assign(new Camera(), this, { turn: from.turn, tilt: from.tilt });
    c.target = [0, 1, 2].map((k) => (box[0][k] + box[1][k]) / 2);
    const { right, up, back } = c.axes();
    const tan = Math.tan(LENS / 2) * room;
    c.distance = 1;
    for (let i = 0; i < 8; i++) {
      const p = add([0, 1, 2].map((k) => box[(i >> k) & 1][k]), c.target, -1);
      c.distance = Math.max(c.distance, dot(p, back) + Math.abs(dot(p, up)) / tan, dot(p, back) + Math.abs(dot(p, right)) / (tan * (this.width / this.height)));
    }
    return { target: c.target, turn: c.turn, tilt: c.tilt, distance: c.distance };
  }

  place() { return { target: [...this.target], turn: this.turn, tilt: this.tilt, distance: this.distance }; }

  /** Part `t` (0 to 1) of the way from one place to another, turning the shorter way round. */
  between(a, b, t) {
    const s = t * t * (3 - 2 * t);
    const turn = ((((b.turn - a.turn) % 360) + 540) % 360) - 180;
    this.target = a.target.map((v, i) => v + (b.target[i] - v) * s);
    this.turn = a.turn + turn * s;
    this.tilt = a.tilt + (b.tilt - a.tilt) * s;
    this.distance = a.distance * (b.distance / a.distance) ** s;
  }
}
