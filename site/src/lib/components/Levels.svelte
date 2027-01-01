<script lang="ts">
	import { onMount } from 'svelte';

	// The app's pill, at full width: the voice enters in the middle and travels out to both edges.
	// While the model downloads, the bars stand up from left to right instead.
	let { level, progress }: { level: () => number; progress: number | null } = $props();
	let canvas: HTMLCanvasElement;
	let redraw = () => {};

	$effect(() => {
		void progress;
		redraw();
	});

	onMount(() => {
		const ctx = canvas.getContext('2d')!;
		const calm = matchMedia('(prefers-reduced-motion: reduce)');
		const past = new Float32Array(64); // recent levels, newest first
		const pointer = { x: -1e4, near: 0 };
		let [width, height, frame, visible, now, last, filled] = [0, 0, 0, true, 0, 0, 0];

		function draw(time: number) {
			const t = calm.matches ? 0 : time / 1000;
			const gap = width < 800 ? 11 : 17;
			const thick = gap * 0.42;
			const half = Math.floor((width / 2 - thick) / gap);
			const tall = height * 0.84 - thick;
			ctx.clearRect(0, 0, width, height);
			ctx.lineWidth = thick;
			ctx.lineCap = 'round';
			for (let i = -half; i <= half; i++) {
				const away = Math.abs(i) / half;
				const x = width / 2 + i * gap;
				const arch = 1 - 0.72 * away * away;
				const wobble = 0.58 + 0.42 * Math.sin(t * 7 + i * 1.9);
				const heard = calm.matches ? now : past[Math.round(away * 42)];
				let size = heard * arch * wobble;
				let light = heard * 1.6;
				if (progress !== null) {
					// one bar per share of the download, the newest still rising
					const full = Math.min(1, Math.max(0, filled * (2 * half + 1) - (i + half)));
					size = full * (0.25 + 0.3 * Math.abs(Math.sin(i * 1.9)));
					light = full;
				} else {
					// at rest a slow ripple runs outwards, and the pointer lifts the bars it passes
					const idle = Math.max(0, Math.sin(t * 1.5 - Math.abs(i) * 0.16)) ** 3;
					const d = (x - pointer.x) / (gap * 5);
					const lift = pointer.near * Math.exp(-d * d) * 0.5;
					size = Math.max(size, idle * 0.07, lift * (0.7 + 0.3 * wobble));
					light = Math.max(light, idle * 0.55, lift * 2);
				}
				const grey = Math.round(92 + 163 * Math.min(1, light));
				ctx.strokeStyle = `rgb(${grey} ${grey} ${grey})`;
				ctx.beginPath();
				ctx.moveTo(x, height / 2 - (size * tall) / 2);
				ctx.lineTo(x, height / 2 + (size * tall) / 2 + 0.01);
				ctx.stroke();
			}
		}

		function tick(time: number) {
			frame = 0;
			// one step per 1/60 s, whatever the screen's refresh rate
			let steps = Math.min(6, Math.round((time - last) / 16.67));
			if (steps > 0) last = time;
			for (; steps > 0; steps--) {
				const target = level();
				now += (target - now) * (target > now ? 0.5 : 0.14);
				past.copyWithin(1, 0);
				past[0] = now;
				filled += ((progress ?? 0) - filled) * 0.12;
				pointer.near += ((pointer.x > -1e3 ? 1 : 0) - pointer.near) * 0.12;
			}
			// with reduced motion only what carries information moves: level and progress
			if (calm.matches) filled = progress ?? 0;
			draw(time);
			wake();
		}
		function wake() {
			if (!frame && visible && !document.hidden) frame = requestAnimationFrame(tick);
		}
		redraw = wake;

		const sized = new ResizeObserver(() => {
			const ratio = Math.min(devicePixelRatio || 1, 2);
			[width, height] = [canvas.clientWidth, canvas.clientHeight];
			[canvas.width, canvas.height] = [width * ratio, height * ratio].map(Math.round);
			ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
			draw(performance.now());
		});
		const seen = new IntersectionObserver(([entry]) => {
			visible = entry.isIntersecting;
			wake();
		});
		const moved = (event: PointerEvent) => {
			if (event.pointerType === 'mouse' && !calm.matches) pointer.x = event.offsetX;
		};
		const left = () => (pointer.x = -1e4);
		sized.observe(canvas);
		seen.observe(canvas);
		document.addEventListener('visibilitychange', wake);
		canvas.addEventListener('pointermove', moved);
		canvas.addEventListener('pointerleave', left);
		return () => {
			cancelAnimationFrame(frame);
			sized.disconnect();
			seen.disconnect();
			document.removeEventListener('visibilitychange', wake);
		};
	});
</script>

<div class="meter"><canvas bind:this={canvas} aria-hidden="true"></canvas></div>

<style>
	.meter {
		position: relative;
		flex: 1 0 150px;
	}
	canvas {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
	}
	@media (max-width: 800px) {
		.meter {
			flex-basis: 88px;
		}
	}
</style>
