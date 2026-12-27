// Builds the page into dist/. With --serve it stays on and shows it at http://127.0.0.1:4173
import { build, context } from 'esbuild';
import { cpSync, rmSync, watch } from 'node:fs';

rmSync('dist', { recursive: true, force: true });
cpSync('public', 'dist', { recursive: true });
const o = { entryPoints: ['src/main.js', 'src/scene.js'], outdir: 'dist', bundle: true, splitting: true, format: 'esm', minify: true, target: 'es2022', legalComments: 'eof', logLevel: 'info' };
if (process.argv.includes('--serve')) {
	const c = await context(o);
	await c.watch();
	watch('public', { recursive: true }, () => cpSync('public', 'dist', { recursive: true }));
	await c.serve({ servedir: 'dist', host: '127.0.0.1', port: 4173 });
} else await build(o);
