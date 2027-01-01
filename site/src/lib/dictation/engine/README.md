TinyASR for the browser, from https://github.com/dkaraush/tinyasr (Apache-2.0), folder `web/`, commit
`82df8aaa266baacd80f54f80459028dd24e55b31`. The `.wasm` files are unmodified. `tinyasr-relaxed.wasm` is faster and used where the browser
has relaxed SIMD.
`mic-worklet.js` is ours: the microphone at 16 kHz. It is plain JavaScript because it runs in the AudioWorklet scope.
