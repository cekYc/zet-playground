// Zet Playground arayuzu.
import { EditorState, StateEffect, StateField, RangeSetBuilder } from "@codemirror/state";
import {
  EditorView, keymap, lineNumbers, highlightActiveLine, highlightActiveLineGutter,
  drawSelection, dropCursor, highlightSpecialChars, Decoration, WidgetType,
} from "@codemirror/view";
import { defaultKeymap, history, historyKeymap, indentWithTab } from "@codemirror/commands";
import { bracketMatching, indentOnInput, indentUnit, syntaxHighlighting } from "@codemirror/language";
import { closeBrackets, closeBracketsKeymap } from "@codemirror/autocomplete";
import { searchKeymap, highlightSelectionMatches } from "@codemirror/search";
import { lintGutter, setDiagnostics } from "@codemirror/lint";
import { rust } from "@codemirror/lang-rust";

import { ZetCompiler } from "./zet-wasm.js";
import { verifyCompile, verifyRuns } from "./dogrula.js";
import { zetEditorExtensions, zetHighlight, zetTheme } from "./zet-lang.js";

const $ = (id) => document.getElementById(id);
const esc = (s) =>
  String(s).replace(/[&<>"']/g, (c) => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" })[c]);

const KIND = {
  taint: { label: "Taint", cls: "taint", about: "Leke analizi: Untrusted veri validate edilmeden kullanıldı." },
  determinism: { label: "Determinizm", cls: "det", about: "det fonksiyon I/O ya da nondet çağrı içeremez; call yalnızca I/O içindir." },
  scope: { label: "Kapsam", cls: "scope", about: "Tanımsız değişken, scope dışında spawn, döngü dışında break/continue." },
  syntax: { label: "Sözdizimi", cls: "syntax", about: "Parser kaynağı ayrıştıramadı." },
  module: { label: "Modül", cls: "module", about: "import edilen dosya bulunamadı ya da ayrıştırılamadı." },
  main: { label: "main", cls: "main", about: "Programda main fonksiyonu yok." },
  run: { label: "Çalışma", cls: "run", about: "Program çalışırken durdu." },
};
const PRECISION = {
  exact: "tam konum",
  statement: "deyim",
  function: "fonksiyon",
  item: "CLI'nin gösterdiği yer",
  estimate: "tahmini konum",
};

// ─── Durum ───────────────────────────────────────────────────────
const state = {
  compiler: null,
  data: null, // examples.json
  example: null, // secili ornek
  edits: new Map(), // ornek id -> duzenlenmis metin
  file: null, // editorde acik sanal yol
  states: new Map(), // sanal yol -> EditorState (moduller salt okunur)
  last: null, // son derleme sonucu
  lastMs: 0,
  tab: "diag",
  timer: null,
  // Calistirma (yorumlayici)
  wasmBytes: null,
  worker: null,
  workerReady: null,
  running: false,
  runDiag: null, // { kind: "run", location, message, ... }
  stdinFor: new Map(), // ornek id -> girdi
  argsFor: new Map(),
};

// ─── Satir ici hata kutusu (blok widget) ────────────────────────
const setInline = StateEffect.define();
class InlineWidget extends WidgetType {
  constructor(diag) {
    super();
    this.diag = diag;
  }
  eq(other) {
    return other.diag.message === this.diag.message && other.diag.precision === this.diag.precision;
  }
  toDOM() {
    const k = KIND[this.diag.kind] || KIND.syntax;
    const el = document.createElement("div");
    el.className = `cm-zet-inline k-${k.cls}`;
    el.innerHTML = `<span class="pill k-${k.cls}">${esc(k.label)}</span><span class="txt">${esc(this.diag.short)}</span>${
      this.diag.precision === "estimate" ? `<span class="hint">tahmini satır</span>` : ""
    }`;
    return el;
  }
  ignoreEvent() {
    return false;
  }
}
const inlineField = StateField.define({
  create: () => Decoration.none,
  update(deco, tr) {
    for (const e of tr.effects) if (e.is(setInline)) return e.value;
    return deco.map(tr.changes);
  },
  provide: (f) => EditorView.decorations.from(f),
});
function inlineDecorations(doc, items) {
  const builder = new RangeSetBuilder();
  const sorted = [...items].sort((a, b) => a.lineTo - b.lineTo);
  for (const it of sorted) {
    const line = doc.line(Math.min(it.lineTo, doc.lines));
    builder.add(line.to, line.to, Decoration.widget({ widget: new InlineWidget(it), block: true, side: 1 }));
  }
  return builder.finish();
}
const errorLine = Decoration.line({ class: "cm-zet-errline" });
const lineField = StateField.define({
  create: () => Decoration.none,
  update(deco, tr) {
    for (const e of tr.effects) if (e.is(setLines)) return e.value;
    return deco.map(tr.changes);
  },
  provide: (f) => EditorView.decorations.from(f),
});
const setLines = StateEffect.define();

