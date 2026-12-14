// Programi ayri bir is parcaciginda (Web Worker) calistirir: sonsuz dongu
// sayfayi dondurmaz ve "Durdur" isci ipligini sonlandirir. Cikti ~40 ms'de bir
// toplu olarak ana sayfaya akar.
import { ZetCompiler } from "./zet-wasm.js";

let compiler = null;

self.onmessage = async (event) => {
  const msg = event.data;
  if (msg.type === "init") {
    compiler = await ZetCompiler.load(msg.wasm);
    self.postMessage({ type: "ready" });
    return;
  }
  if (msg.type !== "run" || !compiler) return;

  let chunks = [];
  let last = performance.now();
  const flush = () => {
    if (chunks.length) self.postMessage({ type: "out", chunks });
    chunks = [];
    last = performance.now();
  };
  const t0 = performance.now();
  const out = compiler.compile(msg.request, {
    onOutput: (stream, text) => {
      const tail = chunks[chunks.length - 1];
      if (tail && tail[0] === stream) tail[1] += text;
      else chunks.push([stream, text]);
      if (performance.now() - last > 40) flush();
    },
  });
  flush();
  self.postMessage({ type: "done", out, ms: performance.now() - t0 });
};
