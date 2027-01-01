/* eslint-disable @typescript-eslint/ban-ts-comment */
// @ts-nocheck: TypeScript has no library for the AudioWorklet scope
// Microphone audio at the device's own rate in, 16 kHz in pieces of 40 ms out.
class Mic extends AudioWorkletProcessor {
	constructor() {
		super();
		this.step = sampleRate / 16000;
		this.at = 0; // position of the next output sample, relative to this block
		this.before = [0, 0, 0]; // the last three input samples of the previous block
		this.out = [];
	}

	process([input]) {
		if (!input[0]) return true;
		const count = input[0].length;
		// mono, with the previous block's end in front
		const x = new Float32Array(count + 3);
		x.set(this.before);
		for (const channel of input)
			for (let i = 0; i < count; i++) x[i + 3] += channel[i] / input.length;
		// a three-sample average keeps what 16 kHz can't hold from folding back
		const smooth = (i) => (this.step >= 2 ? (x[i - 1] + x[i] + x[i + 1]) / 3 : x[i]);
		while (this.at < count - 1) {
			const i = Math.floor(this.at);
			const part = this.at - i;
			const a = smooth(i + 2);
			this.out.push(part ? a + (smooth(i + 3) - a) * part : a);
			this.at += this.step;
		}
		this.at -= count;
		this.before = [x[count], x[count + 1], x[count + 2]];
		if (this.out.length >= 640) {
			const piece = Float32Array.from(this.out);
			this.out = [];
			this.port.postMessage(piece, [piece.buffer]);
		}
		return true;
	}
}
registerProcessor('mic', Mic);