// ─── Editor ──────────────────────────────────────────────────────
function baseExtensions(readOnly) {
  return [
    lineNumbers(),
    highlightActiveLineGutter(),
    highlightSpecialChars(),
    history(),
    drawSelection(),
    dropCursor(),
    indentOnInput(),
    bracketMatching(),
    closeBrackets(),
    highlightActiveLine(),
    highlightSelectionMatches(),
    lintGutter(),
    inlineField,
    lineField,
    EditorState.tabSize.of(4),
    indentUnit.of("    "),
    EditorView.lineWrapping,
    keymap.of([
      { key: "Mod-Shift-Enter", run: () => (runNow(), true) },
      { key: "Mod-Enter", run: () => (compileNow(), true) },
      ...closeBracketsKeymap,
      ...defaultKeymap,
      ...searchKeymap,
      ...historyKeymap,
      indentWithTab,
    ]),
    ...zetEditorExtensions,
    EditorState.readOnly.of(readOnly),
    EditorView.editable.of(!readOnly),
    EditorView.updateListener.of((u) => {
      if (u.docChanged && !readOnly) {
        state.edits.set(state.example.id, u.state.doc.toString());
        if (state.runDiag) {
          state.runDiag = null;
          $("run-term").classList.add("stale");
        }
        scheduleCompile();
      }
    }),
  ];
}

const view = new EditorView({ parent: $("editor") });
const rustView = new EditorView({
  parent: $("rust-view"),
  state: EditorState.create({
    doc: "",
    extensions: [
      lineNumbers(), highlightActiveLineGutter(), drawSelection(), highlightSelectionMatches(),
      keymap.of([...defaultKeymap, ...searchKeymap]),
      rust(), syntaxHighlighting(zetHighlight), zetTheme,
      EditorState.readOnly.of(true),
    ],
  }),
});

// ─── Ornekler ────────────────────────────────────────────────────
function mainPath() {
  return state.example.path;
}
function filesForCompile() {
  const set = state.data.sets[state.example.set];
  const files = { ...set.files };
  files[mainPath()] = currentMainText();
  return files;
}
function currentMainText() {
  return state.edits.get(state.example.id) ?? state.data.sets[state.example.set].files[state.example.path];
}

function fillExamples() {
  const select = $("example");
  const groups = new Map();
  for (const ex of state.data.examples) {
    if (!groups.has(ex.group)) groups.set(ex.group, []);
    groups.get(ex.group).push(ex);
  }
  select.innerHTML = [...groups]
    .map(
      ([group, list]) =>
        `<optgroup label="${esc(group)}">${list
          .map((ex) => `<option value="${esc(ex.id)}">${esc(ex.title)}</option>`)
          .join("")}</optgroup>`,
    )
    .join("");
}

function selectExample(id, { keepHash = false } = {}) {
  const ex = state.data.examples.find((e) => e.id === id) || state.data.examples[0];
  state.example = ex;
  state.states.clear();
  $("example").value = ex.id;
  $("example-note").textContent = ex.note || "";
  $("stdin").value = state.stdinFor.get(ex.id) ?? ex.stdin ?? "";
  $("args").value = state.argsFor.get(ex.id) ?? ex.args ?? "";
  state.runDiag = null;
  resetRunView();
  if (!keepHash) window.history.replaceState(null, "", `#ornek=${encodeURIComponent(ex.id)}`);
  openFile(mainPath());
  compileNow();
}

function stateFor(path) {
  if (state.states.has(path)) return state.states.get(path);
  const isMain = path === mainPath();
  const doc = isMain ? currentMainText() : state.data.sets[state.example.set].files[path] ?? "";
  const st = EditorState.create({ doc, extensions: baseExtensions(!isMain) });
  state.states.set(path, st);
  return st;
}

function openFile(path) {
  if (state.file && state.file !== path) state.states.set(state.file, view.state);
  state.file = path;
  view.setState(stateFor(path));
  renderFileTabs();
  applyDiagnosticsToEditor();
}

function renderFileTabs() {
  const modules = state.last && !state.last.fatal ? state.last.modules : [];
  const paths = [mainPath(), ...modules.filter((m) => m !== mainPath())];
  const errFiles = new Set(
    (state.last?.diagnostics || []).filter((d) => d.location).map((d) => d.location.file),
  );
  $("file-tabs").innerHTML = paths
    .map((p, i) => {
      const name = p.split("/").pop();
      const cls = ["ftab", p === state.file ? "active" : "", errFiles.has(p) ? "has-error" : ""].join(" ");
      const lock = i === 0 ? "" : `<span class="lock" title="Salt okunur modül">salt okunur</span>`;
      return `<button class="${cls}" data-path="${esc(p)}" title="${esc(p)}">${esc(name)}${lock}</button>`;
    })
    .join("");
}

// ─── Derleme ─────────────────────────────────────────────────────
function scheduleCompile() {
  clearTimeout(state.timer);
  state.timer = setTimeout(compileNow, 250);
}

