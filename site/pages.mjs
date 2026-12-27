// Everything that search engines and people read beside the front page: the guides, their list, and the files that
// tell what is there. A guide is a file in guides/, its first line holds the title and what it is about.
import { mkdirSync, readFileSync, readdirSync, writeFileSync } from 'node:fs';

const HOME = 'https://code.synagy.org', REPO = 'https://github.com/sernoxxx/synagy-code';
/// Where the program runs. It stands in public/index.html too.
const SYSTEMS = 'macOS, Linux and Windows';
const WHAT = 'One window for all your coding agents. Claude Code, Codex and others run side by side, and you see at once which one needs you.';
/// The order in which they are listed.
const ORDER = ['run-multiple-coding-agents', 'claude-code-codex-desktop-app', 'claude-code-usage-limits', 'claude-code-notifications', 'voice-input-for-coding-agents', 'better-prompts-for-coding-agents'];
const CHANGED = '2026-12-27';

const safe = t => t.replace(/&/g, '&amp;').replace(/"/g, '&quot;').replace(/</g, '&lt;');
const data = o => `<script type="application/ld+json">${JSON.stringify({ '@context': 'https://schema.org', ...o }).replace(/</g, '\\u003c')}</script>`;
const maker = { '@type': 'Organization', name: 'Synagy', url: 'https://synagy.org' };

const page = ({ path, title, description, body, extra = '' }) => `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1, viewport-fit=cover">
<title>${safe(title)}</title>
<meta name="description" content="${safe(description)}">
<meta name="theme-color" content="#000000">
<meta name="color-scheme" content="dark">
<link rel="canonical" href="${HOME}${path}">
<meta property="og:type" content="article">
<meta property="og:url" content="${HOME}${path}">
<meta property="og:title" content="${safe(title)}">
<meta property="og:description" content="${safe(description)}">
<meta property="og:image" content="${HOME}/img/social.jpg">
<meta name="twitter:card" content="summary_large_image">
<link rel="icon" href="/icon.svg" type="image/svg+xml">
<link rel="preload" href="/archivo-wide.woff2" as="font" type="font/woff2" crossorigin>
<link rel="preload" href="/archivo.woff2" as="font" type="font/woff2" crossorigin>
<link rel="stylesheet" href="/style.css">
<link rel="stylesheet" href="/guide.css">
${extra}
</head>
<body class="reading">
<header>
	<a class="home" href="/"><img src="/icon.svg" width="28" height="28" alt="">Synagy Code</a>
	<nav>
		<a href="/guides">Guides</a>
		<a href="${REPO}">GitHub</a>
	</nav>
</header>
<main>
${body}
</main>
<footer>
	<p>MIT licence. This page sets no cookies and counts nobody.</p>
	<nav>
		<a href="/">Synagy Code</a>
		<a href="${REPO}">GitHub</a>
		<a href="${REPO}/issues">Report a problem</a>
	</nav>
</footer>
</body>
</html>
`;

export function pages() {
	const put = (path, text) => {
		mkdirSync(`dist/${path}`.replace(/\/[^/]*$/, ''), { recursive: true });
		writeFileSync(`dist/${path}`, text);
	};
	const names = readdirSync('guides').map(f => f.replace(/\.html$/, ''));
	const lost = names.filter(n => !ORDER.includes(n));
	if (lost.length) throw Error(`Not in the list of guides: ${lost}`);
	const guides = ORDER.map(slug => {
		const [head, ...rest] = readFileSync(`guides/${slug}.html`, 'utf8').replaceAll('{{systems}}', SYSTEMS).split('\n');
		return { slug, path: `/guides/${slug}`, ...JSON.parse(head.slice(5, -4)), text: rest.join('\n').trim() };
	});

	for (const g of guides) {
		const more = guides.filter(o => o !== g).map(o => `<li><a href="${o.path}">${o.title}</a></li>`).join('\n');
		put(`guides/${g.slug}.html`, page({
			...g,
			extra: data({ '@type': 'TechArticle', headline: g.title, description: g.description, url: HOME + g.path, image: `${HOME}/img/social.jpg`, datePublished: CHANGED, dateModified: CHANGED, inLanguage: 'en', author: maker, publisher: maker })
				+ data({ '@type': 'BreadcrumbList', itemListElement: [['Synagy Code', '/'], ['Guides', '/guides'], [g.short, g.path]].map(([name, p], i) => ({ '@type': 'ListItem', position: i + 1, name, item: HOME + p })) }),
			body: `<article>
<h1>${g.title}</h1>
${g.text}
<aside>
<img src="/icon.svg" width="56" height="56" alt="">
<div><p><strong>Synagy Code</strong></p><p>One window for all your coding agents. Free and open source, for ${SYSTEMS}.</p></div>
<a class="copy" href="/#install">Install it</a>
</aside>
</article>
<nav class="more" aria-labelledby="more"><h2 id="more">More guides</h2><ul>
${more}
</ul></nav>`,
		}));
	}
	put('guides.html', page({
		path: '/guides', title: 'Guides for working with coding agents | Synagy Code',
		description: 'Short guides for Claude Code, Codex and other coding agents: several sessions, usage limits, notifications, voice input and better prompts.',
		body: `<article class="list">
<h1>Guides</h1>
<p class="lead">For everyday work with Claude Code, Codex and other coding agents. They help without Synagy Code too.</p>
<ul>
${guides.map(g => `<li><a href="${g.path}"><h2>${g.title}</h2><p>${g.description}</p></a></li>`).join('\n')}
</ul>
</article>`,
	}));

	// What the front page is about, for machines.
	const front = readFileSync('dist/index.html', 'utf8');
	const about = data({
		'@type': 'SoftwareApplication', name: 'Synagy Code', url: `${HOME}/`, description: WHAT, applicationCategory: 'DeveloperApplication', operatingSystem: SYSTEMS.replace(' and ', ', '),
		image: `${HOME}/img/social.jpg`, downloadUrl: `${REPO}/releases/latest`, license: `${REPO}/blob/main/LICENSE`, isAccessibleForFree: true, offers: { '@type': 'Offer', price: '0', priceCurrency: 'USD' }, author: maker, sameAs: REPO,
	}) + data({ '@type': 'WebSite', name: 'Synagy Code', url: `${HOME}/` });
	if (!front.includes('</head>')) throw Error('The front page has no head');
	put('index.html', front.replace('</head>', `${about}\n</head>`));

	const all = ['/', '/guides', ...guides.map(g => g.path)];
	put('sitemap.xml', `<?xml version="1.0" encoding="UTF-8"?>\n<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9">\n${all.map(p => `<url><loc>${HOME}${p}</loc><lastmod>${CHANGED}</lastmod></url>`).join('\n')}\n</urlset>\n`);
	put('robots.txt', `User-agent: *\nAllow: /\n\nSitemap: ${HOME}/sitemap.xml\n`);
	const docs = [['Keys and mouse', 'keys', 'every shortcut'], ['Settings', 'settings', 'the settings file and the sounds'], ['Agents', 'agents', 'your own agents, model and effort, running commands'], ['Prompt Boost', 'prompt-boost', 'which messages are rewritten, by what, and how'], ['Speaking', 'speaking', 'the local speech model and the services'], ['Limits', 'limits', 'which plans, and a command of your own'], ['Good to know', 'good-to-know', 'what does not work yet']];
	put('llms.txt', `# Synagy Code

> ${WHAT} A native program in Rust and OpenGL for ${SYSTEMS}. Free, MIT licence, no account, no tracking.

It runs the real programs (Claude Code, Codex, OpenCode, Antigravity, Hermes and any other agent with a command) in real terminals. The agents go on when the window is closed. It shows which agent works, asks or is done, the usage limits of the plans and how full the context is, and it has voice input, quick commands and a rewriter for prompts.

## Install

- macOS and Linux: \`curl -fsSL ${HOME}/install.sh | sh\`
- Windows, in PowerShell: \`irm ${HOME}/install.ps1 | iex\`

## Guides

${guides.map(g => `- [${g.title}](${HOME}${g.path}): ${g.description}`).join('\n')}

## Docs

- [Source code and readme](${REPO})
${docs.map(([n, f, w]) => `- [${n}](${REPO}/blob/main/docs/${f}.md): ${w}`).join('\n')}
- [Changelog](${REPO}/blob/main/CHANGELOG.md)
`);
}
