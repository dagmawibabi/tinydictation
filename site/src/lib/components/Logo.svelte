<script lang="ts">
	let { size = 22 }: { size?: number } = $props();
</script>

<svg viewBox="96 96 320 320" width={size} height={size} aria-hidden="true">
	<path
		d="M128 238v36M212 168v176M296 208v96M380 128v256"
		stroke="currentColor"
		stroke-width="46"
		stroke-linecap="round"
	/>
</svg>
