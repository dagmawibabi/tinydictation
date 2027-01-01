/// <reference lib="webworker" />
// Owns the model: downloads, checks and loads it, and recognizes. TinyASR does the work; this moves bytes.
import relaxedUrl from './engine/tinyasr-relaxed.wasm?url';
import simdUrl from './engine/tinyasr.wasm?url';
import { cacheName, filesFor, url, type ModelFile } from './catalog';
import type { Event } from './words';

export type ToWorker =
	| { type: 'load'; language: string; onlyIfCached: boolean }
	| { type: 'abort' }
	| { type: 'start'; run: number }
	| { type: 'audio'; samples: Float32Array<ArrayBuffer> }
	| { type: 'stop' }
	| { type: 'cancel' };
export type FromWorker =
	| { type: 'missing' | 'loading' | 'ready'; language: string }
	| { type: 'progress'; got: number; total: number }
	| { type: 'failed'; error: string }
	| { type: 'events'; run: number; events: Event[]; last: boolean };

type Engine = {
	memory: WebAssembly.Memory;
	tinyasr_alloc(size: number): number;
	tinyasr_dealloc(at: number, size: number): void;
	tinyasr_load(a: number, an: number, v: number, vn: number, e: number, en: number): number;
	tinyasr_clock(): number;
	tinyasr_session_new(
		models: number,
		language: number,
		clock: number,
		beam: number,
		context: number,
		error: number,
		errorSize: number
	): number;
	tinyasr_session_push(session: number, samples: number, count: number): number;
	tinyasr_session_finish(session: number): number;
	tinyasr_session_free(session: number): void;
};

const scope = self as unknown as DedicatedWorkerGlobalScope;
const post = (message: FromWorker) => scope.postMessage(message);

let engine: Engine | undefined;
let models = 0;
let loaded = ''; // the recognizer file in memory
let language = '';
let session = 0;
let run = 0;
let heard: Float32Array[] = [];
let pumping = false;
let download: AbortController | undefined;

// ---------- Downloading ----------

const sha256 = async (bytes: ArrayBuffer) =>
	[...new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))]
		.map((b) => b.toString(16).padStart(2, '0'))
		.join('');

/** What has arrived of each file, so that a stopped or broken download goes on where it was. */
const partial = new Map<string, { bytes: Uint8Array<ArrayBuffer>; at: number }>();

async function fetchFile(file: ModelFile, signal: AbortSignal, got: (bytes: number) => void) {
	const part = partial.get(file.file) ?? { bytes: new Uint8Array(file.size), at: 0 };
	partial.set(file.file, part);
	got(part.at);
	for (let failures = 0; part.at < file.size;) {
		try {
			const response = await fetch(url(file), {
				signal,
				headers: part.at ? { Range: `bytes=${part.at}-` } : {}
			});
			if (!response.ok || !response.body) throw new Error(`the server answered ${response.status}`);
			if (part.at && response.status !== 206) {
				got(-part.at);
				part.at = 0;
			}
			const reader = response.body.getReader();
			for (;;) {
				const { done, value } = await reader.read();
				if (done) break;
				if (part.at + value.length > file.size) throw new Error('the file has the wrong size');
				part.bytes.set(value, part.at);
				part.at += value.length;
				got(value.length);
				failures = 0;
			}
			if (part.at < file.size) throw new Error('the connection was lost');
		} catch (error) {
			if (signal.aborted || ++failures > 3) throw error;
			await new Promise((again) => setTimeout(again, 1000 * failures));
			if (signal.aborted) throw error;
		}
	}
	partial.delete(file.file);
	if ((await sha256(part.bytes.buffer)) !== file.sha256)
		throw new Error('the file arrived damaged');
	return part.bytes;
}

async function unpack(packed: Response) {
	const stream = packed.body!.pipeThrough(new DecompressionStream('gzip'));
	return new Uint8Array(await new Response(stream).arrayBuffer());
}

// ---------- The engine ----------

const memory = () => new Uint8Array(engine!.memory.buffer);

function put(bytes: Uint8Array): [at: number, size: number] {
	const at = engine!.tinyasr_alloc(bytes.length);
	memory().set(bytes, at);
	return [at, bytes.length];
}

function text(at: number) {
	const all = memory();
	return new TextDecoder().decode(all.subarray(at, all.indexOf(0, at)));
}

/** Runs a call that reports its error in a buffer and returns 0 when it fails. */
function checked(call: (error: number, size: number) => number) {
	const [at, size] = put(new Uint8Array(512));
	const result = call(at, size);
	const error = text(at);
	engine!.tinyasr_dealloc(at, size);
	if (!result) throw new Error(error || 'TinyASR gave no reason');
	return result;
}

