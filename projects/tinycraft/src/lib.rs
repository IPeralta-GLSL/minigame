use engine::renderer::Renderer;
use engine::mesh::Mesh;
use engine::audio::AudioEngine;
use engine::voxel::{BlockMesh, FrameEnv, VoxelPipeline};
use kira::sound::static_sound::StaticSoundData;
use nalgebra::{Matrix4, Vector3, Point3};
use std::collections::HashMap;
use web_sys::WebGlTexture;
use wasm_bindgen::JsCast;
use wasm_bindgen::JsValue;

mod ao;
mod clouds;

const STEP_MS: f64 = 1000.0 / 60.0;
const GRAVITY: f32 = 0.02;
const JUMP_SPEED: f32 = 0.23;

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum BlockType {
    Grass,
    Dirt,
    Stone,
    Wood,
    Leaves,
    Bedrock,
    Sand,
    Water,
    Glass,
    Snow,
    Ice,
}

impl BlockType {
    pub fn color(&self) -> (f32, f32, f32) {
        match self {
            BlockType::Grass => (0.2, 0.8, 0.2),
            BlockType::Dirt => (0.5, 0.3, 0.1),
            BlockType::Stone => (0.5, 0.5, 0.5),
            BlockType::Wood => (0.4, 0.2, 0.0),
            BlockType::Leaves => (0.1, 0.6, 0.1),
            BlockType::Bedrock => (0.1, 0.1, 0.1),
            BlockType::Sand => (0.76, 0.7, 0.5),
            BlockType::Water => (0.2, 0.4, 0.8),
            BlockType::Glass => (0.9, 0.9, 1.0),
            BlockType::Snow => (1.0, 1.0, 1.0),
            BlockType::Ice => (0.6, 0.8, 1.0),
        }
    }

    pub fn is_transparent(&self) -> bool {
        match self {
            BlockType::Leaves | BlockType::Water | BlockType::Glass | BlockType::Ice => true,
            _ => false,
        }
    }
}

pub struct Minecraft {
    renderer: Renderer,
    blocks: HashMap<(i32, i32, i32), BlockType>,
    player_pos: Vector3<f32>,
    player_rot: (f32, f32),
    pipeline: VoxelPipeline,
    cube_mesh: BlockMesh,
    top_mesh: BlockMesh,
    bottom_mesh: BlockMesh,
    side_mesh: BlockMesh,
    is_locked: bool,
    velocity: Vector3<f32>,
    on_ground: bool,
    selected_block_type: BlockType,
    input_state: InputState,

    grass_top_texture: Option<WebGlTexture>,
    grass_side_texture: Option<WebGlTexture>,
    dirt_texture: Option<WebGlTexture>,
    leaves_texture: Option<WebGlTexture>,
    stone_texture: Option<WebGlTexture>,
    wood_side_texture: Option<WebGlTexture>,
    wood_top_texture: Option<WebGlTexture>,
    bedrock_texture: Option<WebGlTexture>,
    sand_texture: Option<WebGlTexture>,
    water_texture: Option<WebGlTexture>,
    glass_texture: Option<WebGlTexture>,
    snow_texture: Option<WebGlTexture>,
    ice_texture: Option<WebGlTexture>,
    sun_texture: Option<WebGlTexture>,
    moon_texture: Option<WebGlTexture>,
    time_of_day: f32,

    cached_instance_data: HashMap<BlockType, Vec<f32>>,
    cached_counts: HashMap<BlockType, i32>,
    ao_cache: HashMap<(i32, i32, i32), [f32; 2]>,
    clouds_start_ms: f64,
    is_dirty: bool,
    last_shadow_time: f32,

    audio_engine: Option<AudioEngine>,
    footstep_sounds: HashMap<String, Vec<StaticSoundData>>,
    last_footstep_time: f64,
    current_ground_type: Option<BlockType>,
    last_footstep_category: Option<&'static str>,

    last_update_ms: f64,
    accumulator_ms: f64,
    prev_player_pos: Vector3<f32>,
}

struct InputState {
    forward: bool,
    backward: bool,
    left: bool,
    right: bool,
    jump: bool,
}

impl Drop for Minecraft {
    fn drop(&mut self) {
        let gl = &self.renderer.gl;
        if let Some(t) = &self.grass_top_texture { gl.delete_texture(Some(t)); }
        if let Some(t) = &self.grass_side_texture { gl.delete_texture(Some(t)); }
        if let Some(t) = &self.dirt_texture { gl.delete_texture(Some(t)); }
        if let Some(t) = &self.leaves_texture { gl.delete_texture(Some(t)); }
        if let Some(t) = &self.stone_texture { gl.delete_texture(Some(t)); }
        if let Some(t) = &self.wood_side_texture { gl.delete_texture(Some(t)); }
        if let Some(t) = &self.wood_top_texture { gl.delete_texture(Some(t)); }
        if let Some(t) = &self.bedrock_texture { gl.delete_texture(Some(t)); }
        if let Some(t) = &self.sand_texture { gl.delete_texture(Some(t)); }
        if let Some(t) = &self.water_texture { gl.delete_texture(Some(t)); }
        if let Some(t) = &self.glass_texture { gl.delete_texture(Some(t)); }
        if let Some(t) = &self.snow_texture { gl.delete_texture(Some(t)); }
        if let Some(t) = &self.ice_texture { gl.delete_texture(Some(t)); }
        if let Some(t) = &self.sun_texture { gl.delete_texture(Some(t)); }
        if let Some(t) = &self.moon_texture { gl.delete_texture(Some(t)); }
    }
}