function compileNow() {
  clearTimeout(state.timer);
  if (!state.compiler || !state.example) return;
  if (state.file === mainPath()) state.edits.set(state.example.id, view.state.doc.toString());
  const request = {
    main: mainPath(),
    files: filesForCompile(),
    all_errors: $("all-errors").checked,
    want_ast: state.tab === "ast",
  };
  const t0 = performance.now();
  const out = state.compiler.compile(request);
  state.lastMs = performance.now() - t0;
  state.last = out;
  renderAll();
}

function shortMessage(d) {
  if (d.kind === "run") return d.message;
  if (d.kind === "syntax") {
    return d.cli.startsWith("Parser erken durdu")
      ? "Parser bu noktadan sonrasını ayrıştıramadı."
      : "Ayrıştırma hatası.";
  }
  if (d.kind === "module") return d.message.split("\n")[0];
  return d.message;
}

function applyDiagnosticsToEditor() {
  const out = state.last;
  const doc = view.state.doc;
  const cm = [];
  const inline = [];
  const lines = new RangeSetBuilder();
  const lineSet = new Set();
  const runList = state.runDiag ? [state.runDiag] : [];
  if (out && !out.fatal) {
    for (const d of [...out.diagnostics, ...runList]) {
      const loc = d.location;
      if (!loc || loc.file !== state.file) continue;
      if (loc.line > doc.lines) continue;
      const fromLine = doc.line(loc.line);
      const toLine = doc.line(Math.min(loc.end_line, doc.lines));
      const from = Math.min(fromLine.from + loc.col, fromLine.to);
      const to = Math.max(from, Math.min(toLine.from + loc.end_col, toLine.to));
      const k = KIND[d.kind] || KIND.syntax;
      cm.push({
        from,
        to: to === from ? Math.min(from + 1, doc.length) : to,
        severity: "error",
        source: `${k.label}${d.function ? " · " + d.function : ""}`,
        message: d.message + (loc.precision === "estimate" ? "\n(Tahmini konum: CLI yalnızca ayrıştırmanın durduğu yeri verir.)" : ""),
      });
      inline.push({ kind: d.kind, short: shortMessage(d), message: d.message, precision: loc.precision, lineTo: toLine.number });
      lineSet.add(fromLine.number);
    }
  }
  for (const n of [...lineSet].sort((a, b) => a - b)) lines.add(doc.line(n).from, doc.line(n).from, errorLine);
  view.dispatch(setDiagnostics(view.state, cm));
  view.dispatch({ effects: [setInline.of(inlineDecorations(doc, inline)), setLines.of(lines.finish())] });
}

// ─── Cikti panelleri ─────────────────────────────────────────────
function locLink(loc) {
  if (!loc) return `<span class="loc none">konum yok</span>`;
  const name = loc.file.split("/").pop();
  return `<a href="#" class="loc" data-file="${esc(loc.file)}" data-from="${loc.from}" data-line="${loc.line}" data-col="${loc.col}" data-eline="${loc.end_line}" data-ecol="${loc.end_col}">${esc(name)}:${loc.line}:${loc.col + 1}</a><span class="prec p-${loc.precision}">${esc(PRECISION[loc.precision] || loc.precision)}</span>`;
}

function renderDiagnostics(out) {
  const el = $("out-diag");
  if (out.fatal) {
    el.innerHTML = `<div class="card fatal"><h3>Derleyici çöktü</h3><pre>${esc(out.fatal)}</pre><p>Aynı girdi CLI'da da panic'e yol açar; bu, derleyicideki bir hatadır.</p></div>`;
    return;
  }
  const parts = [];
  if (out.ok) {
    parts.push(`<div class="card ok">
      <h3><span class="dot ok"></span>Derleme başarılı</h3>
      <p>Determinizm, taint ve kapsam denetimlerinin hepsi geçti (${out.function_count} fonksiyon).
      CLI bu noktada <a href="#" data-tab="rust">üretilen Rust kodunu</a> <code>cargo run --release</code> ile derleyip çalıştırır.
      Playground'da <b>▶ Çalıştır</b> programı tarayıcıdaki yorumlayıcıyla çalıştırır (<a href="#" data-tab="run">Çıktı</a>).</p>
    </div>`);
  } else {
    const n = out.diagnostics.length;
    const first = out.diagnostics.find((d) => d.cli_stops_here);
    parts.push(`<div class="summary">${
      n === 1 ? "1 hata" : `${n} hata`
    } &middot; CLI ${first ? `<b>${esc((KIND[first.kind] || KIND.syntax).label)}</b> hatasında durur` : "durur"}${
      $("all-errors").checked && n > 1 ? " &middot; diğerleri yalnızca playground'da (CLI onlara ulaşmaz)" : ""
    }</div>`);
    for (const d of out.diagnostics) {
      const k = KIND[d.kind] || KIND.syntax;
      const msg = d.kind === "syntax" ? shortMessage(d) : d.message;
      parts.push(`<div class="diag k-${k.cls} ${d.cli_stops_here ? "" : "secondary"}">
        <div class="diag-head">
          <span class="pill k-${k.cls}">${esc(k.label)}</span>
          ${d.function ? `<span class="fn">${esc(d.function)}</span>` : ""}
          <span class="grow"></span>
          ${locLink(d.location)}
        </div>
        <div class="msg">${esc(msg)}</div>
        ${d.location && d.location.precision === "estimate" ? `<div class="note">CLI yalnızca ayrıştırmanın durduğu üst düzey öğeyi (fonksiyonun başını) verir. İşaretli satır, playground'un derleyicinin kendi parser'ıyla gövdeyi deyim deyim tarayarak bulduğu tahmini yerdir.</div>` : ""}
        <details ${d.kind === "syntax" ? "" : ""}><summary>CLI çıktısı ${d.cli_stops_here ? "" : "(CLI bu hataya ulaşmaz)"}</summary><pre class="ansi">${ansi(d.cli)}</pre></details>
      </div>`);
    }
  }
  parts.push(`<div class="legend">
    <p>Zet derleyicisi her fonksiyonu sırayla <b>Determinizm &rarr; Taint &rarr; Kapsam</b> denetiminden geçirir ve <b>ilk hatada durur</b>.
    Derleyici uyarı üretmez: taint ihlalleri de derleme hatasıdır. Mesajlar <code>zet-compiler</code> ile birebir aynıdır;
    satır/sütun bilgisini derleyici vermediği için konum playground tarafından bulunur.</p>
  </div>`);
  el.innerHTML = parts.join("");
}

