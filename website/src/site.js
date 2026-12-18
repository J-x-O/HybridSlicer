/* HybridSlicer website: theme, menus, screenshot tabs, the interactive plate,
   live release data from GitHub and the manual's search. No dependencies. */
(function () {
  "use strict";
  var root = document.documentElement;
  var $ = function (s, el) { return (el || document).querySelector(s); };
  var $$ = function (s, el) { return Array.prototype.slice.call((el || document).querySelectorAll(s)); };
  var store = {
    get: function (k) { try { return localStorage.getItem(k); } catch (e) { return null; } },
    set: function (k, v) { try { localStorage.setItem(k, v); } catch (e) {} }
  };

  /* ---------- light / dark, following the system like the app does ---------- */
  var media = window.matchMedia ? window.matchMedia("(prefers-color-scheme: dark)") : null;
  function applyTheme(t) { root.setAttribute("data-theme", t); }
  function toggleTheme() {
    var next = root.getAttribute("data-theme") === "dark" ? "light" : "dark";
    store.set("theme", next);
    applyTheme(next);
  }
  if (media && media.addEventListener) {
    media.addEventListener("change", function (e) { if (!store.get("theme")) applyTheme(e.matches ? "dark" : "light"); });
  }
  $$("[data-theme-toggle]").forEach(function (b) { b.addEventListener("click", toggleTheme); });

  /* ---------- language ---------- */
  $$("[data-lang-link]").forEach(function (a) {
    a.addEventListener("click", function () { store.set("lang", a.getAttribute("data-lang-link")); });
  });
  var langToggle = $(".lang-toggle"), langMenu = $(".lang-menu");
  if (langToggle && langMenu) {
    var openLang = function () { langMenu.hidden = false; langToggle.setAttribute("aria-expanded", "true"); };
    var closeLang = function () { langMenu.hidden = true; langToggle.setAttribute("aria-expanded", "false"); };
    langToggle.addEventListener("click", function (e) { e.stopPropagation(); langMenu.hidden ? openLang() : closeLang(); });
    document.addEventListener("click", function (e) { if (!langMenu.hidden && !langMenu.contains(e.target)) closeLang(); });
    document.addEventListener("keydown", function (e) { if (e.key === "Escape" && !langMenu.hidden) { closeLang(); langToggle.focus(); } });
  }

  /* ---------- phone menu ---------- */
  var menu = $(".mobile-menu"), menuBtn = $(".menu-btn"), closeBtn = $(".close-btn");
  if (menu && menuBtn) {
    var openMenu = function () { menu.classList.add("active"); menu.setAttribute("aria-hidden", "false"); menuBtn.setAttribute("aria-expanded", "true"); document.body.classList.add("menu-open"); if (closeBtn) closeBtn.focus(); };
    var closeMenu = function () { menu.classList.remove("active"); menu.setAttribute("aria-hidden", "true"); menuBtn.setAttribute("aria-expanded", "false"); document.body.classList.remove("menu-open"); };
    menuBtn.addEventListener("click", openMenu);
    if (closeBtn) closeBtn.addEventListener("click", function () { closeMenu(); menuBtn.focus(); });
    $$("a", menu).forEach(function (a) { a.addEventListener("click", closeMenu); });
    document.addEventListener("keydown", function (e) { if (e.key === "Escape" && menu.classList.contains("active")) { closeMenu(); menuBtn.focus(); } });
    window.addEventListener("resize", function () { if (window.innerWidth > 880) closeMenu(); });
  }

  /* ---------- screenshot tabs ---------- */
  var screens = $("[data-screens]");
  if (screens) {
    var tabs = $$(".screen-tab", screens), imgs = $$(".screen-img", screens);
    var title = $("[data-screen-title]", screens), count = $("[data-screen-count]", screens), caption = $("[data-screen-caption]", screens);
    var current = 0, userTouched = false, timer = null;
    var select = function (i, focus) {
      current = (i + tabs.length) % tabs.length;
      tabs.forEach(function (t, k) {
        var on = k === current;
        t.setAttribute("aria-selected", on ? "true" : "false");
        t.tabIndex = on ? 0 : -1;
        imgs[k].classList.toggle("is-active", on);
      });
      var t = tabs[current];
      title.textContent = t.getAttribute("data-frame-title");
      caption.textContent = t.getAttribute("data-caption");
      count.textContent = ("0" + (current + 1)).slice(-2) + " / " + ("0" + tabs.length).slice(-2);
      if (focus) t.focus();
      if (window.innerWidth <= 860) {
        var strip = t.parentNode;
        strip.scrollTo({ left: t.offsetLeft - (strip.clientWidth - t.offsetWidth) / 2, behavior: "smooth" });
      }
    };
    tabs.forEach(function (t, k) {
      t.addEventListener("click", function () { userTouched = true; select(k); });
      t.addEventListener("keydown", function (e) {
        var d = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
        if (d) { e.preventDefault(); userTouched = true; select(current + d, true); }
        if (e.key === "Home") { e.preventDefault(); select(0, true); }
        if (e.key === "End") { e.preventDefault(); select(tabs.length - 1, true); }
      });
    });
    var reduce = window.matchMedia && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    if (!reduce && "IntersectionObserver" in window) {
      new IntersectionObserver(function (entries) {
        entries.forEach(function (en) {
          clearInterval(timer);
          if (en.isIntersecting) timer = setInterval(function () { if (!userTouched && !document.hidden) select(current + 1); }, 7000);
        });
      }, { threshold: 0.3 }).observe(screens);
    }
  }

  /* ---------- the plate: starter bears in 3D, sliced and scrubbed through layer by layer ---------- */
  // Drawn with WebGL in the app's look: a grid plate outlined in the mode's colour (orange for
  // filament, teal for resin), the starter bear (assets/bear.bin, from src/shapes.rs) and, for
  // resin, a smaller plate with the bears on a raft and supports.
  var stage = $("[data-plate]");
  if (stage) initPlate(stage);

  function initPlate(stage) {
    var S = JSON.parse($("#plate-strings").textContent);
    var canvas = $(".plate-canvas", stage), plateLabel = $("[data-plate-label]", stage);
    var cell = $(".plate-panel-cell"), panel = $(".plate-panel");
    var status = $("[data-plate-status]", panel), sliceBtn = $("[data-plate-slice]", panel), sliceLabel = $("[data-plate-slice-label]", panel);
    var arrangeBtn = $("[data-plate-arrange]", panel), progressRow = $("[data-plate-progress]", panel), progressFill = $(".plate-progress__fill", panel), progressVal = $("[data-plate-progress-val]", panel);
    var scrubRow = $("[data-plate-scrub]", panel), range = $(".plate-range", panel), layerVal = $("[data-plate-layer]", panel), zVal = $("[data-plate-z]", panel), playBtn = $("[data-plate-play]", panel), playLabel = $("[data-plate-play-label]", panel);
    var modeBtns = $$(".mode-switch button", panel);
    var gl = canvas.getContext("webgl", { antialias: true, alpha: true, premultipliedAlpha: false });
    var fail = function () { stage.classList.add("no-webgl"); if (cell) cell.hidden = true; };
    if (!gl || !window.fetch) { fail(); return; }
    fetch(stage.getAttribute("data-bear")).then(function (r) { return r.ok ? r.arrayBuffer() : Promise.reject(); }).then(start, fail);

    function start(buf) {
      /* the bear: corners (x, y, z in mm), triangles; centred on x and y, standing on z = 0 */
      var nv = new Uint32Array(buf, 0, 2), pos = new Float32Array(buf, 8, nv[0] * 3), idx = new Uint16Array(buf, 8 + nv[0] * 12, nv[1] * 3);
      var lo = [1e9, 1e9, 1e9], hi = [-1e9, -1e9, -1e9], i, k;
      for (i = 0; i < pos.length; i += 3) for (k = 0; k < 3; k++) { lo[k] = Math.min(lo[k], pos[i + k]); hi[k] = Math.max(hi[k], pos[i + k]); }
      var cx = (lo[0] + hi[0]) / 2, cy = (lo[1] + hi[1]) / 2, bearH = hi[2] - lo[2];
      for (i = 0; i < pos.length; i += 3) { pos[i] -= cx; pos[i + 1] -= cy; pos[i + 2] -= lo[2]; }
      var nrm = new Float32Array(pos.length);
      for (i = 0; i < idx.length; i += 3) {
        var a = idx[i] * 3, b = idx[i + 1] * 3, c = idx[i + 2] * 3;
        var ux = pos[b] - pos[a], uy = pos[b + 1] - pos[a + 1], uz = pos[b + 2] - pos[a + 2];
        var vx = pos[c] - pos[a], vy = pos[c + 1] - pos[a + 1], vz = pos[c + 2] - pos[a + 2];
        var fx = uy * vz - uz * vy, fy = uz * vx - ux * vz, fz = ux * vy - uy * vx;
        [a, b, c].forEach(function (j) { nrm[j] += fx; nrm[j + 1] += fy; nrm[j + 2] += fz; });
      }

      var MODES = {
        filament: { w: 220, d: 220, layer: 0.2, scale: 1.4, lift: 0, label: S.plateFilament,
          places: [[[-60, -30, 25], [45, 50, -20], [55, -50, -40]], [[-68, 0, 0], [0, 0, 0], [68, 0, 0]]] },
        resin: { w: 130, d: 82, layer: 0.05, scale: 0.9, lift: 6, label: S.plateResin,
          places: [[[-30, -8, 20], [31, 10, -25]], [[-29, 0, 0], [29, 0, 0]]] }
      };

      /* resin supports, in the bear's own millimetres: a raft and pillars up to its underside */
      function underside(px, py) {
        var best = Infinity;
        for (var t = 0; t < idx.length; t += 3) {
          var a = idx[t] * 3, b = idx[t + 1] * 3, c = idx[t + 2] * 3;
          var x1 = pos[a], y1 = pos[a + 1], x2 = pos[b], y2 = pos[b + 1], x3 = pos[c], y3 = pos[c + 1];
          var den = (y2 - y3) * (x1 - x3) + (x3 - x2) * (y1 - y3);
          if (Math.abs(den) < 1e-9) continue;
          var l1 = ((y2 - y3) * (px - x3) + (x3 - x2) * (py - y3)) / den, l2 = ((y3 - y1) * (px - x3) + (x1 - x3) * (py - y3)) / den, l3 = 1 - l1 - l2;
          if (l1 < 0 || l2 < 0 || l3 < 0) continue;
          best = Math.min(best, l1 * pos[a + 2] + l2 * pos[b + 2] + l3 * pos[c + 2]);
        }
        return best;
      }
      function supports(lift) {
        var tri = [], RAFT = 1.1, pts = [], x, y;
        for (x = lo[0] - cx + 3; x < hi[0] - cx - 2; x += 5) for (y = lo[1] - cy + 3; y < hi[1] - cy - 2; y += 5) {
          var z = underside(x, y);
          if (z < 14) pts.push([x, y, z]);
        }
        var bx0 = 1e9, by0 = 1e9, bx1 = -1e9, by1 = -1e9;
        pts.forEach(function (p) { bx0 = Math.min(bx0, p[0]); by0 = Math.min(by0, p[1]); bx1 = Math.max(bx1, p[0]); by1 = Math.max(by1, p[1]); });
        function quad(a, b, c, d, n) { [a, b, c, a, c, d].forEach(function (p) { tri.push(p[0], p[1], p[2], n[0], n[1], n[2]); }); }
        var m = 3, X0 = bx0 - m, X1 = bx1 + m, Y0 = by0 - m, Y1 = by1 + m, Z = RAFT, s = 1.2;
        quad([X0 + s, Y0 + s, Z], [X1 - s, Y0 + s, Z], [X1 - s, Y1 - s, Z], [X0 + s, Y1 - s, Z], [0, 0, 1]);
        quad([X0, Y0, 0], [X1, Y0, 0], [X1 - s, Y0 + s, Z], [X0 + s, Y0 + s, Z], [0, -0.7, 0.7]);
        quad([X1, Y0, 0], [X1, Y1, 0], [X1 - s, Y1 - s, Z], [X1 - s, Y0 + s, Z], [0.7, 0, 0.7]);
        quad([X1, Y1, 0], [X0, Y1, 0], [X0 + s, Y1 - s, Z], [X1 - s, Y1 - s, Z], [0, 0.7, 0.7]);
        quad([X0, Y1, 0], [X0, Y0, 0], [X0 + s, Y0 + s, Z], [X0 + s, Y1 - s, Z], [-0.7, 0, 0.7]);
        pts.forEach(function (p) {
          var top = lift + p[2] + 0.3, N = 8, r0 = 0.85, r1 = 0.35, tip = top - 1.4;
          for (var j = 0; j < N; j++) {
            var a0 = j / N * 2 * Math.PI, a1 = (j + 1) / N * 2 * Math.PI, c0 = Math.cos(a0), s0 = Math.sin(a0), c1 = Math.cos(a1), s1 = Math.sin(a1);
            quad([p[0] + c0 * r0, p[1] + s0 * r0, Z], [p[0] + c1 * r0, p[1] + s1 * r0, Z], [p[0] + c1 * r0, p[1] + s1 * r0, tip], [p[0] + c0 * r0, p[1] + s0 * r0, tip], [Math.cos((a0 + a1) / 2), Math.sin((a0 + a1) / 2), 0]);
            quad([p[0] + c0 * r0, p[1] + s0 * r0, tip], [p[0] + c1 * r0, p[1] + s1 * r0, tip], [p[0] + c1 * r1, p[1] + s1 * r1, top], [p[0] + c0 * r1, p[1] + s0 * r1, top], [Math.cos((a0 + a1) / 2), Math.sin((a0 + a1) / 2), 0.4]);
          }
        });
        return new Float32Array(tri);
      }

      /* WebGL */
      function shader(type, src) { var s = gl.createShader(type); gl.shaderSource(s, src); gl.compileShader(s); return s; }
      function program(vs, fs) {
        var p = gl.createProgram();
        gl.attachShader(p, shader(gl.VERTEX_SHADER, vs)); gl.attachShader(p, shader(gl.FRAGMENT_SHADER, fs)); gl.linkProgram(p);
        if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p));
        return p;
      }
      var meshProg = program(
        "attribute vec3 p;attribute vec3 n;uniform mat4 vp;uniform mat4 m;varying vec3 wp;varying vec3 wn;" +
        "void main(){vec4 w=m*vec4(p,1.);wp=w.xyz;wn=(m*vec4(n,0.)).xyz;gl_Position=vp*w;}",
        "precision mediump float;uniform vec3 base;uniform vec3 eye;uniform float cut;uniform float below;uniform float top;uniform float stripe;varying vec3 wp;varying vec3 wn;" +
        "vec3 ramp(float t){t=clamp(t,0.,1.);vec3 a=vec3(.17,.37,.62),b=vec3(.17,.75,.70),c=vec3(.91,.73,.29),d=vec3(.94,.54,.24);" +
        "if(t<.4)return mix(a,b,t/.4);if(t<.75)return mix(b,c,(t-.4)/.35);return mix(c,d,(t-.75)/.25);}" +
        "void main(){if(wp.z>cut)discard;vec3 col=base;if(wp.z<below){col=ramp(wp.z/top);if(fract(wp.z/stripe)<.2)col*=.78;}" +
        "vec3 N=normalize(wn);if(!gl_FrontFacing){N=-N;col*=.5;}vec3 L1=normalize(vec3(-.45,-.6,.75)),L2=normalize(vec3(.6,.35,.45)),V=normalize(eye-wp);" +
        "float d=.42+.52*max(dot(N,L1),0.)+.22*max(dot(N,L2),0.);float s=pow(max(dot(reflect(-L1,N),V),0.),24.)*.16;gl_FragColor=vec4(col*d+s,1.);}");
      var flatProg = program("attribute vec3 p;uniform mat4 vp;void main(){gl_Position=vp*vec4(p,1.);}",
        "precision mediump float;uniform vec4 c;void main(){gl_FragColor=c;}");
      function buffer(data, target) { var b = gl.createBuffer(); gl.bindBuffer(target || gl.ARRAY_BUFFER, b); gl.bufferData(target || gl.ARRAY_BUFFER, data, gl.STATIC_DRAW); return b; }
      var bearPos = buffer(pos), bearNrm = buffer(nrm), bearIdx = buffer(idx, gl.ELEMENT_ARRAY_BUFFER);
      var supLift = MODES.resin.lift / MODES.resin.scale, supData = supports(supLift), supBuf = buffer(supData), supCount = supData.length / 6;
      var plateBuf = gl.createBuffer();
      gl.enable(gl.DEPTH_TEST);

      /* matrices (column-major, as WebGL wants them) */
      function mul(a, b) { var o = new Float32Array(16); for (var c = 0; c < 4; c++) for (var r = 0; r < 4; r++) { var s = 0; for (var k = 0; k < 4; k++) s += a[k * 4 + r] * b[c * 4 + k]; o[c * 4 + r] = s; } return o; }
      function perspective(fov, asp, n, f) { var t = 1 / Math.tan(fov / 2); return new Float32Array([t / asp, 0, 0, 0, 0, t, 0, 0, 0, 0, (f + n) / (n - f), -1, 0, 0, 2 * f * n / (n - f), 0]); }
      function lookAt(e, c, u) {
        var z = norm([e[0] - c[0], e[1] - c[1], e[2] - c[2]]), x = norm(cross(u, z)), y = cross(z, x);
        return new Float32Array([x[0], y[0], z[0], 0, x[1], y[1], z[1], 0, x[2], y[2], z[2], 0, -dot(x, e), -dot(y, e), -dot(z, e), 1]);
      }
      function cross(a, b) { return [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]; }
      function dot(a, b) { return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; }
      function norm(a) { var l = Math.sqrt(dot(a, a)) || 1; return [a[0] / l, a[1] / l, a[2] / l]; }
      function model(x, y, z, deg, s) { var r = deg * Math.PI / 180, c = Math.cos(r) * s, n = Math.sin(r) * s; return new Float32Array([c, n, 0, 0, -n, c, 0, 0, 0, 0, s, 0, x, y, z, 1]); }

      /* state */
      var mode = "filament", state = "prepare", arrangement = 0, arrangeT = 1, from = null;
      var plateW = 220, plateD = 220, sweep = 0, layers = 1, shown = 1;
      var yaw = -0.62, pitch = 0.58, raf = 0, slicing = 0, playing = null;
      function M() { return MODES[mode]; }
      function topZ() { return bearH * M().scale + M().lift; }
      function places() { return M().places[arrangement]; }
      function current() {
        var to = places(), e = arrangeT * arrangeT * (3 - 2 * arrangeT);
        return to.map(function (p, j) { var f = from && from[j] ? from[j] : p; return [f[0] + (p[0] - f[0]) * e, f[1] + (p[1] - f[1]) * e, f[2] + (p[2] - f[2]) * e]; });
      }
      function colours() {
        var dark = document.documentElement.getAttribute("data-theme") !== "light";
        return {
          grid: dark ? [0.87, 0.89, 0.91, 0.17] : [0.11, 0.13, 0.16, 0.16],
          fill: dark ? [1, 1, 1, 0.045] : [0.11, 0.13, 0.16, 0.05],
          accent: mode === "resin" ? (dark ? [0.17, 0.75, 0.7, 1] : [0, 0.46, 0.42, 1]) : (dark ? [0.94, 0.54, 0.24, 1] : [0.78, 0.36, 0.05, 1]),
          bear: mode === "resin" ? [0.64, 0.67, 0.73] : [0.91, 0.51, 0.23],
          support: [0.72, 0.75, 0.8]
        };
      }
      function plateGeometry(w, d) {
        var v = [], x, y, hw = w / 2, hd = d / 2, t = Math.max(w, d) / 260;
        for (x = -hw; x <= hw + 0.01; x += 10) v.push(x, -hd, 0, x, hd, 0);
        for (y = -hd; y <= hd + 0.01; y += 10) v.push(-hw, y, 0, hw, y, 0);
        var lines = v.length / 3;
        function rect(x0, y0, x1, y1) { v.push(x0, y0, 0, x1, y0, 0, x1, y1, 0, x0, y0, 0, x1, y1, 0, x0, y1, 0); }
        rect(-hw, -hd, hw, hd);                                         // the fill
        rect(-hw - t, -hd - t, hw + t, -hd + t); rect(-hw - t, hd - t, hw + t, hd + t);   // the outline
        rect(-hw - t, -hd, -hw + t, hd); rect(hw - t, -hd, hw + t, hd);
        gl.bindBuffer(gl.ARRAY_BUFFER, plateBuf); gl.bufferData(gl.ARRAY_BUFFER, new Float32Array(v), gl.DYNAMIC_DRAW);
        return lines;
      }

      function draw() {
        var dpr = Math.min(window.devicePixelRatio || 1, 2), W = Math.round(canvas.clientWidth * dpr), H = Math.round(canvas.clientHeight * dpr);
        if (!W || !H) return;
        if (canvas.width !== W || canvas.height !== H) { canvas.width = W; canvas.height = H; }
        gl.viewport(0, 0, W, H); gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
        // The camera only partly follows the plate's size, so the resin plate looks smaller than the filament one.
        var asp = W / H, fov = 0.5, R = 0.55 * Math.sqrt(plateW * plateW + plateD * plateD) / 2 + 0.45 * 155;
        var dist = R / Math.sin(fov / 2) * (asp < 1.4 ? 1.4 / asp : 1) * 0.92;
        var target = [0, 0, topZ() * 0.3];
        var eye = [target[0] + dist * Math.sin(yaw) * Math.cos(pitch), target[1] - dist * Math.cos(yaw) * Math.cos(pitch), target[2] + dist * Math.sin(pitch)];
        var vp = mul(perspective(fov, asp, 1, dist * 4), lookAt(eye, target, [0, 0, 1]));
        var col = colours(), lines = plateGeometry(plateW, plateD);

        // The plate: fill, grid and outline, without writing depth.
        gl.useProgram(flatProg); gl.depthMask(false); gl.enable(gl.BLEND); gl.blendFunc(gl.SRC_ALPHA, gl.ONE_MINUS_SRC_ALPHA);
        gl.uniformMatrix4fv(gl.getUniformLocation(flatProg, "vp"), false, vp);
        var ploc = gl.getAttribLocation(flatProg, "p"), cloc = gl.getUniformLocation(flatProg, "c");
        gl.bindBuffer(gl.ARRAY_BUFFER, plateBuf); gl.enableVertexAttribArray(ploc); gl.vertexAttribPointer(ploc, 3, gl.FLOAT, false, 0, 0);
        gl.uniform4fv(cloc, col.fill); gl.drawArrays(gl.TRIANGLES, lines, 6);
        gl.uniform4fv(cloc, col.grid); gl.drawArrays(gl.LINES, 0, lines);
        gl.uniform4fv(cloc, col.accent); gl.drawArrays(gl.TRIANGLES, lines + 6, 24);
        gl.depthMask(true); gl.disable(gl.BLEND);

        // The bears, and in resin mode their supports.
        gl.useProgram(meshProg);
        var U = function (n) { return gl.getUniformLocation(meshProg, n); };
        var pl = gl.getAttribLocation(meshProg, "p"), nl = gl.getAttribLocation(meshProg, "n");
        gl.uniformMatrix4fv(U("vp"), false, vp); gl.uniform3fv(U("eye"), eye);
        var cut = state === "preview" ? shown * M().layer + 1e-3 : 1e9, below = state === "preview" ? 1e9 : state === "slicing" ? sweep : -1;
        gl.uniform1f(U("cut"), cut); gl.uniform1f(U("below"), below); gl.uniform1f(U("top"), topZ()); gl.uniform1f(U("stripe"), mode === "resin" ? 0.6 : 1.0);
        gl.enableVertexAttribArray(pl); gl.enableVertexAttribArray(nl);
        current().forEach(function (p) {
          var s = M().scale;
          gl.uniform3fv(U("base"), col.bear);
          gl.uniformMatrix4fv(U("m"), false, model(p[0], p[1], M().lift, p[2], s));
          gl.bindBuffer(gl.ARRAY_BUFFER, bearPos); gl.vertexAttribPointer(pl, 3, gl.FLOAT, false, 0, 0);
          gl.bindBuffer(gl.ARRAY_BUFFER, bearNrm); gl.vertexAttribPointer(nl, 3, gl.FLOAT, false, 0, 0);
          gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, bearIdx); gl.drawElements(gl.TRIANGLES, idx.length, gl.UNSIGNED_SHORT, 0);
          if (mode === "resin") {
            gl.uniform3fv(U("base"), col.support);
            gl.uniformMatrix4fv(U("m"), false, model(p[0], p[1], 0, p[2], s));
            gl.bindBuffer(gl.ARRAY_BUFFER, supBuf); gl.vertexAttribPointer(pl, 3, gl.FLOAT, false, 24, 0); gl.vertexAttribPointer(nl, 3, gl.FLOAT, false, 24, 12);
            gl.drawArrays(gl.TRIANGLES, 0, supCount);
          }
        });

        // While slicing, a plane in the mode's colour climbs through the models.
        if (state === "slicing") {
          var hw = plateW / 2, hd = plateD / 2, a = col.accent;
          gl.useProgram(flatProg); gl.enable(gl.BLEND); gl.depthMask(false);
          gl.bindBuffer(gl.ARRAY_BUFFER, plateBuf);
          gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-hw, -hd, sweep, hw, -hd, sweep, hw, hd, sweep, -hw, -hd, sweep, hw, hd, sweep, -hw, hd, sweep]), gl.DYNAMIC_DRAW);
          gl.vertexAttribPointer(ploc, 3, gl.FLOAT, false, 0, 0);
          gl.uniform4fv(cloc, [a[0], a[1], a[2], 0.13]); gl.drawArrays(gl.TRIANGLES, 0, 6);
          gl.depthMask(true); gl.disable(gl.BLEND);
        }
      }

      function frame() {
        raf = 0;
        var busy = false, M0 = M();
        plateW += (M0.w - plateW) * 0.16; plateD += (M0.d - plateD) * 0.16;
        if (Math.abs(M0.w - plateW) > 0.2 || Math.abs(M0.d - plateD) > 0.2) busy = true; else { plateW = M0.w; plateD = M0.d; }
        if (arrangeT < 1) { arrangeT = Math.min(1, arrangeT + 0.045); busy = true; }
        draw();
        if (busy) kick();
      }
      function kick() { if (!raf) raf = requestAnimationFrame(frame); }

      /* the panel */
      function setStatus(text, done) { status.textContent = text; if (done) status.setAttribute("data-status", "done"); else status.removeAttribute("data-status"); }
      function showLayers(n) {
        shown = n;
        layerVal.textContent = n + " / " + layers;
        zVal.textContent = (n * M().layer).toFixed(2) + " mm";
        range.setAttribute("aria-valuetext", S.layer + " " + n + " / " + layers);
        kick();
      }
      function toPrepare() {
        state = "prepare"; stopPlay(); cancelAnimationFrame(slicing);
        progressRow.hidden = true; scrubRow.hidden = true;
        sliceBtn.classList.add("is-idle"); sliceLabel.textContent = S.slice; sliceBtn.removeAttribute("aria-disabled");
        setStatus(S.ready.replace("{n}", places().length));
        kick();
      }
      function slice() {
        if (state === "slicing") return;
        if (state === "preview") { toPrepare(); return; }
        state = "slicing"; stopPlay();
        sliceBtn.classList.remove("is-idle"); sliceBtn.setAttribute("aria-disabled", "true");
        progressRow.hidden = false; scrubRow.hidden = true;
        setStatus(S.generating);
        var t0 = performance.now(), dur = 2300;
        (function step(now) {
          var t = Math.max(0, Math.min(1, (now - t0) / dur)), pct = Math.round(t * 100);
          progressFill.style.width = pct + "%"; progressVal.textContent = pct + "%";
          sliceLabel.textContent = S.slicing + " " + pct + "%";
          sweep = t * topZ(); draw();
          if (t < 1) slicing = requestAnimationFrame(step); else done();
        })(t0);
      }
      function done() {
        state = "preview";
        progressRow.hidden = true; scrubRow.hidden = false;
        sliceBtn.removeAttribute("aria-disabled"); sliceLabel.textContent = S.reslice;
        setStatus(S.complete, true);
        layers = Math.ceil(topZ() / M().layer);
        range.max = layers; range.value = layers; showLayers(layers);
      }
      function stopPlay() { if (playing) { clearInterval(playing); playing = null; } playLabel.textContent = S.play; }
      function play() {
        if (playing) { stopPlay(); return; }
        var n = +range.value >= layers ? 0 : +range.value, stepBy = Math.max(1, Math.round(layers / 120));
        playLabel.textContent = S.pause;
        playing = setInterval(function () {
          n = Math.min(layers, n + stepBy); range.value = n; showLayers(n);
          if (n >= layers) stopPlay();
        }, 30);
      }

      sliceBtn.addEventListener("click", slice);
      playBtn.addEventListener("click", play);
      range.addEventListener("input", function () { stopPlay(); showLayers(+range.value); });
      arrangeBtn.addEventListener("click", function () {
        from = current(); arrangement = (arrangement + 1) % M().places.length; arrangeT = 0; kick();
      });
      modeBtns.forEach(function (b) {
        b.addEventListener("click", function () {
          var m = b.getAttribute("data-mode");
          if (m === mode) return;
          mode = m; from = null; arrangeT = 1;
          modeBtns.forEach(function (x) { x.setAttribute("aria-pressed", x === b ? "true" : "false"); });
          panel.setAttribute("data-print", mode);
          plateLabel.textContent = M().label;
          toPrepare();
        });
      });

      // Drag to turn the plate.
      var dragging = false, sx = 0, sy = 0, y0 = 0, p0 = 0;
      canvas.addEventListener("pointerdown", function (e) { dragging = true; sx = e.clientX; sy = e.clientY; y0 = yaw; p0 = pitch; canvas.setPointerCapture(e.pointerId); canvas.classList.add("is-dragging"); });
      canvas.addEventListener("pointermove", function (e) {
        if (!dragging) return;
        yaw = y0 - (e.clientX - sx) * 0.008;
        pitch = Math.max(0.2, Math.min(1.25, p0 + (e.clientY - sy) * 0.006));
        kick();
      });
      var end = function () { dragging = false; canvas.classList.remove("is-dragging"); };
      canvas.addEventListener("pointerup", end); canvas.addEventListener("pointercancel", end);

      // Redraw on resizing and when the theme changes.
      if (window.ResizeObserver) new ResizeObserver(kick).observe(canvas); else window.addEventListener("resize", kick);
      new MutationObserver(kick).observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme"] });
      toPrepare();
    }
  }

  /* ---------- live data from GitHub (version, stars, direct downloads) ---------- */
  var ghNodes = $$("[data-gh]"), tiles = $$("[data-asset]");
  if (ghNodes.length || tiles.length) {
    var REPO = "Jorgen-VikingGod/HybridSlicer";
    // What GitHub said is kept for a quarter of an hour, so a tab left open across a release
    // asks again instead of showing the old version.
    var cached = null;
    try { cached = JSON.parse(sessionStorage.getItem("gh-data") || "null"); } catch (e) {}
    if (cached && !(Date.now() - (cached.at || 0) < 15 * 60 * 1000)) cached = null;
    // "v0.31.0" -> [0, 31, 0], to tell which of two versions is newer.
    var parts = function (v) { return String(v || "").replace(/^v/, "").split(".").map(Number); };
    var older = function (a, b) {
      var x = parts(a), y = parts(b);
      for (var i = 0; i < 3; i++) if ((x[i] || 0) !== (y[i] || 0)) return (x[i] || 0) < (y[i] || 0);
      return false;
    };
    var built = (ghNodes.filter(function (n) { return n.getAttribute("data-gh") === "version"; })[0] || {}).textContent;
    var apply = function (d) {
      if (!d) return;
      // An answer about an older release than the page was built for keeps the page's
      // version and download links.
      var stale = older(d.version, built);
      ghNodes.forEach(function (n) {
        var k = n.getAttribute("data-gh");
        if (k === "version" && stale) return;
        if (d[k] != null && d[k] !== "") n.textContent = k === "stars" ? Number(d[k]).toLocaleString("en-US") + " ★" : (k === "forks" ? Number(d[k]).toLocaleString("en-US") : d[k]);
      });
      if (!stale) tiles.forEach(function (t) {
        var re = new RegExp(t.getAttribute("data-asset"), "i");
        var hit = (d.assets || []).filter(function (a) { return re.test(a.name); })[0];
        if (hit) t.href = hit.url;
      });
    };
    if (cached) apply(cached);
    else if (window.fetch) {
      Promise.all([
        fetch("https://api.github.com/repos/" + REPO).then(function (r) { return r.ok ? r.json() : {}; }),
        fetch("https://api.github.com/repos/" + REPO + "/releases/latest").then(function (r) { return r.ok ? r.json() : {}; })
      ]).then(function (res) {
        var d = {
          at: Date.now(), stars: res[0].stargazers_count, forks: res[0].forks_count,
          version: res[1].tag_name || "",
          assets: (res[1].assets || []).map(function (a) { return { name: a.name, url: a.browser_download_url }; })
        };
        try { sessionStorage.setItem("gh-data", JSON.stringify(d)); } catch (e) {}
        apply(d);
      }).catch(function () {});
    }
  }

  /* ---------- manual: search, phone menu and the current section ---------- */
  var wikiNav = $(".wiki-nav");
  if (wikiNav) {
    var search = $(".wiki-search input"), links = $$("a", wikiNav);
    if (search) {
      search.addEventListener("input", function () {
        var q = search.value.trim().toLowerCase();
        links.forEach(function (a) {
          var li = a.parentNode;
          li.style.display = !q || a.textContent.toLowerCase().indexOf(q) > -1 || $$("a", li).some(function (x) { return x.textContent.toLowerCase().indexOf(q) > -1; }) ? "" : "none";
        });
        if (q && window.innerWidth <= 960) wikiNav.classList.add("is-open");
      });
      search.addEventListener("keydown", function (e) {
        if (e.key !== "Enter") return;
        var q = search.value.trim().toLowerCase();
        var hit = links.filter(function (a) { return a.textContent.toLowerCase().indexOf(q) > -1; })[0];
        if (hit) { location.hash = hit.getAttribute("href"); wikiNav.classList.remove("is-open"); }
        else {
          var heads = $$(".wiki-article p, .wiki-article li");
          var found = heads.filter(function (p) { return p.textContent.toLowerCase().indexOf(q) > -1; })[0];
          if (found) { found.classList.add("wiki-hl"); found.scrollIntoView({ block: "center" }); setTimeout(function () { found.classList.remove("wiki-hl"); }, 2500); }
        }
      });
    }
    var wm = $(".wiki-menu-btn");
    if (wm) wm.addEventListener("click", function () { wikiNav.classList.toggle("is-open"); });
    links.forEach(function (a) { a.addEventListener("click", function () { wikiNav.classList.remove("is-open"); }); });
    if ("IntersectionObserver" in window) {
      var byId = {};
      links.forEach(function (a) { byId[a.getAttribute("href").slice(1)] = a; });
      var io = new IntersectionObserver(function (entries) {
        entries.forEach(function (en) {
          if (en.isIntersecting && byId[en.target.id]) {
            links.forEach(function (a) { a.classList.remove("is-active"); });
            byId[en.target.id].classList.add("is-active");
          }
        });
      }, { rootMargin: "-50px 0px -70% 0px" });
      $$(".wiki-article h1[id], .wiki-article h2[id]").forEach(function (h) { io.observe(h); });
    }
  }
})();
