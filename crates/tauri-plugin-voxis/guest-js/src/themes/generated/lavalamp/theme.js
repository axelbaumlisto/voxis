// src/theme-engine/motion.ts
function prefersReducedMotion() {
  if (typeof window === "undefined" || typeof window.matchMedia !== "function") {
    return false;
  }
  return window.matchMedia("(prefers-reduced-motion: reduce)")?.matches === true;
}

// src/theme-engine/builtin/_shared/gl-theme.ts
function createGlSurface(container, opts) {
  const renderScale = opts.renderScale ?? 2;
  const canvas = document.createElement("canvas");
  canvas.width = opts.size.width * renderScale;
  canvas.height = opts.size.height * renderScale;
  canvas.style.width = "100%";
  canvas.style.height = "100%";
  canvas.style.display = "block";
  container.appendChild(canvas);
  const bail = (reason) => {
    console.warn(`${opts.id}: WebGL unavailable (${reason}), skipping`);
    canvas.remove();
    return { unmount() {} };
  };
  const gl = canvas.getContext("webgl", {
    alpha: true,
    premultipliedAlpha: true,
    antialias: false
  });
  if (!gl)
    return bail("no webgl context");
  const compile = (type, src) => {
    const sh = gl.createShader(type);
    if (!sh)
      return null;
    gl.shaderSource(sh, src);
    gl.compileShader(sh);
    if (!gl.getShaderParameter(sh, gl.COMPILE_STATUS)) {
      console.warn(`${opts.id}: shader compile failed`, gl.getShaderInfoLog(sh));
      gl.deleteShader(sh);
      return null;
    }
    return sh;
  };
  const vs = compile(gl.VERTEX_SHADER, opts.vert);
  const fs = compile(gl.FRAGMENT_SHADER, opts.frag);
  const prog = gl.createProgram();
  if (!vs || !fs || !prog)
    return bail("shader/program");
  gl.attachShader(prog, vs);
  gl.attachShader(prog, fs);
  gl.linkProgram(prog);
  if (!gl.getProgramParameter(prog, gl.LINK_STATUS))
    return bail(`link: ${gl.getProgramInfoLog(prog)}`);
  gl.useProgram(prog);
  const buf = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, buf);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  const aPos = gl.getAttribLocation(prog, "aPos");
  gl.enableVertexAttribArray(aPos);
  gl.vertexAttribPointer(aPos, 2, gl.FLOAT, false, 0, 0);
  gl.enable(gl.BLEND);
  gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
  gl.clearColor(0, 0, 0, 0);
  gl.viewport(0, 0, canvas.width, canvas.height);
  let raf = 0;
  let last = 0;
  let elapsed = 0;
  let frameCb = null;
  let disposed = false;
  const tick = (now) => {
    if (disposed || !frameCb)
      return;
    const dt = Math.min(0.1, Math.max(0, (now - last) / 1000));
    last = now;
    elapsed += dt;
    gl.clear(gl.COLOR_BUFFER_BIT);
    frameCb(dt, elapsed);
    gl.drawArrays(gl.TRIANGLES, 0, 3);
    if (prefersReducedMotion()) {
      raf = 0;
      return;
    }
    raf = requestAnimationFrame(tick);
  };
  const onVisibility = () => {
    if (disposed)
      return;
    if (document.hidden) {
      cancelAnimationFrame(raf);
      raf = 0;
    } else if (!raf && frameCb) {
      last = performance.now();
      raf = requestAnimationFrame(tick);
    }
  };
  document.addEventListener("visibilitychange", onVisibility);
  return {
    gl,
    canvas,
    uniform: (name) => gl.getUniformLocation(prog, name),
    run(frame) {
      frameCb = frame;
      last = performance.now();
      raf = requestAnimationFrame(tick);
    },
    dispose() {
      disposed = true;
      cancelAnimationFrame(raf);
      document.removeEventListener("visibilitychange", onVisibility);
      gl.useProgram(null);
      gl.deleteBuffer(buf);
      gl.deleteProgram(prog);
      gl.deleteShader(vs);
      gl.deleteShader(fs);
      canvas.remove();
    }
  };
}
function isBailed(surface) {
  return typeof surface.unmount === "function" && !("run" in surface);
}

