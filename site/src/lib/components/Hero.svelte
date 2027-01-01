<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { android, androidLite, linux, mac, macLite, windows, windowsLite } from '#lib/index.js';
	import { filesFor, guessLanguage, languages, megabytes } from '#lib/dictation/catalog.js';
	import { Dictation } from '#lib/dictation/dictation.svelte.js';
	import { spaced } from '#lib/dictation/words.js';
	import Levels from './Levels.svelte';

	const HOLD = 220; // ms; shorter than this is a tap, as in the app
	const dictation = new Dictation();

	let language = $state('en');
	let supported = $state(true);
	let hasEsc = $state(true); // phones don't
	let notice = $state('');
	let written = $state('');
	let down = $state(false);
	let key: HTMLButtonElement;
	let field: HTMLTextAreaElement | undefined = $state();
	let getButton: HTMLButtonElement | undefined = $state();

	const size = $derived(megabytes(filesFor(language).reduce((sum, file) => sum + file.size, 0)));
	const name = $derived(languages.find((l) => l.code === language)?.name ?? 'English');
	const busy = $derived(dictation.phase !== 'idle');
	const progress = $derived(
		dictation.model === 'downloading'
			? dictation.got / Math.max(1, dictation.total)
			: dictation.model === 'loading'
				? 1
				: null
	);
	const hint = $derived.by(() => {
		const esc = hasEsc ? ' Esc cancels.' : '';
		if (dictation.phase === 'asking') return 'Opening the microphone.';
		if (dictation.phase === 'listening') return `Listening. Let go to finish.${esc}`;
		if (dictation.phase === 'finishing') return 'Writing the last words.';
		if (notice) return notice;
		if (dictation.model === 'ready') return 'Hold the key and talk.';
		if (dictation.model === 'downloading') return 'The key works once the model is here.';
		return 'To try it here, download the model first.';
	});

	// ---------- Where the words go ----------

	let from = 0;
	let to = 0;
	let replaced = '';

	function write(text: string) {
		if (!field) return;
		field.setRangeText(text, from, to, 'end');
		to = from + text.length;
		written = field.value;
		field.scrollTop = field.scrollHeight;
	}
	dictation.ontext = (text, last) => {
		if (text || to > from + replaced.length)
			write(last && text && spaced(language) ? `${text} ` : text);
	};

	// ---------- The key ----------

	let pressed: 'keyboard' | 'pointer' | 'toggle' | null = null;
	let waiting = 0;

	function press(by: 'keyboard' | 'pointer' | 'toggle') {
		if (pressed) return;
		pressed = by;
		down = true;
		notice = '';
		clearTimeout(waiting);
		waiting = window.setTimeout(begin, by === 'toggle' ? 0 : HOLD);
	}

	function begin() {
		waiting = 0;
		if (dictation.model !== 'ready') {
			if (dictation.model === 'missing') {
				notice = 'The speech model isn’t here yet. Download it first.';
				getButton?.focus();
			}
			return;
		}
		if (!field || busy) return;
		[from, to] = [field.selectionStart, field.selectionEnd];
		replaced = field.value.slice(from, to);
		void dictation.start();
	}

	/** Ends the press. Returns true if it was only a tap. */
	function release() {
		if (!pressed) return false;
		const tap = waiting !== 0;
		clearTimeout(waiting);
		waiting = 0;
		pressed = null;
		down = false;
		if (!tap && dictation.stop()) notice = 'The microphone wasn’t open yet. Hold the key again.';
		return tap;
	}

	function cancel() {
		const running = busy;
		release();
		dictation.cancel();
		if (!running) return;
		write(replaced);
		notice = 'Cancelled.';
	}

	const tapped = () => (notice = 'That was a tap. Keep the key down while you talk.');

	/** Whether Space is for dictation, and not for a control or for a page scrolled away from the demo. */
	function ours(event: KeyboardEvent) {
		if (event.code !== 'Space' || event.ctrlKey || event.altKey || event.metaKey || event.shiftKey)
			return false;
		const target = event.target as Element;
		if (target === key || target === field) return true;
		if (target.closest?.('a, button, input, textarea, select, summary')) return false;
		const box = key.getBoundingClientRect();
		return box.top < innerHeight && box.bottom > 0;
	}

	function keydown(event: KeyboardEvent) {
		if (event.key === 'Escape' && (pressed || busy)) return cancel();
		if (event.isComposing) return;
		if (event.code === 'Space' && pressed === 'keyboard') return event.preventDefault();
		if (pressed === 'keyboard' && waiting && event.target === field) {
			// the next letter of fast typing came before Space was let go
			release();
			type(' ');
			return;
		}
		if (!ours(event)) return;
		event.preventDefault();
		if (!event.repeat) press('keyboard');
	}

	function keyup(event: KeyboardEvent) {
		if (event.code !== 'Space') return;
		if (event.target === key) event.preventDefault(); // no click on top of the press
		if (pressed !== 'keyboard' || !release()) return;
		if (event.target === key) tapped();
		else if (event.target === field) type(' ');
		// a tap keeps its usual job, which on a web page is scrolling
		else {
			const calm = matchMedia('(prefers-reduced-motion: reduce)').matches;
			scrollBy({ top: innerHeight * 0.9, behavior: calm ? 'auto' : 'smooth' });
		}
	}

	/** Types into the focused field so that undo still works. */
	const type = (text: string) => document.execCommand('insertText', false, text);

	function pointerdown(event: PointerEvent) {
		if (event.button !== 0 || pressed === 'toggle') return;
		key.setPointerCapture(event.pointerId);
		press('pointer');
	}
	function pointerup() {
		if (pressed === 'pointer' && release()) tapped();
	}
	// Enter and assistive technology can't hold: they start with one press and finish with the next.
	function click(event: MouseEvent) {
		if (pressed === 'toggle') release();
		else if (event.detail === 0) {
			press('toggle');
			if (dictation.model !== 'ready') setTimeout(release, 50);
		}
	}

	// ---------- The model ----------

	function choose() {
		notice = '';
		try {
			localStorage.setItem('language', language);
		} catch {
			// only a convenience
		}
		dictation.look(language);
	}

	let wasDownloading = false;
	$effect(() => {
		if (dictation.model === 'downloading') wasDownloading = true;
		if (dictation.model !== 'ready' || !wasDownloading) return;
		wasDownloading = false;
		// on a phone this would only bring up the on-screen keyboard
		if (hasEsc) void tick().then(() => field?.focus({ preventScroll: true }));
	});

	onMount(() => {
		hasEsc = matchMedia('(hover: hover)').matches;
		supported = dictation.supported;
		let saved: string | null = null;
		try {
			saved = localStorage.getItem('language');
		} catch {
			// only a convenience
		}
		language = guessLanguage(saved ? [saved] : navigator.languages);
		if (supported) dictation.look(language);
		return () => dictation.destroy();
	});