impl Minecraft {
    fn block_type_name(block_type: BlockType) -> &'static str {
        match block_type {
            BlockType::Grass => "grass",
            BlockType::Dirt => "dirt",
            BlockType::Stone => "stone",
            BlockType::Wood => "wood",
            BlockType::Leaves => "leaves",
            BlockType::Bedrock => "bedrock",
            BlockType::Sand => "sand",
            BlockType::Water => "water",
            BlockType::Glass => "glass",
            BlockType::Snow => "snow",
            BlockType::Ice => "ice",
        }
    }

    pub fn new(renderer: Renderer) -> Self {
        let mut blocks = HashMap::new();
        let cube_mesh_src = Mesh::cube(1.0, 1.0, 1.0, 1.0);
        let top_mesh_src = Mesh::face_top(1.0);
        let bottom_mesh_src = Mesh::face_bottom(1.0);
        let side_mesh_src = Mesh::face_sides(1.0);

        let grass_top_texture = renderer.create_texture("projects/tinycraft/assets/tiles/grass_top.png").ok();
        let grass_side_texture = renderer.create_texture("projects/tinycraft/assets/tiles/dirt_grass.png").ok();
        let dirt_texture = renderer.create_texture("projects/tinycraft/assets/tiles/dirt.png").ok();
        let leaves_texture = renderer.create_texture("projects/tinycraft/assets/tiles/leaves_transparent.png").ok();
        let stone_texture = renderer.create_texture("projects/tinycraft/assets/tiles/stone.png").ok();
        let wood_side_texture = renderer.create_texture("projects/tinycraft/assets/tiles/trunk_side.png").ok();
        let wood_top_texture = renderer.create_texture("projects/tinycraft/assets/tiles/trunk_top.png").ok();
        let bedrock_texture = renderer.create_texture("projects/tinycraft/assets/tiles/greystone.png").ok();
        let sand_texture = renderer.create_texture("projects/tinycraft/assets/tiles/sand.png").ok();
        let water_texture = renderer.create_texture("projects/tinycraft/assets/tiles/water.png").ok();
        let glass_texture = renderer.create_texture("projects/tinycraft/assets/tiles/glass.png").ok();
        let snow_texture = renderer.create_texture("projects/tinycraft/assets/tiles/snow.png").ok();
        let ice_texture = renderer.create_texture("projects/tinycraft/assets/tiles/ice.png").ok();

        let sun_texture = renderer.create_pixel_texture("projects/tinycraft/assets/Sky/sun.png").ok();
        let moon_texture = renderer.create_pixel_texture("projects/tinycraft/assets/Sky/moon.png").ok();

        let mut pipeline = VoxelPipeline::new(renderer.gl.clone()).expect("VoxelPipeline");
        pipeline.upload_clouds(&clouds::build_cloud_mesh());
        let cube_mesh = pipeline.create_block_mesh(&cube_mesh_src);
        let top_mesh = pipeline.create_block_mesh(&top_mesh_src);
        let bottom_mesh = pipeline.create_block_mesh(&bottom_mesh_src);
        let side_mesh = pipeline.create_block_mesh(&side_mesh_src);

        let size = 64;
        let water_level = 3;

        for x in -size..size {
            for z in -size..size {
                let is_snow_biome = x > 10;

                let h_base = (x as f32 * 0.1).sin() * 2.0 +
                    (z as f32 * 0.15).cos() * 2.0 +
                    ((x as f32 * 0.3).sin() * (z as f32 * 0.3).cos()) * 1.0;

                let mountain = if h_base > 2.0 {
                    (h_base - 2.0).powf(1.5) * 2.0
                } else {
                    0.0
                };

                let h = (h_base + mountain).round() as i32 + 4;

                blocks.insert((x, 0, z), BlockType::Bedrock);

                for y in 1..=h {
                    if y == h {
                        if y > 8 {
                            if is_snow_biome {
                                blocks.insert((x, y, z), BlockType::Snow);
                            } else {
                                blocks.insert((x, y, z), BlockType::Stone);
                            }
                        } else if y <= water_level + 1 {
                            if is_snow_biome {
                                blocks.insert((x, y, z), BlockType::Snow);
                            } else {
                                blocks.insert((x, y, z), BlockType::Sand);
                            }
                        } else {
                            if is_snow_biome {
                                blocks.insert((x, y, z), BlockType::Snow);
                            } else {
                                blocks.insert((x, y, z), BlockType::Grass);
                            }
                        }
                    } else if y > h - 3 {
                        blocks.insert((x, y, z), BlockType::Dirt);
                    } else {
                        blocks.insert((x, y, z), BlockType::Stone);
                    }
                }

                if h < water_level {
                    for y in (h+1)..=water_level {
                        if is_snow_biome {
                            blocks.insert((x, y, z), BlockType::Ice);
                        } else {
                            blocks.insert((x, y, z), BlockType::Water);
                        }
                    }
                }
            }
        }

        let tree_spacing = 5;
        for x_base in (-size..size).step_by(tree_spacing) {
            for z_base in (-size..size).step_by(tree_spacing) {
                let offset_x = ((x_base * 31 + z_base * 17) as i32).abs() % 3;
                let offset_z = ((x_base * 13 + z_base * 23) as i32).abs() % 3;

                let x = x_base + offset_x;
                let z = z_base + offset_z;

                if x >= size || z >= size { continue; }

                if ((x * x + z * z * 3) as i32).abs() % 100 > 40 { continue; }

                let is_snow_biome = x > 10;

                let mut ground_y = -1;
                for y in (0..20).rev() {
                    if let Some(block) = blocks.get(&(x, y, z)) {
                        if *block != BlockType::Water && *block != BlockType::Ice && *block != BlockType::Leaves && *block != BlockType::Wood {
                            ground_y = y;
                            break;
                        }
                    }
                }

                if ground_y > 0 && ground_y <= 12 {
                    let tree_height = 4 + ((x * z * 7) as i32).abs() % 3;
                    for y in 1..=tree_height {
                        blocks.insert((x, ground_y + y, z), BlockType::Wood);
                    }

                    let leaves_start = ground_y + tree_height - 2;
                    let leaves_end = ground_y + tree_height + 1;

                    for ly in leaves_start..=leaves_end {
                        let radius = if ly == leaves_end { 1 } else { 2 };
                        for lx in -radius..=radius {
                            for lz in -radius..=radius {
                                if (lx as i32).abs() + (lz as i32).abs() > radius + 1 { continue; }
                                let key = (x + lx, ly, z + lz);
                                if !blocks.contains_key(&key) {
                                    if is_snow_biome {
                                        if ly == leaves_end {
                                             blocks.insert(key, BlockType::Snow);
                                        } else {
                                             blocks.insert(key, BlockType::Leaves);
                                        }
                                    } else {
                                        blocks.insert(key, BlockType::Leaves);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        Minecraft {
            renderer,
            blocks,
            player_pos: Vector3::new(0.0, 10.0, 0.0),
            player_rot: (0.0, 0.0),
            pipeline,
            cube_mesh,
            top_mesh,
            bottom_mesh,
            side_mesh,
            is_locked: false,
            velocity: Vector3::new(0.0, 0.0, 0.0),
            on_ground: false,
            selected_block_type: BlockType::Grass,
            input_state: InputState {
                forward: false,
                backward: false,
                left: false,
                right: false,
                jump: false,
            },
            grass_top_texture,
            grass_side_texture,
            dirt_texture,
            leaves_texture,
            stone_texture,
            wood_side_texture,
            wood_top_texture,
            bedrock_texture,
            sand_texture,
            water_texture,
            glass_texture,
            snow_texture,
            ice_texture,
            sun_texture,
            moon_texture,
            time_of_day: 0.5,
            cached_instance_data: HashMap::new(),
            cached_counts: HashMap::new(),
            ao_cache: HashMap::new(),
            clouds_start_ms: js_sys::Date::now(),
            is_dirty: true,
            last_shadow_time: -1.0,
            audio_engine: None,
            footstep_sounds: HashMap::new(),
            last_footstep_time: 0.0,
            current_ground_type: None,
            last_footstep_category: None,
            last_update_ms: 0.0,
            accumulator_ms: 0.0,
            prev_player_pos: Vector3::new(0.0, 10.0, 0.0),
        }
    }

    pub fn update(&mut self) {
        let now = js_sys::Date::now();
        let elapsed = if self.last_update_ms == 0.0 {
            STEP_MS
        } else {
            (now - self.last_update_ms).clamp(0.0, 100.0)
        };
        self.last_update_ms = now;
        self.accumulator_ms += elapsed;

        while self.accumulator_ms >= STEP_MS * 0.5 {
            self.prev_player_pos = self.player_pos;
            self.physics_step();
            self.accumulator_ms -= STEP_MS;
        }

        if self.on_ground && (self.velocity.x.abs() > 0.01 || self.velocity.z.abs() > 0.01) {
            let now = js_sys::Date::now();
            if now - self.last_footstep_time > 500.0 {
                let block_type = self.current_ground_type.unwrap_or(BlockType::Grass);

                let sound_category = match block_type {
                    BlockType::Grass => "grass",
                    BlockType::Dirt => "gravel",
                    BlockType::Stone => "stone",
                    BlockType::Wood => "wood",
                    BlockType::Leaves => "foliage",
                    BlockType::Bedrock => "stone",
                    BlockType::Sand => "sand",
                    BlockType::Water => "water",
                    BlockType::Glass => "glass",
                    BlockType::Snow => "snow",
                    BlockType::Ice => "ice",
                };

                if let Some(sounds) = self.footstep_sounds.get(sound_category) {
                    if self.last_footstep_category != Some(sound_category) {
                        web_sys::console::log_1(&JsValue::from_str(&format!(
                            "footstep category={} variants={}",
                            sound_category,
                            sounds.len()
                        )));
                        self.last_footstep_category = Some(sound_category);
                    }

                    if !sounds.is_empty() {
                        let idx = (js_sys::Math::random() * sounds.len() as f64) as usize;
                        if let Some(engine) = &mut self.audio_engine {
                            engine.play(&sounds[idx]);
                        }
                    }
                } else if self.last_footstep_category != Some("(missing)") {
                    web_sys::console::log_1(&JsValue::from_str(&format!(
                        "footstep category={} (missing)",
                        sound_category
                    )));
                    self.last_footstep_category = Some("(missing)");
                }
                self.last_footstep_time = now;
            }
        }

        self.update_time_ui();
    }

    fn physics_step(&mut self) {
        let speed = 0.02;
        let max_speed = 0.15;

        let (yaw, _) = self.player_rot;
        let forward = Vector3::new(yaw.cos(), 0.0, yaw.sin()).normalize();
        let right = Vector3::new(-yaw.sin(), 0.0, yaw.cos()).normalize();

        let mut move_dir = Vector3::new(0.0, 0.0, 0.0);
        if self.input_state.forward { move_dir += forward; }
        if self.input_state.backward { move_dir -= forward; }
        if self.input_state.right { move_dir += right; }
        if self.input_state.left { move_dir -= right; }

        if move_dir.norm() > 0.0 {
            move_dir = move_dir.normalize();
            self.velocity.x += move_dir.x * speed;
            self.velocity.z += move_dir.z * speed;
        }

        let h_vel = Vector3::new(self.velocity.x, 0.0, self.velocity.z);
        if h_vel.norm() > max_speed {
            let clamped = h_vel.normalize() * max_speed;
            self.velocity.x = clamped.x;
            self.velocity.z = clamped.z;
        }

        let in_water = self.in_water();
        if in_water {
            let swim = if self.input_state.jump { 0.015 } else { 0.0 };
            self.velocity.y = (self.velocity.y - 0.005 + swim).clamp(-0.06, 0.08);
        } else {
            if self.input_state.jump && self.on_ground {
                self.velocity.y = JUMP_SPEED;
            }
            self.velocity.y = (self.velocity.y - GRAVITY).max(-0.6);
        }

        let (vx, vz) = (self.velocity.x, self.velocity.z);
        self.player_pos.x += vx;
        self.resolve_collisions(0);

        self.player_pos.z += vz;
        self.resolve_collisions(2);

        let hit_wall = (vx != 0.0 && self.velocity.x == 0.0) || (vz != 0.0 && self.velocity.z == 0.0);
        if in_water && hit_wall && self.input_state.jump {
            self.velocity.y = JUMP_SPEED;
        }

        self.player_pos.y += self.velocity.y;
        self.on_ground = false;
        self.resolve_collisions(1);

        self.velocity.x *= 0.8;
        self.velocity.z *= 0.8;

        if self.player_pos.y < -10.0 {
            self.player_pos = self.spawn_point();
            self.prev_player_pos = self.player_pos;
            self.velocity = Vector3::new(0.0, 0.0, 0.0);
        }
    }

    fn in_water(&self) -> bool {
        let cell = (
            self.player_pos.x.round() as i32,
            (self.player_pos.y - 1.4).round() as i32,
            self.player_pos.z.round() as i32,
        );
        self.blocks.get(&cell) == Some(&BlockType::Water)
    }

    fn spawn_point(&self) -> Vector3<f32> {
        let top = (0..256).rev().find(|y| self.blocks.contains_key(&(0, *y, 0))).unwrap_or(10);
        Vector3::new(0.0, top as f32 + 2.5, 0.0)
    }

    fn camera_pos(&self) -> Vector3<f32> {
        let alpha = (self.accumulator_ms / STEP_MS + 0.5).clamp(0.0, 1.0) as f32;
        self.prev_player_pos + (self.player_pos - self.prev_player_pos) * alpha
    }

    fn player_bounds(&self) -> (Vector3<f32>, Vector3<f32>) {
        let half_width = 0.3;
        let p = self.player_pos;
        (
            Vector3::new(p.x - half_width, p.y - 1.5, p.z - half_width),
            Vector3::new(p.x + half_width, p.y + 0.3, p.z + half_width),
        )
    }

    fn get_ground_block(&self) -> Option<BlockType> {
        let y = (self.player_pos.y - 2.0).round() as i32;

        let offsets = [
            (0.0, 0.0),
            (0.3, 0.0),
            (-0.3, 0.0),
            (0.0, 0.3),
            (0.0, -0.3),
            (0.3, 0.3),
            (0.3, -0.3),
            (-0.3, 0.3),
            (-0.3, -0.3),
        ];

        for (ox, oz) in offsets.iter() {
            let check_x = (self.player_pos.x + ox).round() as i32;
            let check_z = (self.player_pos.z + oz).round() as i32;

            if let Some(block) = self.blocks.get(&(check_x, y, check_z)) {
                if *block != BlockType::Water {
                    return Some(*block);
                }
            }
        }

        None
    }

    fn update_time_ui(&mut self) {
        if let Some(window) = web_sys::window() {
            if let Some(document) = window.document() {
                if let Some(element) = document.get_element_by_id("time-slider") {
                    if let Ok(input) = element.dyn_into::<web_sys::HtmlInputElement>() {
                        let is_active = if let Some(active) = document.active_element() {
                            &active == input.as_ref() as &web_sys::Element
                        } else {
                            false
                        };

                        if is_active {
                            let val_str = input.value();
                            if let Ok(val) = val_str.parse::<f32>() {
                                self.time_of_day = val;
                            }
                        } else {
                            if self.time_of_day > 1.0 { self.time_of_day -= 1.0; }
                            input.set_value(&self.time_of_day.to_string());
                        }
                    }
                }
            }
        }
    }

    fn resolve_collisions(&mut self, axis: usize) {
        let px = self.player_pos.x.round() as i32;
        let py = self.player_pos.y.round() as i32;
        let pz = self.player_pos.z.round() as i32;

        for y in (py - 2)..=(py + 2) {
            for x in (px - 1)..=(px + 1) {
                for z in (pz - 1)..=(pz + 1) {
                    if self.blocks.contains_key(&(x, y, z)) {
                        if let Some(block) = self.blocks.get(&(x, y, z)) {
                            if *block == BlockType::Water {
                                continue;
                            }
                        }

                        let block_min = Vector3::new(x as f32 - 0.5, y as f32 - 0.5, z as f32 - 0.5);
                        let block_max = Vector3::new(x as f32 + 0.5, y as f32 + 0.5, z as f32 + 0.5);

                        let player_width = 0.6;
                        let (player_min, player_max) = self.player_bounds();

                        if self.aabb_intersect(player_min, player_max, block_min, block_max) {
                            match axis {
                                0 => {
                                    if self.velocity.x > 0.0 {
                                        self.player_pos.x = block_min.x - player_width / 2.0 - 0.001;
                                    } else if self.velocity.x < 0.0 {
                                        self.player_pos.x = block_max.x + player_width / 2.0 + 0.001;
                                    }
                                    self.velocity.x = 0.0;
                                },
                                1 => {
                                    if self.velocity.y > 0.0 {
                                        self.player_pos.y = block_min.y - 0.3 - 0.001;
                                        self.velocity.y = 0.0;
                                    } else if self.velocity.y < 0.0 {
                                        self.player_pos.y = block_max.y + 1.5;
                                        self.velocity.y = 0.0;
                                        self.on_ground = true;
                                        if let Some(block) = self.blocks.get(&(x, y, z)) {
                                            if self.current_ground_type != Some(*block) {
                                                web_sys::console::log_1(&JsValue::from_str(&format!(
                                                    "ground block={}",
                                                    Self::block_type_name(*block)
                                                )));
                                            }
                                            self.current_ground_type = Some(*block);
                                        }
                                    }
                                },
                                2 => {
                                    if self.velocity.z > 0.0 {
                                        self.player_pos.z = block_min.z - player_width / 2.0 - 0.001;
                                    } else if self.velocity.z < 0.0 {
                                        self.player_pos.z = block_max.z + player_width / 2.0 + 0.001;
                                    }
                                    self.velocity.z = 0.0;
                                },
                                _ => {}
                            }
                        }
                    }
                }
            }
        }
    }

    fn aabb_intersect(&self, min1: Vector3<f32>, max1: Vector3<f32>, min2: Vector3<f32>, max2: Vector3<f32>) -> bool {
        min1.x < max2.x && max1.x > min2.x &&
        min1.y < max2.y && max1.y > min2.y &&
        min1.z < max2.z && max1.z > min2.z
    }

    fn calculate_shadow(&self, x: i32, y: i32, z: i32, light_dir: Vector3<f32>) -> f32 {
        if light_dir.y <= 0.0 { return 1.0; }
        let origin = Vector3::new(x as f32, y as f32 + 0.6, z as f32);
        let mut ray_pos = origin;

        let max_steps = 100;
        let step_size = 0.2;

        for _ in 0..max_steps {
            ray_pos += light_dir * step_size;

            let check_x = ray_pos.x.round() as i32;
            let check_y = ray_pos.y.round() as i32;
            let check_z = ray_pos.z.round() as i32;

            if let Some(block) = self.blocks.get(&(check_x, check_y, check_z)) {
                if matches!(block, BlockType::Leaves) {
                    return 0.6;
                } else {
                    return 0.3;
                }
            }

            if ray_pos.y > 20.0 { break; }
        }

        1.0
    }

    fn is_block_hidden(&self, x: i32, y: i32, z: i32) -> bool {
        let neighbors = [
            (x + 1, y, z), (x - 1, y, z),
            (x, y + 1, z), (x, y - 1, z),
            (x, y, z + 1), (x, y, z - 1),
        ];

        for neighbor in neighbors.iter() {
            match self.blocks.get(neighbor) {
                Some(block) => {
                    if block.is_transparent() {
                        return false;
                    }
                },
                None if neighbor.1 < 0 => {}
                None => return false,
            }
        }
        true
    }

    fn update_instance_data(&mut self, light_dir: Vector3<f32>) {
        self.cached_instance_data.clear();
        self.cached_counts.clear();

        for ((x, y, z), block_type) in &self.blocks {
            if self.is_block_hidden(*x, *y, *z) {
                continue;
            }

            let light_level = self.calculate_shadow(*x, *y, *z, light_dir);
            let ao_val = if let Some(v) = self.ao_cache.get(&(*x, *y, *z)) {
                *v
            } else {
                let v = ao::compute_ao(&self.blocks, (*x, *y, *z));
                self.ao_cache.insert((*x, *y, *z), v);
                v
            };

            let data = self.cached_instance_data.entry(*block_type).or_insert(Vec::new());
            data.extend_from_slice(&[
                *x as f32, *y as f32, *z as f32,
                light_level,
                ao_val[0], ao_val[1]
            ]);
            *self.cached_counts.entry(*block_type).or_insert(0) += 1;
        }
    }

    pub fn render(&mut self, width: i32, height: i32) {
        self.renderer.resize(width, height);

        let aspect = width as f32 / height as f32;
        let projection = Matrix4::new_perspective(aspect, 45.0f32.to_radians(), 0.1, 500.0);

        let (yaw, pitch) = self.player_rot;
        let front = Vector3::new(
            yaw.cos() * pitch.cos(),
            pitch.sin(),
            yaw.sin() * pitch.cos()
        ).normalize();

        let eye = self.camera_pos();
        let target = eye + front;
        let view = Matrix4::look_at_rh(
            &Point3::from(eye),
            &Point3::from(target),
            &Vector3::y(),
        );

        let sun_angle = (self.time_of_day - 0.25) * std::f32::consts::PI * 2.0;
        let sun_dir = Vector3::new(sun_angle.cos(), sun_angle.sin(), 0.0).normalize();
        let moon_dir = -sun_dir;

        let env = FrameEnv {
            view: &view,
            projection: &projection,
            camera_pos: eye,
            sun_dir,
        };

        self.pipeline.begin_frame();
        self.pipeline.draw_sky(&env);
        self.pipeline.draw_body(&env, self.sun_texture.as_ref(), sun_dir, 8.0, (1.0, 0.75, 0.35), 0.6);
        self.pipeline.draw_body(&env, self.moon_texture.as_ref(), moon_dir, 6.0, (0.55, 0.65, 0.9), 0.25);

        if self.is_dirty || (self.time_of_day - self.last_shadow_time).abs() > 0.01 {
            self.update_instance_data(sun_dir);
            self.last_shadow_time = self.time_of_day;
            self.is_dirty = false;
        }

        let mut water_data: Option<&Vec<f32>> = None;
        let mut water_count = 0;
        let mut glass_data: Option<&Vec<f32>> = None;
        let mut glass_count = 0;
        let mut ice_data: Option<&Vec<f32>> = None;
        let mut ice_count = 0;

        for (block_type, data) in &self.cached_instance_data {
            if *block_type == BlockType::Water {
                water_data = Some(data);
                water_count = self.cached_counts[block_type];
                continue;
            }
            if *block_type == BlockType::Glass {
                glass_data = Some(data);
                glass_count = self.cached_counts[block_type];
                continue;
            }
            if *block_type == BlockType::Ice {
                ice_data = Some(data);
                ice_count = self.cached_counts[block_type];
                continue;
            }

            let count = self.cached_counts[block_type];

            match *block_type {
                BlockType::Grass => {
                    self.pipeline.draw_blocks(&env, &self.top_mesh, data, count, self.grass_top_texture.as_ref(), 1.0);
                    self.pipeline.draw_blocks(&env, &self.bottom_mesh, data, count, self.dirt_texture.as_ref(), 1.0);
                    self.pipeline.draw_blocks(&env, &self.side_mesh, data, count, self.grass_side_texture.as_ref(), 1.0);
                },
                BlockType::Wood => {
                    self.pipeline.draw_blocks(&env, &self.top_mesh, data, count, self.wood_top_texture.as_ref(), 1.0);
                    self.pipeline.draw_blocks(&env, &self.bottom_mesh, data, count, self.wood_top_texture.as_ref(), 1.0);
                    self.pipeline.draw_blocks(&env, &self.side_mesh, data, count, self.wood_side_texture.as_ref(), 1.0);
                },
                _ => {
                    let texture = match *block_type {
                        BlockType::Dirt => self.dirt_texture.as_ref(),
                        BlockType::Leaves => self.leaves_texture.as_ref(),
                        BlockType::Stone => self.stone_texture.as_ref(),
                        BlockType::Bedrock => self.bedrock_texture.as_ref(),
                        BlockType::Sand => self.sand_texture.as_ref(),
                        BlockType::Snow => self.snow_texture.as_ref(),
                        _ => None,
                    };
                    self.pipeline.draw_blocks(&env, &self.cube_mesh, data, count, texture, 1.0);
                }
            }
        }

        let drift = (js_sys::Date::now() - self.clouds_start_ms) / 1000.0;
        self.pipeline.draw_clouds(&env, drift);

        self.renderer.gl.enable(web_sys::WebGl2RenderingContext::BLEND);
        self.renderer.gl.blend_func(web_sys::WebGl2RenderingContext::SRC_ALPHA, web_sys::WebGl2RenderingContext::ONE_MINUS_SRC_ALPHA);

        if let Some(data) = ice_data {
            self.pipeline.draw_blocks(&env, &self.cube_mesh, data, ice_count, self.ice_texture.as_ref(), 0.8);
        }
        if let Some(data) = glass_data {
            self.pipeline.draw_blocks(&env, &self.cube_mesh, data, glass_count, self.glass_texture.as_ref(), 0.5);
        }
        if let Some(data) = water_data {
            self.pipeline.draw_blocks(&env, &self.cube_mesh, data, water_count, self.water_texture.as_ref(), 0.6);
        }

        self.pipeline.end_frame();
    }

    fn init_audio(&mut self) {
        if self.audio_engine.is_none() {
            let audio_engine = AudioEngine::new().ok();
            if let Some(engine) = &audio_engine {
                let mut load_sound = |name: &str, bytes: &[u8]| {
                    if let Ok(sound) = engine.create_sound(bytes) {
                        self.footstep_sounds.entry(name.to_string()).or_insert_with(Vec::new).push(sound);
                    }
                };

                load_sound("grass", include_bytes!("../assets/audio/JDSherbert - Footstep Foley SFX Pack - Footstep (Grass - 1).ogg"));
                load_sound("grass", include_bytes!("../assets/audio/JDSherbert - Footstep Foley SFX Pack - Footstep (Grass - 2).ogg"));
                load_sound("gravel", include_bytes!("../assets/audio/JDSherbert - Footstep Foley SFX Pack - Footstep (Gravel - 1).ogg"));
                load_sound("gravel", include_bytes!("../assets/audio/JDSherbert - Footstep Foley SFX Pack - Footstep (Gravel - 2).ogg"));
                load_sound("stone", include_bytes!("../assets/audio/JDSherbert - Footstep Foley SFX Pack - Footstep (Stone - 1).ogg"));
                load_sound("stone", include_bytes!("../assets/audio/JDSherbert - Footstep Foley SFX Pack - Footstep (Stone - 2).ogg"));
                load_sound("wood", include_bytes!("../assets/audio/JDSherbert - Footstep Foley SFX Pack - Footstep (Wood - 1).ogg"));
                load_sound("wood", include_bytes!("../assets/audio/JDSherbert - Footstep Foley SFX Pack - Footstep (Wood - 2).ogg"));
                load_sound("foliage", include_bytes!("../assets/audio/JDSherbert - Footstep Foley SFX Pack - Footstep (Foliage - 1).ogg"));
                load_sound("foliage", include_bytes!("../assets/audio/JDSherbert - Footstep Foley SFX Pack - Footstep (Foliage - 2).ogg"));
                load_sound("sand", include_bytes!("../assets/audio/JDSherbert - Footstep Foley SFX Pack - Footstep (Sand - 1).ogg"));
                load_sound("sand", include_bytes!("../assets/audio/JDSherbert - Footstep Foley SFX Pack - Footstep (Sand - 2).ogg"));
                load_sound("water", include_bytes!("../assets/audio/JDSherbert - Footstep Foley SFX Pack - Footstep (Water - 1).ogg"));
                load_sound("water", include_bytes!("../assets/audio/JDSherbert - Footstep Foley SFX Pack - Footstep (Water - 2).ogg"));
                load_sound("snow", include_bytes!("../assets/audio/JDSherbert - Footstep Foley SFX Pack - Footstep (Snow - 1).ogg"));
                load_sound("snow", include_bytes!("../assets/audio/JDSherbert - Footstep Foley SFX Pack - Footstep (Snow - 2).ogg"));
                load_sound("ice", include_bytes!("../assets/audio/JDSherbert - Footstep Foley SFX Pack - Footstep (Ice - 1).ogg"));
                load_sound("ice", include_bytes!("../assets/audio/JDSherbert - Footstep Foley SFX Pack - Footstep (Ice - 2).ogg"));
                load_sound("glass", include_bytes!("../assets/audio/JDSherbert - Footstep Foley SFX Pack - Footstep (Broken Glass - 1).ogg"));
                load_sound("glass", include_bytes!("../assets/audio/JDSherbert - Footstep Foley SFX Pack - Footstep (Broken Glass - 2).ogg"));
            }
            self.audio_engine = audio_engine;
        }
    }

    pub fn handle_input(&mut self, key: &str) {
        self.init_audio();
        match key {
            "w" | "W" => self.input_state.forward = true,
            "s" | "S" => self.input_state.backward = true,
            "a" | "A" => self.input_state.left = true,
            "d" | "D" => self.input_state.right = true,
            " " => self.input_state.jump = true,
            "1" => { self.selected_block_type = BlockType::Grass; self.update_block_ui(); },
            "2" => { self.selected_block_type = BlockType::Dirt; self.update_block_ui(); },
            "3" => { self.selected_block_type = BlockType::Stone; self.update_block_ui(); },
            "4" => { self.selected_block_type = BlockType::Wood; self.update_block_ui(); },
            "5" => { self.selected_block_type = BlockType::Leaves; self.update_block_ui(); },
            "6" => { self.selected_block_type = BlockType::Sand; self.update_block_ui(); },
            "7" => { self.selected_block_type = BlockType::Glass; self.update_block_ui(); },
            "8" => { self.selected_block_type = BlockType::Snow; self.update_block_ui(); },
            "9" => { self.selected_block_type = BlockType::Ice; self.update_block_ui(); },
            _ => {}
        }
    }

    fn update_block_ui(&self) {
        if let Some(window) = web_sys::window() {
            if let Some(document) = window.document() {
                let selected_index = match self.selected_block_type {
                    BlockType::Grass => 1,
                    BlockType::Dirt => 2,
                    BlockType::Stone => 3,
                    BlockType::Wood => 4,
                    BlockType::Leaves => 5,
                    BlockType::Sand => 6,
                    BlockType::Glass => 7,
                    BlockType::Snow => 8,
                    BlockType::Ice => 9,
                    _ => 0,
                };

                for i in 1..=9 {
                    if let Some(element) = document.get_element_by_id(&format!("slot-{}", i)) {
                        let class_name = if i == selected_index {
                            "hotbar-slot selected"
                        } else {
                            "hotbar-slot"
                        };
                        element.set_class_name(class_name);
                    }
                }
            }
        }
    }

    pub fn handle_keyup(&mut self, key: &str) {
        match key {
            "w" | "W" => self.input_state.forward = false,
            "s" | "S" => self.input_state.backward = false,
            "a" | "A" => self.input_state.left = false,
            "d" | "D" => self.input_state.right = false,
            " " => self.input_state.jump = false,
            _ => {}
        }
    }

    pub fn set_locked(&mut self, locked: bool) {
        self.is_locked = locked;
    }

    pub fn handle_mouse_move(&mut self, dx: i32, dy: i32) {
        if self.is_locked {
            let sensitivity = 0.005;
            self.player_rot.0 += dx as f32 * sensitivity;
            self.player_rot.1 -= dy as f32 * sensitivity;
            self.player_rot.1 = self.player_rot.1.max(-1.5).min(1.5);
        }
    }

    pub fn handle_mouse_down(&mut self, _x: i32, _y: i32, button: i32) {
        self.init_audio();
        if !self.is_locked {
            self.is_locked = true;
            return;
        }

        if let Some((bx, by, bz, face)) = self.raycast() {
            if button == 0 && self.blocks.get(&(bx, by, bz)) != Some(&BlockType::Bedrock) {
                self.blocks.remove(&(bx, by, bz));
                ao::invalidate_ao(&mut self.ao_cache, (bx, by, bz));
                self.is_dirty = true;
            } else if button == 2 {
                let (nx, ny, nz) = match face {
                    0 => (bx + 1, by, bz),
                    1 => (bx - 1, by, bz),
                    2 => (bx, by + 1, bz),
                    3 => (bx, by - 1, bz),
                    4 => (bx, by, bz + 1),
                    5 => (bx, by, bz - 1),
                    _ => (bx, by, bz),
                };
                let center = Vector3::new(nx as f32, ny as f32, nz as f32);
                let half = Vector3::new(0.5, 0.5, 0.5);
                let (player_min, player_max) = self.player_bounds();
                if !self.aabb_intersect(player_min, player_max, center - half, center + half) {
                    self.blocks.insert((nx, ny, nz), self.selected_block_type);
                    ao::invalidate_ao(&mut self.ao_cache, (nx, ny, nz));
                    self.is_dirty = true;
                }
            }
        }
    }

    fn raycast(&self) -> Option<(i32, i32, i32, usize)> {
        let (yaw, pitch) = self.player_rot;
        let dir = [
            yaw.cos() * pitch.cos(),
            pitch.sin(),
            yaw.sin() * pitch.cos(),
        ];
        let origin = [
            self.player_pos.x + 0.5,
            self.player_pos.y + 0.5,
            self.player_pos.z + 0.5,
        ];
        let max_dist = 5.0;

        let mut cell = [0i32; 3];
        let mut step = [0i32; 3];
        let mut next = [f32::INFINITY; 3];
        let mut delta = [f32::INFINITY; 3];
        for i in 0..3 {
            cell[i] = origin[i].floor() as i32;
            if dir[i] != 0.0 {
                step[i] = if dir[i] > 0.0 { 1 } else { -1 };
                delta[i] = 1.0 / dir[i].abs();
                let to_edge = if dir[i] > 0.0 {
                    cell[i] as f32 + 1.0 - origin[i]
                } else {
                    origin[i] - cell[i] as f32
                };
                next[i] = to_edge * delta[i];
            }
        }

        loop {
            let axis = if next[0] < next[1] && next[0] < next[2] {
                0
            } else if next[1] < next[2] {
                1
            } else {
                2
            };
            if next[axis] > max_dist {
                return None;
            }
            cell[axis] += step[axis];
            next[axis] += delta[axis];

            let key = (cell[0], cell[1], cell[2]);
            if self.blocks.get(&key).is_some_and(|b| *b != BlockType::Water) {
                let face = axis * 2 + if step[axis] > 0 { 1 } else { 0 };
                return Some((key.0, key.1, key.2, face));
            }
        }
    }
}