function ansi(text) {
  const colors = { 31: "red", 32: "green", 33: "yellow", 34: "blue", 35: "magenta", 36: "cyan" };
  let html = "";
  let open = false;
  for (const part of String(text).split(/(\x1b\[\d+m)/)) {
    const m = part.match(/^\x1b\[(\d+)m$/);
    if (m) {
      if (open) html += "</span>";
      open = false;
      if (colors[m[1]]) {
        html += `<span class="ansi-${colors[m[1]]}">`;
        open = true;
      }
    } else html += esc(part);
  }
  return html + (open ? "</span>" : "");
}

function renderCli(out) {
  const el = $("out-cli");
  if (out.fatal) {
    el.innerHTML = `<pre class="term">${esc(out.fatal)}</pre>`;
    return;
  }
  const lines = out.transcript
    .map((l) => `<div class="tl ${l.stream}">${ansi(l.text)}</div>`)
    .join("");
  const tail = out.ok
    ? `<div class="tl comment"># Buradan sonra CLI:  [Zet v${esc(out.compiler_version)}] ... derleniyor ve calistiriliyor...</div>
       <div class="tl comment"># ve cargo run --release ile programı çalıştırır. Playground'da: ▶ Çalıştır (yorumlayıcı).</div>`
    : `<div class="tl comment"># çıkış kodu 1</div>`;
  el.innerHTML = `<div class="term">
    <div class="tl prompt">$ zet-compiler ${esc(mainPath().split("/").pop())}</div>${lines}${tail}
  </div>
  <p class="muted">stdout beyaz, stderr kırmızı. Bu satırlar komut satırındaki <code>zet-compiler</code> ${esc(out.compiler_version)} çıktısıyla bayt bayt aynıdır
  (doğrulama: <code>npm run compare</code>, rapor: KARSILASTIRMA.md).</p>`;
}

function renderRust(out) {
  const code = out.rust || "";
  if (rustView.state.doc.toString() !== code) {
    rustView.dispatch({ changes: { from: 0, to: rustView.state.doc.length, insert: code } });
  }
  $("rust-empty").hidden = !!out.rust;
  $("rust-view").hidden = !out.rust;
  $("rust-copy").disabled = !out.rust;
  $("rust-meta").textContent = out.rust
    ? `${out.rust.split("\n").length} satır · CLI bunu .zet/runtime/src/app.rs olarak yazar`
    : "";
}

function renderFunctions(out) {
  const el = $("out-fns");
  if (out.fatal || !out.functions || !out.functions.length) {
    el.innerHTML = `<p class="muted">Fonksiyon listesi için kaynak ayrıştırılabilmeli.</p>`;
    return;
  }
  const rows = out.functions
    .map(
      (f) => `<tr>
      <td class="mono">${esc(f.name)}</td>
      <td><span class="pill ${f.purity === "det" ? "k-det-ok" : "k-nondet"}">${f.purity}</span></td>
      <td>${f.untrusted_params.length ? f.untrusted_params.map((p) => `<span class="pill k-taint">${esc(p)}</span>`).join(" ") : `<span class="muted">-</span>`}</td>
      <td>${f.returns_untrusted ? `<span class="pill k-taint">Untrusted</span>` : `<span class="muted">-</span>`}</td>
      <td>${f.location ? locLink(f.location) : ""}</td>
    </tr>`,
    )
    .join("");
  el.innerHTML = `<table class="fns"><thead><tr><th>Fonksiyon</th><th>Saflık</th><th>Lekeli parametreler</th><th>Lekeli dönüş</th><th>Konum</th></tr></thead><tbody>${rows}</tbody></table>
  <p class="muted">Untrusted tipli parametreler fonksiyona lekeli olarak girer; <code>Untrusted</code> döndüren fonksiyonların sonucu da lekelidir.
  Ayrıca <code>input</code>, <code>inputln</code>, <code>Console.read</code>, <code>HTTP.get</code> ve <code>__rust__</code> lekeli veri üretir.</p>`;
}

function renderAst(out) {
  $("out-ast").textContent = out.fatal ? "" : out.ast || "(AST için kaynak ayrıştırılabilmeli)";
}

function renderStatus(out) {
  const el = $("status-left");
  if (out.fatal) {
    el.innerHTML = `<span class="dot bad"></span>Derleyici çöktü`;
  } else if (out.ok) {
    el.innerHTML = `<span class="dot ok"></span>Hata yok &middot; ${out.function_count} fonksiyon &middot; Rust kodu üretildi`;
  } else {
    const d = out.diagnostics.find((x) => x.cli_stops_here) || out.diagnostics[0];
    const k = KIND[d.kind] || KIND.syntax;
    const where = d.location ? ` &middot; ${esc(d.location.file.split("/").pop())}:${d.location.line}` : "";
    el.innerHTML = `<span class="dot bad"></span>${esc(k.label)} hatası${d.function ? ` (${esc(d.function)})` : ""}${where}`;
  }
  $("status-right").textContent = `${state.lastMs.toFixed(1)} ms · zet-compiler ${out.compiler_version || "?"} (WASM)`;
  const diagCount = out.fatal ? 1 : out.diagnostics.length;
  $("diag-count").textContent = diagCount ? String(diagCount) : "";
  $("diag-count").className = diagCount ? "count bad" : "count";
}

function renderAll() {
  const out = state.last;
  const main = out && !out.fatal && out.functions ? out.functions.find((f) => f.name === "main") : null;
  $("args-field").hidden = !(main && main.untrusted_params.length);
  renderFileTabs();
  applyDiagnosticsToEditor();
  renderDiagnostics(out);
  renderCli(out);
  renderRust(out);
  renderFunctions(out);
  renderAst(out);
  renderStatus(out);
}

function showTab(tab) {
  const needAst = tab === "ast" && state.tab !== "ast";
  state.tab = tab;
  for (const b of document.querySelectorAll(".otab")) b.classList.toggle("active", b.dataset.tab === tab);
  for (const p of document.querySelectorAll(".out")) p.hidden = p.id !== `out-${tab}`;
  if (needAst) compileNow();
  if (tab === "rust") rustView.requestMeasure();
}

function goTo(link) {
  const file = link.dataset.file;
  if (file !== state.file) openFile(file);
  const doc = view.state.doc;
  const line = doc.line(Math.min(+link.dataset.line, doc.lines));
  const eline = doc.line(Math.min(+link.dataset.eline, doc.lines));
  const from = Math.min(line.from + +link.dataset.col, line.to);
  const to = Math.min(eline.from + +link.dataset.ecol, eline.to);
  view.dispatch({ selection: { anchor: from, head: Math.max(from, to) }, scrollIntoView: true });
  view.focus();
  if (window.matchMedia("(max-width: 900px)").matches) $("editor").scrollIntoView({ behavior: "smooth" });
}

// ─── Calistirma (B secenegi: yorumlayici, Web Worker icinde) ─────
function ensureWorker() {
  if (state.worker) return state.workerReady;
  const worker = new Worker("run-worker.js");
  state.worker = worker;
  state.workerReady = new Promise((resolve) => {
    worker.onmessage = (e) => {
      if (e.data.type === "ready") resolve();
      else onWorkerMessage(e.data);
    };
  });
  worker.postMessage({ type: "init", wasm: state.wasmBytes.slice(0) });
  return state.workerReady;
}

function resetRunView() {
  $("run-term").innerHTML = `<div class="tl comment"># ▶ Çalıştır'a bas. Program tarayıcıda, Zet yorumlayıcısıyla çalışır.</div>`;
  $("run-term").classList.remove("stale");
  $("run-status").innerHTML = "";
  $("run-badge").textContent = "";
  $("run-badge").className = "count";
}

function appendOutput(chunks) {
  const term = $("run-term");
  const atBottom = term.scrollHeight - term.scrollTop - term.clientHeight < 40;
  const cls = { 1: "stdout", 2: "stderr", 3: "stdin" };
  for (const [stream, text] of chunks) {
    // Satir parcalari: ayni akistaki son satira eklenir.
    const parts = text.split("\n");
    parts.forEach((part, i) => {
      let line = term.lastElementChild;
      const open = line && line.dataset.open === "1" && line.dataset.stream === String(stream);
      if (!open || stream === 3) {
        if (part === "" && i === parts.length - 1) return;
        line = document.createElement("div");
        line.className = `tl ${cls[stream]}`;
        line.dataset.stream = String(stream);
        line.dataset.raw = "";
        term.appendChild(line);
      }
      line.dataset.raw += part;
      line.innerHTML = ansi(line.dataset.raw) || "&nbsp;";
      line.dataset.open = i === parts.length - 1 ? "1" : "0";
    });
  }
  if (atBottom) term.scrollTop = term.scrollHeight;
}

async function runNow() {
  if (state.running) return stopRun();
  if (!state.compiler || !state.example) return;
  compileNow();
  showTab("run");
  if (!state.last || state.last.fatal || !state.last.ok) {
    $("run-status").innerHTML = `<div class="card rustc"><h3>Program derlenemedi</h3><p>Zet derleyicisi hata verdi; CLI de bu durumda programı çalıştırmaz. Önce <a href="#" data-tab="diag">Denetimler</a>'deki hatayı düzelt.</p></div>`;
    return;
  }
  state.stdinFor.set(state.example.id, $("stdin").value);
  state.argsFor.set(state.example.id, $("args").value);
  state.runDiag = null;
  applyDiagnosticsToEditor();
  const term = $("run-term");
  term.innerHTML = `<div class="tl prompt">$ zet run ${esc(mainPath().split("/").pop())}${$("args").value && !$("args-field").hidden ? " " + esc($("args").value) : ""}</div>`;
  term.classList.remove("stale");
  state.running = true;
  state.runStarted = performance.now();
  $("run").classList.add("stop");
  $("run").innerHTML = "■ Durdur";
  $("run-badge").textContent = "";
  $("run-status").innerHTML = `<div class="running"><span class="spinner"></span>Çalışıyor… <span class="muted">(Durdur ile kesebilirsin)</span></div>`;
  await ensureWorker();
  state.worker.postMessage({
    type: "run",
    request: {
      main: mainPath(),
      files: filesForCompile(),
      run: { stdin: $("stdin").value, args: $("args-field").hidden ? "" : $("args").value, max_steps: 200000000 },
    },
  });
}

function finishRunUi() {
  state.running = false;
  $("run").classList.remove("stop");
  $("run").innerHTML = "▶ Çalıştır <kbd>Ctrl ⇧ ↵</kbd>";
}

function stopRun() {
  if (state.worker) state.worker.terminate();
  state.worker = null;
  state.workerReady = null;
  finishRunUi();
  $("run-status").innerHTML = `<div class="card limit"><h3>Durduruldu</h3><p>Program kullanıcı tarafından durduruldu.</p></div>`;
  $("run-badge").textContent = "■";
  $("run-badge").className = "count bad";
}

const RUN_TITLES = {
  panic: "Program panik ile durdu",
  stack: "Yığın taştı (stack overflow)",
  rustc: "rustc bu programı derlemez",
  unsupported: "Yorumlayıcı bunu çalıştıramıyor",
  limit: "Sınır aşıldı, program durduruldu",
};

function onWorkerMessage(msg) {
  if (msg.type === "out") {
    appendOutput(msg.chunks);
    return;
  }
  if (msg.type !== "done") return;
  finishRunUi();
  const out = msg.out;
  const ms = msg.ms < 1000 ? `${msg.ms.toFixed(0)} ms` : `${(msg.ms / 1000).toFixed(2)} s`;
  if (out.fatal) {
    $("run-status").innerHTML = `<div class="card fatal"><h3>Yorumlayıcı çöktü</h3><pre>${esc(out.fatal)}</pre></div>`;
    return;
  }
  if (!out.ok || !out.run) {
    $("run-status").innerHTML = `<div class="card rustc"><h3>Program derlenemedi</h3><p>Önce <a href="#" data-tab="diag">Denetimler</a>'deki hatayı düzelt.</p></div>`;
    return;
  }
  const r = out.run;
  const steps = Number(r.steps).toLocaleString("tr-TR");
  if (r.status === "ok") {
    $("run-status").innerHTML = `<div class="card ok"><h3><span class="dot ok"></span>Program bitti</h3><p>${ms} · ${steps} adım · çıkış kodu 0</p></div>`;
    $("run-badge").textContent = "✓";
    $("run-badge").className = "count run-ok";
    return;
  }
  const loc = r.location ? `<p>${locLink(r.location)}${r.function ? ` <span class="muted">(${esc(r.function)})</span>` : ""}</p>` : "";
  let note = "";
  if (r.status === "panic" || r.status === "stack") {
    note = `Gerçek programda da aynı ${r.status === "panic" ? "panik" : "taşma"} oluşur (iş parçacığı <code>${esc(r.thread || "main")}</code>); <code>zet run</code> ardından "Derleme veya calisma zamani hatasi!" yazar.`;
  } else if (r.status === "rustc") {
    note = r.precheck
      ? "Zet denetimleri geçti ama codegen'in ürettiği Rust kodunu rustc derlemez; <code>zet run</code> cargo aşamasında hata verir. Program çalıştırılmadı."
      : "Zet denetimleri geçti ama codegen'in ürettiği Rust kodunu rustc derlemez. <b>Yukarıdaki çıktı gerçekte oluşmaz</b>: program hiç çalışmaz.";
    if (!r.precheck) $("run-term").classList.add("stale");
  } else if (r.status === "unsupported") {
    note = "Bu, playground yorumlayıcısının bir sınırı; program gerçek <code>zet run</code> ile çalışabilir.";
  }
  $("run-status").innerHTML = `<div class="card ${esc(r.status)}"><h3><span class="dot bad"></span>${esc(RUN_TITLES[r.status] || r.status)}</h3>
    <p class="mono">${esc(r.message || "")}</p>${loc}<p class="muted">${note} · ${ms} · ${steps} adım</p></div>`;
  $("run-badge").textContent = "!";
  $("run-badge").className = "count bad";
  if (r.location) {
    state.runDiag = { kind: "run", message: r.message || "", cli: "", function: r.function, location: r.location };
    applyDiagnosticsToEditor();
  }
}

// ─── Tarayicida CLI ile dogrulama ────────────────────────────────
// `npm run compare` ve `npm run run-compare` gercek zet-compiler ciktilarini
// testler/beklenen/ altina yazar; build onlari siteye kopyalar. Burada her ornek bu
// tarayicida, editore yuklenen metnin aynisiyla derlenir ve karsilastirilir
// (karsilastirma kodu dogrula.js: `npm test` de ayni kodu kullanir).

async function verifyAll() {
  const expected = state.expected;
  if (!expected) return;
  showTab("diag");
  const checked = verifyCompile(state.compiler, state.data, expected);
  const { same, total } = checked;
  const rows = checked.rows.map((r) => {
    if (!r.out) return r;
    const d = r.out.diagnostics[0];
    return { ...r, result: r.out.ok ? "hata yok" : (KIND[d.kind] || KIND.syntax).label, loc: d && d.location };
  });
  const yes = (b) => (b ? `<span class="v-ok">aynı</span>` : `<span class="v-bad">FARKLI</span>`);
  const runs = state.runExpected ? verifyRuns(state.compiler, state.data, state.runExpected) : { rows: [], same: 0, total: 0 };
  const yes2 = (b, note) => (b === null ? "-" : yes(b) + (note ? ` <span class="muted">${note}</span>` : ""));
  const runHtml = runs.total
    ? `<div class="card ${runs.same === runs.total ? "ok" : "fatal"}" style="margin-top:16px">
      <h3><span class="dot ${runs.same === runs.total ? "ok" : "bad"}"></span>Çalıştırma: ${runs.same}/${runs.total} program gerçek <code>zet run</code> ile aynı</h3>
      <p>Her program bu tarayıcıdaki yorumlayıcıyla, gerçek çalıştırmadakiyle aynı girdiyle çalıştırıldı ve <code>zet-compiler</code> + <code>cargo run --release</code>
      çıktısıyla karşılaştırıldı (<code>npm run run-compare</code>, ${esc(state.runExpected.generated.slice(0, 16).replace("T", " "))} UTC).
      Zaman satırlarındaki sayılar ve panik başlığındaki <code>app.rs</code> konumu normalleştirilir; rustc'nin reddettiği programlarda yalnızca durum karşılaştırılır.</p>
    </div>
    <table class="fns verify"><thead><tr><th>Program</th><th>Gerçek</th><th>Yorumlayıcı</th><th>stdout</th><th>stderr</th></tr></thead><tbody>
    ${runs.rows
      .map(
        (r) => `<tr><td class="mono"><a href="#ornek=${encodeURIComponent(r.ex.id)}">${esc(r.ex.id)}</a></td>
        <td>${esc(r.want)}</td><td>${r.status === r.want ? esc(r.status) : `<span class="v-bad">${esc(r.status)}</span>`}</td>
        <td>${yes2(r.stdoutOk, r.orderOnly ? "(sıra hariç)" : "")}</td><td>${yes2(r.stderrOk)}</td></tr>`,
      )
      .join("")}
    </tbody></table>`
    : "";
  $("out-diag").innerHTML = `<div class="card ${same === total ? "ok" : "fatal"}">
      <h3><span class="dot ${same === total ? "ok" : "bad"}"></span>Tarayıcıda doğrulama: ${same}/${total} örnek CLI ile birebir aynı</h3>
      <p>Her örnek bu tarayıcıdaki WASM derleyiciyle derlendi ve <code>${esc(expected.cli_version)}</code> komut satırı
      derleyicisinin çıktısıyla (stdout, stderr, üretilen Rust) karşılaştırıldı. CLI çıktıları: <code>npm run compare</code>
      (${esc(expected.generated.slice(0, 16).replace("T", " "))} UTC).</p>
    </div>
    <table class="fns verify"><thead><tr><th>Örnek</th><th>Sonuç</th><th>stdout</th><th>stderr</th><th>Rust</th><th>Konum</th></tr></thead><tbody>
    ${rows
      .map(
        (r) => `<tr><td class="mono"><a href="#ornek=${encodeURIComponent(r.ex.id)}">${esc(r.ex.id)}</a></td>
        <td>${esc(r.result || "")}</td>
        <td>${r.checks ? yes(r.checks.stdout) : "-"}</td><td>${r.checks ? yes(r.checks.stderr) : "-"}</td><td>${r.checks ? yes(r.checks.rust) : "-"}</td>
        <td class="mono">${r.loc ? `${esc(r.loc.file.split("/").pop())}:${r.loc.line}` : ""}</td></tr>`,
      )
      .join("")}
    </tbody></table>
    <p class="muted">Modül bulunamadığında CLI mutlak yolu ve işletim sisteminin hata metnini yazar; yalnızca o metin karşılaştırmadan önce normalleştirilir.</p>
    ${runHtml}`;
  const allOk = same === total && runs.same === runs.total;
  $("status-left").innerHTML = `<span class="dot ${allOk ? "ok" : "bad"}"></span>Doğrulama: derleme ${same}/${total}${runs.total ? `, çalıştırma ${runs.same}/${runs.total}` : ""} aynı`;
  window.__zetVerify = {
    same,
    total,
    rows: rows.map((r) => ({ id: r.ex.id, ok: r.ok, checks: r.checks })),
    runs: { same: runs.same, total: runs.total, bad: runs.rows.filter((r) => !r.ok).map((r) => r.ex.id) },
  };
}

// ─── Olaylar ─────────────────────────────────────────────────────
document.addEventListener("click", (e) => {
  const loc = e.target.closest("a.loc");
  if (loc) {
    e.preventDefault();
    goTo(loc);
    return;
  }
  const tabLink = e.target.closest("[data-tab]");
  if (tabLink) {
    e.preventDefault();
    showTab(tabLink.dataset.tab);
    return;
  }
  const ftab = e.target.closest(".ftab");
  if (ftab) openFile(ftab.dataset.path);
});
$("example").addEventListener("change", (e) => selectExample(e.target.value));
$("verify").addEventListener("click", verifyAll);
$("all-errors").addEventListener("change", compileNow);
$("compile").addEventListener("click", compileNow);
$("run").addEventListener("click", runNow);
$("reset").addEventListener("click", () => {
  state.edits.delete(state.example.id);
  state.states.delete(mainPath());
  state.file = null;
  openFile(mainPath());
  compileNow();
});
$("rust-copy").addEventListener("click", async () => {
  if (!state.last?.rust) return;
  await navigator.clipboard.writeText(state.last.rust);
  $("rust-copy").textContent = "Kopyalandı";
  setTimeout(() => ($("rust-copy").textContent = "Kopyala"), 1200);
});
window.addEventListener("hashchange", () => {
  const id = decodeURIComponent((location.hash.match(/ornek=([^&]+)/) || [])[1] || "");
  if (id && id !== state.example?.id) selectExample(id, { keepHash: true });
});

// Otomatik testler icin kucuk kanca (editor metnini degistirir).
window.__zet = {
  setCode(text) {
    if (state.file !== mainPath()) openFile(mainPath());
    view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: text } });
    compileNow();
  },
  run: () => runNow(),
};

