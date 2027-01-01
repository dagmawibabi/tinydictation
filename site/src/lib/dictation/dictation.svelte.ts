import workletUrl from './engine/mic-worklet.js?url&no-inline';
import { Words } from './words';
import type { FromWorker, ToWorker } from './worker';

type Mic = { stream: MediaStream; context: AudioContext };

/** The app's dictation, in the page: one model, one microphone, one recording at a time. */
export class Dictation {
	/** `checking`: whether the model is already in this browser isn't known yet. */
	model = $state<'checking' | 'missing' | 'downloading' | 'loading' | 'ready'>('checking');
	/** `asking`: waiting for the microphone. `finishing`: the key is up, the last words are on their way. */
	phase = $state<'idle' | 'asking' | 'listening' | 'finishing'>('idle');
	got = $state(0);
	total = $state(0);
	error = $state('');
	/** Loudness right now, 0 to 1. Read every frame, so not reactive. */
	level = 0;

	/** Called with the whole text of the running dictation each time it changes. */
	ontext: (text: string, last: boolean) => void = () => {};

	#worker: Worker | undefined;
	#mic: Mic | undefined;
	#words = new Words();
	#run = 0;
	#heardAnything = false;

	get supported() {
		return (
			typeof WebAssembly === 'object' &&
			typeof DecompressionStream === 'function' &&
			typeof AudioWorkletNode === 'function' &&
			!!navigator.mediaDevices &&
			'caches' in window
		);
	}

	#send(message: ToWorker, transfer: Transferable[] = []) {
		if (!this.#worker) {
			// eslint-disable-next-line svelte/prefer-svelte-reactivity -- Vite finds the worker by this exact form
			this.#worker = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' });
			this.#worker.onmessage = ({ data }: MessageEvent<FromWorker>) => this.#receive(data);
			this.#worker.onerror = () => {
				this.#worker = undefined;
				this.#receive({
					type: 'failed',
					error: 'The speech engine didn’t start. Reload the page.'
				});
			};
		}
		this.#worker.postMessage(message, transfer);
	}

	/** Loads a language's model if this browser has it already; otherwise `model` becomes `missing`. */
	look(language: string) {
		this.cancel();
		this.error = '';
		this.model = 'checking';
		this.#send({ type: 'load', language, onlyIfCached: true });
	}

	download(language: string) {
		this.error = '';
		[this.got, this.total] = [0, 0];
		this.model = 'downloading';
		this.#send({ type: 'load', language, onlyIfCached: false });
	}

	stopDownload() {
		this.#send({ type: 'abort' });
		this.model = 'missing';
	}

	#receive(message: FromWorker) {
		if (message.type === 'progress') [this.got, this.total] = [message.got, message.total];
		else if (message.type === 'failed') {
			this.cancel();
			this.model = 'missing';
			this.error = message.error;
		} else if (message.type === 'events') {
			if (message.run !== this.#run || this.phase === 'idle') return;
			this.#words.add(message.events);
			const text = this.#words.toString();
			if (message.last) {
				this.phase = 'idle';
				if (!text && !this.#heardAnything)
					this.error = 'The microphone is silent. Check that it isn’t muted.';
			}
			this.ontext(text, message.last);
		} else this.model = message.type;
	}

	async start() {
		if (this.model !== 'ready' || this.phase !== 'idle') return;
		this.error = '';
		this.phase = 'asking';
		const run = ++this.#run;
		let mic: Mic | undefined;
		try {
			// the model was trained on untreated sound
			const stream = await navigator.mediaDevices.getUserMedia({
				audio: { echoCancellation: false, noiseSuppression: false, autoGainControl: false }
			});
			mic = { stream, context: new AudioContext() };
			await mic.context.audioWorklet.addModule(workletUrl);
			await mic.context.resume();
		} catch (error) {
			close(mic);
			if (run !== this.#run) return;
			this.phase = 'idle';
			const name = error instanceof DOMException ? error.name : '';
			this.error =
				name === 'NotAllowedError'
					? 'The browser blocked the microphone. Allow it in the site settings next to the address, then try again.'
					: name === 'NotFoundError'
						? 'No microphone found. Connect one and try again.'
						: 'The microphone could not be opened. Close other apps that use it and try again.';
			return;
		}
		// let go, or cancelled, while the browser was asking
		if (run !== this.#run) return close(mic);

		this.#mic = mic;
		this.#words = new Words();
		this.#heardAnything = false;
		this.#send({ type: 'start', run });
		const node = new AudioWorkletNode(mic.context, 'mic');
		node.port.onmessage = ({ data }: MessageEvent<Float32Array<ArrayBuffer>>) => {
			if (this.#mic !== mic) return;
			let sum = 0;
			for (const x of data) sum += x * x;
			const loudness = Math.sqrt(sum / data.length);
			if (loudness > 1e-4) this.#heardAnything = true;
			// quiet speech is around 0.01, loud 0.2
			this.level = Math.min(1, Math.max(0, (Math.log10(Math.max(loudness, 1e-4)) + 2.6) / 1.9));
			this.#send({ type: 'audio', samples: data }, [data.buffer]);
		};
		mic.context.createMediaStreamSource(mic.stream).connect(node);
		this.phase = 'listening';
	}

	/** Returns true if the microphone hadn't opened yet, so nothing was heard. */
	stop() {
		if (this.phase === 'asking') {
			this.cancel();
			return true;
		}
		if (this.phase !== 'listening') return false;
		this.phase = 'finishing';
		const run = this.#run;
		// people let go on the last syllable
		setTimeout(() => {
			if (run !== this.#run) return;
			this.#closeMic();
			this.#send({ type: 'stop' });
		}, 150);
		return false;
	}

	cancel() {
		if (this.phase === 'idle') return;
		this.#run++;
		this.phase = 'idle';
		this.#closeMic();
		this.#send({ type: 'cancel' });
	}

	destroy() {
		this.#run++;
		this.#closeMic();
		this.#worker?.terminate();
		this.#worker = undefined;
	}

	#closeMic() {
		close(this.#mic);
		this.#mic = undefined;
		this.level = 0;
	}
}

function close(mic: Mic | undefined) {
	mic?.stream.getTracks().forEach((track) => track.stop());
	void mic?.context.close();
}
