// The room of the intro film, live: the pieces of the real window as slabs of glass, in the same light.
// Everything is a function of p, the place on the page: section 3 stands still around p = 3.
import * as THREE from 'three';
import voice from './voice.json';

const V3 = THREE.Vector3;
const cl = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x));
const mix = (a, b, k) => a + (b - a) * k;
const sm = (a, b, x) => { x = cl((x - a) / (b - a)); return x * x * (3 - 2 * x); };
function bez(x1, y1, x2, y2) {
	const f = (a, b, t) => (((1 - 3 * b + 3 * a) * t + (3 * b - 6 * a)) * t + 3 * a) * t;
	return x => {
		if (x <= 0) return 0;
		if (x >= 1) return 1;
		let a = 0, b = 1, t = x;
		for (let i = 0; i < 20; i++) { t = (a + b) / 2; f(x1, x2, t) < x ? a = t : b = t; }
		return f(y1, y2, t);
	};
}
const B = bez(.66, 0, .14, 1), fly = bez(.5, 0, .1, 1), out = bez(.16, 1, .3, 1), soft = bez(.45, 0, .3, 1);
// Slow start, strong pull, a small overshoot.
const heavy = x => x <= 0 ? 0 : x >= 1 ? 1 : B(x) + .022 * Math.sin(Math.PI * cl((x - .5) / .5)) ** 2;
// A sum of moves: each one starts at its place, has a length, and may overlap the next.
const tr = (p, v, moves, e0 = soft) => {
	const many = Array.isArray(v);
	let from = v, s = many ? v.slice() : v;
	for (const [at, d, to, e = e0] of moves) {
		const k = e((p - at) / d);
		if (many) for (let i = 0; i < s.length; i++) s[i] += (to[i] - from[i]) * k; else s += (to - from) * k;
		from = to;
	}
	return s;
};
const px = (x, y, z = 0) => new V3(x / 900 - 1.6, 1 - y / 900, z);

// ── What stands where ──

const CARDS = { stage: [22, 22, 1718, 1778], api: [1741, 22, 2857, 548], docs: [1741, 571, 2857, 1095], site: [1741, 1117, 2857, 1642], bar: [1741, 1664, 2857, 1778] };
const POP = [853, 1006, 1536, 1638];
const FAR = { stage: [[-2.5, .33, -2.5], [.02, .42, .02]], api: [[1.9, .9, -.9], [-.04, -.40, -.03]], docs: [[-.3, -1.5, .3], [.06, .26, .02]], site: [[2.5, -.6, -3.2], [0, -.3, .02]], bar: [[1.2, -2.6, -2], [.2, .5, 0]] };
const ALONE = { stage: [[-.56, .02, -.5], [0, .34, 0]], api: [[1.02, .50, -.35], [.02, -.30, 0]], docs: [[2.02, -.02, -1.75], [0, -.24, 0]], site: [[1.04, -.52, -1.05], [-.03, -.14, 0]], bar: [[3.4, -.9, -4], [0, -.4, 0]] };
// Which picture of the window lies on the glass from where on.
const PICTURES = [[-9, 'ask'], [1.2, 'done'], [2.62, 'messy'], [3.39, 'boosted'], [3.66, 'mic'], [4.24, 'heard'], [4.62, 'done'], [6.5, 'quick'], [10.6, 'ask']];

// from, length, camera, target, roll, opening, blur, and where the middle of the view stands (share of the page, right and down)
const START = [.1, -.05, 6.9, 0, .16, 0, 0, 28, .16, 0, 0];
const WIDE = [
	[.30, .56, [.46, -.70, 2.55, .90, -.56, .2, .02, 30, .8, .19, .0]],
	[1.34, .5, [-.8, .20, 5.0, .12, .08, 1.35, -.01, 28, .7, .12, .0]],
	[2.34, .5, [-.40, -.34, 3.6, -.70, -.30, 0, 0, 29, .55, -.17, .02]],
	[3.42, .5, [.34, -.58, 1.45, -.36, -.80, 0, -.02, 32, 1.05, .12, .13]],
	[4.32, .5, [.42, -.16, 1.95, -.22, -.42, .2, .02, 30, .9, .20, .0]],
	[5.34, .46, [.96, -.80, 2.35, .72, -.98, .55, .02, 30, .8, .17, -.02]],
	[6.00, .42, [.34, .62, 1.5, -.02, .86, 0, -.015, 30, .8, .19, -.02]],
	[6.42, .46, [-.78, -.55, 1.85, -1.17, -.78, 0, .01, 30, .8, -.19, .05]],
	[7.38, .5, [.5, .45, 8.1, 0, 0, 0, 0, 30, .35, 0, .10]],
	[8.36, .55, [.75, .10, 4.3, .2, 0, -.8, 0, 32, .7, .21, 0]],
	[9.40, .5, [-.2, .16, 5.8, -.2, -.06, 0, 0, 28, .45, 0, 0]],
	[10.4, .55, [0, 0, 6.4, 0, .1, 0, 0, 28, 1.1, 0, 0]],
];
// Upright screens: the scene stands above, the words below.
const TALL = WIDE.map(([a, d, v], i) => [a, d, [...v.slice(0, 9), 0, [-.17, -.19, -.16, -.2, -.17, -.2, -.2, -.17, -.12, -.17, -.14, 0][i]]]);
const AWAY = [1.6, 1.85, 2.1, 1.75, 1.6, 1.75, 2.05, 1.8, 1.9, 1.7, 1.6, 2.4, 2.4];

// ── Shaders of the film ──