// src/theme-engine/builtin/lavalamp/index.ts
var VERT = `
attribute vec2 aPos;
void main() { gl_Position = vec4(aPos, 0.0, 1.0); }
`;
var FRAG = `
precision highp float;

uniform vec2  uResolution;
uniform float uPhase;       // CPU-accumulated orbit phase (replaces spd*t)
uniform float uLevel;
uniform float uColorMode;

// S2 tunables (set once at mount from api.params; defaults == current look)
uniform float uShine;       // highlight tightness (default 28)
uniform float uSpecW;       // overall specular weight (default 0.6)
uniform float uSaturation;  // chroma boost factor (default 1.45)
uniform float uZoom;        // scene scale / framing (default 1.7)
uniform vec3  uCol1;        // sphere colors (defaults #e63333,#1a1ae6,#33e633,#e6e60d)
uniform vec3  uCol2;
uniform vec3  uCol3;
uniform vec3  uCol4;

const int   MAX_ITERS = 80;
const float EPSILON   = 1e-2;

float saturate(float x) { return clamp(x, 0.0, 1.0); }

float sphereImplicit(vec3 pt, float radius, vec3 position) {
  return length(pt - position) - radius;
}

// polynomial smooth-min: blends two SDFs into one gooey surface (blendRadius = neck width)
float smin(float a, float b, float blendRadius) {
  float c = saturate(0.5 + (b - a) * (0.5 / blendRadius));
  return mix(b, a, c) - blendRadius * c * (1.0 - c);
}

// combined gooey field — single source of truth for the surface (marching loop,
// rim gradient and rim projection all sample this same function)
float fieldAt(vec3 p, float rad, vec3 c1, vec3 c2, vec3 c3, vec3 c4) {
  return smin(smin(smin(
      sphereImplicit(p, rad, c1),
      sphereImplicit(p, rad, c2), 1.3),
      sphereImplicit(p, rad, c3), 1.2),
      sphereImplicit(p, rad, c4), 1.25);
}

// Renders one ray for a given pixel coordinate. Returns straight-alpha RGBA:
// vec4(0) outside the silhouette (transparent), vec4(rgb,1) on a surface hit.
// Called 4x by main() with jittered offsets for edge anti-aliasing (MSAA).
vec4 render(vec2 fragCoord) {
  vec2 uv = fragCoord / uResolution.xy;
  // square aspect-correct ray through the scene
  float aspect = uResolution.x / uResolution.y;
  vec2 p = (uv - 0.5);
  p.x *= aspect;

  // pull the scene back so the spread-out mass fits with margin
  vec3 rayDir = normalize(vec3(p * uZoom, 1.0));
  vec3 iterPos = vec3(p * uZoom, 1.0);

  // audio drives sphere radius (louder = bigger). Orbit motion is driven by
  // uPhase, which is integrated on the CPU so a change in speed never causes a
  // phase jump (the classic sin(spd*t) jerk). Same per-sphere frequency ratios.
  // strong voice PULSE: radius swells clearly on loud transients. At uLevel~0.9
  // the cluster noticeably throbs but the wider zoom keeps it from clipping the
  // frame or merging into a featureless ball.
  float rad = 0.85 + 0.55 * uLevel;     // bigger wax blobs (spread-out loop)

  // LAVA-LAMP CONVECTION: each blob rides a closed elliptical circulation
  // loop around the pill — up one side, across the top, down the other side,
  // back along the bottom. An ellipse (wide X, shorter Y) traced at each
  // blob's own angular offset/speed IS a convection cell for a horizontal
  // vessel; per-blob wobble (second harmonic at an irrational ratio) breaks
  // the mechanical look so blobs meet, fuse and separate like real wax.
  // X half-span uses the aspect so the loop fills the wide pill.
  // Loop size: the visible half-span at z=5 is ~2.5*uZoom*aspect horizontally
  // and ~2.5*uZoom vertically (perspective at unit focal). Fill ~55% of it so
  // blobs sweep the whole pill but never clip the frame.
  float spanX = 1.4 * uZoom * aspect;
  float spanY = 1.15 * uZoom;
  vec3 c1 = vec3( spanX*cos(uPhase),
                  spanY*sin(uPhase)             + 0.35*sin(2.7*uPhase), 5.0);
  vec3 c2 = vec3( spanX*cos(uPhase + 1.57),
                  spanY*0.92*sin(uPhase + 1.57) + 0.40*sin(2.3*uPhase), 5.0);
  vec3 c3 = vec3( spanX*cos(0.8*uPhase + 3.14),
                  spanY*sin(0.8*uPhase + 3.14)  + 0.30*sin(3.1*uPhase), 5.0);
  vec3 c4 = vec3( spanX*cos(1.15*uPhase + 4.71),
                  spanY*0.85*sin(1.15*uPhase + 4.71) + 0.45*sin(2.0*uPhase), 5.0);

  vec3 color  = vec3(0.0);
  vec3 normal = vec3(0.0, 1.0, 0.0);
  bool hit = false;
  // Track the closest approach to the surface. Near-misses get a partial,
  // continuous coverage alpha instead of a binary miss — this kills the
  // frame-to-frame edge flicker (rays at grazing angles used to pop between
  // hit and miss) and feathers the silhouette naturally.
  float minD = 1e9;
  vec3  minPos = iterPos;

  for (int i = 0; i < MAX_ITERS; i++) {
    float d = fieldAt(iterPos, rad, c1, c2, c3, c4);
    if (d < minD) { minD = d; minPos = iterPos; }
    if (d < EPSILON) {
      // field-weighted blend of per-sphere normals + colors (gooey surface)
      float d1 = abs(1.0/(EPSILON + sphereImplicit(iterPos, rad, c1)));
      float d2 = abs(1.0/(EPSILON + sphereImplicit(iterPos, rad, c2)));
      float d3 = abs(1.0/(EPSILON + sphereImplicit(iterPos, rad, c3)));
      float d4 = abs(1.0/(EPSILON + sphereImplicit(iterPos, rad, c4)));
      float s = d1 + d2 + d3 + d4;
      float i1 = d1/s, i2 = d2/s, i3 = d3/s, i4 = d4/s;

      vec3 n1 = normalize(iterPos - c1);
      vec3 n2 = normalize(iterPos - c2);
      vec3 n3 = normalize(iterPos - c3);
      vec3 n4 = normalize(iterPos - c4);

      normal = normalize(i1*n1 + i2*n2 + i3*n3 + i4*n4);
      color  = i1*uCol1 + i2*uCol2 + i3*uCol3 + i4*uCol4;
      hit = true;
      break;
    }
    iterPos += d * rayDir;
  }

  // Soft silhouette: a near-miss within ~1.5px of the surface contributes a
  // feathered, continuous alpha (shaded at the closest-approach point) instead
  // of a hard transparent cutoff. edgeW scales with distance and resolution so
  // the feather stays ~1.5 screen pixels at any size.
  float edgeAlpha = 1.0;
  if (!hit) {
    // 2.0 render-px feather: at renderScale=2 the compositor's exact box
    // downscale turns this into ~1 screen pixel — soft edge, not blurry.
    float edgeW = length(minPos) * uZoom * 2.0 / uResolution.y;
    if (minD > edgeW) return vec4(0.0, 0.0, 0.0, 0.0); // truly outside
    edgeAlpha = 1.0 - smoothstep(0.0, edgeW, minD);
    // Project the closest-approach point ONTO the surface along the field
    // gradient and shade THERE. Shading at raw minPos (off-surface) made the
    // rim color weights jump frame-to-frame (перелив дёргался): minPos slides
    // along the ray as the lobes move. The projected surface point matches the
    // color an adjacent hitting ray produces, so the rim blends seamlessly.
    vec2 e = vec2(0.02, -0.02);
    vec3 grad = normalize(
        e.xyy * fieldAt(minPos + e.xyy, rad, c1, c2, c3, c4) +
        e.yyx * fieldAt(minPos + e.yyx, rad, c1, c2, c3, c4) +
        e.yxy * fieldAt(minPos + e.yxy, rad, c1, c2, c3, c4) +
        e.xxx * fieldAt(minPos + e.xxx, rad, c1, c2, c3, c4));
    iterPos = minPos - grad * minD;
    float d1 = abs(1.0/(EPSILON + sphereImplicit(iterPos, rad, c1)));
    float d2 = abs(1.0/(EPSILON + sphereImplicit(iterPos, rad, c2)));
    float d3 = abs(1.0/(EPSILON + sphereImplicit(iterPos, rad, c3)));
    float d4 = abs(1.0/(EPSILON + sphereImplicit(iterPos, rad, c4)));
    float s = d1 + d2 + d3 + d4;
    float i1 = d1/s, i2 = d2/s, i3 = d3/s, i4 = d4/s;
    normal = normalize(i1*normalize(iterPos - c1) + i2*normalize(iterPos - c2)
                     + i3*normalize(iterPos - c3) + i4*normalize(iterPos - c4));
    color  = i1*uCol1 + i2*uCol2 + i3*uCol3 + i4*uCol4;
  }

  // error mode -> saturated red surface
  if (uColorMode > 0.5) color = vec3(0.9, 0.08, 0.08);

  vec3 L1 = vec3( 10.0, -10.0, -10.0);
  vec3 L2 = vec3(  0.0,   0.0, -10.0);
  vec3 L3 = vec3(-10.0,  10.0, -10.0);
  vec3 lightCol = vec3(0.5);

  vec3 l1 = normalize(L1 - iterPos);
  vec3 l2 = normalize(L2 - iterPos);
  vec3 l3 = normalize(L3 - iterPos);
  vec3 v  = -normalize(iterPos);
  vec3 h1 = normalize(l1 + v);
  vec3 h2 = normalize(l2 + v);
  vec3 h3 = normalize(l3 + v);
  float spec = (8.0 * uShine) / (8.0 * 3.14159265);

  // diffuse clamped (no negative light leaking) + Blinn specular per light.
  // The 0.30 ambient floor keeps grazing-angle pixels colored — without it the
  // silhouette rim went almost black (diffuse ~ 0 at the edge), reading as an
  // unnatural dark outline around the blob.
  vec3 lit = vec3(0.30) + lightCol * (
      max(dot(normal, l1), 0.0) + uSpecW*spec*pow(max(dot(normal, h1), 0.0), uShine) +
      max(dot(normal, l2), 0.0) + uSpecW*spec*pow(max(dot(normal, h2), 0.0), uShine) +
      max(dot(normal, l3), 0.0) + uSpecW*spec*pow(max(dot(normal, h3), 0.0), uShine)
  );

  // boost saturation so lobes read as vivid color regions, not washed pastel
  float lum = dot(color, vec3(0.299, 0.587, 0.114));
  color = clamp(lum + (color - lum) * uSaturation, 0.0, 1.0);

  vec3 outc = lit * color;
  // subtle voice GLOW: lift brightness on loud moments so the pulse also reads
  // as "alive" (capped at +25% so it never blows out to white). RGB only, alpha
  // stays 1.0; the miss path above already returns a fully transparent pixel.
  outc *= (1.0 + 0.25 * uLevel);
  // LUMINANCE-based Reinhard tonemap: compress only the brightness, preserve
  // chroma. Per-channel Reinhard (outc/(1+outc)) crushes the brightest channel
  // hardest and desaturates toward grey (washed-out pastel). Instead tonemap the
  // luminance and scale the color by the ratio, so highlights roll off smoothly
  // (no milky blowout) WHILE the hue stays saturated and juicy.
  outc *= 1.6;
  float L = dot(outc, vec3(0.299, 0.587, 0.114));
  float Lt = L / (1.0 + L);
  outc *= (L > 1e-4) ? (Lt / L) : 1.0;
  // re-saturate post-tonemap so the lobes read as vivid color regions, not
  // washed pastel (tonemapping always pulls a little chroma).
  float lum2 = dot(outc, vec3(0.299, 0.587, 0.114));
  outc = clamp(lum2 + (outc - lum2) * 1.25, 0.0, 1.0);
  // gamma-2.2 encode for cleaner gradients
  outc = pow(clamp(outc, 0.0, 1.0), vec3(1.0/2.2));
  return vec4(outc, edgeAlpha);
}

void main() {
  // 4x MSAA: average straight-alpha RGBA over a rotated-grid of sub-pixel rays.
  // This anti-aliases both the outer silhouette (alpha feathers over ~1px) and
  // the color at the rim. Interior stays alpha=1, well-outside stays alpha=0.
  // Accumulate PREMULTIPLIED (rgb*a) and OUTPUT premultiplied: the context is
  // created with premultipliedAlpha:true, so the compositor filters/blends
  // this buffer correctly (straight alpha fringes at edges — RGB would be
  // interpolated independently of A during the layer downscale).
  vec3  rgbAcc = vec3(0.0);
  float aAcc   = 0.0;
  vec4 s;
  s = render(gl_FragCoord.xy + vec2(-0.125, -0.375)); rgbAcc += s.rgb * s.a; aAcc += s.a;
  s = render(gl_FragCoord.xy + vec2( 0.375, -0.125)); rgbAcc += s.rgb * s.a; aAcc += s.a;
  s = render(gl_FragCoord.xy + vec2(-0.375,  0.125)); rgbAcc += s.rgb * s.a; aAcc += s.a;
  s = render(gl_FragCoord.xy + vec2( 0.125,  0.375)); rgbAcc += s.rgb * s.a; aAcc += s.a;
  gl_FragColor = vec4(rgbAcc * 0.25, aAcc * 0.25);
}
`;
var DEFAULT_COLORS = [
  [0.9, 0.2, 0.2],
  [0.1, 0.1, 0.9],
  [0.2, 0.9, 0.2],
  [0.9, 0.9, 0.05]
];
function numOr(v, def, lo, hi) {
  const n = Number(v);
  if (!Number.isFinite(n))
    return def;
  return Math.max(lo, Math.min(hi, n));
}
function hexToRgb(hex) {
  if (typeof hex !== "string")
    return null;
  let s = hex.trim().replace(/^#/, "");
  if (s.length === 3)
    s = s[0] + s[0] + s[1] + s[1] + s[2] + s[2];
  if (s.length !== 6 || !/^[0-9a-fA-F]{6}$/.test(s))
    return null;
  return [
    parseInt(s.slice(0, 2), 16) / 255,
    parseInt(s.slice(2, 4), 16) / 255,
    parseInt(s.slice(4, 6), 16) / 255
  ];
}
function resolveColors(colors) {
  if (!Array.isArray(colors) || colors.length !== 4)
    return DEFAULT_COLORS;
  const out = colors.map(hexToRgb);
  if (out.some((c) => c === null))
    return DEFAULT_COLORS;
  return out;
}
function mount(container, api) {
  const W = api.size.width;
  const H = api.size.height;
  const made = createGlSurface(container, {
    id: "lavalamp",
    size: { width: W, height: H },
    vert: VERT,
    frag: FRAG
  });
  if (isBailed(made))
    return made;
  const surface = made;
  const gl = surface.gl;
  const uRes = surface.uniform("uResolution");
  const uPhase = surface.uniform("uPhase");
  const uLevel = surface.uniform("uLevel");
  const uColorMode = surface.uniform("uColorMode");
  const params = api.params && typeof api.params === "object" ? api.params : {};
  const shine = numOr(params.shine, 28, 1, 400);
  const specW = numOr(params.specWeight, 0.6, 0, 2);
  const saturation = numOr(params.saturation, 1.7, 0, 3);
  const speed = numOr(params.speed, 1, 0, 5);
  const zoom = numOr(params.zoom, 1.7, 0.5, 4);
  const cols = resolveColors(params.colors);
  gl.uniform2f(uRes, surface.canvas.width, surface.canvas.height);
  gl.uniform1f(surface.uniform("uShine"), shine);
  gl.uniform1f(surface.uniform("uSpecW"), specW);
  gl.uniform1f(surface.uniform("uSaturation"), saturation);
  gl.uniform1f(surface.uniform("uZoom"), zoom);
  gl.uniform3f(surface.uniform("uCol1"), cols[0][0], cols[0][1], cols[0][2]);
  gl.uniform3f(surface.uniform("uCol2"), cols[1][0], cols[1][1], cols[1][2]);
  gl.uniform3f(surface.uniform("uCol3"), cols[2][0], cols[2][1], cols[2][2]);
  gl.uniform3f(surface.uniform("uCol4"), cols[3][0], cols[3][1], cols[3][2]);
  let phase = 0;
  let smoothLevel = 0;
  let mode = "idle";
  let level = 0;
  const unsubscribe = api.onState((s) => {
    mode = s.mode;
    level = Number.isFinite(s.audioLevel) ? Math.min(1, Math.max(0, s.audioLevel)) : 0;
  });
  surface.run((dt, elapsed) => {
    const t = elapsed;
    let target, modeSpeed;
    if (mode === "idle") {
      target = 0.12 + 0.04 * Math.sin(t * 0.6);
      modeSpeed = 0.8;
    } else if (mode === "transcribing") {
      target = 0.4;
      modeSpeed = 1.35;
    } else if (mode === "error") {
      target = 0.25;
      modeSpeed = 1;
    } else {
      target = level;
      modeSpeed = 1;
    }
    const a = target > smoothLevel ? 0.35 : 0.1;
    smoothLevel += (target - smoothLevel) * a;
    const energy = 0.5 + smoothLevel;
    const spdJs = 0.5 * energy * speed * modeSpeed;
    phase += spdJs * dt;
    gl.uniform1f(uPhase, phase);
    gl.uniform1f(uLevel, smoothLevel);
    gl.uniform1f(uColorMode, mode === "error" ? 1 : 0);
  });
  return {
    unmount() {
      unsubscribe();
      surface.dispose();
    }
  };
}
export {
  mount
};
