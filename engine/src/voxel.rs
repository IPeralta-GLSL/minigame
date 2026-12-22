use crate::mesh::Mesh;
use crate::renderer::compile_shader;
use nalgebra::{Matrix4, Vector3};
use wasm_bindgen::JsValue;
use web_sys::{
    WebGl2RenderingContext as Gl, WebGlBuffer, WebGlProgram, WebGlTexture, WebGlUniformLocation,
    WebGlVertexArrayObject,
};

pub struct FrameEnv<'a> {
    pub view: &'a Matrix4<f32>,
    pub projection: &'a Matrix4<f32>,
    pub camera_pos: Vector3<f32>,
    pub sun_dir: Vector3<f32>,
}

pub struct BlockMesh {
    gl: Gl,
    vao: WebGlVertexArrayObject,
    vertex_buffer: WebGlBuffer,
    index_buffer: WebGlBuffer,
    index_count: i32,
}

impl Drop for BlockMesh {
    fn drop(&mut self) {
        self.gl.delete_vertex_array(Some(&self.vao));
        self.gl.delete_buffer(Some(&self.vertex_buffer));
        self.gl.delete_buffer(Some(&self.index_buffer));
    }
}

const SKY_VS: &str = r#"#version 300 es
out vec2 vNdc;
void main() {
    vec2 p = vec2(float((gl_VertexID << 1) & 2), float(gl_VertexID & 2));
    vNdc = p * 2.0 - 1.0;
    gl_Position = vec4(vNdc, 1.0, 1.0);
}
"#;

const SKY_FS: &str = r#"#version 300 es
precision highp float;
in vec2 vNdc;
uniform mat4 uInvViewProj;
uniform vec3 uSunDir;
out vec4 fragColor;

vec3 skyBase(vec3 dir, vec3 sunDir) {
    float day = smoothstep(-0.1, 0.25, sunDir.y);
    float dusk = 1.0 - smoothstep(0.0, 0.35, abs(sunDir.y));
    vec3 zen = mix(vec3(0.01, 0.015, 0.04), vec3(0.32, 0.55, 0.95), day);
    vec3 hor = mix(vec3(0.05, 0.07, 0.14), vec3(0.70, 0.83, 1.00), day);
    vec3 col = mix(hor, zen, smoothstep(0.0, 0.65, dir.y));
    float side = max(dot(dir, sunDir), 0.0);
    col = mix(col, vec3(0.98, 0.55, 0.25), dusk * side * (1.0 - smoothstep(0.0, 0.45, dir.y)) * 0.75);
    return col;
}

float hash3(vec3 p) {
    p = fract(p * 0.3183099 + vec3(0.71, 0.113, 0.419));
    p *= 17.0;
    return fract(p.x * p.y * p.z * (p.x + p.y + p.z));
}

void main() {
    vec4 wp = uInvViewProj * vec4(vNdc, 1.0, 1.0);
    vec3 dir = normalize(wp.xyz / wp.w);
    vec3 col = skyBase(dir, uSunDir);
    float day = smoothstep(-0.1, 0.25, uSunDir.y);
    if (dir.y > 0.0) {
        vec3 q = normalize(dir) * 160.0;
        float h = hash3(floor(q));
        float star = step(0.994, h);
        float tw = 0.6 + 0.4 * sin(h * 50.0 + dir.x * 20.0);
        col += vec3(star * tw) * (1.0 - day);
    }
    fragColor = vec4(col, 1.0);
}
"#;

const BODY_VS: &str = r#"#version 300 es
uniform mat4 uViewNoTrans;
uniform mat4 uProjection;
uniform vec3 uDir;
uniform float uSize;
out vec2 vUv;
void main() {
    vec2 c = vec2(float(gl_VertexID & 1), float((gl_VertexID >> 1) & 1)) * 2.0 - 1.0;
    vec3 center = (uViewNoTrans * vec4(uDir * 100.0, 1.0)).xyz;
    vec3 pv = center + vec3(c.x, c.y, 0.0) * uSize;
    gl_Position = uProjection * vec4(pv, 1.0);
    vUv = c * 0.5 + 0.5;
}
"#;

