/** Headlines marked data-thicken grow from a hairline as they scroll in. Returns a cleanup. */
export function setupThicken() {
	if (matchMedia('(prefers-reduced-motion: reduce)').matches) return () => {};
	const observer = new IntersectionObserver(
		(entries) => {
			for (const entry of entries) {
				if (!entry.isIntersecting) continue;
				entry.target.classList.add('seen');
				observer.unobserve(entry.target);
			}
		},
		{ threshold: 0.4 }
	);
	document.documentElement.classList.add('motion');
	document.querySelectorAll('[data-thicken]').forEach((element) => observer.observe(element));
	return () => observer.disconnect();
}