const VS = `uniform vec3 plane; varying vec2 q; varying vec3 wp; varying vec3 wn; varying vec2 vb;
void main(){ q=position.xy; vec4 w=modelMatrix*vec4(position,1.); wp=w.xyz; wn=normalize(mat3(modelMatrix)*normal); vec4 v=viewMatrix*w; vb=vec2(1.-dot(plane,v.xyz),-v.z); gl_Position=projectionMatrix*v; }`;
const LIB = `precision highp float; varying vec2 q; varying vec3 wp; varying vec3 wn; varying vec2 vb;
uniform sampler2D tA,tB,tBehind; uniform vec4 words; uniform float hush; uniform float mixv,coc,per,crisp,sweep,sweepA; uniform vec2 res; uniform vec3 key;
const vec3 SILVER=vec3(.79,.79,.82);
float box(vec2 p, vec2 b, float r){ vec2 d=abs(p)-b+r; return length(max(d,0.))+min(max(d.x,d.y),0.)-r; }
// How far the points of the lens spread this place, in pixels. Nothing on the plane that is in focus.
float blurpx(){ return coc*abs(vb.x)/vb.y; }
vec3 lin(vec3 c){ return pow(c,vec3(2.2)); }
vec4 look(sampler2D t, vec2 uv, vec2 dx, vec2 dy){ float s=max(crisp,blurpx()*per); return textureGrad(t,uv,dx*s,dy*s); }
vec4 look(sampler2D t, vec2 uv){ return look(t,uv,dFdx(uv),dFdy(uv)); }
float swept(float w){ return exp(-pow((wp.x+.45*wp.y-sweep)/w,2.))*sweepA; }`;
const FRONT = LIB + `uniform vec4 rect,lit; uniform vec2 half_; uniform float rad,gain,rim,trans,dark,litA,loud; uniform sampler2D tS; uniform float kind,frame;
// The sheet of the lever: 36 pictures of its strip, and below them the whole list once.
vec3 atlas(vec2 k){ vec2 sheet=vec2(4096.,2048.), p=k*vec2(682.,632.), dx=dFdx(p)/sheet, dy=dFdy(p)/sheet;
 if(p.y>231.) return look(tS,(p+vec2(0.,1400.))/sheet,dx,dy).rgb;
 float a=floor(frame), b=min(a+1.,35.); vec2 lo=vec2(1.), hi=vec2(681.,231.);
 // Between two pictures the knob slides, or one would see it twice.
 float w=smoothstep(66.,32.,abs(p.x-341.-7.948*frame))*smoothstep(46.,34.,abs(p.y-126.))*7.948; vec2 s=clamp(p-vec2((frame-a)*w,0.),lo,hi), e=clamp(p+vec2((b-frame)*w,0.),lo,hi);
 return mix(look(tS,(s+vec2(mod(a,6.)*682.,floor(a/6.)*232.))/sheet,dx,dy).rgb, look(tS,(e+vec2(mod(b,6.)*682.,floor(b/6.)*232.))/sheet,dx,dy).rgb, frame-a); }
void main(){ float d=box(q,half_,rad); if(d>0.) discard;
 vec2 k=q/half_*.5+.5; vec2 uv=vec2(mix(rect.x,rect.z,k.x),mix(rect.w,rect.y,k.y)); vec3 c;
 if(kind>1.5) c=lin(atlas(vec2(k.x,1.-k.y))); else if(kind>.5) c=lin(look(tS,uv).rgb); else c=mixv<=0.?lin(look(tA,uv).rgb):mix(lin(look(tA,uv).rgb),lin(look(tB,uv).rgb),mixv);
 float keep=litA*smoothstep(.03,-.03,box(uv*vec2(3.2,2.)-lit.xy*vec2(3.2,2.),lit.zw*vec2(3.2,2.),.07)); c*=mix(gain,1.,keep)*(1.-dark);
 // Where the words of the page stand, the window keeps quiet.
 float near=max(0.,1.-length(max(max(words.xy-gl_FragCoord.xy,gl_FragCoord.xy-words.zw),0.))/(.24*res.y)); c*=1.-hush*(1.-loud)*smoothstep(0.,.85,near*near);
 // Thick glass: the edge bends what stands behind it, the face lets a little of it through.
 vec2 e=vec2(.002,0.); vec2 n=normalize(vec2(box(q+e.xy,half_,rad)-box(q-e.xy,half_,rad),box(q+e.yx,half_,rad)-box(q-e.yx,half_,rad))+1e-5); float ed=exp(d/.035);
 if(trans>0.){ vec2 s=gl_FragCoord.xy/res; vec2 off=n*(-.050*pow(ed,1.6)); c+=(texture2D(tBehind,s+off).rgb*.5+textureLod(tBehind,s+off*1.05+vec2(.0015,0.),2.).rgb*.5)*trans*(.35+1.1*ed); }
 float l=max(0.,dot(normalize(vec3(n,.35)),key)); float line=exp(-pow((d+.0045)/.0032,2.)); float sw=swept(.34);
 c+=rim*line*(.05+.55*pow(l,3.)+1.5*sw)*SILVER; c+=rim*sw*.030*SILVER; gl_FragColor=vec4(c,1.); }`;
const SIDE = LIB + `uniform float rim; void main(){ vec3 n=normalize(wn); float l=pow(max(0.,dot(n,key)),2.); gl_FragColor=vec4(SILVER*(.012+.34*l+1.2*swept(.4))*rim,1.); }`;
const SHADE = LIB + `uniform vec2 half_; uniform float a; void main(){ float d=box(q,half_,.06); gl_FragColor=vec4(0.,0.,0.,a*(1.-smoothstep(-.10,.26,d))); }`;
const GLYPH = LIB + `uniform sampler2D tex; uniform vec2 half_; uniform float a,glow,shade_; uniform vec3 col;
void main(){ vec2 uv=q/half_*.5+.5; float m=look(tex,uv).r; vec3 c=col*(mix(1.,.42+.58*uv.y,shade_)*glow+swept(.5)*.8); float al=m*a; if(al<.002) discard; gl_FragColor=vec4(c*al,al); }`;
const SKY = `varying vec2 u; uniform float t,a; void main(){ vec2 p=(u-.5)*vec2(60.,34.);
 float A=length(p-vec2(-7.+sin(t*.11)*1.6,-19.+cos(t*.09)))-17.5; float B=length(p-vec2(17.+cos(t*.08)*1.5,13.))-14.;
 float f=smoothstep(-.04,.04,A)*exp(-max(A,0.)/4.2)*.030+smoothstep(-.04,.04,B)*exp(-max(B,0.)/3.4)*.020*smoothstep(-2.,3.,A); gl_FragColor=vec4(vec3(.79,.79,.82)*f*a,1.); }`;

