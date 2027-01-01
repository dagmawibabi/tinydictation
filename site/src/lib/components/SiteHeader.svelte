<script lang="ts">
	import { onMount } from 'svelte';
	import { github } from '#lib/index.js';
	import Logo from './Logo.svelte';

	const links = [
		{ href: '#how', label: 'How it works' },
		{ href: '#facts', label: 'Facts' },
		{ href: '#questions', label: 'Questions' }
	];
	let scrollY = $state(0);
	let hidden = $state(false);

	onMount(() => {
		let last = window.scrollY;
		function scrolled() {
			const now = window.scrollY;
			if (Math.abs(now - last) < 7) return;
			hidden = now > last && now > 500;
			last = now;
		}
		addEventListener('scroll', scrolled, { passive: true });
		return () => removeEventListener('scroll', scrolled);
	});
</script>

<svelte:window bind:scrollY />

<header class:hidden class:solid={scrollY > 40}>
	<a class="brand" href="#main"><Logo /><span>TinyDictation</span></a>
	<nav aria-label="Main">
		{#each links as link (link.href)}
			<a class="quiet section" href={link.href}><span>{link.label}</span></a>
		{/each}
		<a class="quiet" href={github}><span>GitHub</span></a>
	</nav>
	<a class="button small" href="#get">Download</a>
</header>