async function compile() {
	for (const source of [relaxedUrl, simdUrl]) {
		const bytes = await (await fetch(source)).arrayBuffer();
		if (WebAssembly.validate(bytes)) return WebAssembly.compile(bytes);
	}
	throw new Error('this browser is too old to run the speech model');
}
let compiled: Promise<WebAssembly.Module> | undefined;

async function load(message: Extract<ToWorker, { type: 'load' }>) {
	download?.abort();
	const mine = (download = new AbortController());
	const files = filesFor(message.language);
	const ready = () => {
		language = message.language;
		post({ type: 'ready', language });
	};
	try {
		if (loaded === files[1].file) return ready();
		const cache = await caches.open(cacheName);
		const cached = await Promise.all(files.map((file) => cache.match(url(file))));
		if (mine.signal.aborted) return;
		if (message.onlyIfCached && cached.includes(undefined))
			return post({ type: 'missing', language: message.language });

		const missing = files.filter((_, i) => !cached[i]);
		const total = missing.reduce((sum, file) => sum + file.size, 0);
		let got = 0;
		const packed: Response[] = [];
		for (const [i, file] of files.entries()) {
			const hit = cached[i];
			if (hit) {
				packed.push(hit);
				continue;
			}
			const bytes = await fetchFile(file, mine.signal, (count) => {
				got += count;
				post({ type: 'progress', got, total });
			});
			// A full or blocked storage only means downloading again next time.
			await cache.put(url(file), new Response(bytes)).catch(() => {});
			packed.push(new Response(bytes));
		}
		post({ type: 'loading', language: message.language });
		const [vad, asr] = await Promise.all(packed.map(unpack)).catch(async (error) => {
			await caches.delete(cacheName); // a stored file that can't be read is downloaded again
			throw error;
		});
		const module = await (compiled ??= compile());
		if (mine.signal.aborted) return;

		// A fresh instance per model: the old one's memory goes with it.
		endSession();
		loaded = '';
		const now = () => performance.now() / 1000;
		engine = (await WebAssembly.instantiate(module, { env: { now } })).exports as unknown as Engine;
		const [a, v] = [put(asr), put(vad)];
		models = checked((e, n) => engine!.tinyasr_load(...a, ...v, e, n));
		engine.tinyasr_dealloc(...a);
		engine.tinyasr_dealloc(...v);
		loaded = files[1].file;
		ready();
	} catch (error) {
		if (mine.signal.aborted) return;
		compiled = undefined;
		const reason = error instanceof Error ? error.message : String(error);
		post({ type: 'failed', error: `The model didn’t load: ${reason}. Try again.` });
	}
}

// ---------- Recognizing ----------

function endSession() {
	if (session) engine!.tinyasr_session_free(session);
	session = 0;
	heard = [];
}

/** Recognizes everything that has arrived, in one go, so that a slow computer catches up. */
function pump(last = false) {
	pumping = false;
	if (!session) return;
	const events: Event[] = [];
	if (heard.length) {
		const count = heard.reduce((sum, part) => sum + part.length, 0);
		const at = engine!.tinyasr_alloc(count * 4);
		const samples = new Float32Array(engine!.memory.buffer, at, count);
		let to = 0;
		for (const part of heard) {
			samples.set(part, to);
			to += part.length;
		}
		heard = [];
		events.push(...JSON.parse(text(engine!.tinyasr_session_push(session, at, count))));
		engine!.tinyasr_dealloc(at, count * 4);
	}
	if (last) {
		events.push(...JSON.parse(text(engine!.tinyasr_session_finish(session))));
		endSession();
	}
	if (events.length || last) post({ type: 'events', run, events, last });
}

scope.onmessage = ({ data }: MessageEvent<ToWorker>) => {
	try {
		if (data.type === 'load') void load(data);
		else if (data.type === 'abort') download?.abort();
		else if (data.type === 'start') {
			endSession();
			run = data.run;
			const [at, size] = put(new TextEncoder().encode(`${language}\0`));
			// beam 1: the wider search is a fifth slower here
			session = checked((e, n) =>
				engine!.tinyasr_session_new(models, at, engine!.tinyasr_clock(), 1, 0, e, n)
			);
			engine!.tinyasr_dealloc(at, size);
		} else if (data.type === 'audio') {
			heard.push(data.samples);
			if (!pumping) setTimeout(pump);
			pumping = true;
		} else if (data.type === 'stop') pump(true);
		else if (data.type === 'cancel') endSession();
	} catch (error) {
		endSession();
		const reason = error instanceof Error ? error.message : String(error);
		loaded = '';
		post({ type: 'failed', error: `Recognition stopped: ${reason}. Load the model again.` });
	}
};
