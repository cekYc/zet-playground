// Zet derleyici on ucunun WASM yukleyicisi. Tarayicida ve Node'da ayni kod.
//
//   const zet = await ZetCompiler.load(bytes);   // ArrayBuffer | Uint8Array
//   const out = zet.compile({ main: "ornek.zt", files: { "ornek.zt": "..." } });
//
// Programi calistirmak (yorumlayici) icin istege `run` eklenir; program
// ciktisi `onOutput(stream, text)` ile akar (1 stdout, 2 stderr, 3 girdi yankisi):
//   zet.compile({ ..., run: { stdin: "satir\n", args: "" } }, { onOutput });
//
// Derleyici panik yaparsa (wasm "unreachable" ile durur) modul yeniden
// orneklenir ve sonuc { fatal: "..." } olarak doner.

const encoder = new TextEncoder();
const decoder = new TextDecoder();

export class ZetCompiler {
  static async load(bytes) {
    const module = await WebAssembly.compile(bytes);
    const compiler = new ZetCompiler(module);
    await compiler.#instantiate();
    return compiler;
  }

  constructor(module) {
    this.module = module;
    this.instance = null;
    this.lastPanic = null;
    this.onOutput = null;
  }

  #imports() {
    const text = (ptr, len) => decoder.decode(new Uint8Array(this.instance.exports.memory.buffer, ptr, len));
    return {
      env: {
        zet_host_panic: (ptr, len) => {
          this.lastPanic = text(ptr, len);
        },
        zet_host_out: (stream, ptr, len) => {
          if (this.onOutput) this.onOutput(stream, text(ptr, len));
        },
        zet_host_now: () => Date.now(),
      },
    };
  }

  async #instantiate() {
    this.instance = await WebAssembly.instantiate(this.module, this.#imports());
  }

  #instantiateSync() {
    this.instance = new WebAssembly.Instance(this.module, this.#imports());
  }

  compile(request, { onOutput } = {}) {
    this.onOutput = onOutput || null;
    const exports = this.instance.exports;
    const input = encoder.encode(JSON.stringify(request));
    this.lastPanic = null;
    try {
      const ptr = exports.zet_alloc(input.length);
      new Uint8Array(exports.memory.buffer, ptr, input.length).set(input);
      exports.zet_compile(ptr, input.length);
      const outPtr = exports.zet_result_ptr();
      const outLen = exports.zet_result_len();
      const text = decoder.decode(new Uint8Array(exports.memory.buffer, outPtr, outLen));
      return JSON.parse(text);
    } catch (error) {
      const panic = this.lastPanic;
      // Cokmus ornegi at, temiz bir tane ac.
      this.#instantiateSync();
      return {
        fatal: panic
          ? `Derleyici coktu (panic): ${panic}`
          : `Derleyici coktu: ${error && error.message ? error.message : error}`,
      };
    }
  }
}