const BODY_FS: &str = r#"#version 300 es
precision highp float;
in vec2 vUv;
uniform sampler2D uTexture;
uniform vec4 uColor;
uniform float uAlpha;
uniform int uHalo;
out vec4 fragColor;
void main() {
    if (uHalo == 1) {
        float d = length(vUv - 0.5) * 2.0;
        float a = 1.0 - smoothstep(0.0, 1.0, d);
        a = a * a;
        fragColor = vec4(uColor.rgb, a * uColor.a * uAlpha);
    } else {
        vec4 t = texture(uTexture, vUv);
        if (t.a < 0.01) discard;
        fragColor = vec4(t.rgb, t.a * uAlpha);
    }
}
"#;

const BLOCK_VS: &str = r#"#version 300 es
in vec3 aPosition;
in vec2 aTexCoord;
in vec3 aNormal;
in vec3 aInstPos;
in float aShadow;
in float aAo0;
in float aAo1;
uniform mat4 uProjection;
uniform mat4 uView;
out vec3 vWorldPos;
out vec2 vUv;
flat out vec3 vNormal;
flat out float vShadow;
flat out vec4 vAo;

float aoVal(int v) {
    return v == 0 ? 0.5 : v == 1 ? 0.65 : v == 2 ? 0.8 : 1.0;
}

void main() {
    vec3 world = aInstPos + aPosition;
    vWorldPos = world;
    vUv = aTexCoord;
    vNormal = aNormal;
    vShadow = aShadow;
    vec3 n = normalize(aNormal);
    int face = n.x > 0.5 ? 0 : n.x < -0.5 ? 1 : n.y > 0.5 ? 2 : n.y < -0.5 ? 3 : n.z > 0.5 ? 4 : 5;
    float packed = face < 3 ? aAo0 : aAo1;
    int pi = int(packed + 0.5);
    int slot = face < 3 ? face : face - 3;
    int baseBit = slot * 8;
    vAo = vec4(
        aoVal((pi >> baseBit) & 3),
        aoVal((pi >> (baseBit + 2)) & 3),
        aoVal((pi >> (baseBit + 4)) & 3),
        aoVal((pi >> (baseBit + 6)) & 3)
    );
    gl_Position = uProjection * uView * vec4(world, 1.0);
}
"#;

const BLOCK_FS: &str = r#"#version 300 es
precision highp float;
flat in vec3 vNormal;
in vec2 vUv;
in vec3 vWorldPos;
flat in float vShadow;
flat in vec4 vAo;
uniform sampler2D uTexture;
uniform float uAlpha;
uniform float uSunHeight;
uniform vec3 uCameraPos;
uniform vec3 uSunDir;
out vec4 fragColor;

vec3 skyBase(vec3 dir, vec3 sunDir) {
    float day = smoothstep(-0.1, 0.25, sunDir.y);
    float dusk = 1.0 - smoothstep(0.0, 0.35, abs(sunDir.y));
    vec3 zen = mix(vec3(0.01, 0.015, 0.04), vec3(0.32, 0.55, 0.95), day);
    vec3 hor = mix(vec3(0.05, 0.07, 0.14), vec3(0.70, 0.83, 1.00), day);
    vec3 col = mix(hor, zen, smoothstep(0.0, 0.65, dir.y));
    float side = max(dot(dir, sunDir), 0.0);
    col = mix(col, vec3(0.98, 0.55, 0.25), dusk * side * (1.0 - smoothstep(0.0, 0.45, dir.y)) * 0.75);
    return col;
}

