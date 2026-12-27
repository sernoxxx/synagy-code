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
  else if(kind==6){ float d=box(a,h,q.y); float g=d<=0.0?0.0:exp(-d/q.z*2.2)*(1.0-smoothstep(q.w*0.7,q.w,d)); float v=smoothstep(u.x,u.y,(p.y-r.y)/r.w); o=vec4(c.rgb,1.0)*c.a*g*v; }
  else if(kind==7){ float l=length(a), R=h.x; float m=clamp(R-l+0.5,0.0,1.0)*clamp(l-(R-q.z)+0.5,0.0,1.0); float w=fract(atan(a.x,-a.y)/6.2831853-u.y+1.0);
    if(q.y<0.5){ vec4 x=w<u.x? c : c2; o=vec4(x.rgb,1.0)*x.a*m; }
    else { vec3 z=mix(c.rgb,mix(c2.rgb,vec3(1.0),smoothstep(0.88,0.98,w)),smoothstep(0.6,0.88,w)); float g=mix(0.1,1.0,smoothstep(0.3,0.62,w))*(w>0.99?(1.0-w)*100.0:1.0); o=vec4(z,1.0)*max(g,0.1)*c.a*m; } }
  else if(kind==8){ float d=box(a,h,min(q.y,min(h.x,h.y))); vec4 x=mix(c,c2,pow(clamp(t.x,0.0,1.0),q.z)); o=vec4(x.rgb,1.0)*x.a*clamp(0.5-d,0.0,1.0); }
  if(f.y>f.x) o*=smoothstep(f.x,f.y,p.y);
  if(f.w>f.z) o*=1.0-smoothstep(f.z,f.w,p.y);
}"#;

/// Collects quads for one frame. Coordinates are logical pixels; `s` turns them into real ones.
pub struct Batch {
    quads: Vec<Quad>,
    runs: Vec<(u64, usize)>,
    pub s: f32,
    pub clip: Rect,
    /// Soft edges in y: invisible at .0, full at .1, full until .2, invisible at .3.
    pub soft: [f32; 4],
    /// Opacity of everything that follows.
    pub alpha: f32,
}

impl Batch {
    pub fn new() -> Self {
        Self { quads: Vec::with_capacity(8192), runs: vec![], s: 1.0, clip: Rect::default(), soft: [0.0; 4], alpha: 1.0 }
    }
    pub fn start(&mut self, w: f32, h: f32, s: f32) {
        self.quads.clear();
        self.runs.clear();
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
    pub fn boxed(&mut self, r: Rect, radius: f32, c: Rgba) {
        self.framed(r, radius, c, [0.0; 4], 0.0);
    }
    pub fn framed(&mut self, r: Rect, radius: f32, c: Rgba, line: Rgba, w: f32) {
        self.push(self.px(r), [0.0; 4], c, line, [0.0, radius * self.s, w * self.s, 0.0], 0);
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
        self.push(self.px(r), uv, [1.0, 1.0, 1.0, a], [0.0; 4], [3.0, radius * self.s, 0.0, 0.0], tex);
    }
    /// Soft ellipse: `c` in the centre, `c2` at m1, alpha `a2` at m2, nothing at the edge.
    pub fn glow(&mut self, r: Rect, c: Rgba, c2: Rgba, m1: f32, m2: f32, a2: f32) {
        self.push(self.px(r), [a2 * self.alpha, 0.0, 0.0, 0.0], c, c2, [4.0, m1, m2, 0.0], 0);
    }
    /// Light inside a rounded body, rising from (gx, bottom). `rim` > 0 keeps only the edge.
    pub fn lit(&mut self, r: Rect, radius: f32, gx: f32, b: f32, up: f32, rim: f32, c: Rgba, c2: Rgba, m1: f32, m2: f32) {
        let s = self.s;
        self.push(self.px(r), [gx * s, b * s, up * s, rim * s], c, c2, [5.0, radius * s, m1, m2], 0);
    }
    /// Glow around a rounded body, only outside, fading in between two heights (0 to 1).
    pub fn halo(&mut self, r: Rect, radius: f32, size: f32, c: Rgba, from: f32, to: f32) {
        let s = self.s;
        self.push(self.px(r), [from, to, 0.0, 0.0], c, [0.0; 4], [6.0, radius * s, size * s, size * 1.6 * s], 0);
    }
    /// A box that turns from `c` on the left into `c2` on the right. The higher `bend`, the later.
    pub fn fill(&mut self, r: Rect, radius: f32, c: Rgba, c2: Rgba, bend: f32) {
        self.push(self.px(r), [0.0; 4], c, c2, [8.0, radius * self.s, bend, 0.0], 0);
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
    screen: Option<glow::UniformLocation>,
    pics: HashMap<u64, glow::Texture>,
    next: u64,
}

impl Gfx {
    pub fn new(gl: glow::Context) -> Result<Self, String> {
        unsafe {
            let es = gl.version().is_embedded;
            let head = if es { "#version 300 es\nprecision highp float;\nprecision highp int;\n" } else { "#version 330 core\n" };
            let prog = gl.create_program()?;
            for (kind, src) in [
                (glow::VERTEX_SHADER, format!("{head}bool q0(float k){{return k>5.5&&k<6.5;}}\n{VERT}")),
                (glow::FRAGMENT_SHADER, format!("{head}{FRAG}")),
            ] {
                let sh = gl.create_shader(kind)?;
                gl.shader_source(sh, &src);
                gl.compile_shader(sh);
                if !gl.get_shader_compile_status(sh) {
                    return Err(gl.get_shader_info_log(sh));
                }
                gl.attach_shader(prog, sh);
                gl.delete_shader(sh);
            }
            gl.link_program(prog);
            if !gl.get_program_link_status(prog) {
                return Err(gl.get_program_info_log(prog));
            }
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
            let screen = gl.get_uniform_location(prog, "screen");
            gl.enable(glow::BLEND);
            gl.blend_func(glow::ONE, glow::ONE_MINUS_SRC_ALPHA);
            Ok(Self { gl, prog, vao, vbo, atlas, screen, pics: HashMap::new(), next: 1 })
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
    pub fn draw(&self, b: &Batch, w: u32, h: u32, back: Rgba) {
        unsafe {
            let gl = &self.gl;
            gl.viewport(0, 0, w as i32, h as i32);
            gl.clear_color(back[0], back[1], back[2], 1.0);
            gl.clear(glow::COLOR_BUFFER_BIT);
            if b.quads.is_empty() {
                return;
            }
            gl.use_program(Some(self.prog));
            gl.uniform_2_f32(self.screen.as_ref(), w as f32, h as f32);
            gl.bind_vertex_array(Some(self.vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.vbo));
            let raw = std::slice::from_raw_parts(b.quads.as_ptr() as *const u8, std::mem::size_of_val(b.quads.as_slice()));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, raw, glow::STREAM_DRAW);
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(self.atlas));
            for (i, &(tex, from)) in b.runs.iter().enumerate() {
                let to = b.runs.get(i + 1).map_or(b.quads.len(), |n| n.1);
                gl.active_texture(glow::TEXTURE1);
                gl.bind_texture(glow::TEXTURE_2D, self.pics.get(&tex).copied());
                for a in 0..7 {
                    gl.vertex_attrib_pointer_f32(a, 4, glow::FLOAT, false, FLOATS * 4, (from as i32) * FLOATS * 4 + a as i32 * 16);
                }
                gl.draw_arrays_instanced(glow::TRIANGLE_STRIP, 0, 4, (to - from) as i32);
            }
        }
    }
}
