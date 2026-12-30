//! One shader, one instanced quad: rounded boxes, glyphs, pictures, rings and light.

use crate::spring::Rect;
use glow::HasContext;
use std::collections::HashMap;

pub type Rgba = [f32; 4];

/// 0xRRGGBB with an alpha from 0 to 1.
pub const fn rgb(c: u32, a: f32) -> Rgba {
    [((c >> 16) & 255) as f32 / 255.0, ((c >> 8) & 255) as f32 / 255.0, (c & 255) as f32 / 255.0, a]
}
pub fn fade(c: Rgba, a: f32) -> Rgba {
    [c[0], c[1], c[2], c[3] * a]
}
pub fn mix(a: Rgba, b: Rgba, t: f32) -> Rgba {
    let t = t.clamp(0.0, 1.0);
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t]
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Quad {
    rect: [f32; 4],
    uv: [f32; 4],
    color: Rgba,
    color2: Rgba,
    par: [f32; 4],
    clip: [f32; 4],
    fade: [f32; 4],
}

const FLOATS: i32 = 28;
pub const ATLAS: i32 = 2048;

const VERT: &str = r#"
layout(location=0) in vec4 rect; layout(location=1) in vec4 uv; layout(location=2) in vec4 color; layout(location=3) in vec4 color2;
layout(location=4) in vec4 par; layout(location=5) in vec4 clip; layout(location=6) in vec4 fade;
uniform vec2 screen; out vec2 p; flat out vec4 r, u, c, c2, q, k, f;
void main(){
  vec2 e=vec2(float(gl_VertexID&1),float(gl_VertexID>>1)); float grow=q0(par.x)? par.w : 0.0;
  p=rect.xy-grow+e*(rect.zw+2.0*grow); r=rect;u=uv;c=color;c2=color2;q=par;k=clip;f=fade;
  gl_Position=vec4(p/screen*vec2(2.0,-2.0)+vec2(-1.0,1.0),0.0,1.0);
}"#;

const FRAG: &str = r#"
in vec2 p; flat in vec4 r, u, c, c2, q, k, f; uniform sampler2D atlas; uniform sampler2D pic; out vec4 o;
uniform vec2 screen; uniform sampler2D sharp; uniform sampler2D soft; uniform vec4 glass; uniform float unit;
vec3 behind(vec2 v){ vec2 t=vec2(v.x,screen.y-v.y)/screen; return mix(texture(sharp,t).rgb,texture(soft,t).rgb,glass.w); }
float grain(vec2 v){ return (fract(sin(dot(v,vec2(12.9898,78.233)))*43758.5453)-0.5)/255.0; }
vec2 arc(vec2 m, float R, float w, float turn, float sharpness){
  vec2 v=p-m; float l=length(v), d=l-R; float g=d>0.0? exp(-d/w) : max(exp(d/(1.3*unit)),0.16*exp(d/(w*0.3)));
  return vec2(g,pow(0.5+0.5*dot(v/l,vec2(cos(turn),sin(turn))),sharpness)); }