void main() {
    vec4 tex = texture(uTexture, vUv);
    if (tex.a < 0.1) discard;
    vec3 n = normalize(vNormal);
    float faceShade = n.y > 0.5 ? 1.0 : n.y < -0.5 ? 0.5 : abs(n.x) > 0.5 ? 0.8 : 0.65;
    float day = smoothstep(-0.1, 0.25, uSunHeight);
    vec3 light = mix(vec3(0.12, 0.14, 0.24), vec3(0.6 + 0.4 * vShadow), day);
    float ao = mix(mix(vAo.x, vAo.y, vUv.x), mix(vAo.z, vAo.w, vUv.x), vUv.y);
    vec3 color = tex.rgb * faceShade * light * ao;
    vec3 toFrag = vWorldPos - uCameraPos;
    float f = smoothstep(40.0, 64.0, length(toFrag.xz));
    vec3 dir = normalize(toFrag);
    dir.y = max(dir.y, 0.0);
    color = mix(color, skyBase(normalize(dir), uSunDir), f);
    fragColor = vec4(color, tex.a * uAlpha);
}
"#;

const CLOUD_VS: &str = r#"#version 300 es
in vec3 aPosition;
in float aShadow;
uniform mat4 uProjection;
uniform mat4 uView;
uniform vec3 uShift;
out vec3 vWorldPos;
flat out float vShadow;
void main() {
    vec3 world = aPosition + uShift;
    vWorldPos = world;
    vShadow = aShadow;
    gl_Position = uProjection * uView * vec4(world, 1.0);
}
"#;

const CLOUD_FS: &str = r#"#version 300 es
precision highp float;
in vec3 vWorldPos;
flat in float vShadow;
uniform vec3 uCameraPos;
uniform vec3 uSunDir;
out vec4 fragColor;

vec3 skyBase(vec3 dir, vec3 sunDir) {
    float day = smoothstep(-0.1, 0.25, sunDir.y);
    float dusk = 1.0 - smoothstep(0.0, 0.35, abs(sunDir.y));
    vec3 zen = mix(vec3(0.01, 0.015, 0.04), vec3(0.32, 0.55, 0.95), day);
    vec3 hor = mix(vec3(0.05, 0.07, 0.14), vec3(0.70, 0.83, 1.00), day);
    vec3 col = mix(hor, zen, smoothstep(0.0, 0.65, dir.y));
    float side = max(dot(dir, sunDir), 0.0);
    col = mix(col, vec3(0.98, 0.55, 0.25), dusk * side * (1.0 - smoothstep(0.0, 0.45, dir.y)) * 0.75);
    return col;
}

void main() {
    float day = smoothstep(-0.1, 0.25, uSunDir.y);
    float dusk = 1.0 - smoothstep(0.0, 0.35, abs(uSunDir.y));
    vec3 base = mix(vec3(0.08, 0.09, 0.15), vec3(1.0), day);
    base = mix(base, vec3(0.98, 0.55, 0.25), dusk * 0.35);
    vec3 color = base * vShadow;
    vec3 toFrag = vWorldPos - uCameraPos;
    float f = smoothstep(128.0, 256.0, length(toFrag.xz));
    vec3 dir = normalize(toFrag);
    dir.y = max(dir.y, 0.0);
    color = mix(color, skyBase(normalize(dir), uSunDir), f);
    fragColor = vec4(color, 0.8);
}
"#;

fn create_program(gl: &Gl, vs: &str, fs: &str) -> Result<WebGlProgram, JsValue> {
    let v = compile_shader(gl, Gl::VERTEX_SHADER, vs)?;
    let f = compile_shader(gl, Gl::FRAGMENT_SHADER, fs)?;
    let program = gl.create_program().ok_or("Unable to create program")?;
    gl.attach_shader(&program, &v);
    gl.attach_shader(&program, &f);
    gl.link_program(&program);
    if gl.get_program_parameter(&program, Gl::LINK_STATUS).as_bool().unwrap_or(false) {
        Ok(program)
    } else {
        Err(JsValue::from_str(&gl.get_program_info_log(&program).unwrap_or_default()))
    }
}

