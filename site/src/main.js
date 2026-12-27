// The page around the room: which command, where on the way we are, and when to draw.
const root = document.documentElement, $ = (s, e = document) => [...e.querySelectorAll(s)];

// ── The command ──
const SH = 'curl -fsSL https://code.synagy.org/install.sh | sh', COMMANDS = { linux: SH, macos: SH, windows: 'irm https://code.synagy.org/install.ps1 | iex' };
const gets = $('[data-get]');
for (const g of gets) g.append(document.getElementById('get').content.cloneNode(true));
function pick(os) {
	for (const g of gets) {
		g.querySelector('code').textContent = COMMANDS[os];
		g.querySelector('.copy').textContent = 'Copy';
		for (const b of $('[data-os]', g)) b.setAttribute('aria-pressed', b.dataset.os === os);
	}
}
pick(/Windows/.test(navigator.userAgent) ? 'windows' : /Mac/.test(navigator.userAgent) ? 'macos' : 'linux');
for (const g of gets) g.addEventListener('click', async e => {
	const b = e.target.closest('button');
	if (b?.dataset.os) return pick(b.dataset.os);
	if (!b) return;
	const code = g.querySelector('code');
	try {
		await navigator.clipboard.writeText(code.textContent);
		b.textContent = 'Copied';
		setTimeout(() => b.textContent = 'Copy', 1800);
	} catch {
		getSelection().selectAllChildren(code);
	}
});

// ── The way ──
const calm = matchMedia('(prefers-reduced-motion: reduce)').matches, canvas = document.getElementById('room');
const sections = $('main section'), words = sections.map(s => s.querySelector('.words'));
for (const s of sections) s.style.setProperty('--long', s.dataset.long);
let tops = [], view = [0, 0], ink = [];

/// The place on the way: 3 is the middle of section 3.
function place() {
	const y = scrollY + view[1] / 2, last = sections.length - 1;
	let i = 0;
	while (i < last && y >= tops[i + 1][0]) i++;
	const [top, long] = tops[i], u = (y - top) / long;
	// The first one begins in its middle, and the last one ends there.
	if (!i) return Math.max(0, (y - view[1] / 2) / (long - view[1] / 2) * .5);
	return i === last ? last - .5 + Math.min(.5, u * long / view[1]) : i - .5 + u;
}

