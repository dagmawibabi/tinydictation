<script lang="ts">
	import { onMount } from 'svelte';
	import Hero from '#lib/components/Hero.svelte';
	import { languages } from '#lib/dictation/catalog.js';
	import { installer, lite, releases } from '#lib/index.js';
	import { setupThicken } from '#lib/motion.js';

	// Telegram's count: variants of a language are one, except where they are languages of their own
	const separate = ['Kurdish', 'Norwegian'];
	const names = [
		...new Set(
			languages.map(({ name }) => {
				const plain = name.split(' (')[0];
				return separate.includes(plain) ? name : plain;
			})
		)
	];

	onMount(setupThicken);
</script>

<svelte:head>
	<title>TinyDictation: hold a key, speak, and it types</title>
	<meta
		name="description"
		content="A small Windows app that types what you say wherever your cursor is, while you are still talking. It works offline, with English included. Try it in your browser."
	/>
	<meta property="og:title" content="TinyDictation" />
	<meta
		property="og:description"
		content="Hold Space, speak, and the words are typed wherever your cursor is. Offline, for Windows. Try it in your browser."
	/>
	<meta property="og:type" content="website" />
</svelte:head>

<main id="main">
	<Hero />

	<section class="band" aria-labelledby="how">
		<h2 id="how" data-thicken>Hold, talk, let go.</h2>
		<ol class="steps">
			<li>
				<div class="art" aria-hidden="true"><span class="key down">Space</span></div>
				<h3>Hold the key</h3>
				<p>
					Click where you want the text, in any app, and hold Space. A quick tap still types a
					space.
				</p>
			</li>
			<li>
				<div class="art" aria-hidden="true">
					<svg class="pill" viewBox="0 0 104 32"
						><rect x=".5" y=".5" width="103" height="31" rx="15.5" /><path
							d="M22 14.6v2.8M28 12.4v7.2M34 13.6v4.8M40 9.6v12.8M46 11.6v8.8M52 7.4v17.2M58 10.4v11.2M64 8.6v14.8M70 12.8v6.4M76 11.2v9.6M82 14.4v3.2"
						/></svg
					>
				</div>
				<h3>Talk</h3>
				<p>
					A small pill at the bottom of the screen moves with your voice, and the words appear at
					your cursor as you speak.
				</p>
			</li>
			<li>
				<div class="art" aria-hidden="true">
					<span class="sample">See you at nine.<i class="caret"></i></span>
				</div>
				<h3>Let go</h3>
				<p>
					Dictation ends and the text is yours to edit. Changed your mind halfway? Press Esc to
					cancel.
				</p>
			</li>
		</ol>
	</section>

	<section class="band" aria-labelledby="facts">
		<h2 id="facts" data-thicken>Small, and it stays on your PC.</h2>
		<dl class="facts">
			<div>
				<dt>Offline</dt>
				<dd>
					Your own processor turns speech into text, so your voice never leaves the PC. English
					works without ever going online. Any other language needs one download first.
				</dd>
			</div>
			<div>
				<dt>35 MB</dt>
				<dd>
					That’s the installer with English inside. Lite is under 2 MB and downloads the language
					you pick. The app is the same, and waits in the tray using about 100 MB of memory.
				</dd>
			</div>
			<div>
				<dt>Any key</dt>
				<dd>
					Space is only the default. Use another key or a combination, and choose to hold it or to
					press once to start and again to finish.
					<span class="keys" aria-hidden="true"
						><span class="key">Right Ctrl</span><span class="key">F9</span><span class="key"
							>Ctrl + Alt + D</span
						></span
					>
				</dd>
			</div>
			<div>
				<dt>75 languages</dt>
				<dd>
					94 with regional variants. English is included, and the others download in the app.
					Related languages share one download of 30 to 40 MB.
					<details class="all">
						<summary>See every language</summary>
						<p>{names.join(', ')}.</p>
					</details>
				</dd>
			</div>
		</dl>
	</section>

	<section class="band ask" aria-labelledby="questions">
		<h2 id="questions" data-thicken>Questions</h2>
		<div>
			<details>
				<summary>Can I still type a space?</summary>
				<p>
					Yes. A quick tap types a space as usual. Dictation only starts when you hold the key. In
					full-screen apps Space is left alone completely, so games keep working.
				</p>
			</details>
			<details>
				<summary>Should I get the normal version or Lite?</summary>
				<p>
					For English, the normal one: it works as soon as it’s installed, even without internet.
					Lite suits you if you only dictate in another language. It comes with none, and downloads
					the one you pick, 30 to 40 MB. Otherwise they’re the same app.
				</p>
			</details>
			<details>
				<summary>Why does Windows warn me about the installer?</summary>
				<p>
					The installer isn’t code-signed, so SmartScreen may say it protected your PC. Choose More
					info, then Run anyway.
				</p>
			</details>
			<details>
				<summary>Is there anywhere it can’t type?</summary>
				<p>Programs running as administrator. Windows doesn’t let ordinary apps type into them.</p>
			</details>
			<details>
				<summary>What recognises my speech?</summary>
				<p>
					<a class="link" href="https://github.com/dkaraush/tinyasr">TinyASR</a>, a speech model
					Telegram released as open source under Apache 2.0. It runs on the processor, so you don’t
					need a graphics card.
				</p>
			</details>
			<details>
				<summary>What does the demo on this page do with my voice?</summary>
				<p>
					It turns it into text inside your browser and sends it nowhere. The model comes from
					Telegram’s page on Hugging Face and stays in this browser until you clear the site’s data.
					The app works the same way, in every program instead of one page.
				</p>
			</details>
			<details>
				<summary>What can I change?</summary>
				<p>
					The key, whether you hold it or press it twice, whether it presses Enter or Ctrl + Enter when
					you finish, the language, the microphone, a light or dark window, and whether the app
					starts with Windows. The settings window also has a box
					for trying it out.
				</p>
			</details>
			<details>
				<summary>Does it work on Mac or Linux?</summary>
				<p>Not for now. It’s Windows only.</p>
			</details>
		</div>
	</section>

	<section class="download" aria-labelledby="get">
		<svg class="mark" viewBox="106 106 296 300" aria-hidden="true"
			><rect x="106" y="216" width="44" height="80" rx="22" /><rect
				x="190"
				y="146"
				width="44"
				height="220"
				rx="22"
			/><rect x="274" y="186" width="44" height="140" rx="22" /><rect
				x="358"
				y="106"
				width="44"
				height="300"
				rx="22"
			/></svg
		>
		<div>
			<h2 id="get" data-thicken>Put your keyboard to rest.</h2>
			<ul class="choices">
				<li>
					<a class="button dark" href={installer}>Download for Windows</a>
					<p>35 MB. English is included and works right away, without internet.</p>
				</li>
				<li>
					<a class="button light" href={lite}>Download Lite</a>
					<p>Under 2 MB. Pick a language in the app and it downloads that one, 30 to 40 MB.</p>
				</li>
			</ul>
			<a class="link all-versions" href={releases}>All versions</a>
		</div>
	</section>
</main>