fn loc(gl: &Gl, program: &WebGlProgram, name: &str) -> Result<WebGlUniformLocation, JsValue> {
    gl.get_uniform_location(program, name)
        .ok_or_else(|| JsValue::from_str(&format!("Missing uniform {}", name)))
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub struct VoxelPipeline {
    gl: Gl,
    sky_program: WebGlProgram,
    sky_u_inv_vp: WebGlUniformLocation,
    sky_u_sun_dir: WebGlUniformLocation,
    body_program: WebGlProgram,
    body_u_view: WebGlUniformLocation,
    body_u_proj: WebGlUniformLocation,
    body_u_dir: WebGlUniformLocation,
    body_u_size: WebGlUniformLocation,
    body_u_tex: WebGlUniformLocation,
    body_u_color: WebGlUniformLocation,
    body_u_alpha: WebGlUniformLocation,
    body_u_halo: WebGlUniformLocation,
    block_program: WebGlProgram,
    block_u_proj: WebGlUniformLocation,
    block_u_view: WebGlUniformLocation,
    block_u_cam: WebGlUniformLocation,
    block_u_sun_dir: WebGlUniformLocation,
    block_u_sun_height: WebGlUniformLocation,
    block_u_tex: WebGlUniformLocation,
    block_u_alpha: WebGlUniformLocation,
    block_a_pos: i32,
    block_a_uv: i32,
    block_a_normal: i32,
    block_a_inst_pos: i32,
    block_a_shadow: i32,
    block_a_ao0: i32,
    block_a_ao1: i32,
    block_instance_buffer: WebGlBuffer,
    cloud_program: WebGlProgram,
    cloud_u_proj: WebGlUniformLocation,
    cloud_u_view: WebGlUniformLocation,
    cloud_u_shift: WebGlUniformLocation,
    cloud_u_cam: WebGlUniformLocation,
    cloud_u_sun_dir: WebGlUniformLocation,
    cloud_a_pos: i32,
    cloud_a_shadow: i32,
    cloud_vao: Option<WebGlVertexArrayObject>,
    cloud_vbo: WebGlBuffer,
    cloud_vertex_count: i32,
    sky_vao: Option<WebGlVertexArrayObject>,
}

impl VoxelPipeline {
    pub fn new(gl: Gl) -> Result<Self, JsValue> {
        let sky_program = create_program(&gl, SKY_VS, SKY_FS)?;
        let sky_u_inv_vp = loc(&gl, &sky_program, "uInvViewProj")?;
        let sky_u_sun_dir = loc(&gl, &sky_program, "uSunDir")?;

        let body_program = create_program(&gl, BODY_VS, BODY_FS)?;
        let body_u_view = loc(&gl, &body_program, "uViewNoTrans")?;
        let body_u_proj = loc(&gl, &body_program, "uProjection")?;
        let body_u_dir = loc(&gl, &body_program, "uDir")?;
        let body_u_size = loc(&gl, &body_program, "uSize")?;
        let body_u_tex = loc(&gl, &body_program, "uTexture")?;
        let body_u_color = loc(&gl, &body_program, "uColor")?;
        let body_u_alpha = loc(&gl, &body_program, "uAlpha")?;
        let body_u_halo = loc(&gl, &body_program, "uHalo")?;

        let block_program = create_program(&gl, BLOCK_VS, BLOCK_FS)?;
        let block_u_proj = loc(&gl, &block_program, "uProjection")?;
        let block_u_view = loc(&gl, &block_program, "uView")?;
        let block_u_cam = loc(&gl, &block_program, "uCameraPos")?;
        let block_u_sun_dir = loc(&gl, &block_program, "uSunDir")?;
        let block_u_sun_height = loc(&gl, &block_program, "uSunHeight")?;
        let block_u_tex = loc(&gl, &block_program, "uTexture")?;
        let block_u_alpha = loc(&gl, &block_program, "uAlpha")?;
        let block_a_pos = gl.get_attrib_location(&block_program, "aPosition");
        let block_a_uv = gl.get_attrib_location(&block_program, "aTexCoord");
        let block_a_normal = gl.get_attrib_location(&block_program, "aNormal");
        let block_a_inst_pos = gl.get_attrib_location(&block_program, "aInstPos");
        let block_a_shadow = gl.get_attrib_location(&block_program, "aShadow");
        let block_a_ao0 = gl.get_attrib_location(&block_program, "aAo0");
        let block_a_ao1 = gl.get_attrib_location(&block_program, "aAo1");

        let block_instance_buffer = gl.create_buffer().ok_or("Failed to create instance buffer")?;

        let cloud_program = create_program(&gl, CLOUD_VS, CLOUD_FS)?;
        let cloud_u_proj = loc(&gl, &cloud_program, "uProjection")?;
        let cloud_u_view = loc(&gl, &cloud_program, "uView")?;
        let cloud_u_shift = loc(&gl, &cloud_program, "uShift")?;
        let cloud_u_cam = loc(&gl, &cloud_program, "uCameraPos")?;
        let cloud_u_sun_dir = loc(&gl, &cloud_program, "uSunDir")?;
        let cloud_a_pos = gl.get_attrib_location(&cloud_program, "aPosition");
        let cloud_a_shadow = gl.get_attrib_location(&cloud_program, "aShadow");

        let cloud_vao = gl.create_vertex_array();
        let cloud_vbo = gl.create_buffer().ok_or("Failed to create cloud buffer")?;
        let sky_vao = gl.create_vertex_array();

        Ok(Self {
            gl,
            sky_program,
            sky_u_inv_vp,
            sky_u_sun_dir,
            body_program,
            body_u_view,
            body_u_proj,
            body_u_dir,
            body_u_size,
            body_u_tex,
            body_u_color,
            body_u_alpha,
            body_u_halo,
            block_program,
            block_u_proj,
            block_u_view,
            block_u_cam,
            block_u_sun_dir,
            block_u_sun_height,
            block_u_tex,
            block_u_alpha,
            block_a_pos,
            block_a_uv,
            block_a_normal,
            block_a_inst_pos,
            block_a_shadow,
            block_a_ao0,
            block_a_ao1,
            block_instance_buffer,
            cloud_program,
            cloud_u_proj,
            cloud_u_view,
            cloud_u_shift,
            cloud_u_cam,
            cloud_u_sun_dir,
            cloud_a_pos,
            cloud_a_shadow,
            cloud_vao,
            cloud_vbo,
            cloud_vertex_count: 0,
            sky_vao,
        })
    }

    pub fn create_block_mesh(&self, mesh: &Mesh) -> BlockMesh {
        let gl = &self.gl;
        let vao = gl.create_vertex_array().expect("Failed to create VAO");
        gl.bind_vertex_array(Some(&vao));

        let vertex_buffer = gl.create_buffer().expect("Failed to create vertex buffer");
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&vertex_buffer));
        unsafe {
            let arr = js_sys::Float32Array::view(&mesh.vertices);
            gl.buffer_data_with_array_buffer_view(Gl::ARRAY_BUFFER, &arr, Gl::STATIC_DRAW);
        }

        let index_buffer = gl.create_buffer().expect("Failed to create index buffer");
        gl.bind_buffer(Gl::ELEMENT_ARRAY_BUFFER, Some(&index_buffer));
        unsafe {
            let arr = js_sys::Uint16Array::view(&mesh.indices);
            gl.buffer_data_with_array_buffer_view(Gl::ELEMENT_ARRAY_BUFFER, &arr, Gl::STATIC_DRAW);
        }

        if self.block_a_pos != -1 {
            gl.vertex_attrib_pointer_with_i32(self.block_a_pos as u32, 3, Gl::FLOAT, false, 44, 0);
            gl.enable_vertex_attrib_array(self.block_a_pos as u32);
        }
        if self.block_a_uv != -1 {
            gl.vertex_attrib_pointer_with_i32(self.block_a_uv as u32, 2, Gl::FLOAT, false, 44, 24);
            gl.enable_vertex_attrib_array(self.block_a_uv as u32);
        }
        if self.block_a_normal != -1 {
            gl.vertex_attrib_pointer_with_i32(self.block_a_normal as u32, 3, Gl::FLOAT, false, 44, 32);
            gl.enable_vertex_attrib_array(self.block_a_normal as u32);
        }

        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&self.block_instance_buffer));
        let attrs = [
            (self.block_a_inst_pos, 3, 0),
            (self.block_a_shadow, 1, 12),
            (self.block_a_ao0, 1, 16),
            (self.block_a_ao1, 1, 20),
        ];
        for (a, size, offset) in attrs {
            if a != -1 {
                gl.vertex_attrib_pointer_with_i32(a as u32, size, Gl::FLOAT, false, 24, offset);
                gl.enable_vertex_attrib_array(a as u32);
                gl.vertex_attrib_divisor(a as u32, 1);
            }
        }

        gl.bind_vertex_array(None);

        BlockMesh {
            gl: gl.clone(),
            vao,
            vertex_buffer,
            index_buffer,
            index_count: mesh.indices.len() as i32,
        }
    }

    pub fn upload_clouds(&mut self, vertices: &[f32]) {
        let gl = &self.gl;
        if let Some(vao) = &self.cloud_vao {
            gl.bind_vertex_array(Some(vao));
        }
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&self.cloud_vbo));
        unsafe {
            let arr = js_sys::Float32Array::view(vertices);
            gl.buffer_data_with_array_buffer_view(Gl::ARRAY_BUFFER, &arr, Gl::STATIC_DRAW);
        }
        if self.cloud_a_pos != -1 {
            gl.vertex_attrib_pointer_with_i32(self.cloud_a_pos as u32, 3, Gl::FLOAT, false, 16, 0);
            gl.enable_vertex_attrib_array(self.cloud_a_pos as u32);
        }
        if self.cloud_a_shadow != -1 {
            gl.vertex_attrib_pointer_with_i32(self.cloud_a_shadow as u32, 1, Gl::FLOAT, false, 16, 12);
            gl.enable_vertex_attrib_array(self.cloud_a_shadow as u32);
        }
        gl.bind_vertex_array(None);
        self.cloud_vertex_count = (vertices.len() / 4) as i32;
    }

    pub fn begin_frame(&self) {
        let gl = &self.gl;
        gl.bind_vertex_array(None);
        gl.enable(Gl::DEPTH_TEST);
        gl.depth_func(Gl::LESS);
        gl.depth_mask(true);
        gl.color_mask(true, true, true, true);
        gl.disable(Gl::BLEND);
        gl.enable(Gl::CULL_FACE);
        gl.cull_face(Gl::BACK);
        gl.clear_color(0.0, 0.0, 0.0, 1.0);
        gl.clear(Gl::COLOR_BUFFER_BIT | Gl::DEPTH_BUFFER_BIT);
    }

    pub fn draw_sky(&self, env: &FrameEnv) {
        let gl = &self.gl;
        let mut view_no_trans = *env.view;
        view_no_trans[(0, 3)] = 0.0;
        view_no_trans[(1, 3)] = 0.0;
        view_no_trans[(2, 3)] = 0.0;
        let vp = *env.projection * view_no_trans;
        let inv = vp.try_inverse().unwrap_or_else(Matrix4::identity);

        gl.use_program(Some(&self.sky_program));
        gl.disable(Gl::DEPTH_TEST);
        gl.depth_mask(false);
        gl.disable(Gl::CULL_FACE);
        gl.disable(Gl::BLEND);
        gl.uniform_matrix4fv_with_f32_array(Some(&self.sky_u_inv_vp), false, inv.as_slice());
        gl.uniform3f(Some(&self.sky_u_sun_dir), env.sun_dir.x, env.sun_dir.y, env.sun_dir.z);
        gl.bind_vertex_array(self.sky_vao.as_ref());
        gl.draw_arrays(Gl::TRIANGLES, 0, 3);
        gl.bind_vertex_array(None);
        gl.enable(Gl::DEPTH_TEST);
        gl.depth_mask(true);
    }

    pub fn draw_body(
        &self,
        env: &FrameEnv,
        texture: Option<&WebGlTexture>,
        dir: Vector3<f32>,
        size: f32,
        halo_color: (f32, f32, f32),
        halo_strength: f32,
    ) {
        let visibility = smoothstep(-0.05, 0.1, dir.y);
        if visibility <= 0.001 {
            return;
        }
        let gl = &self.gl;
        let mut view_no_trans = *env.view;
        view_no_trans[(0, 3)] = 0.0;
        view_no_trans[(1, 3)] = 0.0;
        view_no_trans[(2, 3)] = 0.0;

        gl.use_program(Some(&self.body_program));
        gl.disable(Gl::DEPTH_TEST);
        gl.depth_mask(false);
        gl.disable(Gl::CULL_FACE);
        gl.enable(Gl::BLEND);
        gl.uniform_matrix4fv_with_f32_array(Some(&self.body_u_view), false, view_no_trans.as_slice());
        gl.uniform_matrix4fv_with_f32_array(Some(&self.body_u_proj), false, env.projection.as_slice());
        gl.uniform3f(Some(&self.body_u_dir), dir.x, dir.y, dir.z);
        gl.uniform1i(Some(&self.body_u_tex), 0);
        if let Some(tex) = texture {
            gl.active_texture(Gl::TEXTURE0);
            gl.bind_texture(Gl::TEXTURE_2D, Some(tex));
        }
        gl.bind_vertex_array(self.sky_vao.as_ref());

        gl.uniform1i(Some(&self.body_u_halo), 1);
        gl.uniform1f(Some(&self.body_u_size), size * 0.5 * 3.5);
        gl.uniform4f(Some(&self.body_u_color), halo_color.0, halo_color.1, halo_color.2, halo_strength);
        gl.uniform1f(Some(&self.body_u_alpha), visibility);
        gl.blend_func(Gl::SRC_ALPHA, Gl::ONE);
        gl.draw_arrays(Gl::TRIANGLE_STRIP, 0, 4);

        gl.uniform1i(Some(&self.body_u_halo), 0);
        gl.uniform1f(Some(&self.body_u_size), size * 0.5);
        gl.uniform1f(Some(&self.body_u_alpha), visibility);
        gl.blend_func(Gl::SRC_ALPHA, Gl::ONE_MINUS_SRC_ALPHA);
        gl.draw_arrays(Gl::TRIANGLE_STRIP, 0, 4);

        gl.bind_vertex_array(None);
        gl.disable(Gl::BLEND);
        gl.enable(Gl::DEPTH_TEST);
        gl.depth_mask(true);
        gl.enable(Gl::CULL_FACE);
    }

    pub fn draw_blocks(
        &self,
        env: &FrameEnv,
        mesh: &BlockMesh,
        instances: &[f32],
        count: i32,
        texture: Option<&WebGlTexture>,
        alpha: f32,
    ) {
        if count <= 0 {
            return;
        }
        let gl = &self.gl;
        gl.use_program(Some(&self.block_program));
        gl.enable(Gl::DEPTH_TEST);
        gl.depth_mask(true);
        gl.depth_func(Gl::LESS);
        gl.enable(Gl::CULL_FACE);
        gl.cull_face(Gl::BACK);
        gl.uniform_matrix4fv_with_f32_array(Some(&self.block_u_proj), false, env.projection.as_slice());
        gl.uniform_matrix4fv_with_f32_array(Some(&self.block_u_view), false, env.view.as_slice());
        gl.uniform3f(Some(&self.block_u_cam), env.camera_pos.x, env.camera_pos.y, env.camera_pos.z);
        gl.uniform3f(Some(&self.block_u_sun_dir), env.sun_dir.x, env.sun_dir.y, env.sun_dir.z);
        gl.uniform1f(Some(&self.block_u_sun_height), env.sun_dir.y);
        gl.uniform1f(Some(&self.block_u_alpha), alpha);
        gl.uniform1i(Some(&self.block_u_tex), 0);
        if let Some(tex) = texture {
            gl.active_texture(Gl::TEXTURE0);
            gl.bind_texture(Gl::TEXTURE_2D, Some(tex));
        }
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&self.block_instance_buffer));
        unsafe {
            let arr = js_sys::Float32Array::view(instances);
            gl.buffer_data_with_array_buffer_view(Gl::ARRAY_BUFFER, &arr, Gl::DYNAMIC_DRAW);
        }
        gl.bind_vertex_array(Some(&mesh.vao));
        gl.draw_elements_instanced_with_i32(Gl::TRIANGLES, mesh.index_count, Gl::UNSIGNED_SHORT, 0, count);
        gl.bind_vertex_array(None);
    }

    pub fn draw_clouds(&self, env: &FrameEnv, drift: f64) {
        if self.cloud_vertex_count <= 0 {
            return;
        }
        let gl = &self.gl;
        let shift = (drift % 512.0) as f32;
        let base_x = ((env.camera_pos.x - 256.0 - shift) / 512.0).floor() * 512.0 + shift;
        let base_z = ((env.camera_pos.z - 256.0) / 512.0).floor() * 512.0;
        let mut shifts = [(0.0f32, 0.0f32); 4];
        let mut idx = 0;
        for i in 0..2 {
            for j in 0..2 {
                shifts[idx] = (base_x + i as f32 * 512.0, base_z + j as f32 * 512.0);
                idx += 1;
            }
        }

        gl.use_program(Some(&self.cloud_program));
        gl.uniform_matrix4fv_with_f32_array(Some(&self.cloud_u_proj), false, env.projection.as_slice());
        gl.uniform_matrix4fv_with_f32_array(Some(&self.cloud_u_view), false, env.view.as_slice());
        gl.uniform3f(Some(&self.cloud_u_cam), env.camera_pos.x, env.camera_pos.y, env.camera_pos.z);
        gl.uniform3f(Some(&self.cloud_u_sun_dir), env.sun_dir.x, env.sun_dir.y, env.sun_dir.z);
        gl.bind_vertex_array(self.cloud_vao.as_ref());

        gl.enable(Gl::DEPTH_TEST);
        gl.depth_func(Gl::LESS);
        gl.depth_mask(true);
        gl.color_mask(false, false, false, false);
        gl.disable(Gl::BLEND);
        gl.disable(Gl::CULL_FACE);
        for (sx, sz) in shifts {
            gl.uniform3f(Some(&self.cloud_u_shift), sx, 0.0, sz);
            gl.draw_arrays(Gl::TRIANGLES, 0, self.cloud_vertex_count);
        }

        gl.color_mask(true, true, true, true);
        gl.depth_mask(false);
        gl.depth_func(Gl::LEQUAL);
        gl.enable(Gl::BLEND);
        gl.blend_func(Gl::SRC_ALPHA, Gl::ONE_MINUS_SRC_ALPHA);
        for (sx, sz) in shifts {
            gl.uniform3f(Some(&self.cloud_u_shift), sx, 0.0, sz);
            gl.draw_arrays(Gl::TRIANGLES, 0, self.cloud_vertex_count);
        }

        gl.bind_vertex_array(None);
        gl.disable(Gl::BLEND);
        gl.depth_func(Gl::LESS);
        gl.depth_mask(true);
        gl.color_mask(true, true, true, true);
    }

    pub fn end_frame(&self) {
        let gl = &self.gl;
        gl.disable(Gl::BLEND);
        gl.depth_mask(true);
        gl.depth_func(Gl::LESS);
        gl.color_mask(true, true, true, true);
        gl.enable(Gl::DEPTH_TEST);
        gl.enable(Gl::CULL_FACE);
        gl.cull_face(Gl::BACK);
        gl.bind_vertex_array(None);
    }
}

impl Drop for VoxelPipeline {
    fn drop(&mut self) {
        let gl = &self.gl;
        gl.delete_program(Some(&self.sky_program));
        gl.delete_program(Some(&self.body_program));
        gl.delete_program(Some(&self.block_program));
        gl.delete_program(Some(&self.cloud_program));
        gl.delete_buffer(Some(&self.block_instance_buffer));
        gl.delete_buffer(Some(&self.cloud_vbo));
        if let Some(vao) = &self.cloud_vao {
            gl.delete_vertex_array(Some(vao));
        }
        if let Some(vao) = &self.sky_vao {
            gl.delete_vertex_array(Some(vao));
        }
    }
}
