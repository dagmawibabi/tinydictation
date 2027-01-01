import catalog from '#lib/data/catalog.json';

// The same list and the same pinned files as the app (src-tauri/catalog.json).

export type ModelFile = { file: string; size: number; sha256: string };

export const languages = catalog.languages;
export const cacheName = `tinyasr-${catalog.revision.slice(0, 8)}`;

export const url = (file: ModelFile) =>
	`https://huggingface.co/TelegramMessenger/TinyASR/resolve/${catalog.revision}/models/${file.file}`;

/** What a language needs: the voice detector and the recognizer. */
export function filesFor(code: string): [vad: ModelFile, asr: ModelFile] {
	const language = languages.find((l) => l.code === code) ?? languages[0];
	return [catalog.vad, catalog.packs[language.pack]];
}

/** Megabytes as Windows counts them, like the app does. */
export const megabytes = (bytes: number) => Math.round(bytes / 1048576);

/** The catalog's language closest to what the browser is set to, or English. */
export function guessLanguage(wanted: readonly string[]) {
	for (const tag of wanted) {
		const exact = languages.find((l) => l.code.toLowerCase() === tag.toLowerCase());
		const plain = tag.split('-')[0].toLowerCase();
		const found = exact ?? languages.find((l) => l.code.split('-')[0].toLowerCase() === plain);
		if (found) return found.code;
	}
	return 'en';
}