async function start() {
	const { room } = await import('./scene.js');
	const r = await room(canvas);
	const soft = /SwiftShader|llvmpipe|Basic Render/i.test(r.gpu()), test = new URLSearchParams(location.search);
	root.classList.add('room');

	const fixed = +test.get('points');
	let scale = 1, full = 1, points = fixed || (soft ? 1 : 8);
	let less = 1;
	// Whether the picture before is of any use for the next one.
	let kept = false, turn = 0, deep = 0, p0 = 0;
	const size = to => { scale = to; kept = false; r.size(root.clientWidth, canvas.clientHeight, scale); };
	function measure() {
		const w = root.clientWidth, h = canvas.clientHeight;
		// As sharp as the screen, but never more than a graphics card of a laptop can take.
		full = Math.min(devicePixelRatio, 2, Math.sqrt((soft ? 5e5 : 8.4e6) / (w * h)));
		view = [w, innerHeight];
		size(full * less);
		root.style.setProperty('--rust', `${(r.rust() * w).toFixed(1)}px`);
		tops = sections.map(s => [s.getBoundingClientRect().top + scrollY, s.offsetHeight]);
		// Where the letters are inside of each block of words.
		ink = words.map(w => {
			const line = document.createRange(), b = w.getBoundingClientRect(), all = [...w.querySelectorAll('h1, h2, p')].flatMap(e => { line.selectNodeContents(e); return [...line.getClientRects()]; });
			return [Math.min(...all.map(r => r.left)) - b.left, Math.min(...all.map(r => r.top)) - b.top, Math.max(...all.map(r => r.right)) - b.left, Math.max(...all.map(r => r.bottom)) - b.top];
		});
	}
	// How much of the words of a section can be seen.
	const shown = i => { const d = p - i; return !i ? 1 - ease((d - .1) / .2) : i === words.length - 1 ? ease((d + .42) / .25) : ease((d + .42) / .16) * (1 - ease((d - .26) / .16)); };
	function hush() {
		const i = Math.max(0, Math.min(words.length - 1, Math.round(p))), b = words[i].getBoundingClientRect();
		// The first and the last ones stand on a window that is dark already.
		r.quiet(ink[i].map((v, k) => v + (k % 2 ? b.top : b.left)), i && i < words.length - 1 ? shown(i) : 0);
	}
	measure();

	let p = place(), speed = 0, last = performance.now(), t = 0, pace = 1, seen = last, begun = p > .4 || calm ? -9 : 0, had = 0;
	// Steps from fine to light. When the pictures come too slowly, the next one is tried, and it only stays when it helped.
	const STEPS = soft ? [[1, 1], [1, .7]] : [[16, 1], [8, 1], [4, 1], [2, 1], [1, 1], [1, .75], [1, .55]];
	let step = soft ? 0 : 1, sum = 0, count = 0, was = 0, idle = 0, best = 0, shut = false;
	const take = i => { step = i; [points, less] = STEPS[i]; if (Math.abs(scale - full * less) > .001) size(full * less); };
	function judge(raw) {
		sum += raw; count++;
		if (count < 45) return;
		const mean = sum / count;
		sum = count = 0;
		if (was) {
			// Not faster than before: something else sets the pace, for example a slow screen.
			if (mean > was * .88) { take(step - 1); shut = true; }
			was = 0;
		} else if (mean > (step ? .0215 : .0178) && !shut && step < STEPS.length - 1) { was = mean; best = step + 1; take(step + 1); idle = 0; }
		else if (mean < .0178 && step > best && ++idle > 2) { take(step - 1); idle = 0; }
	}
	const at = { x: 0, y: 0, on: 0 };
	Object.assign(r.mouse, at);
	const touch = () => { seen = performance.now(); had = 0; go(); };
	addEventListener('scroll', touch, { passive: true });
	new ResizeObserver(() => { measure(); touch(); }).observe(document.body);
	addEventListener('resize', () => { measure(); touch(); });
	if (matchMedia('(hover: hover)').matches && !calm) {
		addEventListener('pointermove', e => { at.x = e.clientX / view[0] * 2 - 1; at.y = e.clientY / view[1] * 2 - 1; at.on = 1; touch(); }, { passive: true });
		root.addEventListener('pointerleave', () => { at.x = at.y = at.on = 0; touch(); });
	}

	let asked = 0, before = null;
	const go = () => asked ||= requestAnimationFrame(frame);
	function frame(n) {
		asked = 0;
		if (document.hidden) return;
		const raw = (n - last) / 1000, dt = Math.min(.05, Math.max(.001, raw));
		last = n;
		// The place follows the scrolling like something with weight.
		const goal = place();
		if (calm) p = goal; else for (let i = 0; i < 4; i++) { const h = dt / 4; speed += ((goal - p) * 90 - speed * 19) * h; p += speed * h; }
		if (Math.abs(goal - p) < 1e-4 && Math.abs(speed) < 1e-3) { p = goal; speed = 0; }
		const intro = begun < 0 ? 9 : (begun += dt), m = r.mouse, k = 1 - Math.exp(-dt * 7);
		for (const a of ['x', 'y', 'on']) m[a] = Math.abs(at[a] - m[a]) < .001 ? at[a] : m[a] + (at[a] - m[a]) * k;
		const card = at.on && Math.abs(speed) < .4 ? r.over(at.x, -at.y) : null;
		for (const c of r.cards) { const to = c === card ? 1 : 0; r.hover[c] = Math.abs(to - r.hover[c]) < .002 ? to : r.hover[c] + (to - r.hover[c]) * k; }
		// The room floats while somebody is there, comes to rest after a while, and then costs nothing.
		const voice = p > 3.6 && p < 4.32;
		pace += ((voice || n - seen < 1600 || intro < 4 ? 1 : 0) - pace) * Math.min(1, dt * 2.4);
		if (pace < .01 || calm) pace = calm && !test.has('t') ? 0 : pace < .01 ? 0 : pace;
		t += dt * pace;
		r.set(p, t, intro);
		hush();

		const state = [p, t, m.x, m.y, m.on, intro < 5 ? intro : 5, ...r.cards.map(c => r.hover[c])].map(v => v.toFixed(4)).join(), still = state === before;
		before = state;
		const news = r.news();
		if (news || !still) had = 0;
		if (news) kept = false;
		if (!fixed && !still && scale !== full * less) size(full * less);
		if (!still || had < 32) {
			// At rest there is time for the full sharpness.
			if (still && scale !== full) { size(full); had = 0; }
			const some = still ? Math.min(soft ? 2 : 8, 32 - had) : points;
			if (still) {
				if (!had && kept) had = Math.min(16, deep | 0);
				r.expose(had, some);
				had += some;
			} else {
				// Where hardly anything moves, the pictures before are still right, and few new points are enough. The rest smears by half a pixel at most.
				const far = r.moved() + Math.abs(p - p0) * 1500 + (voice ? 2 : 0) + (intro < 5 ? 9 : 0) + (news ? 9 : 0), part = kept && far < 8 ? Math.max(.1, far / (far + .5)) : 1;
				r.expose(0, points, part, turn);
				turn = (turn + points) % 32;
				deep = points * (2 - part) / part;
			}
			kept = true;
			p0 = p;
			go();
		} else go.wait = setTimeout(go, 1000);
		// How many points of the lens this graphics card manages between two pictures.
		if (!fixed && !still && raw < .2) judge(raw);
		words.forEach((w, i) => {
			const d = p - i, first = i === 0, end = i === words.length - 1;
			const a = shown(i);
			w.style.opacity = a;
			if (first) w.parentElement.style.setProperty('--lead', a);
			w.style.visibility = a < .01 ? 'hidden' : '';
			w.style.transform = end || first ? '' : `translateY(${(d < 0 ? 1 - ease((d + .42) / .2) : -ease((d - .26) / .16)) * 28}px)`;
		});
	}
	const ease = x => { x = Math.min(1, Math.max(0, x)); return x * x * (3 - 2 * x); };
	addEventListener('visibilitychange', () => { last = performance.now(); go(); });
	go();
	canvas.classList.add('on');
	r.rest().then(touch);
	// For the check of single places: still pictures without waiting for anything.
	window.look = async (where, time = 3, intro = 9) => { cancelAnimationFrame(asked); asked = 1; await r.rest(); r.set(where, time, intro); for (let i = 0; i < 4; i++) r.expose(i * 8, 8); return [points, scale]; };
	window.cost = (n, k = 12) => { const g = canvas.getContext('webgl2'), b = new Uint8Array(4), end = () => g.readPixels(0, 0, 1, 1, g.RGBA, g.UNSIGNED_BYTE, b); r.expose(0, n); end(); const a = performance.now(); for (let i = 0; i < k; i++) r.expose(0, n); end(); return +((performance.now() - a) / k).toFixed(2); };
	window.info = () => ({ p, points, scale, step, shut, gpu: r.gpu(), had, deep });
}
if (canvas.getContext && window.WebGL2RenderingContext) start().catch(e => { console.error(e); root.classList.remove('room'); });
