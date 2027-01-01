// The same joining and tidying of words as the app (src-tauri/src/speech.rs).

export type Word = { text: string; join?: boolean };
export type Event =
	| { type: 'commit' | 'replace'; words: Word[] }
	| { type: 'partial'; open: Word[]; tail: Word[] }
	| { type: 'eou' };

/** The model marks pauses with "...", and puts a Latin full stop after scripts that have their own. */
function tidy(word: string) {
	const bare = word.replace(/\.+$/, '');
	const stops = word.length - bare.length;
	if (stops >= 2 || /[።፧፨।॥۔။៕։]$/.test(bare)) return bare;
	if (stops === 1 && !bare.includes('.') && /[\u1200-\u135A]$/.test(bare)) return `${bare}።`;
	return word;
}

/** The words so far: final ones, then those that may still change. */
export class Words {
	private done: Word[] = [];
	private open: Word[] = [];

	add(events: Event[]) {
		for (const event of events) {
			if (event.type === 'commit') {
				this.done.push(...event.words);
				this.open = [];
			} else if (event.type === 'replace') {
				this.done = event.words;
				this.open = [];
			} else if (event.type === 'partial') {
				this.open = [...event.open, ...event.tail];
			}
		}
	}

	toString() {
		let text = '';
		for (const word of [...this.done, ...this.open]) {
			const tidied = tidy(word.text);
			if (text && tidied && !word.join) text += ' ';
			text += tidied;
		}
		return text;
	}
}

/** Scripts written without spaces between words don't get one after a dictation either. */
export const spaced = (language: string) =>
	!['zh', 'ja', 'yue', 'th', 'lo', 'km', 'my'].includes(language.split('-')[0]);