float box(vec2 a, vec2 h, float rad){ vec2 d=abs(a)-h+rad; return length(max(d,0.0))+min(max(d.x,d.y),0.0)-rad; }
vec4 light(float d, float m1, float m2, float a2){
  vec3 rgb=mix(c.rgb,c2.rgb,clamp(d/m1,0.0,1.0));
  float a=d<m1? mix(c.a,c2.a,d/m1) : d<m2? mix(c2.a,a2,(d-m1)/(m2-m1)) : mix(a2,0.0,clamp((d-m2)/(1.0-m2),0.0,1.0));
  return vec4(rgb,a);
}
void main(){
  if(p.x<k.x||p.y<k.y||p.x>k.z||p.y>k.w) discard;
  int kind=int(q.x+0.5); vec2 h=r.zw*0.5; vec2 a=p-r.xy-h; vec4 col=vec4(0.0); vec2 t=(p-r.xy)/r.zw;
  if(kind==0){ float d=box(a,h,min(q.y,min(h.x,h.y))); float m=clamp(0.5-d,0.0,1.0); float b=q.z>0.0? clamp(0.5+d+q.z,0.0,1.0):0.0;
    vec4 x=mix(vec4(c.rgb*c.a,c.a), vec4(c2.rgb*c2.a,c2.a)+vec4(c.rgb*c.a,c.a)*(1.0-c2.a), b); o=x*m; }
  else if(kind==1){ float m=texture(atlas,mix(u.xy,u.zw,t)).a; o=vec4(c.rgb,1.0)*c.a*m; }
  else if(kind==2){ o=texture(atlas,mix(u.xy,u.zw,t))*c.a; }
  else if(kind==3){ float d=box(a,h,q.y); vec4 x=texture(pic,mix(u.xy,u.zw,t)); o=vec4(x.rgb,1.0)*x.a*c.a*clamp(0.5-d,0.0,1.0); }
  else if(kind==4){ vec4 x=light(length(a/h),q.y,q.z,u.x); o=vec4(x.rgb,1.0)*x.a; }
  else if(kind==5){ float d=box(a,h,q.y); float m=clamp(0.5-d,0.0,1.0); if(u.w>0.0) m*=clamp(0.5+d+u.w,0.0,1.0);
    vec2 e=(p-vec2(r.x+u.x,r.y+r.w))/u.yz; vec4 x=light(length(e),q.z,q.w,c2.a*0.3); o=vec4(x.rgb,1.0)*x.a*m; }
  else if(kind==6){ float d=box(a,h,q.y); float g=d<=-0.5?0.0:exp(-max(d,0.0)/q.z*2.2)*(1.0-smoothstep(q.w*0.7,q.w,d)); float v=smoothstep(u.x,u.y,(p.y-r.y)/r.w); o=vec4(c.rgb,1.0)*c.a*g*v; }
  else if(kind==7){ float l=length(a), R=h.x; float m=clamp(R-l+0.5,0.0,1.0)*clamp(l-(R-q.z)+0.5,0.0,1.0); float w=fract(atan(a.x,-a.y)/6.2831853-u.y+1.0);
    if(q.y<0.5){ vec4 x=w<u.x? c : c2; o=vec4(x.rgb,1.0)*x.a*m; }
    else { vec3 z=mix(c.rgb,mix(c2.rgb,vec3(1.0),smoothstep(0.88,0.98,w)),smoothstep(0.6,0.88,w)); float g=mix(0.1,1.0,smoothstep(0.3,0.62,w))*(w>0.99?(1.0-w)*100.0:1.0); o=vec4(z,1.0)*max(g,0.1)*c.a*m; } }
  else if(kind==8){ float d=box(a,h,min(q.y,min(h.x,h.y))); vec4 x=mix(c,c2,pow(clamp(t.x,0.0,1.0),q.z)); o=vec4(x.rgb,1.0)*x.a*clamp(0.5-d,0.0,1.0); }
  else if(kind==9){
    float R=min(q.y,min(h.x,h.y)); float d=box(a,h,R); float m=clamp(0.5-d,0.0,1.0); if(m<=0.0) discard;
    vec2 g=abs(a)-h+R; vec2 n=(max(g.x,g.y)>0.0? normalize(max(g,0.0)+1e-5) : g.x>g.y? vec2(1.0,0.0):vec2(0.0,1.0))*vec2(a.x<0.0?-1.0:1.0,a.y<0.0?-1.0:1.0);
    // The edge is rounded like a lens: the steeper it is, the further away lies what is seen through it.
    float e=clamp(1.0+d/min(u.y,R),0.0,1.0); float s=min(e,0.985); float off=tan(asin(s)-asin(s/1.5))*u.x;
    vec3 x=behind(p-n*off);
    x=mix(vec3(dot(x,vec3(0.3,0.59,0.11))),x,1.2); x=mix(x,c.rgb,c.a*(1.0-0.45*e*e));
    // The light hangs where the mouse is. It shines on the side that faces it, and leaves through the opposite one.
    vec2 m0=r.xy+r.zw*0.5, dl=(glass.xy-m0)/unit; float wide=0.55*min(h.x,h.y)/unit;
    // Over the middle it has no side: there it fades into a light from the upper left instead of flipping over.
    vec2 L=dl/sqrt(dot(dl,dl)+wide*wide); L+=vec2(-0.3,-0.5)*(1.0-length(L));
    vec2 to=(glass.xy-p)/unit, back=(2.0*m0-glass.xy-p)/unit; float far=dot(to,to), face=dot(n,L);
    float hit=pow(max(face,0.0),2.2)/(1.0+far/52000.0)+0.55*pow(max(-face,0.0),2.2)/(1.0+dot(back,back)/52000.0);
    float up=max(-n.y,0.0), down=max(n.y,0.0), line=smoothstep(1.7*unit,0.4*unit,-d), lit=glass.z*u.z;
    float edge=0.045+0.1*up+lit*hit*1.25;
    float sheen=e*e*e*(0.03*up+lit*hit*0.32)+lit*0.03*exp(-far/36000.0);
    x*=1.0-0.25*e*e*down; x+=c2.rgb*(line*edge+sheen); o=vec4(clamp(x+grain(p),0.0,1.0),1.0)*m*c2.a; }
  else if(kind==10){
    vec2 z=r.zw, s=q.zw; float t=q.y; vec3 x=u.rgb*u.a; float al=u.a;
    vec2 A=arc(vec2(0.2*z.x,1.5*z.y)+s+z.y*0.03*vec2(sin(t*0.11),cos(t*0.09)),1.12*z.y,0.2*z.y,-1.25+0.35*sin(t*0.05),5.0);
    vec2 B=arc(vec2(0.88*z.x,-0.6*z.y)+s*1.7+z.y*0.03*vec2(cos(t*0.08),sin(t*0.1)),1.02*z.y,0.16*z.y,1.75+0.3*sin(t*0.06+2.0),6.0);
    vec2 C=arc(vec2(0.6*z.x,0.86*z.y)+s*2.6+z.y*0.04*vec2(sin(t*0.07+1.0),sin(t*0.09)),0.36*z.y,0.1*z.y,-0.5+0.8*sin(t*0.04),4.0);
    vec3 i=vec3(A.x*A.y,B.x*B.y*0.85,C.x*C.y*0.6); vec3 g=vec3(A.x,B.x,C.x); g*=g*g;
    for(int j=0;j<3;j++){ float w=clamp(i[j]*c.a,0.0,1.0); x=mix(x,mix(c.rgb,c2.rgb,g[j]),w); al=mix(al,1.0,w); }
    o=vec4(x+grain(p)*al,al); }
  else if(kind==11){ float d=box(a,h,min(q.y,min(h.x,h.y))); vec2 v=clamp(t,0.0,1.0); float hue=q.z>0.5? v.x : u.x;
    vec3 x=clamp(abs(fract(hue+vec3(0.0,2.0,1.0)/3.0)*6.0-3.0)-1.0,0.0,1.0); if(q.z<0.5) x=mix(vec3(1.0),x,v.x)*(1.0-v.y);
    o=vec4(x+grain(p),1.0)*c.a*clamp(0.5-d,0.0,1.0); }
  else if(kind==12){ vec4 x=texture(pic,mix(u.xy,u.zw,t),-0.5); vec3 g=vec3(dot(x.rgb,vec3(0.2126,0.7152,0.0722)));
    o=vec4(clamp(mix(g,x.rgb,q.y)+grain(p),0.0,x.a),x.a)*c.a; }
  if(f.y>f.x) o*=smoothstep(f.x,f.y,p.y);
  if(f.w>f.z) o*=1.0-smoothstep(f.z,f.w,p.y);
}"#;