</script>

<svelte:window onkeydown={keydown} onkeyup={keyup} onblur={() => release()} />
<svelte:document onvisibilitychange={() => document.hidden && release()} />

<section class="hero" aria-labelledby="title">
	<div class="intro">
		<div>
			<h1 id="title"><span>Hold Space.</span> <span>Say it.</span></h1>
			<p class="lead">
				TinyDictation types your words wherever your cursor is, while you’re still talking. It runs
				offline, on Windows, Mac, Linux and Android.
			</p>
			<div class="get">
				<div class="systems">
					<a class="button computer" href={windows}>Download for Windows</a>
					<a class="button computer" href={mac}>Download for Mac</a>
					<a class="button computer" href={linux}>Download for Linux</a>
					<a class="button" href={android}>Download for Android</a>
				</div>
				<p>
					About 35 MB, English included. Or get Lite, under 3 MB, for
					<span class="computer"
						><a class="link" href={windowsLite}>Windows</a>, <a class="link" href={macLite}>Mac</a> or</span
					>
					<a class="link" href={androidLite}>Android</a>.
					<span class="computer"
						>The Mac app needs Apple silicon. The Linux AppImage is 113 MB, and there are <a
							class="link"
							href="#get">smaller packages</a
						>.</span
					>
					Android 13 or newer.
				</p>
			</div>
		</div>

		<div class="demo" class:busy>
			{#if !supported}
				<div class="setup">
					<h2>Try it on this page</h2>
					<p>
						This browser can’t run the speech model. Use a current version of Edge, Chrome, Firefox
						or Safari.
					</p>
				</div>
			{:else if dictation.model === 'ready'}
				<textarea
					bind:this={field}
					aria-label="Your dictation"
					placeholder="Hold Space and talk. You can type here too."
					dir="auto"
					spellcheck="false"
					readonly={busy}
					oninput={() => (written = field!.value)}></textarea>
			{:else}
				<div class="setup" class:checking={dictation.model === 'checking'}>
					<h2>Try it on this page</h2>
					{#if dictation.model === 'downloading' || dictation.model === 'loading'}
						<p class="count">
							{#if dictation.model === 'loading'}
								Starting the model
							{:else}
								{(dictation.got / 1048576).toFixed(1)} of {megabytes(dictation.total) || size} MB
							{/if}
						</p>
						<div
							class="progress"
							role="progressbar"
							aria-label={`Downloading the ${name} model`}
							aria-valuenow={Math.round((progress ?? 0) * 100)}
						>
							<i style:width={`${(progress ?? 0) * 100}%`}></i>
						</div>
						{#if dictation.model === 'downloading'}
							<button class="text" type="button" onclick={() => dictation.stopDownload()}>
								Stop the download
							</button>
						{/if}
					{:else}
						<p>
							Download the {name} model once, then dictate right here.
						</p>
						<button
							bind:this={getButton}
							class="button ghost"
							type="button"
							onclick={() => {
								notice = '';
								dictation.download(language);
							}}
						>
							Download the model, {size} MB
						</button>
					{/if}
				</div>
			{/if}
			<div class="foot">
				<label>
					<span>Language</span>
					<select
						bind:value={language}
						onchange={choose}
						disabled={!supported ||
							busy ||
							dictation.model === 'downloading' ||
							dictation.model === 'loading'}
					>
						{#each languages as option (option.code)}
							<option value={option.code}>{option.name}</option>
						{/each}
					</select>
				</label>
				{#if dictation.model === 'ready' && written}
					<button
						class="text"
						type="button"
						disabled={busy}
						onclick={() => {
							field!.value = written = '';
							field!.focus();
						}}
					>
						Clear
					</button>
				{/if}
			</div>
		</div>
		{#if dictation.error}
			<p class="note error" role="alert">{dictation.error}</p>
		{:else}
			<p class="note">It runs inside your browser. Your voice isn’t sent anywhere.</p>
		{/if}
	</div>

	<Levels level={() => dictation.level} {progress} />

	<div class="board">
		<button
			bind:this={key}
			class="key"
			class:down
			type="button"
			aria-label="Space: hold to dictate"
			aria-describedby="hint"
			onpointerdown={pointerdown}
			onpointerup={pointerup}
			onpointercancel={() => pressed === 'pointer' && release()}
			onmousedown={(event) => event.preventDefault()}
			oncontextmenu={(event) => event.preventDefault()}
			onclick={click}>Space</button
		>
		<p id="hint" aria-live="polite">{hint}</p>
	</div>
</section>

<style>
	.hero {
		display: flex;
		flex-direction: column;
		min-height: clamp(660px, 100svh, 1100px);
		padding-top: 76px;
	}
	.intro {
		display: grid;
		grid-template-columns: minmax(0, 7fr) minmax(0, 5fr);
		grid-template-rows: auto auto;
		column-gap: clamp(28px, 5vw, 88px);
		align-items: end;
		padding: clamp(14px, 3vh, 48px) var(--gutter) 0;
	}
	h1 span {
		display: block;
		animation: settle 1.8s var(--snap) both;
	}
	h1 span + span {
		animation-delay: 0.25s;
	}
	@keyframes settle {
		from {
			font-weight: 100;
		}
	}
	.lead {
		max-width: 37ch;
		margin: 18px 0 22px;
		font-size: clamp(16px, 1.35vw, 20px);
		line-height: 1.5;
		color: var(--pale);
	}

	.systems {
		display: grid;
		grid-template-columns: repeat(2, max-content);
		gap: 12px;
	}
	.get p {
		margin-top: 12px;
		font-size: 13px;
		color: var(--pale);
	}

	.demo {
		border: 1px solid var(--steel);
		transition: border-color 0.2s;
	}
	.demo.busy,
	.demo:focus-within {
		border-color: var(--white);
	}
	.setup,
	textarea {
		display: block;
		width: 100%;
		height: clamp(216px, 30vh, 300px);
		padding: 22px;
	}
	.setup {
		display: flex;
		flex-direction: column;
		align-items: flex-start;
	}
	.setup.checking > * {
		visibility: hidden;
	}
	.setup h2 {
		font-size: clamp(21px, 1.8vw, 28px);
		letter-spacing: -0.035em;
		line-height: 1.2;
	}
	.setup p {
		max-width: 42ch;
		margin: 10px 0 auto;
		color: var(--pale);
	}
	.setup .count {
		font-size: clamp(28px, 2.9vw, 46px);
		font-weight: 200;
		line-height: 1.1;
		letter-spacing: -0.04em;
		font-variant-numeric: tabular-nums;
		color: var(--white);
	}
	.progress {
		width: 100%;
		height: 1px;
		margin-bottom: 14px;
		background: var(--graphite);
	}
	.progress i {
		display: block;
		height: 3px;
		margin-top: -1px;
		background: var(--white);
	}
	textarea {
		font: inherit;
		font-size: clamp(20px, 2.05vw, 32px);
		font-weight: 400;
		line-height: 1.32;
		letter-spacing: -0.03em;
		color: var(--white);
		background: none;
		border: 0;
		outline: 0;
		resize: none;
	}
	textarea::placeholder {
		font-weight: 200;
		color: var(--steel);
		opacity: 1;
	}
	.foot {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: 16px;
		height: 50px;
		padding: 0 22px;
		font-size: 14px;
		border-top: 1px solid var(--graphite);
	}
	label {
		display: flex;
		align-items: center;
		gap: 12px;
		min-width: 0;
		color: var(--pale);
	}
	select {
		min-width: 0;
		height: 34px;
		font: inherit;
		font-weight: 400;
		color: var(--white);
		background: var(--black);
		border: 0;
		cursor: pointer;
	}
	select:disabled {
		color: var(--steel);
		opacity: 1;
		cursor: default;
	}
	.text {
		padding: 6px 0;
		font-size: 14px;
		text-decoration: underline;
		text-underline-offset: 5px;
		background: none;
		border: 0;
		cursor: pointer;
	}
	.text:disabled {
		color: var(--steel);
		cursor: default;
	}
	.note {
		grid-column: 2;
		min-height: 2lh;
		margin-top: 12px;
		font-size: 13px;
		color: var(--pale);
	}
	.error {
		font-weight: 500;
		color: var(--white);
	}

	.board {
		padding: 0 var(--gutter) 22px;
		text-align: center;
	}
	.board .key {
		width: 100%;
		min-height: clamp(76px, 11vh, 104px);
		font-size: 18px;
		border-radius: 14px;
		box-shadow: 0 9px 0 var(--steel);
		cursor: pointer;
		touch-action: pan-y;
		user-select: none;
		-webkit-user-select: none;
		-webkit-touch-callout: none;
		-webkit-tap-highlight-color: transparent;
		transition:
			transform 0.09s,
			box-shadow 0.09s,
			background 0.09s,
			color 0.09s;
	}
	.board .key.down {
		transform: translateY(7px);
		box-shadow: 0 2px 0 var(--steel);
	}
	.board .key:focus-visible {
		outline-color: var(--white);
		outline-offset: 5px;
	}
	#hint {
		margin-top: 24px;
		font-size: 14px;
		color: var(--pale);
	}

	@media (max-width: 1000px) {
		.setup .button {
			padding: 0 14px;
			white-space: nowrap;
		}
	}
	@media (max-width: 800px) {
		.hero {
			padding-top: 64px;
		}
		.intro {
			grid-template-columns: minmax(0, 1fr);
			grid-template-rows: none;
			padding-top: 12px;
		}
		.lead {
			margin: 16px 0 0;
		}
		.get {
			margin-top: 20px;
		}
		/* A phone can't install these, and the header has the link. */
		.get .computer {
			display: none;
		}
		.demo {
			margin-top: 22px;
		}
		.setup,
		textarea {
			height: 180px;
			padding: 16px;
		}
		.foot {
			padding: 0 16px;
		}
		.note {
			grid-column: 1;
			min-height: 0;
			margin-top: 8px;
		}
	}
</style>