// ─── Baslangic ───────────────────────────────────────────────────
async function boot() {
  try {
    const [wasm, data] = await Promise.all([
      fetch("zet_wasm.wasm").then((r) => {
        if (!r.ok) throw new Error(`zet_wasm.wasm yüklenemedi (${r.status})`);
        return r.arrayBuffer();
      }),
      fetch("examples.json").then((r) => r.json()),
    ]);
    state.wasmBytes = wasm;
    state.compiler = await ZetCompiler.load(wasm);
    state.data = data;
    $("version").textContent = `zet-compiler ${data.compiler_version} · ${data.compiler_branch} · WASM ${(wasm.byteLength / 1024).toFixed(0)} KB`;
    fillExamples();
    const fromHash = decodeURIComponent((location.hash.match(/ornek=([^&]+)/) || [])[1] || "");
    selectExample(fromHash || data.default_example, { keepHash: !fromHash });
    document.body.classList.remove("loading");
    Promise.all([
      fetch("cli-expected.json").then((r) => (r.ok ? r.json() : null)).catch(() => null),
      fetch("run-expected.json").then((r) => (r.ok ? r.json() : null)).catch(() => null),
    ]).then(([expected, runExpected]) => {
      state.expected = expected;
      state.runExpected = runExpected;
      $("verify").hidden = !expected;
      if (expected && location.hash === "#dogrula") verifyAll();
    });
  } catch (error) {
    $("status-left").innerHTML = `<span class="dot bad"></span>Yüklenemedi: ${esc(error.message)}`;
    console.error(error);
  }
}
boot();