/// Covers the whole target with one triangle.
const WHOLE: &str = "out vec2 t; void main(){ t=vec2(float((gl_VertexID<<1)&2),float(gl_VertexID&2)); gl_Position=vec4(t*2.0-1.0,0.0,1.0); }";
/// Blurs by going down in size and up again, a few taps for each step.
const BLUR: &str = "in vec2 t; out vec4 o; uniform sampler2D src; uniform vec3 step;
void main(){ vec2 h=step.xy; vec4 x;
  if(step.z<0.5){ x=texture(src,t)*4.0+texture(src,t-h)+texture(src,t+h)+texture(src,t+vec2(h.x,-h.y))+texture(src,t+vec2(-h.x,h.y)); o=x/8.0; }
  else { x=texture(src,t+vec2(-2.0*h.x,0.0))+texture(src,t+vec2(2.0*h.x,0.0))+texture(src,t+vec2(0.0,2.0*h.y))+texture(src,t+vec2(0.0,-2.0*h.y));
    x+=2.0*(texture(src,t+vec2(-h.x,h.y))+texture(src,t+h)+texture(src,t-h)+texture(src,t+vec2(h.x,-h.y))); o=x/12.0; } }";

/// What all glass of one frame has in common.
#[derive(Clone, Copy)]
pub struct Shine {
    /// Where the light hangs, in logical pixels, and how strong it is.
    pub lamp: (f32, f32),
    pub light: f32,
}