export async function room(canvas, { still = false } = {}) {
	const R = new THREE.WebGLRenderer({ canvas, antialias: false, powerPreference: 'high-performance' });
	R.autoClear = false;
	R.outputColorSpace = THREE.LinearSRGBColorSpace;
	THREE.ColorManagement.enabled = false;
	let W = 0, H = 0, ratio = 1, dirty = true;

	// ── Pictures ──
	const blank = new THREE.DataTexture(new Uint8Array([4, 4, 5, 255]), 1, 1);
	blank.needsUpdate = true;
	const texture = image => {
		const x = new THREE.Texture(image);
		Object.assign(x, { generateMipmaps: true, minFilter: THREE.LinearMipmapLinearFilter, magFilter: THREE.LinearFilter, anisotropy: Math.min(8, R.capabilities.getMaxAnisotropy()), flipY: false, needsUpdate: true });
		return x;
	};
	// On a large screen the camera comes closer than the pictures are fine, so there are finer ones for it.
	const large = innerWidth * Math.min(devicePixelRatio, 2) > 1900 && R.capabilities.maxTextureSize >= 8192 && matchMedia('(pointer: fine)').matches, FINE = ['ask', 'done', 'messy', 'boosted', 'mic', 'heard', 'quick', 'lever'];
	const store = {};
	const load = name => store[name] ||= (async () => {
		const i = new Image();
		i.src = `/img/${large && FINE.includes(name) ? 'fine/' : ''}${name}.webp`;
		await i.decode();
		let source = i;
		if (Math.max(i.width, i.height) > R.capabilities.maxTextureSize) source = await createImageBitmap(i, { resizeWidth: i.width / 2, resizeHeight: i.height / 2 });
		const t = texture(source);
		R.initTexture(t);
		dirty = true;
		return store[name].now = t;
	})();
	const now = name => store[name]?.now;

	// ── Light, glass ──
	const U = { tA: { value: blank }, tB: { value: blank }, mixv: { value: 0 }, plane: { value: new V3(0, 0, -.2) }, coc: { value: 0 }, per: { value: .42 }, crisp: { value: 1 }, words: { value: new THREE.Vector4() }, hush: { value: 0 }, tBehind: { value: null }, res: { value: new THREE.Vector2() }, sweep: { value: 0 }, sweepA: { value: 0 }, key: { value: new V3(-.55, .72, .42).normalize() } };
	const mat = (fs, u, o = {}) => new THREE.ShaderMaterial({ vertexShader: VS, fragmentShader: fs, uniforms: { ...U, ...u }, ...o });
	const scene = new THREE.Scene(), behind = new THREE.Scene(), cam = new THREE.PerspectiveCamera(28, 1.6, .05, 60);
	const round = (w, h, r) => {
		const s = new THREE.Shape(), x = w / 2, y = h / 2;
		s.moveTo(-x + r, -y); s.lineTo(x - r, -y); s.absarc(x - r, -y + r, r, -Math.PI / 2, 0); s.lineTo(x, y - r); s.absarc(x - r, y - r, r, 0, Math.PI / 2);
		s.lineTo(-x + r, y); s.absarc(-x + r, y - r, r, Math.PI / 2, Math.PI); s.lineTo(-x, -y + r); s.absarc(-x + r, -y + r, r, Math.PI, 1.5 * Math.PI);
		return s;
	};
	class Slab {
		constructor([x0, y0, x1, y1], r, { T = .022, kind = 0, tS = blank } = {}) {
			const w = (x1 - x0) / 900, h = (y1 - y0) / 900, hv = new THREE.Vector2(w / 2, h / 2);
			this.home = px((x0 + x1) / 2, (y0 + y1) / 2);
			this.g = new THREE.Group();
			this.u = { rect: { value: new THREE.Vector4(x0 / 2880, y0 / 1800, x1 / 2880, y1 / 1800) }, half_: { value: hv }, rad: { value: r / 900 }, gain: { value: 1 }, rim: { value: 1 }, trans: { value: 0 }, dark: { value: 0 }, tS: { value: tS }, kind: { value: kind }, frame: { value: 0 }, lit: { value: new THREE.Vector4(870 / 2880, 1697 / 1800, 836 / 2880, 66 / 1800) }, litA: { value: 0 }, loud: { value: 0 } };
			this.face = new THREE.Mesh(new THREE.PlaneGeometry(w, h), mat(FRONT, this.u));
			const body = new THREE.ExtrudeGeometry(round(w, h, r / 900), { depth: T, bevelEnabled: false, curveSegments: 16 });
			body.translate(0, 0, -T - .0006);
			this.shadow = new THREE.Mesh(new THREE.PlaneGeometry(w + .6, h + .6), mat(SHADE, { half_: { value: hv }, a: { value: 0 } }, { transparent: true, depthWrite: false }));
			this.shadow.position.set(.02, -.05, -T - .05);
			this.g.add(this.face, new THREE.Mesh(body, mat(SIDE, { rim: this.u.rim }, { side: THREE.DoubleSide })), this.shadow);
			this.g.position.copy(this.home);
		}
	}
	const win = new THREE.Group();
	scene.add(win);
	const P = { back: new Slab([0, 0, 2880, 1800], 44, { T: .03 }) };
	for (const k in CARDS) P[k] = new Slab(CARDS[k], k === 'bar' ? 57 : 40);
	P.pop = new Slab(POP, 36, { kind: 2 });
	for (const k of ['bar', 'pop']) P[k].u.loud.value = 1;
	for (const k in P) win.add(P[k].g);
	const cards = Object.keys(CARDS);
	const fan = [2, 1, 4, 5, 6, 7, 8].map(i => {
		const s = new Slab([0, 0, 2880, 1800], 44, { T: .03, kind: 1 });
		s.look = `look${i}`;
		s.g.visible = false;
		scene.add(s.g);
		return s;
	});

	// ── Type that stands in the room ──
	function type(str, size, { wide = true, far = false, res = 300, shade = 1 } = {}) {
		const c = document.createElement('canvas'), x = c.getContext('2d'), font = () => { x.font = wide ? `700 ${res}px "Archivo Wide"` : `600 ${res}px Archivo`; };
		font();
		const m = x.measureText(str).width;
		c.width = Math.ceil(m + res * .3);
		c.height = Math.ceil(res * 1.35);
		font();
		x.fillStyle = '#fff';
		x.fillText(str, res * .15, res);
		const t = new THREE.CanvasTexture(c);
		t.anisotropy = 8;
		const k = size / res, h = new THREE.Vector2(c.width * k / 2, c.height * k / 2), u = { tex: { value: t }, half_: { value: h }, a: { value: 0 }, glow: { value: 1 }, shade_: { value: shade }, col: { value: new V3(.91, .91, .93) } };
		const me = new THREE.Mesh(new THREE.PlaneGeometry(h.x * 2, h.y * 2), mat(GLYPH, u, { transparent: true, depthWrite: false, side: THREE.DoubleSide, blending: THREE.CustomBlending, blendSrc: THREE.OneFactor, blendDst: THREE.OneMinusSrcAlphaFactor }));
		me.adv = m * k;
		me.u = u;
		me.visible = false;
		(far ? behind : scene).add(me);
		return me;
	}
	const show = (m, a, x, y, z, rx = 0, ry = 0, rz = 0, s = 1) => {
		m.visible = a > .003;
		m.u.a.value = a;
		m.position.set(x, y, z);
		m.rotation.set(rx, ry, rz);
		m.scale.setScalar(s);
	};
	const T = { name: type('Synagy Code', .62, { far: true, res: 340 }), rust: type('Rust', .78, { res: 420 }), l0: type('34 %', .075), l1: type('46 %', .075), l2: type('$18.20', .075) };

	// The message as it is typed, and what becomes of it.
	const MSG = 'ok so the search is still kinda slow i think its the index or something can you look at that and maybe also a test so it doesnt happen again';
	const NEW = ['The search is still slow.', 'Check if the index is rebuilt', 'on every request, cache it, and', 'add a test so it stays fast.'];
	const rnd = i => { const s = Math.sin(i * 127.1 + 3.7) * 43758.5453; return s - Math.floor(s); };
	const old = [], neu = [];
	{
		const rows = [[-1.46, .44, .100], [-1.38, .28, .094], [-1.46, .12, .098], [-1.40, -.04, .094], [-1.44, -.19, .092], [-1.36, -.33, .090]], cut = [6, 12, 17, 23, 28, 99];
		let r = 0, x = 0;
		MSG.split(' ').forEach((w, i) => {
			if (i === cut[r]) { r++; x = 0; }
			const s = rows[r][2] * (.9 + .35 * rnd(i)), m = type(w, s, { wide: false, res: 130, shade: 0 });
			old.push({ m, w, i, x: rows[r][0] + x + m.adv / 2, y: rows[r][1] - .10 + (rnd(i + 9) - .5) * .07, z: .16 + rnd(i + 40) * .30, rz: (rnd(i + 70) - .5) * .16, ry: (rnd(i + 90) - .5) * .34, s, r: rnd(i + 5) });
			x += m.adv + s * .42;
		});
		const S = .094, used = new Set(), same = ['search', 'is', 'still', 'slow', 'index', 'a', 'test', 'so', 'it', 'and', 'the'];
		NEW.forEach((line, r) => {
			let x = 0;
			line.split(' ').forEach(w => {
				const m = type(w, S, { wide: false, res: 150, shade: 0 }), bare = w.toLowerCase().replace(/[^a-z]/g, ''), from = same.includes(bare) ? old.find(o => o.w === bare && !used.has(o)) : null;
				if (from) used.add(from);
				neu.push({ m, from, x: -1.42 + x + m.adv / 2, y: .24 - r * .155, r, i: neu.length });
				x += m.adv + S * .26;
			});
		});
		old.forEach(o => o.to = neu.find(n => n.from === o));
	}
	// The voice as light on the edge of the text field.
	const bars = new THREE.InstancedMesh(new THREE.BoxGeometry(.0046, 1, .0046), new THREE.MeshBasicMaterial({ color: 0xffffff }), 150), grey = new THREE.Color(), M = new THREE.Matrix4();
	bars.frustumCulled = false;
	for (let i = 0; i < 150; i++) bars.setColorAt(i, grey.setRGB(1, 1, 1));
	win.add(bars);
	const voiceAt = t => { const i = ((t * 50) % voice.length + voice.length) % voice.length; return mix(voice[i | 0], voice[((i | 0) + 1) % voice.length], i % 1); };

	// A notification of the desktop.
	const note = (() => {
		const c = document.createElement('canvas'), x = c.getContext('2d');
		c.width = 1080; c.height = 300;
		x.fillStyle = '#101013'; x.fillRect(0, 0, 1080, 300);
		const g = x.createLinearGradient(0, 300, 1080, 0);
		g.addColorStop(0, '#0a0a0c'); g.addColorStop(.6, '#1a1a1e'); g.addColorStop(1, '#2a2a2f');
		x.fillStyle = g; x.fillRect(0, 0, 1080, 300);
		x.fillStyle = '#050506'; x.beginPath(); x.roundRect(54, 78, 144, 144, 38); x.fill();
		x.strokeStyle = 'rgba(255,255,255,.16)'; x.lineWidth = 2; x.stroke();
		x.strokeStyle = '#fff'; x.lineWidth = 13; x.lineCap = x.lineJoin = 'round';
		x.beginPath(); x.moveTo(98, 122); x.lineTo(126, 149); x.lineTo(98, 176); x.moveTo(133, 178); x.lineTo(158, 178); x.stroke();
		x.fillStyle = '#f2f2f5'; x.font = '600 50px Archivo'; x.fillText('site asks you something', 246, 138);
		x.fillStyle = '#a5a5ad'; x.font = '400 40px Archivo'; x.fillText('Do you want to make this edit to hero.tsx?', 246, 202);
		const s = new Slab([0, 0, 1080, 300], 64, { T: .03, kind: 1, tS: texture(c) });
		s.u.rect.value.set(0, 0, 1, 1);
		s.g.visible = false;
		scene.add(s.g);
		return s;
	})();

	const sky = new THREE.Mesh(new THREE.PlaneGeometry(60, 34), new THREE.ShaderMaterial({ depthWrite: false, uniforms: { t: { value: 0 }, a: { value: 1 } }, vertexShader: 'varying vec2 u; void main(){ u=uv; gl_Position=projectionMatrix*modelViewMatrix*vec4(position,1.); }', fragmentShader: SKY }));
	sky.position.z = -11;
	sky.renderOrder = -1;
	behind.add(sky);

	// ── Everything at one place of the page ──
	const mouse = { x: 0, y: 0 }, hover = Object.fromEntries(cards.map(k => [k, 0]));
	let focus = 5, blur = .5, away = 1;
	// What is in focus where on the way.
	const plane = new V3(0, 0, -.2), lean = new THREE.Matrix4(), AIM = [[0, () => win], [1, () => P.site.g], [2, () => note.g], [3, () => win, .30], [4, () => P.stage.g, .03], [5, () => P.pop.g], [6, () => [P.bar.g, T.l0, T.l2]], [6.42, () => P.stage.g], [7, () => P.stage.g], [8, () => win], [9, () => P.stage.g], [10, () => T.rust], [11, () => win]];
	const level = new V3(), n = new V3(), x = new V3(), straight = new V3();
	function planeOf([, what, z = 0], out) {
		const g = what(), m = (g[0] || g).matrixWorld;
		n.setFromMatrixColumn(m, 2).normalize().transformDirection(cam.matrixWorldInverse);
		x.set(0, 0, z).applyMatrix4(m).applyMatrix4(cam.matrixWorldInverse);
		// Three things at once: the plane goes through all of them.
		if (g[0]) { const [a, b] = [g[1], g[2]].map(o => new V3().setFromMatrixPosition(o.matrixWorld).applyMatrix4(cam.matrixWorldInverse).sub(x)); n.crossVectors(a, b).normalize(); }
		// A surface that stands edge on cannot be in focus as a whole.
		const c = n.dot(x), k = sm(.25, .5, Math.abs(c) / x.length());
		return out.copy(straight).lerp(n.multiplyScalar(1 / (Math.abs(c) < 1e-3 ? 1e-3 : c)), k);
	}
	function aim(p) {
		cam.updateMatrixWorld();
		scene.updateMatrixWorld();
		straight.set(0, 0, -1 / focus);
		let i = 0;
		while (i < AIM.length - 2 && p >= AIM[i + 1][0]) i++;
		const a = AIM[i], b = AIM[i + 1], k = sm(.35, .75, (p - a[0]) / (b[0] - a[0]));
		planeOf(a, plane);
		if (k > 0) plane.lerp(planeOf(b, level), k);
	}

	function set(p, t, intro) {
		const tall = ratio < 1, c = tr(p, START, tall ? TALL : WIDE), pos = new V3(c[0], c[1], c[2]), to = new V3(c[3], c[4], c[5]);
		// Narrow screens step back until the same part of the window fits.
		if (tall) { const i = cl(p, 0, 11), a = AWAY[i | 0], b = AWAY[(i | 0) + 1]; away = mix(a, b, sm(.35, .85, i % 1)) * mix(1.18, 1, sm(.42, .62, ratio)); } else away = mix(1.25, 1, sm(1, 1.55, ratio));
		pos.sub(to).multiplyScalar(away).add(to);
		pos.x += mouse.x * .10 * pos.distanceTo(to) * .35 + .03 * Math.sin(t * .62);
		pos.y -= mouse.y * .07 * pos.distanceTo(to) * .35 - .02 * Math.sin(t * .47 + 1);
		cam.position.copy(pos);
		cam.up.set(Math.sin(c[6]), Math.cos(c[6]), 0);
		cam.lookAt(to);
		cam.fov = c[7];
		cam.aspect = ratio;
		cam.setViewOffset(W, H, -c[9] * W, -c[10] * H, W, H);
		focus = pos.distanceTo(to);
		blur = c[8];

		// The pieces: in the dark, then one window; on their own again after it was closed.
		const shut = heavy((p - 8.3) / .42), again = p > 9.05, alone = p > 8.62 && !again || p >= 9.05 && p < 10,
			// The window goes dark when it closes, and again behind the words of the last section.
			dim = .85 * Math.max(p < 9 ? sm(.45, .95, shut) : 0, sm(10.45, 10.9, p));
		const J = i => alone ? fly((p - 9.12 - i * .03) / .42) : fly((intro - .1 - i * .09) / 1.7);
		const quiet = sm(2.5, 2.85, p) * (1 - sm(4.4, 4.7, p)), bar = tr(p, 0, [[5.42, .36, 1], [6.04, .34, 0]], heavy);
		const lift = { stage: 0, api: 0, docs: 0, site: tr(p, 0, [[.46, .4, .3], [1.3, .4, 0]], heavy), bar: .62 * bar };
		const field = sm(6.5, 6.8, p) * (1 - sm(7.25, 7.5, p));
		let low = 0;
		cards.forEach((k, i) => {
			const s = P[k], F = (alone ? ALONE : FAR)[k], j = J(i), w = i * 1.7, h = s.home, fl = [.05 * Math.sin(t * .7 + w), .045 * Math.sin(t * .55 + w * 2), 0];
			const at = [0, 1, 2].map(n => mix(F[0][n] + fl[n], h.getComponent(n), j)), rot = F[1].map((v, n) => mix(v + .02 * Math.sin(t * .5 + w + n), 0, j));
			at[2] += lift[k] + Math.sin(Math.PI * cl(j)) * .35 + hover[k] * .07;
			if (k === 'bar') { rot[1] -= .30 * bar; rot[0] -= .16 * bar; at[0] -= .16 * bar; at[1] += .05 * bar; }
			s.g.position.set(...at);
			s.g.rotation.set(...rot);
			low = Math.min(low, at[2] - Math.abs(rot[1]) * s.u.half_.value.x - Math.abs(rot[0]) * s.u.half_.value.y);
			s.shadow.material.uniforms.a.value = .75 * cl(at[2] * 3) * j;
			let g = 1;
			const asks = sm(.45, .8, p) * (1 - sm(1.35, 1.6, p));
			if (k !== 'site') g *= 1 - .55 * asks;
			g *= 1 - .72 * sm(1.4, 1.75, p) * (1 - sm(2.3, 2.6, p));
			g *= 1 - (k === 'stage' ? .82 : .93) * quiet;
			g *= 1 - (k === 'stage' ? .45 : .6) * sm(4.4, 4.75, p) * (1 - sm(5.3, 5.6, p));
			g *= k === 'bar' ? 1 + .25 * bar : 1 - .72 * bar;
			if (k === 'stage') g *= 1 - .74 * field;
			if (k !== 'stage') g *= 1 - .55 * sm(6.05, 6.4, p) * (1 - sm(7.3, 7.6, p));
			// Below the title the window makes room for the words that lie on it.
			g *= mix(.5, 1, sm(.2, .5, p)) * mix(1, .16, sm(10.45, 10.9, p)) * 1.12;
			s.u.gain.value = g * (alone && k === 'bar' && p < 9.1 ? 0 : 1);
			s.u.rim.value = alone ? sm(9.1, 9.35, p) : mix(.55, 1, 1 - j) * cl(g * 1.5);
			s.u.dark.value = alone ? 1 - out((p - 8.62 - i * .05) / .22) : dim;
			s.u.trans.value = .8 * (1 - sm(.35, .7, p)) + .5 * sm(10.4, 10.8, p);
		});
		const whole = alone ? sm(9.4, 9.5, p) : sm(-.043, -.008, low) * sm(1.2, 1.8, intro);
		P.back.fade = whole;
		P.back.g.position.z = -.045;
		P.back.u.gain.value = .5 * whole * mix(1, .12, Math.max(lift.site * 3, bar, quiet)) * mix(1, .16, sm(10.45, 10.9, p));
		P.back.u.rim.value = .8 * whole * mix(1, .3, quiet);
		P.back.u.dark.value = alone ? 0 : dim;
		P.back.u.trans.value = P.stage.u.trans.value * 1.2;
		P.stage.u.litA.value = quiet;
		// The text field grows with what stands in it.
		const grow = sm(3.39, 3.45, p) * (1 - sm(3.62, 3.7, p));
		P.stage.u.lit.value.set(870 / 2880, mix(1697, 1634, grow) / 1800, 836 / 2880, mix(66, 128, grow) / 1800);
		if (p > 6) { P.stage.u.litA.value = field; P.stage.u.lit.value.set(870 / 2880, 1656 / 1800, 836 / 2880, 106 / 1800); }

		// The whole window: small turns with weight, closing, edge on.
		const ry = tr(p, -.16, [[.3, .5, 0], [8.28, .4, -.25], [8.7, .01, 0], [9.42, .5, -1.5708], [10.4, .5, -.1]], heavy), rx = tr(p, -.06, [[.3, .5, 0], [8.3, .36, -1.5], [8.7, .01, 0], [10.4, .5, -.05]], bez(.7, 0, .5, 1));
		win.rotation.set(rx + mouse.y * .05, ry + mouse.x * .07, 0);
		win.position.set(tr(p, 0, [[9.42, .5, 1.15], [10.4, .5, 0]], heavy), tr(p, -.36, [[.3, .5, 0], [10.4, .5, -.1]], heavy), tr(p, 0, [[8.3, .36, -3], [8.7, .01, 0]], bez(.7, 0, .5, 1)));
		win.visible = !(p > 8.6 && p < 8.62);

		// The list of models, and the lever.
		const pz = tr(p, 0, [[4.44, .3, .3], [5.32, .24, 0]], heavy);
		P.pop.g.visible = p > 4.44 && p < 5.54 && !!P.pop.u.tS.value.image;
		P.pop.g.position.set(P.pop.home.x, P.pop.home.y, .01 + pz);
		P.pop.shadow.material.uniforms.a.value = cl(pz * 3);
		const pull = sm(4.74, 5.18, p);
		P.pop.u.frame.value = 35 * pull;
		P.pop.u.dark.value = 1 - sm(4.46, 4.6, p) * (1 - sm(5.4, 5.52, p));
		P.pop.u.rim.value = 1 - P.pop.u.dark.value;

		// A notification comes in from the side.
		const n0 = heavy((p - 1.52) / .42), n1 = fly((p - 2.26) / .3);
		note.g.visible = p > 1.5 && p < 2.6;
		note.g.position.set(mix(2.9, tall ? .05 : .30, n0) + 2.6 * n1, .30 + .02 * Math.sin(t * .8), 1.35 + .3 * n1);
		note.g.rotation.set(-.03 + mouse.y * .05, mix(-.7, -.16, n0) - .4 * n1 + mouse.x * .07, 0);
		note.g.scale.setScalar(tall ? 1.05 : .98);
		note.u.gain.value = 1.15;
		note.u.loud.value = 1;
		P.site.u.loud.value = p < 2 ? 1 : 0;

		// One window becomes many.
		const sp = fly((p - 7.42) / .45) - fly((p - 8.16) / .3);
		fan.forEach((f, i) => {
			const n = [-1, 1, -2, 2, -3, 3, 4][i], m = Math.abs(n), dir = Math.sign(n), late = cl(sp, 0, 1.2);
			f.g.visible = sp > .004 && p < 8.5 && !!now(f.look);
			if (f.g.visible) f.u.tS.value = now(f.look);
			f.g.position.set(dir * (2.02 + (m - 1) * .80) * late, .05 * sp * Math.sin(i * 2.3), (-.20 - .42 * m) * late - .05 - .012 * m);
			f.g.rotation.set(0, -dir * (.92 + .04 * m) * late, 0);
			f.u.gain.value = 1.35;
		});

		// Words in the room.
		const e = heavy((intro - .5) / 1.6), gone = sm(.22, .5, p), back = sm(10.5, 10.9, p) * 0;
		show(T.name, cl(e * 1.4) * (1 - gone) + back, 0, mix(.15, tall ? .98 : 1.13, e) + .5 * gone, -.9, 0, 0, 0, tall ? .57 : 1);
		const rk = heavy((p - 9.5) / .4), ro = sm(10.34, 10.55, p);
		show(T.rust, cl(rk * 1.4) * (1 - ro), (tall ? -.24 : -.82) - .5 * (1 - rk), tall ? .1 : .3, -.1, 0, .22 * (1 - rk), 0, tall ? .8 : 1);
		const lw = [T.l0.adv, T.l1.adv, T.l2.adv], lx = .715 - (lw[0] + lw[1] + lw[2] + .14) / 2;
		[[1849, lx + lw[0] / 2], [2006, lx + lw[0] + .07 + lw[1] / 2], [2153, lx + lw[0] + lw[1] + .14 + lw[2] / 2]].forEach(([x0, x1], i) => {
			const k = heavy((p - 5.5 - i * .05) / .3), o = sm(6.02, 6.2, p), a = px(x0, 1728);
			show(T['l' + i], cl(k * 2) * (1 - o), mix(a.x - .12, x1, k), mix(-.86, -1.10, k) - .012 * Math.sin(t * .8 + i), mix(.62, .70, k) + .10 * Math.sin(Math.PI * cl(k)) - .4 * o, 0, -.10, 0, mix(.25, 1, k));
		});

		// The message: words hang there as they were typed, then most of them fall and the rest find their place.
		for (const o of old) {
			const born = 2.60 + o.i * .0075, a = out((p - born) / .07), turn = o.to ? 2.93 + o.to.r * .03 + (o.to.i % 9) * .006 : 2.92 + o.r * .12, d = cl((p - turn) / .2);
			let { x, y, z, rz } = o, al = a;
			if (o.to) al *= p < turn ? 1 : 0; else { y -= .55 * d * d; z -= .5 * d; rz += (o.r - .5) * 1.6 * d * d; al *= 1 - sm(.15, .9, d); }
			show(o.m, al * .96, x, y + .010 * Math.sin(t + o.r * 9), z, 0, o.ry, rz, 1 + .22 * (1 - a));
		}
		for (const w of neu) {
			const st = 2.93 + w.r * .03 + (w.i % 9) * .006, k = heavy((p - st) / .19), g = fly((p - 3.37 - w.i * .0015) / .17);
			let a = w.from ? (p >= st ? 1 : 0) : out((p - st - .07) / .1), x = w.x, y = w.y, z = .30, rz = 0, ry = 0, s = 1;
			if (w.from) {
				const f = w.from, up = Math.sin(Math.PI * cl(k));
				x = mix(f.x, x, k); y = mix(f.y, y, k) + .10 * up; z = mix(f.z, z, k) + .25 * up; rz = mix(f.rz, 0, k); ry = mix(f.ry, 0, k); s = mix(f.s / .094, 1, k);
			} else z = mix(-.1, .30, out((p - st - .07) / .15));
			x = mix(x, -.6, g); y = mix(y, -.86, g); z = mix(z, .05, g); s *= mix(1, .15, g); a *= 1 - sm(.55, .95, g);
			show(w.m, a, x, y, z, 0, ry, rz, s);
			w.m.u.glow.value = 1 + .9 * Math.exp(-(((p - st - .165) / .045) ** 2)) * (w.from ? 1 : .3);
		}

		// The voice.
		const on = sm(3.62, 3.78, p) * (1 - sm(4.18, 4.3, p));
		bars.visible = on > .002;
		if (bars.visible) {
			for (let i = 0; i < 150; i++) {
				const e = voiceAt(t - i * .012) ** .8, h = (.004 + .30 * e * (.55 + .45 * Math.sin(i * 1.7) * Math.sin(i * .63 + 2))) * on * sm(150, 118, i);
				M.makeScale(1, Math.max(h, .0004), 1);
				M.setPosition(.10 - i * .0112, -.955 + h / 2 + .006, .03);
				bars.setMatrixAt(i, M);
				const v = (.25 + 1.1 * e) * on;
				bars.setColorAt(i, grey.setRGB(v * .92, v * .92, v));
			}
			bars.instanceMatrix.needsUpdate = bars.instanceColor.needsUpdate = true;
		}

		// A light runs over the glass when something falls into place, and it follows the mouse.
		U.sweep.value = mix(-3.2, 3.6, B((intro - 1.1) / 1.9));
		U.sweepA.value = Math.sin(Math.PI * cl((intro - 1.1) / 1.9));
		for (const [a, d] of [[1.3, .4], [3.1, .3], [7.5, .4], [9.2, .35], [10.5, .45]]) if (p > a && p < a + d) { const k = (p - a) / d; U.sweep.value = mix(-3.2, 3.6, k); U.sweepA.value = Math.sin(Math.PI * k); }
		if (U.sweepA.value < .22 * mouse.on) { U.sweep.value = mouse.x * 1.7 - mouse.y * .3; U.sweepA.value = .22 * mouse.on; }
		sky.material.uniforms.t.value = t;
		sky.material.uniforms.a.value = tr(p, sm(0, 1.6, intro), [[2.5, .3, .45], [7.4, .3, .9], [8.35, .3, 0], [9.1, .35, .9]]);

		// Which picture lies on the glass.
		let i = 0;
		while (i < PICTURES.length - 1 && p >= PICTURES[i + 1][0]) i++;
		const b = PICTURES[i], a = PICTURES[Math.max(0, i - 1)], k = i ? sm(0, .07, p - b[0]) : 1, tb = now(b[1]), ta = now(a[1]);
		U.tA.value = (k >= 1 ? tb : ta) || tb || ta || now('ask') || blank;
		U.tB.value = tb || U.tA.value;
		U.mixv.value = k >= 1 ? 0 : k;
		glow = .42 + 1.0 * pull * pull * (1 - sm(5.3, 5.45, p));
		aim(p);
	}
	let glow = .42;

	// ── One picture: several points of the lens, laid over each other ──
	const HF = { type: THREE.HalfFloatType, minFilter: THREE.LinearFilter, magFilter: THREE.LinearFilter };
	const rtB = new THREE.WebGLRenderTarget(4, 4, { ...HF, generateMipmaps: true, minFilter: THREE.LinearMipmapLinearFilter }), rtS = new THREE.WebGLRenderTarget(4, 4, HF), rtA = new THREE.WebGLRenderTarget(4, 4, { ...HF, depthBuffer: false });
	const lv = [2, 4, 8, 16, 32, 64].map(d => ({ d, a: new THREE.WebGLRenderTarget(4, 4, { ...HF, depthBuffer: false }), b: new THREE.WebGLRenderTarget(4, 4, { ...HF, depthBuffer: false }) }));
	U.tBehind.value = rtB.texture;
	const quad = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), null), flat = new THREE.Scene(), eye = new THREE.OrthographicCamera(-1, 1, 1, -1, 0, 1);
	quad.frustumCulled = false;
	flat.add(quad);
	const pass = (fs, u, o = {}) => new THREE.ShaderMaterial({ vertexShader: 'varying vec2 u; void main(){ u=uv; gl_Position=vec4(position.xy,0.,1.); }', fragmentShader: 'precision highp float; varying vec2 u;' + fs, uniforms: u, depthTest: false, depthWrite: false, ...o });
	const run = (m, to) => { quad.material = m; R.setRenderTarget(to); R.render(flat, eye); };
	const copy = pass('uniform sampler2D t; void main(){ gl_FragColor=vec4(texture2D(t,u).rgb,1.); }', { t: { value: null } });
	const add = pass('uniform sampler2D t; uniform float k; void main(){ gl_FragColor=vec4(min(texture2D(t,u).rgb,vec3(24.)),k); }', { t: { value: null }, k: { value: 1 } }, { blending: THREE.CustomBlending, blendSrc: THREE.SrcAlphaFactor, blendDst: THREE.OneMinusSrcAlphaFactor, transparent: true });
	const pre = pass('uniform sampler2D t; void main(){ vec3 c=texture2D(t,u).rgb; float l=max(c.r,max(c.g,c.b)); gl_FragColor=vec4(c*smoothstep(.42,.92,l),1.); }', { t: { value: null } });
	const gauss = pass('uniform sampler2D t; uniform vec2 d; void main(){ vec3 c=texture2D(t,u).rgb*.227027; c+=(texture2D(t,u+d*1.384615).rgb+texture2D(t,u-d*1.384615).rgb)*.316216; c+=(texture2D(t,u+d*3.230769).rgb+texture2D(t,u-d*3.230769).rgb)*.070270; gl_FragColor=vec4(c,1.); }', { t: { value: null }, d: { value: new THREE.Vector2() } });
	const fin = pass(`uniform sampler2D t,b0,b1,b2,b3,b4,b5; uniform vec2 px; uniform float g,fade,crisp; float h(vec2 p){ vec3 q=fract(vec3(p.xyx)*.1031); q+=dot(q,q.yzx+33.33); return fract((q.x+q.y)*q.z); }
void main(){ vec3 c=texture2D(t,u).rgb;
 // Laying many pictures over each other takes a little of the edge off the letters. This gives it back.
 vec3 e=(texture2D(t,u+vec2(px.x,0.)).rgb+texture2D(t,u-vec2(px.x,0.)).rgb+texture2D(t,u+vec2(0.,px.y)).rgb+texture2D(t,u-vec2(0.,px.y)).rgb)*.25; c=max(c+clamp((c-e)*crisp,-.25,.25),0.);
 float y=dot(c,vec3(.2126,.7152,.0722)); c=mix(vec3(y),c,smoothstep(.004,.03,max(c.r,max(c.g,c.b)))); vec3 b=texture2D(b0,u).rgb*.30+texture2D(b1,u).rgb*.24+texture2D(b2,u).rgb*.18+texture2D(b3,u).rgb*.13+texture2D(b4,u).rgb*.09+texture2D(b5,u).rgb*.06; 
 // Dark letters on a bright button stay dark.
 c+=b*g*mix(1.,.25,smoothstep(.2,.55,max(b.r,max(b.g,b.b)))); vec2 p=u-.5; c*=1.-.67*dot(p,p); c*=fade; c=mix(c,1.-exp(-(c-.62)/.38)*.38,step(.62,c)); c=pow(max(c,0.),vec3(1./2.2)); float n=h(gl_FragCoord.xy)+h(gl_FragCoord.xy*1.7+9.)-1.; c+=n*1.25/255.; gl_FragColor=vec4(c,1.); }`,
		{ t: { value: rtA.texture }, ...Object.fromEntries(lv.map((l, i) => ['b' + i, { value: l.a.texture }])), g: { value: .55 }, fade: { value: 1 }, crisp: { value: 0 }, px: { value: new THREE.Vector2() } });
	const lens = [];
	for (let i = 0; i < 32; i++) lens.push([Math.sqrt(((i * 7 + 3) % 32 + .5) / 32), i * 2.399963]);

	// How far the picture moved since the last one, in pixels: four corners of the window and the cards in front of it.
	const marks = [() => win, () => P.site.g, () => P.pop.g, () => note.g, () => P.bar.g].flatMap(g => [[-.6, -.4], [.6, .4]].map(([x, y]) => [g, x, y])), then = marks.map(() => new V3());
	function moved() {
		let far = 0;
		cam.updateMatrixWorld();
		cam.updateProjectionMatrix();
		scene.updateMatrixWorld();
		marks.forEach(([g, x, y], i) => {
			const seen = g().visible;
			n.set(x, y, 0).applyMatrix4(g().matrixWorld).project(cam);
			if (seen && Math.abs(n.x) < 1.6 && Math.abs(n.y) < 1.6) far = Math.max(far, Math.hypot((n.x - then[i].x) * W, (n.y - then[i].y) * H) / 2);
			then[i].copy(n);
		});
		return far;
	}

	/// Draws `n` more points of the lens on top of the `had` that are there already.
	/// With `part` below 1 the picture before stays in it, and the new points only take that part. `turn` says where in the lens they begin.
	function expose(had, n, part = 1, turn = 0) {
		const far = away > 1 ? away : 1;
		const ap = .030 * blur * Math.min(1, focus / 2.2 / far), all = had + n, deep = part < 1 ? n * (2 - part) / part : all;
		U.plane.value.copy(plane);
		U.coc.value = ap * H / Math.tan(cam.fov * Math.PI / 360);
		// Many points smooth the edges by themselves, so the pictures may be read finer.
		U.crisp.value = deep >= 8 ? .6 : deep >= 4 ? .75 : 1;
		U.per.value = Math.min(1.2, 1.7 / Math.sqrt(Math.max(4, Math.min(32, deep))));
		cam.updateMatrixWorld();
		cam.updateProjectionMatrix();
		const clean = cam.projectionMatrix.clone();
		if (!had) {
			R.setRenderTarget(rtB);
			R.clear();
			R.render(behind, cam);
		}
		for (let k = had; k < all; k++) {
			const i = k + turn;
			// Few points stand on a ring, many fill the disc.
			const [r0, an] = lens[i % 32], r = had || deep >= 8 ? r0 : n < 4 ? (n - 1) * .3 : n === 4 ? .72 : r0, dx = r * Math.cos(an) * ap, dy = r * Math.sin(an) * ap;
			// Everything moves with the point of the lens, except the plane that is in focus. That one lies on what is to be read, however it is turned.
			const m = cam.projectionMatrix.copy(clean).multiply(lean.set(1 + dx * plane.x, dx * plane.y, dx * plane.z, -dx, dy * plane.x, 1 + dy * plane.y, dy * plane.z, -dy, 0, 0, 1, 0, 0, 0, 0, 1)).elements;
			m[8] -= ((i * .754877) % 1 - .5) * 2 / W;
			m[9] -= ((i * .569840) % 1 - .5) * 2 / H;
			cam.projectionMatrixInverse.copy(cam.projectionMatrix).invert();
			copy.uniforms.t.value = rtB.texture;
			run(copy, rtS);
			R.clearDepth();
			P.back.g.visible = win.visible && (i * .618034 + .5) % 1 < P.back.fade;
			R.render(scene, cam);
			add.uniforms.t.value = rtS.texture;
			add.uniforms.k.value = part < 1 ? part / n / (1 - part + part * (k + 1) / n) : 1 / (k + 1);
			run(add, rtA);
		}
		cam.projectionMatrix.copy(clean);
		pre.uniforms.t.value = rtA.texture;
		run(pre, lv[0].a);
		lv.forEach((l, i) => {
			if (i) { copy.uniforms.t.value = lv[i - 1].a.texture; run(copy, l.a); }
			for (let q = 0; q < 2; q++) {
				gauss.uniforms.t.value = l.a.texture; gauss.uniforms.d.value.set(1 / l.a.width, 0); run(gauss, l.b);
				gauss.uniforms.t.value = l.b.texture; gauss.uniforms.d.value.set(0, 1 / l.a.height); run(gauss, l.a);
			}
		});
		fin.uniforms.g.value = glow;
		fin.uniforms.px.value.set(1 / W, 1 / H);
		fin.uniforms.crisp.value = deep >= 8 ? .6 : .3;
		run(fin, null);
	}

	function size(w, h, scale) {
		W = Math.round(w * scale);
		H = Math.round(h * scale);
		ratio = w / h;
		R.setPixelRatio(1);
		R.setSize(W, H, false);
		for (const t of [rtB, rtS, rtA]) t.setSize(W, H);
		for (const l of lv) for (const t of [l.a, l.b]) t.setSize(Math.ceil(W / l.d), Math.ceil(H / l.d));
		U.res.value.set(W, H);
		dirty = true;
	}

	// ── Over which card the mouse stands ──
	const ray = new THREE.Raycaster();
	function over(x, y) {
		ray.setFromCamera(new THREE.Vector2(x, y), cam);
		const hit = win.visible && ray.intersectObjects(cards.map(k => P[k].face))[0];
		return hit ? cards.find(k => P[k].face === hit.object) : null;
	}

	await Promise.all([document.fonts.load('700 90px "Archivo Wide"'), document.fonts.load('600 90px Archivo'), load('ask')]);
	return {
		set, expose, moved, size, over, mouse, hover, cards,
		/// Where the word Rust begins on the screen, as a share of the width, so that the text below stands under it.
		rust() {
			const was = { ...mouse };
			mouse.x = mouse.y = mouse.on = 0;
			set(10, 0, 9);
			cam.updateMatrixWorld();
			T.rust.updateMatrixWorld();
			Object.assign(mouse, was);
			return T.rust.localToWorld(new V3(-T.rust.adv / 2 + .05, -.25, 0)).project(cam).x / 2 + .5;
		},
		/// Tells where words of the page stand (left, top, right, bottom in page pixels) and how much of them can be seen.
		quiet([x0, y0, x1, y1], a) { const k = W / canvas.clientWidth; U.words.value.set(x0 * k, H - y1 * k, x1 * k, H - y0 * k); U.hush.value = .997 * Math.sqrt(a); },
		/// Whether something came in since the last picture.
		news() { const d = dirty; dirty = false; return d; },
		async rest() {
			for (const n of ['done', 'messy', 'boosted', 'mic', 'heard', 'lever', 'quick', 'look1', 'look2', 'look4', 'look5', 'look6', 'look7', 'look8']) {
				const t = await load(n).catch(() => null);
				if (n === 'lever' && t) P.pop.u.tS.value = t;
			}
		},
		gpu: () => { const g = R.getContext(), x = g.getExtension('WEBGL_debug_renderer_info'); return x ? g.getParameter(x.UNMASKED_RENDERER_WEBGL) : ''; },
		canvas: R.domElement, still,
	};
}
