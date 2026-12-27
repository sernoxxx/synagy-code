// Builds the page into dist/. With --serve it stays on and shows it at http://127.0.0.1:4173
import { build, context } from 'esbuild';
import { cpSync, rmSync, watch } from 'node:fs';
import { pages } from './pages.mjs';

rmSync('dist', { recursive: true, force: true });
const copy = () => { cpSync('public', 'dist', { recursive: true }); pages(); };
copy();
const o = { entryPoints: ['src/main.js', 'src/scene.js'], outdir: 'dist', bundle: true, splitting: true, format: 'esm', minify: true, target: 'es2022', legalComments: 'eof', logLevel: 'info' };
if (process.argv.includes('--serve')) {
	const c = await context(o);
	await c.watch();
	for (const d of ['public', 'guides']) watch(d, { recursive: true }, copy);
	await c.serve({ servedir: 'dist', host: '127.0.0.1', port: 4173 });
} else await build(o);