/// Collects quads for one frame. Coordinates are logical pixels; `s` turns them into real ones.
pub struct Batch {
    quads: Vec<Quad>,
    runs: Vec<(u64, usize)>,
    /// From here on glass shows what was painted before, blurred this much (0 to 1).
    cuts: Vec<(usize, f32)>,
    pub s: f32,
    pub clip: Rect,
    /// Soft edges in y: invisible at .0, full at .1, full until .2, invisible at .3.
    pub soft: [f32; 4],
    /// Opacity of everything that follows.
    pub alpha: f32,
    /// How round corners are: 1 as designed, 0 not at all.
    pub round: f32,
}

impl Batch {
    pub fn new() -> Self {
        Self { quads: Vec::with_capacity(8192), runs: vec![], cuts: vec![], s: 1.0, clip: Rect::default(), soft: [0.0; 4], alpha: 1.0, round: 1.0 }
    }
    pub fn start(&mut self, w: f32, h: f32, s: f32) {
        self.quads.clear();
        self.runs.clear();
        self.cuts.clear();
        self.s = s;
        self.alpha = 1.0;
        self.free(w, h);
    }
    pub fn free(&mut self, w: f32, h: f32) {
        self.clip = Rect::new(0.0, 0.0, w, h);
        self.soft = [0.0; 4];
    }
    fn push(&mut self, px: [f32; 4], uv: [f32; 4], c: Rgba, c2: Rgba, par: [f32; 4], tex: u64) {
        let s = self.s;
        let (cl, f) = (self.clip, self.soft);
        if c[3] * self.alpha <= 0.001 && c2[3] * self.alpha <= 0.001 {
            return;
        }
        if tex != 0 {
            match self.runs.last_mut() {
                Some(l) if l.0 == 0 || l.0 == tex => l.0 = tex,
                _ => self.runs.push((tex, self.quads.len())),
            }
        } else if self.runs.is_empty() {
            self.runs.push((0, 0));
        }
        self.quads.push(Quad {
            rect: px,
            uv,
            color: fade(c, self.alpha),
            color2: fade(c2, self.alpha),
            par,
            clip: [cl.x * s, cl.y * s, cl.right() * s, cl.bottom() * s],
            fade: [f[0] * s, f[1] * s, f[2] * s, f[3] * s],
        });
    }
    fn px(&self, r: Rect) -> [f32; 4] {
        let s = self.s;
        [r.x * s, r.y * s, r.w * s, r.h * s]
    }
    /// The radius of a corner in real pixels, as round as the settings want it.
    fn corner(&self, r: Rect, radius: f32) -> f32 {
        if self.round >= 1.0 { radius * self.s } else { radius.min(r.w.min(r.h) / 2.0).max(0.0) * self.round.max(0.0) * self.s }
    }
    pub fn boxed(&mut self, r: Rect, radius: f32, c: Rgba) {
        self.framed(r, radius, c, [0.0; 4], 0.0);
    }
    pub fn framed(&mut self, r: Rect, radius: f32, c: Rgba, line: Rgba, w: f32) {
        self.push(self.px(r), [0.0; 4], c, line, [0.0, self.corner(r, radius), w * self.s, 0.0], 0);
    }
    /// A box in real pixels, for terminal cells.
    pub fn cell(&mut self, px: [f32; 4], c: Rgba) {
        self.push(px, [0.0; 4], c, [0.0; 4], [0.0; 4], 0);
    }
    pub fn cell_corner(&mut self, px: [f32; 4], radius: f32, line: Rgba, w: f32) {
        self.push(px, [0.0; 4], [0.0; 4], line, [0.0, radius, w, 0.0], 0);
    }
    pub fn glyph(&mut self, px: [f32; 4], uv: [f32; 4], c: Rgba, colored: bool) {
        self.push(px, uv, c, [0.0; 4], [if colored { 2.0 } else { 1.0 }, 0.0, 0.0, 0.0], 0);
    }
    pub fn picture(&mut self, r: Rect, radius: f32, tex: u64, a: f32, uv: [f32; 4]) {
        self.push(self.px(r), uv, [1.0, 1.0, 1.0, a], [0.0; 4], [3.0, self.corner(r, radius), 0.0, 0.0], tex);
    }
    /// Soft ellipse: `c` in the centre, `c2` at m1, alpha `a2` at m2, nothing at the edge.
    pub fn glow(&mut self, r: Rect, c: Rgba, c2: Rgba, m1: f32, m2: f32, a2: f32) {
        self.push(self.px(r), [a2 * self.alpha, 0.0, 0.0, 0.0], c, c2, [4.0, m1, m2, 0.0], 0);
    }
    /// Light inside a rounded body, rising from (gx, bottom). `rim` > 0 keeps only the edge.
    pub fn lit(&mut self, r: Rect, radius: f32, gx: f32, b: f32, up: f32, rim: f32, c: Rgba, c2: Rgba, m1: f32, m2: f32) {
        let s = self.s;
        self.push(self.px(r), [gx * s, b * s, up * s, rim * s], c, c2, [5.0, self.corner(r, radius), m1, m2], 0);
    }
    /// Glow around a rounded body, only outside, fading in between two heights (0 to 1).
    pub fn halo(&mut self, r: Rect, radius: f32, size: f32, c: Rgba, from: f32, to: f32) {
        let s = self.s;
        self.push(self.px(r), [from, to, 0.0, 0.0], c, [0.0; 4], [6.0, self.corner(r, radius), size * s, size * 1.6 * s], 0);
    }
    /// A box that turns from `c` on the left into `c2` on the right. The higher `bend`, the later.
    pub fn fill(&mut self, r: Rect, radius: f32, c: Rgba, c2: Rgba, bend: f32) {
        self.push(self.px(r), [0.0; 4], c, c2, [8.0, self.corner(r, radius), bend, 0.0], 0);
    }
    /// All shades of one hue: from grey to full from left to right, and down to black. Without a hue: all of those.
    pub fn shades(&mut self, r: Rect, radius: f32, hue: Option<f32>) {
        self.push(self.px(r), [hue.unwrap_or(0.0), 0.0, 0.0, 0.0], [1.0; 4], [0.0; 4], [11.0, self.corner(r, radius), hue.is_none() as u8 as f32, 0.0], 0);
    }
    pub fn cut(&mut self, blur: f32) {
        self.cuts.push((self.quads.len(), blur));
    }
    /// A plate of glass. `tint` darkens or colours it by its alpha, `bend` is how far its edge moves what lies behind.
    pub fn glass(&mut self, r: Rect, radius: f32, tint: Rgba, shine: Rgba, bend: f32, light: f32) {
        let (s, a) = (self.s, self.alpha);
        // The tint is no opacity: a plate that fades in keeps it.
        self.alpha = 1.0;
        let edge = 9.0 + 15.0 * (bend / 60.0).min(1.0);
        let n = self.quads.len();
        self.push(self.px(r), [bend * s, edge * s, light, 0.0], tint, [shine[0], shine[1], shine[2], a.max(0.002)], [9.0, self.corner(r, radius), 0.0, 0.0], 0);
        self.alpha = a;
        debug_assert!(self.quads.len() == n + 1);
    }
    /// The picture behind everything. `colour` is how colourful it is: 0 grey, 1 as it is.
    pub fn wall(&mut self, r: Rect, tex: u64, a: f32, colour: f32) {
        self.push(self.px(r), [0.0, 0.0, 1.0, 1.0], [1.0, 1.0, 1.0, a], [0.0; 4], [12.0, colour, 0.0, 0.0], tex);
    }
    /// The light behind all glass: `c` in its glow, `c2` on its sharp edge, and how far the mouse has moved it. It lies
    /// over what was painted before as far as `back` lets that through.
    pub fn backdrop(&mut self, r: Rect, back: Rgba, c: Rgba, c2: Rgba, time: f32, by: (f32, f32)) {
        self.push(self.px(r), back, c, c2, [10.0, time, by.0 * self.s, by.1 * self.s], 0);
    }
    pub fn ring(&mut self, r: Rect, w: f32, part: f32, c: Rgba, rest: Rgba) {
        self.push(self.px(r), [part, 0.0, 0.0, 0.0], c, rest, [7.0, 0.0, w * self.s, 0.0], 0);
    }
    /// A ring that turns: `c` at its tail, `c2` towards its white tip.
    pub fn spinner(&mut self, r: Rect, w: f32, turn: f32, c: Rgba, c2: Rgba) {
        self.push(self.px(r), [0.0, turn, 0.0, 0.0], c, c2, [7.0, 1.0, w * self.s, 0.0], 0);
    }
}

pub struct Gfx {
    gl: glow::Context,
    prog: glow::Program,
    vao: glow::VertexArray,
    vbo: glow::Buffer,
    atlas: glow::Texture,
    at: [Option<glow::UniformLocation>; 3],
    lens: Lens,
    pics: HashMap<u64, glow::Texture>,
    next: u64,
}

impl Gfx {
    pub fn new(gl: glow::Context) -> Result<Self, String> {
        unsafe {
            let es = gl.version().is_embedded;
            let head = if es { "#version 300 es\nprecision highp float;\nprecision highp int;\n" } else { "#version 330 core\n" };
            let prog = program(&gl, &format!("{head}bool q0(float k){{return k>5.5&&k<6.5;}}\n{VERT}"), &format!("{head}{FRAG}"))?;
            let vao = gl.create_vertex_array()?;
            let vbo = gl.create_buffer()?;
            gl.bind_vertex_array(Some(vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(vbo));
            for i in 0..7 {
                gl.enable_vertex_attrib_array(i);
                gl.vertex_attrib_divisor(i, 1);
            }
            let atlas = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(atlas));
            gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, ATLAS, ATLAS, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(None));
            for (k, v) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
            }
            gl.use_program(Some(prog));
            gl.uniform_1_i32(gl.get_uniform_location(prog, "atlas").as_ref(), 0);
            gl.uniform_1_i32(gl.get_uniform_location(prog, "pic").as_ref(), 1);
            gl.uniform_1_i32(gl.get_uniform_location(prog, "sharp").as_ref(), 2);
            gl.uniform_1_i32(gl.get_uniform_location(prog, "soft").as_ref(), 3);
            let at = ["screen", "glass", "unit"].map(|n| gl.get_uniform_location(prog, n));
            let lens = Lens::new(&gl, head)?;
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            Ok(Self { gl, prog, vao, vbo, atlas, at, lens, pics: HashMap::new(), next: 1 })
        }
    }
    pub fn upload_glyph(&self, x: i32, y: i32, w: i32, h: i32, rgba: &[u8]) {
        unsafe {
            self.gl.active_texture(glow::TEXTURE0);
            self.gl.bind_texture(glow::TEXTURE_2D, Some(self.atlas));
            self.gl.tex_sub_image_2d(glow::TEXTURE_2D, 0, x, y, w, h, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(rgba)));
        }
    }
    pub fn add_picture(&mut self, w: u32, h: u32, rgba: &[u8]) -> u64 {
        unsafe {
            let Ok(t) = self.gl.create_texture() else { return 0 };
            self.gl.active_texture(glow::TEXTURE1);
            self.gl.bind_texture(glow::TEXTURE_2D, Some(t));
            self.gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w as i32, h as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(rgba)));
            for (k, v) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR_MIPMAP_LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] {
                self.gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
            }
            self.gl.generate_mipmap(glow::TEXTURE_2D);
            self.next += 1;
            self.pics.insert(self.next, t);
            self.next
        }
    }
    /// A picture that is followed by the next one at once, into the same place. The first time that is a new one.
    pub fn film(&mut self, tex: u64, w: u32, h: u32, rgba: &[u8]) -> u64 {
        let tex = if self.pics.contains_key(&tex) { tex } else { self.add_picture(w, h, rgba) };
        unsafe {
            self.gl.active_texture(glow::TEXTURE1);
            self.gl.bind_texture(glow::TEXTURE_2D, self.pics.get(&tex).copied());
            self.gl.tex_image_2d(glow::TEXTURE_2D, 0, glow::RGBA8 as i32, w as i32, h as i32, 0, glow::RGBA, glow::UNSIGNED_BYTE, glow::PixelUnpackData::Slice(Some(rgba)));
            self.gl.tex_parameter_i32(glow::TEXTURE_2D, glow::TEXTURE_MIN_FILTER, glow::LINEAR as i32);
        }
        tex
    }
    pub fn forget(&mut self, tex: u64) {
        if let Some(t) = self.pics.remove(&tex) {
            unsafe { self.gl.delete_texture(t) };
        }
    }
    pub fn draw(&mut self, b: &Batch, w: u32, h: u32, back: Rgba, shine: Shine) {
        unsafe {
            if !b.cuts.is_empty() {
                self.lens.fit(&self.gl, w as i32, h as i32);
            }
            let gl = &self.gl;
            gl.viewport(0, 0, w as i32, h as i32);
            gl.clear_color(back[0], back[1], back[2], 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
            if b.quads.is_empty() {
                return;
            }
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            let raw = std::slice::from_raw_parts(b.quads.as_ptr() as *const u8, std::mem::size_of_val(b.quads.as_slice()));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, raw, glow::STREAM_DRAW);
            let ready = |soft: f32| {
                gl.use_program(Some(self.prog));
                gl.uniform_2_f32(self.at[0].as_ref(), w as f32, h as f32);
                gl.uniform_4_f32(self.at[1].as_ref(), shine.lamp.0 * b.s, shine.lamp.1 * b.s, shine.light, soft);
                gl.uniform_1_f32(self.at[2].as_ref(), b.s);
                gl.bind_vertex_array(Some(self.vao));
                gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
                gl.active_texture(glow::TEXTURE0);
                gl.bind_texture(glow::TEXTURE_2D, Some(self.atlas));
            };
            ready(0.0);
            let mut cuts = b.cuts.iter().peekable();
            for (i, &(tex, from)) in b.runs.iter().enumerate() {
                let to = b.runs.get(i + 1).map_or(b.quads.len(), |n| n.1);
                let mut from = from;
                while from < to {
                    if let Some(&&(_, blur)) = cuts.peek().filter(|c| c.0 <= from) {
                        cuts.next();
                        self.lens.look(gl, blur);
                        // Without any blur the copy itself is seen.
                        ready((blur * 12.0).min(1.0));
                    }
                    let end = cuts.peek().map_or(to, |c| c.0.min(to));
                    if end <= from {
                        continue;
                    }
                    gl.active_texture(glow::TEXTURE1);
                    gl.bind_texture(glow::TEXTURE_2D, self.pics.get(&tex).copied());
                    for a in 0..7 {
                        gl.vertex_attrib_pointer_f32(a, 4, glow::FLOAT, false, FLOATS * 4, (from as i32) * FLOATS * 4 + a as i32 * 16);
                    }
                    gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, (end - from) as i32);
                    from = end;
                }
            }
        }
    }
}

unsafe fn program(gl: &glow::Context, vert: &str, frag: &str) -> Result<glow::Program, String> {
    let prog = gl.create_program()?;
    for (kind, src) in [(glow::VERTEX_SHADER, vert), (glow::FRAGMENT_SHADER, frag)] {
        let sh = gl.create_shader(kind)?;
        gl.shader_source(sh, src);
        gl.compile_shader(sh);
        if !gl.get_shader_compile_status(sh) {
            return Err(gl.get_shader_info_log(sh));
        }
        gl.attach_shader(prog, sh);
        gl.delete_shader(sh);
    }
    gl.link_program(prog);
    if gl.get_program_link_status(prog) { Ok(prog) } else { Err(gl.get_program_info_log(prog)) }
}

/// What glass looks through: a copy of what is painted so far, and a blurred one.
struct Lens {
    prog: glow::Program,
    step: Option<glow::UniformLocation>,
    vao: glow::VertexArray,
    frame: glow::Framebuffer,
    /// The copy, then half, a quarter and an eighth of its size.
    levels: Vec<glow::Texture>,
    size: (i32, i32),
}

impl Lens {
    unsafe fn new(gl: &glow::Context, head: &str) -> Result<Self, String> {
        let prog = program(gl, &format!("{head}{WHOLE}"), &format!("{head}{BLUR}"))?;
        Ok(Self { step: gl.get_uniform_location(prog, "step"), prog, vao: gl.create_vertex_array()?, frame: gl.create_framebuffer()?, levels: vec![], size: (0, 0) })
    }
    fn part(&self, i: usize) -> (i32, i32) {
        ((self.size.0 >> i).max(1), (self.size.1 >> i).max(1))
    }
    unsafe fn fit(&mut self, gl: &glow::Context, w: i32, h: i32) {
        if self.size == (w, h) {
            return;
        }
        self.size = (w, h);
        for t in self.levels.drain(..) {
            gl.delete_texture(t);
        }
        gl.active_texture(glow::TEXTURE2);
        for i in 0..4 {
            let Ok(t) = gl.create_texture() else { return };
            let (w, h) = self.part(i);
            gl.bind_texture(glow::TEXTURE_2D, Some(t));
            // The blurred ones keep more tones, so that dark light does not turn into stripes.
            let (inner, outer, kind) = if i == 0 { (glow::RGB8, glow::RGB, glow::UNSIGNED_BYTE) } else { (glow::RGB10_A2, glow::RGBA, glow::UNSIGNED_INT_2_10_10_10_REV) };
            gl.tex_image_2d(glow::TEXTURE_2D, 0, inner as i32, w, h, 0, outer, kind, glow::PixelUnpackData::Slice(None));
            for (k, v) in [(glow::TEXTURE_MIN_FILTER, glow::LINEAR), (glow::TEXTURE_MAG_FILTER, glow::LINEAR), (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE), (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE)] {
                gl.tex_parameter_i32(glow::TEXTURE_2D, k, v as i32);
            }
            self.levels.push(t);
        }
    }
    /// Takes over what is painted so far.
    unsafe fn look(&self, gl: &glow::Context, blur: f32) {
        if self.levels.len() < 4 {
            return;
        }
        gl.active_texture(glow::TEXTURE2);
        gl.bind_texture(glow::TEXTURE_2D, Some(self.levels[0]));
        gl.copy_tex_sub_image_2d(glow::TEXTURE_2D, 0, 0, 0, 0, 0, self.size.0, self.size.1);
        gl.disable(glow::BLEND);
        gl.use_program(Some(self.prog));
        gl.bind_vertex_array(Some(self.vao));
        gl.active_texture(glow::TEXTURE3);
        gl.uniform_1_i32(gl.get_uniform_location(self.prog, "src").as_ref(), 3);
        gl.bind_framebuffer(glow::FRAMEBUFFER, Some(self.frame));
        // Every step down doubles the blur, and the taps lie further apart in between.
        let far = 16.0 * blur.clamp(0.0, 1.0);
        let (way, wide): (&[(usize, usize)], f32) = if far < 4.0 { (&[(0, 1)], far / 2.0) } else if far < 8.0 { (&[(0, 1), (1, 2), (2, 1)], far / 4.0) } else { (&[(0, 1), (1, 2), (2, 3), (3, 2), (2, 1)], far / 8.0) };
        for &(from, to) in way {
            let ((fw, fh), (tw, th)) = (self.part(from), self.part(to));
            gl.framebuffer_texture_2d(glow::FRAMEBUFFER, glow::COLOR_ATTACHMENT0, glow::TEXTURE_2D, Some(self.levels[to]), 0);
            gl.viewport(0, 0, tw, th);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.levels[from]));
            gl.uniform_3_f32(self.step.as_ref(), wide / fw as f32, wide / fh as f32, (from > to) as u8 as f32);
            gl.draw_arrays(glow::TRIANGLES, 0, 3);
        }
        gl.bind_framebuffer(glow::FRAMEBUFFER, None);
        gl.viewport(0, 0, self.size.0, self.size.1);
        gl.bind_texture(glow::TEXTURE_2D, Some(self.levels[1]));
        gl.enable(glow::BLEND);
    }
}
