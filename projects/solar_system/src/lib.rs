use engine::renderer::Renderer;
use engine::mesh::Mesh;
use nalgebra::{Matrix4, Point3, Vector3, Vector4};
use js_sys::Date;
use web_sys::{Element, HtmlElement, WebGlTexture};
use wasm_bindgen::JsCast;
use rand::Rng;
use std::rc::Rc;

pub struct Body {
    pub mesh: Rc<Mesh>,
    pub is_belt: bool,
    pub radius: f32,
    pub orbit_radius: f32,
    pub orbit_speed: f32,
    pub orbit_angle: f32,
    pub color: (f32, f32, f32),
    pub parent: Option<usize>,
    pub name: String,
    pub trail: Vec<f32>,
    pub label_element: Option<HtmlElement>,
    pub texture: Option<WebGlTexture>,
    pub night_texture: Option<WebGlTexture>,
    pub cloud_texture: Option<WebGlTexture>,
    pub cloud_rotation: f32,
    pub proc_clouds: bool,
    pub rotation_period: f32,
    pub axial_tilt: f32,
    pub current_rotation: f32,
    pub orbit_inclination: f32,
    pub longitude_of_ascending_node: f32,
    pub argument_of_periapsis: f32,
    pub last_trail_angle: f32,
    pub eccentricity: f32,
    pub mass: String,
    pub temperature: f32,
    pub description: String,
    pub ring_texture: Option<WebGlTexture>,
    pub ring_radius: f32,
    pub ring_inner_radius: Option<f32>,
    pub is_frozen: bool,
    pub mean_longitude_at_epoch: f32,
}

#[derive(PartialEq, Clone, Copy)]
pub enum SystemType {
    Solar,
    BlackHole,
    Sirius,
    PsrB1620,
}

pub struct SolarSystem {
    renderer: Renderer,
    bodies: Vec<Body>,
    camera_distance: f32,
    camera_target_distance: f32,
    camera_rotation: (f32, f32),
    camera_target_rotation: (f32, f32),
    last_time: f64,
    is_dragging: bool,
    last_mouse_pos: (i32, i32),
    time_scale: f32,
    current_time: f64,
    background_mesh: Mesh,
    background_texture: Option<WebGlTexture>,
    galaxy_texture: Option<WebGlTexture>,
    focused_body_index: Option<usize>,
    belt_mesh: Mesh,
    beam_mesh: Mesh,
    beam_core_mesh: Mesh,
    ring_mesh: Mesh,
    system_type: SystemType,
    use_celsius: bool,
    asteroid_belt_label: Option<HtmlElement>,
    kuiper_belt_label: Option<HtmlElement>,
    oort_cloud_label: Option<HtmlElement>,
    earth_body_index: Option<usize>,
    country_labels: Vec<(f32, f32, HtmlElement)>,
    positions: Vec<Vector3<f32>>,
    info_speed_element: Option<Element>,
    last_speed_text: String,
    galaxy_labels: Vec<(HtmlElement, (f32, f32))>,
    occluder_indices: Vec<usize>,
    instance_data: Vec<f32>,
    screen_data: Vec<BodyScreenData>,
    countries_visible: bool,
}

struct BodyScreenData {
    index: usize,
    screen_x: f32,
    screen_y: f32,
    label_y: f32,
    radius_px: f32,
    depth: f32,
}

fn orbital_position(body: &Body, angle: f32) -> Vector3<f32> {
    let e = body.eccentricity;
    let big_e = angle + e * angle.sin();
    let x_orb_raw = body.orbit_radius * (big_e.cos() - e);
    let z_orb_raw = body.orbit_radius * (1.0 - e * e).sqrt() * big_e.sin();
    let (sin_w, cos_w) = body.argument_of_periapsis.sin_cos();
    let x_orb = x_orb_raw * cos_w + z_orb_raw * sin_w;
    let z_orb = -x_orb_raw * sin_w + z_orb_raw * cos_w;
    let (sin_i, cos_i) = body.orbit_inclination.sin_cos();
    let y_incl = z_orb * sin_i;
    let z_incl = z_orb * cos_i;
    let (sin_o, cos_o) = body.longitude_of_ascending_node.sin_cos();
    Vector3::new(
        x_orb * cos_o + z_incl * sin_o,
        y_incl,
        -x_orb * sin_o + z_incl * cos_o,
    )
}

fn place_label(element: &HtmlElement, x: f32, y: f32, center: &str) {
    let _ = element.set_attribute(
        "style",
        &format!("display:block;left:0;top:0;transform:translate({}) translate({:.1}px,{:.1}px)", center, x, y),
    );
}

fn hide_label(element: &HtmlElement) {
    let _ = element.set_attribute("style", "display:none");
}

fn cone_mesh(segments: u16, length_steps: u16, base_radius: f32, intensity: f32, color: (f32, f32, f32)) -> Mesh {
    let mut vertices = Vec::new();
    let mut indices = Vec::new();
    for s in 0..=length_steps {
        let t = s as f32 / length_steps as f32;
        let y = t;
        let radius = base_radius * t;
        let falloff = (1.0 - t) * (1.0 - t);
        let r = color.0 * intensity * falloff;
        let g = color.1 * intensity * falloff;
        let b = color.2 * intensity * falloff;
        for i in 0..=segments {
            let a = (i as f32 / segments as f32) * 2.0 * std::f32::consts::PI;
            let (sn, cs) = a.sin_cos();
            let x = radius * cs;
            let z = radius * sn;
            let n = Vector3::new(cs, 0.25, sn).normalize();
            vertices.extend_from_slice(&[x, y, z, r, g, b, i as f32 / segments as f32, t, n.x, n.y, n.z]);
        }
    }
    let row = segments + 1;
    for s in 0..length_steps {
        for i in 0..segments {
            let a = s * row + i;
            let b = a + 1;
            let c = a + row;
            let d = c + 1;
            indices.push(a);
            indices.push(c);
            indices.push(b);
            indices.push(b);
            indices.push(c);
            indices.push(d);
        }
    }
    Mesh::new(vertices, indices)
}

fn photometry_preset(name: &str) -> Option<[f32; 6]> {
    match name {
        "Moon" => Some([0.12, -0.30, 0.06, 1.2, 0.0, 1.0]),
        "Mercury" => Some([0.10, -0.25, 0.05, 1.3, 0.0, 1.0]),
        "Ceres" => Some([0.09, -0.20, 0.06, 0.8, 0.0, 1.0]),
        "Phobos" | "Deimos" => Some([0.07, -0.25, 0.05, 0.9, 0.0, 1.0]),
        "Io" => Some([0.25, -0.15, 0.05, 0.7, 0.0, 1.0]),
        "Europa" | "Ganymede" | "Callisto" => Some([0.30, -0.10, 0.05, 0.6, 0.0, 1.0]),
        "Pluto" | "Charon" => Some([0.15, -0.20, 0.06, 1.0, 0.0, 1.0]),
        "Haumea" | "Makemake" | "Eris" => Some([0.30, -0.10, 0.05, 0.8, 0.0, 1.0]),
        "Chariklo" => Some([0.08, -0.20, 0.05, 0.9, 0.0, 1.0]),
        "Mars" => Some([0.15, 0.20, 0.06, 0.4, 0.15, 1.0]),
        "Venus" => Some([0.60, 0.55, 0.08, 0.2, 0.30, 1.0]),
        "Titan" => Some([0.40, 0.50, 0.08, 0.2, 0.35, 1.0]),
        "Jupiter" | "Saturn" => Some([0.45, 0.35, 0.08, 0.2, 0.45, 1.0]),
        "Uranus" | "Neptune" => Some([0.50, 0.30, 0.08, 0.2, 0.55, 1.0]),
        _ => None,
    }
}



fn galaxy_hash(x: i32, y: i32, seed: i32) -> f32 {
    let mut h = (x.wrapping_mul(374761393)).wrapping_add(y.wrapping_mul(668265263)).wrapping_add(seed.wrapping_mul(1442695041));
    h = h ^ (h >> 13);
    h = h.wrapping_mul(1274126177);
    ((h ^ (h >> 16)) as u32) as f32 / u32::MAX as f32
}

fn galaxy_noise(x: f32, y: f32, seed: i32) -> f32 {
    let xi = x.floor() as i32;
    let yi = y.floor() as i32;
    let fx = x - xi as f32;
    let fy = y - yi as f32;
    let fx = fx * fx * (3.0 - 2.0 * fx);
    let fy = fy * fy * (3.0 - 2.0 * fy);
    let a = galaxy_hash(xi, yi, seed);
    let b = galaxy_hash(xi + 1, yi, seed);
    let c = galaxy_hash(xi, yi + 1, seed);
    let d = galaxy_hash(xi + 1, yi + 1, seed);
    a + (b - a) * fx + (c - a) * fy + (a - b - c + d) * fx * fy
}

fn generate_milky_way_texture() -> (Vec<u8>, i32, i32) {
    let size: i32 = 1024;
    let mut data = vec![0u8; (size * size * 4) as usize];
    let half = (size - 1) as f32 / 2.0;
    let pi = std::f32::consts::PI;
    let tau = std::f32::consts::TAU;
    for y in 0..size {
        for x in 0..size {
            let px = (x as f32 - half) / half;
            let py = (y as f32 - half) / half;
            let r = (px * px + py * py).sqrt();
            let theta = py.atan2(px);

            let mut arm = 0.0f32;
            if r < 1.05 {
                let spiral = (r + 0.14).ln() * 3.4;
                for k in 0..2 {
                    let a = theta - spiral - k as f32 * pi;
                    let a = (a + pi).rem_euclid(tau) - pi;
                    let d = (a * (r + 0.28)).abs();
                    arm = arm.max((-d * d * 13.0).exp());
                }
            }

            let radial = (-r * 2.35).exp();
            let bulge = (-(r * r) * 8.5).exp();
            let n1 = galaxy_noise(px * 6.0, py * 6.0, 0);
            let n2 = galaxy_noise(px * 18.0, py * 18.0, 7);
            let arms = arm * radial * (0.55 + 0.45 * n1) + 0.05 * n2 * radial;

            let dust = if r > 0.12 && r < 0.6 {
                (galaxy_noise(px * 9.0 + 3.0, py * 9.0, 11) - 0.52).max(0.0) * arm.min(1.0)
            } else {
                0.0
            };

            let mut intensity = arms * 0.85 + bulge * 1.2;
            intensity *= 1.0 - dust * 0.75;

            let star_dot = if galaxy_noise(px * 170.0, py * 170.0, 21) > 0.985 && arms > 0.06 { 0.55 } else { 0.0 };
            let total = (intensity + star_dot).clamp(0.0, 1.5);

            let mix_core = (bulge / (bulge + arms + 1e-4)).min(1.0);
            let cr = 0.62 + 0.38 * mix_core;
            let cg = 0.68 + 0.22 * mix_core;
            let cb = 0.95 - 0.25 * mix_core;

            let idx = ((y * size + x) * 4) as usize;
            data[idx] = (total * cr * 255.0).min(255.0) as u8;
            data[idx + 1] = (total * cg * 255.0).min(255.0) as u8;
            data[idx + 2] = (total * cb * 255.0).min(255.0) as u8;
            data[idx + 3] = (intensity.min(1.0) * 255.0) as u8;
        }
    }
    (data, size, size)
}

fn collect_shadow_occluders(
    bodies: &[Body],
    positions: &[Vector3<f32>],
    occluder_indices: &[usize],
    target: Vector3<f32>,
    star_rel: Vector3<f32>,
    body_index: usize,
    max_count: usize,
) -> Vec<[f32; 4]> {
    let body_rel = positions[body_index] - target;
    let to_light = star_rel - body_rel;
    let light_dist = to_light.norm();
    if light_dist < 1e-5 {
        return Vec::new();
    }
    let dir = to_light / light_dist;
    let mut candidates: Vec<(f32, [f32; 4])> = Vec::new();
    for &j in occluder_indices {
        if j == body_index {
            continue;
        }
        let other = &bodies[j];
        let rel = positions[j] - target;
        let oc = rel - body_rel;
        let t = oc.dot(&dir);
        if t <= other.radius * 0.5 || t >= light_dist {
            continue;
        }
        let d2 = oc.dot(&oc) - t * t;
        let penumbra = other.radius * 3.0;
        if d2 >= penumbra * penumbra {
            continue;
        }
        let relevance = d2 / (other.radius * other.radius + 1e-9);
        candidates.push((relevance, [rel.x, rel.y, rel.z, other.radius]));
    }
    candidates.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap_or(std::cmp::Ordering::Equal));
    candidates.into_iter().take(max_count).map(|(_, v)| v).collect()
}

fn compute_positions(bodies: &[Body], out: &mut Vec<Vector3<f32>>, include_belts: bool) {
    out.resize(bodies.len(), Vector3::zeros());
    for i in 0..bodies.len() {
        let body = &bodies[i];
        if body.is_belt && !include_belts {
            continue;
        }
        let mut pos = orbital_position(body, body.orbit_angle);
        if let Some(pidx) = body.parent {
            pos += out[pidx];
        }
        out[i] = pos;
    }
}

fn atmosphere_preset(name: &str) -> Option<(f32, f32, f32)> {
    match name {
        "Earth" => Some((0.22, 0.45, 1.0)),
        "Venus" => Some((0.9, 0.75, 0.45)),
        "Mars" => Some((0.5, 0.3, 0.18)),
        "Titan" => Some((0.7, 0.55, 0.3)),
        "Jupiter" => Some((0.35, 0.3, 0.2)),
        "Saturn" => Some((0.4, 0.35, 0.22)),
        "Uranus" => Some((0.25, 0.5, 0.5)),
        "Neptune" => Some((0.2, 0.3, 0.6)),
        _ => None,
    }
}

impl Drop for SolarSystem {
    fn drop(&mut self) {
        let gl = &self.renderer.gl;
        for body in &self.bodies {
            if let Some(t) = &body.texture { gl.delete_texture(Some(t)); }
            if let Some(t) = &body.night_texture { gl.delete_texture(Some(t)); }
            if let Some(t) = &body.cloud_texture { gl.delete_texture(Some(t)); }
            if let Some(t) = &body.ring_texture { gl.delete_texture(Some(t)); }
        }
        if let Some(t) = &self.background_texture { gl.delete_texture(Some(t)); }
        if let Some(t) = &self.galaxy_texture { gl.delete_texture(Some(t)); }
    }
}

impl SolarSystem {
    pub fn new(renderer: Renderer, system_type: SystemType) -> Self {
        let mut bodies = Vec::new();
        let sphere_mesh = Rc::new(Mesh::sphere(1.0, 40, 40, 1.0, 1.0, 1.0));
        let belt_mesh = Mesh::quad(2.0, 2.0);
        let beam_mesh = cone_mesh(28, 12, 0.10, 0.7, (0.35, 0.65, 1.0));
        let beam_core_mesh = cone_mesh(20, 12, 0.035, 1.1, (0.8, 0.95, 1.0));
        let ring_mesh = Mesh::quad(2.0, 2.0);
        
        let now_ms = Date::now();
        let j2000_ms = 946728000000.0;
        let days_since_j2000 = (now_ms - j2000_ms) / (1000.0 * 60.0 * 60.0 * 24.0);
        
        let get_orbit_speed = |p: f32| -> f32 {
            let p_seconds = p * 24.0 * 3600.0;
            (2.0 * std::f32::consts::PI) / p_seconds
        };

        let load_texture = |url: &str| -> Option<WebGlTexture> {
            let low = match url.rsplit('/').next().unwrap_or("") {
                "8k_earth_daymap.jpg" => Some("projects/solar_system/assets/textures/2k_earth_daymap.jpg"),
                "8k_earth_nightmap.jpg" => Some("projects/solar_system/assets/textures/2k_earth_nightmap.jpg"),
                "8k_earth_clouds.jpg" => Some("projects/solar_system/assets/textures/2k_earth_clouds.jpg"),
                "8k_stars.jpg" => Some("projects/solar_system/assets/textures/2k_stars_milky_way.jpg"),
                _ => None,
            };
            match low {
                Some(low) => renderer.create_streamed_texture(Some(low), url).ok(),
                None => renderer.create_texture(url).ok(),
            }
        };

        let window = web_sys::window().unwrap();
        let document = window.document().unwrap();
        let labels_container = document.get_element_by_id("solar-labels");
        
        // Clear existing labels
        if let Some(container) = &labels_container {
            container.set_inner_html("");
        }

        // Clear existing list items
        if let Ok(Some(list)) = document.query_selector(".body-list") {
             list.set_inner_html("");
        }

        let create_body = |name: &str, radius: f32, orbit_radius: f32, orbit_speed: f32, mean_longitude: f32, color: (f32, f32, f32), parent: Option<usize>, texture_url: Option<&str>, night_texture_url: Option<&str>, cloud_texture_url: Option<&str>, ring_texture_url: Option<&str>, ring_radius: f32, rotation_period: f32, axial_tilt: f32, orbit_inclination: f32, longitude_of_ascending_node: f32, argument_of_periapsis: f32, eccentricity: f32, mass: &str, temperature: f32, description: &str, ring_inner_radius: Option<f32>| {
            let is_small = name.starts_with("Asteroid") || name.starts_with("Kuiper") || name.starts_with("Oort");
            let mut label_element = None;
            if let Some(container) = &labels_container {
                if !is_small {
                    let el = document.create_element("div").unwrap();
                    el.set_class_name("solar-label");
                    el.set_text_content(Some(name));
                    container.append_child(&el).unwrap();
                    if let Ok(html_el) = el.dyn_into::<HtmlElement>() {
                        label_element = Some(html_el);
                    }
                }
            }

            let texture = texture_url.and_then(|url| load_texture(url));
            let night_texture = night_texture_url.and_then(|url| load_texture(url));
            let cloud_texture = cloud_texture_url.and_then(|url| load_texture(url));
            let ring_texture = ring_texture_url.and_then(|url| load_texture(url));

            let body_mesh = sphere_mesh.clone();

            let (final_temp, is_frozen) = if system_type == SystemType::BlackHole && name != "Black Hole" {
                (30.0, true)
            } else {
                (temperature, false)
            };

            let orbit_angle = if orbit_speed.abs() > 0.0 {
                 let n_rad_per_day = orbit_speed * 86400.0;
                 let angle_rad = mean_longitude.to_radians() + n_rad_per_day * days_since_j2000 as f32;
                 angle_rad % (2.0 * std::f32::consts::PI)
            } else {
                 mean_longitude.to_radians()
            };

            Body {
                mesh: body_mesh,
                is_belt: is_small,
                radius,
                orbit_radius,
                orbit_speed,
                orbit_angle,
                mean_longitude_at_epoch: mean_longitude,
                color,
                parent,
                name: if is_small { String::new() } else { name.to_string() },
                trail: Vec::new(),
                label_element,
                texture,
                night_texture,
                cloud_texture,
                cloud_rotation: 0.0,
                proc_clouds: false,
                rotation_period,
                axial_tilt: axial_tilt.to_radians(),
                current_rotation: 0.0,
                orbit_inclination: orbit_inclination.to_radians(),
                longitude_of_ascending_node: longitude_of_ascending_node.to_radians(),
                argument_of_periapsis: argument_of_periapsis.to_radians(),
                last_trail_angle: orbit_angle,
                eccentricity,
                mass: if is_small { String::new() } else { mass.to_string() },
                temperature: final_temp,
                description: if is_small { String::new() } else { description.to_string() },
                ring_texture,
                ring_radius,
                ring_inner_radius,
                is_frozen,
            }
        };



        if system_type == SystemType::Sirius {
            bodies.push(create_body("Sirius A", 0.796, 0.0, 0.0, 0.0, (0.8, 0.9, 1.0), None, None, None, None, None, 0.0, 25.0, 0.0, 0.0, 0.0, 0.0, 0.0, "4.02 × 10^30 kg", 9940.0, "The brightest star in the night sky.", None));
            let p_sirius_b = 18309.5;
            bodies.push(create_body("Sirius B", 0.0039, 1980.0, get_orbit_speed(p_sirius_b), 0.0, (0.3, 0.5, 1.0), Some(0), None, None, None, None, 0.0, 10.0, 0.0, 136.5, 0.0, 0.0, 0.592, "2.02 × 10^30 kg", 25000.0, "A white dwarf companion to Sirius A.", None));
        } else if system_type == SystemType::PsrB1620 {
            bodies.push(create_body("PSR B1620-26", 0.0000066, 0.0, 0.0, 0.0, (0.6, 0.8, 1.0), None, None, None, None, None, 0.0, 0.00000012731, 40.0, 0.0, 0.0, 0.0, 0.0, "2.8 × 10^30 kg", 600000.0, "A millisecond pulsar spinning every 11 ms (~90 rev/s), in the globular cluster M4. Use slow motion to watch the beam sweep.", None));
            bodies.push(create_body("White Dwarf", 0.005, 78.0, get_orbit_speed(191.4), 0.0, (0.85, 0.85, 0.9), Some(0), None, None, None, None, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, "6.8 × 10^29 kg", 4000.0, "A ~0.34 solar-mass white dwarf in a 191-day inner binary orbit with the pulsar.", None));
            bodies.push(create_body("Methuselah", 0.05, 2300.0, get_orbit_speed(36525.0), 0.0, (0.4, 0.6, 0.9), Some(0), Some("projects/solar_system/assets/textures/2k_methuselah.jpg"), None, None, None, 0.0, 0.4, 3.0, 0.0, 0.0, 0.0, 0.0, "4.8 × 10^27 kg", 100.0, "PSR B1620-26 b: a ~2.5 Jupiter-mass circumbinary planet, ~12.7 billion years old, orbiting at ~23 AU.", None));
        } else {
            if system_type == SystemType::BlackHole {
                // 3km radius. Earth (6371km) is 0.0042.
                // 3km = 3 * (0.0042 / 6371) = 0.0000019777
                let bh_radius = 0.0000019777;
                bodies.push(create_body("Black Hole", bh_radius, 0.0, 0.0, 0.0, (0.0, 0.0, 0.0), None, None, None, None, None, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, "1.989 × 10^30 kg", 0.0, "A black hole with the same mass as the Sun. Event Horizon: 3km.", None));
            } else {
                bodies.push(create_body("Sun", 0.465, 0.0, 0.0, 0.0, (1.0, 1.0, 0.0), None, None, None, None, None, 0.0, 25.0, 7.25, 0.0, 0.0, 0.0, 0.0, "1.989 × 10^30 kg", 5778.0, "The star at the center of our Solar System.", None));
            }

        let p_mercury = 87.969;

        bodies.push(create_body("Mercury", 0.0016, 39.0, get_orbit_speed(p_mercury), 252.25, (0.5, 0.5, 0.5), Some(0), Some("projects/solar_system/assets/textures/2k_mercury.jpg"), None, None, None, 0.0, 58.6, 0.03, 7.0, 0.0, 0.0, 0.205, "3.285 × 10^23 kg", 440.0, "The smallest planet in the Solar System and the closest to the Sun.", None));

        let p_venus = 224.701;

        bodies.push(create_body("Venus", 0.004, 72.0, get_orbit_speed(p_venus), 181.98, (0.9, 0.7, 0.2), Some(0), Some("projects/solar_system/assets/textures/2k_venus_surface.jpg"), None, Some("projects/solar_system/assets/textures/2k_venus_atmosphere.jpg"), None, 0.0, -243.0, 177.3, 3.4, 0.0, 0.0, 0.007, "4.867 × 10^24 kg", 737.0, "The second planet from the Sun. It has a dense atmosphere.", None));

        let p_earth = 365.256;

        if system_type == SystemType::BlackHole {
            bodies.push(create_body("Earth", 0.0042, 100.0, get_orbit_speed(p_earth), 100.46, (0.8, 0.9, 1.0), Some(0), Some("projects/solar_system/assets/textures/8k_earth_daymap.jpg"), None, None, None, 0.0, 1.0, 23.4, 0.0, 0.0, 0.0, 0.017, "5.972 × 10^24 kg", 30.0, "A frozen wasteland orbiting a black hole.", None));
        } else {
            bodies.push(create_body("Earth", 0.0042, 100.0, get_orbit_speed(p_earth), 100.46, (0.0, 0.0, 1.0), Some(0), Some("projects/solar_system/assets/textures/8k_earth_daymap.jpg"), Some("projects/solar_system/assets/textures/8k_earth_nightmap.jpg"), Some("projects/solar_system/assets/textures/8k_earth_clouds.jpg"), None, 0.0, 1.0, 23.4, 0.0, 0.0, 0.0, 0.017, "5.972 × 10^24 kg", 288.0, "Our home planet, the third from the Sun.", None));
        }

        let p_moon = 27.322;

        bodies.push(create_body("Moon", 0.0011, 0.257, get_orbit_speed(p_moon), 0.0, (0.6, 0.6, 0.6), Some(3), Some("projects/solar_system/assets/textures/2k_moon.jpg"), None, None, None, 0.0, 27.3, 6.7, 5.1, 0.0, 0.0, 0.055, "7.342 × 10^22 kg", 220.0, "Earth's only natural satellite.", None));

        let p_mars = 686.980;

        bodies.push(create_body("Mars", 0.0022, 152.0, get_orbit_speed(p_mars), 355.45, (1.0, 0.0, 0.0), Some(0), Some("projects/solar_system/assets/textures/2k_mars.jpg"), None, None, None, 0.0, 1.03, 25.2, 1.85, 0.0, 0.0, 0.094, "6.39 × 10^23 kg", 210.0, "The fourth planet from the Sun, known as the Red Planet.", None));
        let mars_idx = bodies.len() - 1;

        // Mars Moons
        bodies.push(create_body("Phobos", 0.00008, 0.006, get_orbit_speed(0.3189), 0.0, (0.6, 0.5, 0.4), Some(mars_idx), Some("projects/solar_system/assets/textures/phobos.webp"), None, None, None, 0.0, 0.3189, 0.0, 1.0, 0.0, 0.0, 0.015, "1.06 × 10^16 kg", 233.0, "The larger and inner of the two natural satellites of Mars.", None));
        bodies.push(create_body("Deimos", 0.00004, 0.015, get_orbit_speed(1.262), 0.0, (0.7, 0.6, 0.5), Some(mars_idx), Some("projects/solar_system/assets/textures/deimos.webp"), None, None, None, 0.0, 1.262, 0.0, 0.9, 0.0, 0.0, 0.0002, "1.47 × 10^15 kg", 233.0, "The smaller and outer of the two natural satellites of Mars.", None));


        let p_ceres = 1681.6;
        bodies.push(create_body("Ceres", 0.00029, 277.0, get_orbit_speed(p_ceres), 0.0, (0.4, 0.4, 0.4), Some(0), Some("projects/solar_system/assets/textures/2k_ceres_fictional.jpg"), None, None, None, 0.0, 0.375, 4.0, 10.6, 0.0, 0.0, 0.076, "9.393 × 10^20 kg", 168.0, "The largest object in the asteroid belt.", None));

        let mut rng = rand::thread_rng();
        for _ in 0..1500 {
            let angle: f32 = rng.gen_range(0.0..360.0);
            let dist: f32 = rng.gen_range(220.0..320.0);
            let size: f32 = rng.gen_range(0.00001..0.00005);
            let period = (dist / 100.0).powf(1.5) * 365.256;
            
            bodies.push(create_body(
                "Asteroid",
                size,
                dist,
                get_orbit_speed(period),
                angle,
                (0.5, 0.5, 0.5),
                Some(0),
                None,
                None,
                None,
                None,
                0.0,
                rng.gen_range(5.0..20.0),
                rng.gen_range(0.0..30.0),
                rng.gen_range(-10.0..10.0),
                rng.gen_range(0.0..360.0),
                rng.gen_range(0.0..360.0),
                rng.gen_range(0.0..0.2),
                "Unknown",
                150.0,
                "Asteroid Belt Object",
                None
            ));
        }

        let p_jupiter = 4332.589;

        bodies.push(create_body("Jupiter", 0.047, 520.0, get_orbit_speed(p_jupiter), 34.40, (0.8, 0.6, 0.4), Some(0), Some("projects/solar_system/assets/textures/2k_jupiter.jpg"), None, None, None, 0.0, 0.41, 3.1, 1.3, 0.0, 0.0, 0.049, "1.898 × 10^27 kg", 165.0, "The largest planet in the Solar System.", None));
        let jupiter_idx = bodies.len() - 1;

        // Jupiter Moons
        bodies.push(create_body("Io", 0.0012, 0.28, get_orbit_speed(1.769), 0.0, (0.8, 0.7, 0.2), Some(jupiter_idx), Some("projects/solar_system/assets/textures/io.webp"), None, None, None, 0.0, 1.769, 0.0, 0.0, 0.0, 0.0, 0.004, "8.93 × 10^22 kg", 110.0, "Jupiter's innermost Galilean moon.", None));
        bodies.push(create_body("Europa", 0.0010, 0.45, get_orbit_speed(3.55), 0.0, (0.9, 0.9, 0.8), Some(jupiter_idx), Some("projects/solar_system/assets/textures/Europa.webp"), None, None, None, 0.0, 3.55, 0.1, 0.47, 0.0, 0.0, 0.009, "4.8 × 10^22 kg", 102.0, "Jupiter's icy moon.", None));
        bodies.push(create_body("Ganymede", 0.0017, 0.71, get_orbit_speed(7.15), 0.0, (0.6, 0.6, 0.6), Some(jupiter_idx), Some("projects/solar_system/assets/textures/Ganymede.webp"), None, None, None, 0.0, 7.15, 0.2, 0.2, 0.0, 0.0, 0.001, "1.48 × 10^23 kg", 110.0, "The largest moon in the Solar System.", None));
        bodies.push(create_body("Callisto", 0.0016, 1.25, get_orbit_speed(16.69), 0.0, (0.4, 0.4, 0.4), Some(jupiter_idx), Some("projects/solar_system/assets/textures/Callisto.webp"), None, None, None, 0.0, 16.69, 0.0, 0.2, 0.0, 0.0, 0.007, "1.08 × 10^23 kg", 134.0, "Jupiter's heavily cratered moon.", None));

        let p_saturn = 10759.22;

        bodies.push(create_body("Saturn", 0.039, 958.0, get_orbit_speed(p_saturn), 49.94, (0.9, 0.8, 0.5), Some(0), Some("projects/solar_system/assets/textures/2k_saturn.jpg"), None, None, Some("projects/solar_system/assets/textures/2k_saturn_ring_alpha.png"), 0.09, 0.45, 26.7, 2.48, 0.0, 0.0, 0.057, "5.683 × 10^26 kg", 134.0, "The sixth planet from the Sun, famous for its rings.", Some(0.15)));
        let saturn_idx = bodies.len() - 1;

        // Saturn Moon
        bodies.push(create_body("Titan", 0.0017, 0.81, get_orbit_speed(15.94), 0.0, (0.9, 0.7, 0.2), Some(saturn_idx), None, None, None, None, 0.0, 15.94, 0.0, 0.3, 0.0, 0.0, 0.028, "1.345 × 10^23 kg", 94.0, "Saturn's largest moon.", None));

        // Chariklo (Centaur)
        let p_chariklo = 22911.0; // ~62.7 years
        bodies.push(create_body("Chariklo", 0.00008, 1500.0, get_orbit_speed(p_chariklo), 0.0, (0.5, 0.4, 0.5), Some(0), Some("projects/solar_system/assets/textures/chariklo.webp"), None, None, Some("projects/solar_system/assets/textures/2k_saturn_ring_alpha.png"), 0.0002, 0.3, 0.0, 23.4, 0.0, 0.0, 0.17, "Unknown", 50.0, "A centaur with rings between Saturn and Uranus.", Some(0.4)));

        let p_uranus = 30685.4;

        bodies.push(create_body("Uranus", 0.017, 1920.0, get_orbit_speed(p_uranus), 313.23, (0.0, 0.8, 0.8), Some(0), Some("projects/solar_system/assets/textures/2k_uranus.jpg"), None, None, None, 0.0, -0.72, 97.8, 0.77, 0.0, 0.0, 0.046, "8.681 × 10^25 kg", 76.0, "The seventh planet from the Sun.", None));

        let p_neptune = 60189.0;

        bodies.push(create_body("Neptune", 0.016, 3005.0, get_orbit_speed(p_neptune), 304.88, (0.0, 0.0, 0.8), Some(0), Some("projects/solar_system/assets/textures/2k_neptune.jpg"), None, None, None, 0.0, 0.67, 28.3, 1.77, 0.0, 0.0, 0.011, "1.024 × 10^26 kg", 72.0, "The eighth and farthest-known Solar planet from the Sun.", None));


        let p_pluto = 90560.0;
        bodies.push(create_body("Pluto", 0.00075, 3948.0, get_orbit_speed(p_pluto), 0.0, (0.6, 0.5, 0.4), Some(0), Some("projects/solar_system/assets/textures/Pluto.webp"), None, None, None, 0.0, -6.39, 122.5, 17.16, 0.0, 0.0, 0.244, "1.309 × 10^22 kg", 44.0, "A dwarf planet in the Kuiper belt.", None));
        let pluto_idx = bodies.len() - 1;

        // Charon
        bodies.push(create_body("Charon", 0.00038, 0.013, get_orbit_speed(6.387), 0.0, (0.5, 0.5, 0.5), Some(pluto_idx), Some("projects/solar_system/assets/textures/Charon.webp"), None, None, None, 0.0, 6.387, 0.0, 0.0, 0.0, 0.0, 0.0, "1.586 × 10^21 kg", 53.0, "Pluto's largest moon.", None));


        let p_haumea = 103368.0;
        bodies.push(create_body("Haumea", 0.00055, 4313.0, get_orbit_speed(p_haumea), 0.0, (0.7, 0.7, 0.7), Some(0), Some("projects/solar_system/assets/textures/2k_haumea_fictional.jpg"), None, None, None, 0.0, 0.16, 0.0, 28.2, 0.0, 0.0, 0.191, "4.006 × 10^21 kg", 50.0, "A dwarf planet located beyond Neptune's orbit.", None));


        let p_makemake = 112862.0;
        bodies.push(create_body("Makemake", 0.00046, 4579.0, get_orbit_speed(p_makemake), 0.0, (0.8, 0.6, 0.5), Some(0), Some("projects/solar_system/assets/textures/2k_makemake_fictional.jpg"), None, None, None, 0.0, 0.95, 0.0, 29.0, 0.0, 0.0, 0.159, "3.1 × 10^21 kg", 30.0, "A dwarf planet in the Kuiper belt.", None));


        let p_eris = 203443.0;
        bodies.push(create_body("Eris", 0.00075, 6767.0, get_orbit_speed(p_eris), 0.0, (0.9, 0.9, 0.9), Some(0), Some("projects/solar_system/assets/textures/2k_eris_fictional.jpg"), None, None, None, 0.0, 1.08, 78.0, 44.0, 0.0, 0.0, 0.441, "1.66 × 10^22 kg", 30.0, "The most massive and second-largest known dwarf planet.", None));

        for _ in 0..3000 {
            let angle: f32 = rng.gen_range(0.0..360.0);
            let dist: f32 = rng.gen_range(3000.0..5500.0);
            let size: f32 = rng.gen_range(0.0002..0.0006);
            let period = (dist / 100.0).powf(1.5) * 365.256;
            
            bodies.push(create_body(
                "Kuiper",
                size,
                dist,
                get_orbit_speed(period),
                angle,
                (0.6, 0.6, 0.7),
                Some(0),
                None,
                None,
                None,
                None,
                0.0,
                rng.gen_range(5.0..20.0),
                rng.gen_range(0.0..30.0),
                rng.gen_range(-20.0..20.0),
                rng.gen_range(0.0..360.0),
                rng.gen_range(0.0..360.0),
                rng.gen_range(0.0..0.3),
                "Unknown",
                40.0,
                "Kuiper Belt Object",
                None
            ));
        }

        for _ in 0..30000 {
            let angle: f32 = rng.gen_range(0.0..360.0);
            // Real scale: Inner Oort ~2,000 AU (200,000 units) to Outer Oort ~50,000 AU (5,000,000 units)
            // Using a logarithmic distribution to have more objects in the inner part would be better, 
            // but linear is fine for now, maybe biased towards inner.
            // Let's use a power distribution to concentrate more density closer to the center
            let r = rng.gen_range(0.0f32..1.0f32);
            let dist_au = 2000.0 + (50000.0 - 2000.0) * r.powf(2.0); // Bias towards outer? No, r^2 biases towards 0 (inner) if r is 0..1? 
            // If r is 0..1, r^2 is smaller, so it biases towards 0.
            // Wait, if I want more density inside, I want smaller distances more often.
            // If r is uniform 0..1. r^2 is clustered near 0.
            // So dist = min + (max-min) * r^2 will cluster near min. Correct.
            
            let dist = dist_au * 100.0; // Convert AU to game units
            
            let size: f32 = rng.gen_range(0.00005..0.00015); 
            let period = (dist / 100.0).powf(1.5) * 365.256;
            
            bodies.push(create_body(
                "Oort",
                size,
                dist,
                get_orbit_speed(period),
                angle,
                (0.8, 0.8, 0.9), 
                Some(0),
                None,
                None,
                None,
                None,
                0.0,
                rng.gen_range(5.0..20.0),
                rng.gen_range(0.0..30.0),
                rng.gen_range(-90.0..90.0), 
                rng.gen_range(0.0..360.0), 
                rng.gen_range(0.0..360.0), 
                rng.gen_range(0.0..0.5),
                "Unknown",
                10.0,
                "Oort Cloud Object",
                None
            ));
        }

        }

        let make_zone_label = |text: &str| -> Option<HtmlElement> {
            let win = web_sys::window()?;
            let doc = win.document()?;
            let container = doc.get_element_by_id("solar-labels")?;
            let el = doc.create_element("div").ok()?;
            el.set_class_name("solar-label solar-zone-label");
            el.set_text_content(Some(text));
            let _ = el.set_attribute("style", "display:none");
            container.append_child(&el).ok()?;
            el.dyn_into::<HtmlElement>().ok()
        };
        let asteroid_belt_label = if system_type == SystemType::Solar { make_zone_label("Asteroid Belt") } else { None };
        let kuiper_belt_label   = if system_type == SystemType::Solar { make_zone_label("Kuiper Belt")   } else { None };
        let oort_cloud_label    = if system_type == SystemType::Solar { make_zone_label("Oort Cloud")     } else { None };

        let earth_body_index = bodies.iter().position(|b| b.name == "Earth");

        #[derive(serde::Deserialize)]
        struct CountryEntry { name: String, lat: f32, lon: f32 }
        let countries_json = include_str!("../assets/countries.json");
        let country_entries: Vec<CountryEntry> = serde_json::from_str(countries_json)
            .expect("Failed to parse countries.json");

        let mut country_labels: Vec<(f32, f32, HtmlElement)> = Vec::new();
        if let Some(container_el) = &labels_container {
            for entry in &country_entries {
                if let Ok(el) = document.create_element("div") {
                    el.set_class_name("solar-label solar-country-label");
                    el.set_text_content(Some(&entry.name));
                    let _ = el.set_attribute("style", "display:none");
                    container_el.append_child(&el).ok();
                    if let Ok(html_el) = el.dyn_into::<HtmlElement>() {
                        country_labels.push((
                            entry.lat.to_radians(),
                            entry.lon.to_radians(),
                            html_el,
                        ));
                    }
                }
            }
        }

        let background_texture = load_texture("projects/solar_system/assets/textures/8k_stars.jpg");
        let background_mesh = Mesh::sphere(1.0, 40, 40, 1.0, 1.0, 1.0);

        let (galaxy_data, galaxy_w, galaxy_h) = generate_milky_way_texture();
        let galaxy_texture = renderer.create_texture_from_rgba(galaxy_w, galaxy_h, &galaxy_data).ok();
        if let Some(tex) = &galaxy_texture {
            renderer.upgrade_texture_from_url(tex, "projects/solar_system/assets/textures/milky_way_esa.jpg");
        }


        let trail_points = 1000;
        let full_circle = 2.0 * std::f32::consts::PI;
        let angle_step = full_circle / trail_points as f32;
        for body in bodies.iter_mut() {
            if body.is_belt { continue; }
            if body.orbit_radius > 0.0 && body.orbit_speed != 0.0 {
                body.trail.reserve(trail_points * 3);
                for j in 0..trail_points {
                    let angle = body.orbit_angle - full_circle + (j as f32 * angle_step);
                    let pos = orbital_position(body, angle);
                    body.trail.push(pos.x);
                    body.trail.push(pos.y);
                    body.trail.push(pos.z);
                }
            }
        }


        if let Ok(Some(list)) = document.query_selector(".body-list") {
            list.set_inner_html(""); // Clear existing
            
            for (i, body) in bodies.iter().enumerate() {
                if body.is_belt { continue; }

                let li = document.create_element("li").unwrap();
                let category = if body.name == "Sun" || body.name == "Black Hole" || body.name.starts_with("Sirius") {
                    "star"
                } else if let Some(parent_idx) = body.parent {
                    if parent_idx == 0 { "planet" } else { "moon" }
                } else {
                    "star"
                };

                let icon_svg = match category {
                    "star" => r#"<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="5"/><path d="M12 1v2M12 21v2M4.22 4.22l1.42 1.42M18.36 18.36l1.42 1.42M1 12h2M21 12h2M4.22 19.78l1.42-1.42M18.36 5.64l1.42-1.42"/></svg>"#,
                    "planet" => r#"<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><circle cx="12" cy="12" r="10"/><path d="M2 12h20"/></svg>"#,
                    "moon" => r#"<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/></svg>"#,
                    _ => ""
                };
                
                li.set_inner_html(&format!("{}<span>{}</span>", icon_svg, body.name));
                
                li.set_attribute("data-category", category).unwrap();
                li.set_attribute("onclick", &format!("selectSolarBody({})", i)).unwrap();
                
                list.append_child(&li).unwrap();
            }
        }

        let mut galaxy_labels = Vec::new();
        if let Some(container) = &labels_container {
            let galaxy_label_data: [(&str, (f32, f32)); 10] = [
                ("Galactic Center", (0.50, 0.55)),
                ("Bar", (0.465, 0.45)),
                ("Near 3kpc Arm", (0.61, 0.47)),
                ("Far 3kpc Arm", (0.40, 0.42)),
                ("Norma Arm", (0.63, 0.52)),
                ("Centaurus Arm", (0.61, 0.58)),
                ("Carina-Sagittarius Arm", (0.72, 0.63)),
                ("Perseus Arm", (0.33, 0.47)),
                ("Outer Arm", (0.27, 0.60)),
                ("Orion Arm", (0.47, 0.66)),
            ];
            for (text, uv) in galaxy_label_data {
                let el = document.create_element("div").unwrap().dyn_into::<HtmlElement>().unwrap();
                el.set_class_name("solar-label galaxy-label");
                el.set_text_content(Some(text));
                let style = el.style();
                style.set_property("display", "none").unwrap();
                style.set_property("font-size", "11px").unwrap();
                style.set_property("letter-spacing", "1.2px").unwrap();
                style.set_property("opacity", "0").unwrap();
                style.set_property("pointer-events", "none").unwrap();
                style.set_property("text-shadow", "0 0 6px rgba(0,0,0,0.9), 0 0 12px rgba(0,0,0,0.8)").unwrap();
                style.set_property("white-space", "nowrap").unwrap();
                container.append_child(&el).unwrap();
                galaxy_labels.push((el, uv));
            }
        }

        let focused_body_index = match system_type {
            SystemType::Solar => Some(3),
            SystemType::BlackHole => Some(1),
            SystemType::Sirius => Some(0),
            SystemType::PsrB1620 => Some(0),
        };
        let initial_camera = if system_type == SystemType::PsrB1620 { 3200.0 } else { 60.0 };

        let utc_sec_today = (now_ms / 1000.0) as f32 % 86400.0;
        let lambda_sun_rad = (43200.0 - utc_sec_today) * 2.0 * std::f32::consts::PI / 86400.0;
        let total_seconds_now = days_since_j2000 * 24.0 * 3600.0;
        for body in &mut bodies {
            if body.rotation_period != 0.0 {
                let period_seconds = body.rotation_period.abs() * 24.0 * 3600.0;
                let rotation_speed = (2.0 * std::f32::consts::PI) / period_seconds;
                if (body.rotation_period - 1.0).abs() < 0.01 {
                    body.current_rotation = -lambda_sun_rad - body.orbit_angle;
                } else {
                    body.current_rotation = (rotation_speed * total_seconds_now as f32) % (2.0 * std::f32::consts::PI);
                }
            }
        }

        let mut initial_positions = Vec::with_capacity(bodies.len());
        compute_positions(&bodies, &mut initial_positions, true);

        let occluder_indices: Vec<usize> = (1..bodies.len()).filter(|&i| !bodies[i].is_belt).collect();
        let mut instance_data = Vec::with_capacity(34500 * 8);
        instance_data.clear();

        SolarSystem {
            renderer,
            bodies,
            camera_distance: initial_camera,
            camera_target_distance: initial_camera,
            camera_rotation: (0.5, 0.0),
            camera_target_rotation: (0.5, 0.0),
            last_time: now_ms,
            is_dragging: false,
            last_mouse_pos: (0, 0),
            time_scale: 1.0,
            current_time: now_ms,
            background_mesh,
            background_texture,
            galaxy_texture,
            focused_body_index,
            belt_mesh,
            beam_mesh,
            beam_core_mesh,
            ring_mesh,
            system_type,
            use_celsius: true,
            asteroid_belt_label,
            kuiper_belt_label,
            oort_cloud_label,
            earth_body_index,
            country_labels,
            positions: initial_positions,
            info_speed_element: None,
            last_speed_text: String::new(),
            galaxy_labels,
            occluder_indices,
            instance_data,
            screen_data: Vec::new(),
            countries_visible: false,
        }
    }

    pub fn select_body(&mut self, index: usize) {
        if index < self.bodies.len() {
            self.focused_body_index = Some(index);
            let body = &self.bodies[index];

            let window = web_sys::window().unwrap();
            let document = window.document().unwrap();

            self.info_speed_element = document.get_element_by_id("info-speed");
            self.last_speed_text.clear();
            
            if let Some(panel) = document.get_element_by_id("solar-info-panel") {
                panel.set_attribute("style", "position: absolute; top: 20px; right: 20px; width: 280px; display: block; pointer-events: auto; padding: 20px;").unwrap();
                panel.set_class_name("panel-glass");
                if let Some(el) = document.get_element_by_id("system-info-content") { let _ = el.set_attribute("style", "display: none;"); }
                if let Some(el) = document.get_element_by_id("body-info-content") { let _ = el.set_attribute("style", "display: block; font-size: 13px; line-height: 1.8; color: var(--text-main);"); }
                if let Some(el) = document.get_element_by_id("info-name") { el.set_text_content(Some(&body.name)); }
                if let Some(el) = document.get_element_by_id("info-mass") { el.set_text_content(Some(&body.mass)); }
                if let Some(el) = document.get_element_by_id("info-radius") { el.set_text_content(Some(&format!("{:.1} km", body.radius * 6371.0 / 0.0042))); }
                if let Some(el) = document.get_element_by_id("info-temp") {
                    let temp_str = if self.use_celsius {
                        format!("{:.0} °C", body.temperature - 273.15)
                    } else {
                        format!("{:.0} K", body.temperature)
                    };
                    el.set_text_content(Some(&temp_str));
                }
                if let Some(el) = document.get_element_by_id("info-speed") {
                    if body.name.trim() == "Sun" || body.name.trim() == "Black Hole" {
                         el.set_text_content(Some("230 km/s (Galactic)"));
                    } else {
                        let speed_km_s = body.orbit_speed.abs() * body.orbit_radius * 1496000.0;
                        el.set_text_content(Some(&format!("{:.2} km/s", speed_km_s)));
                    }
                }
                if let Some(el) = document.get_element_by_id("info-period") { 
                    if body.name.trim() == "Sun" || body.name.trim() == "Black Hole" {
                        el.set_text_content(Some("230,000,000 years (Galactic)"));
                    } else {
                        let period = if body.orbit_speed.abs() > 0.0 {
                            (2.0 * std::f32::consts::PI / body.orbit_speed) / (24.0 * 3600.0)
                        } else {
                            0.0
                        };
                        el.set_text_content(Some(&format!("{:.2} days", period))); 
                    }
                }
                if let Some(el) = document.get_element_by_id("info-eccentricity") { el.set_text_content(Some(&format!("{:.4}", body.eccentricity))); }
                if let Some(el) = document.get_element_by_id("info-desc") { el.set_text_content(Some(&body.description)); }
            }

            let radius = self.bodies[index].radius;
            self.camera_target_distance = (radius * 5.0).max(radius * 1.5);
            self.camera_target_distance = self.camera_target_distance.max(0.0001).min(100000000.0);
        } else {
            self.focused_body_index = None;
            self.info_speed_element = None;
            self.last_speed_text.clear();
            let window = web_sys::window().unwrap();
            let document = window.document().unwrap();
            if let Some(panel) = document.get_element_by_id("solar-info-panel") {
                panel.set_attribute("style", "display: none;").unwrap();
            }
        }
    }

    pub fn toggle_temperature_unit(&mut self) {
        self.use_celsius = !self.use_celsius;
        if let Some(index) = self.focused_body_index {
            self.select_body(index);
        }
    }

    pub fn set_date_from_timestamp(&mut self, timestamp: f64) {
        self.current_time = timestamp;
        let j2000_ms = 946728000000.0;
        let days_since_j2000 = (timestamp - j2000_ms) / (1000.0 * 60.0 * 60.0 * 24.0);
        
        for body in &mut self.bodies {
            if body.orbit_speed.abs() > 0.0 {
                 let n_rad_per_day = body.orbit_speed * 86400.0;
                 let angle_rad = body.mean_longitude_at_epoch.to_radians() + n_rad_per_day * days_since_j2000 as f32;
                 body.orbit_angle = angle_rad % (2.0 * std::f32::consts::PI);
            }
            
            if body.rotation_period != 0.0 {
                let period_seconds = body.rotation_period.abs() * 24.0 * 3600.0;
                let rotation_speed = (2.0 * std::f32::consts::PI) / period_seconds;
                if (body.rotation_period - 1.0).abs() < 0.01 {
                    let utc_sec = (timestamp / 1000.0) as f32 % 86400.0;
                    let lambda_sun = (43200.0 - utc_sec) * 2.0 * std::f32::consts::PI / 86400.0;
                    body.current_rotation = -lambda_sun - body.orbit_angle;
                } else {
                    let total_seconds = days_since_j2000 * 24.0 * 3600.0;
                    body.current_rotation = (rotation_speed * total_seconds as f32) % (2.0 * std::f32::consts::PI);
                }
            }
        }

        compute_positions(&self.bodies, &mut self.positions, true);
    }

    pub fn set_time_scale(&mut self, scale: f32) {
        self.time_scale = scale;
    }

    pub fn get_current_time(&self) -> f64 {
        self.current_time
    }

    pub fn update(&mut self) {
        let now = Date::now();
        let dt = (now - self.last_time) / 1000.0;
        self.last_time = now;
        
        // Prevent huge time jumps if dt is too large (e.g. tab inactive)
        let safe_dt = if dt > 0.1 { 0.1 } else { dt };

        // Smooth zoom: exponential lerp toward target distance
        let zoom_speed = 1.0 - (-10.0_f32 * safe_dt as f32).exp();
        self.camera_distance += (self.camera_target_distance - self.camera_distance) * zoom_speed;
        if self.camera_distance > 5_000_000.0 && self.camera_target_distance > 5_000_000.0 {
            self.camera_distance = self.camera_target_distance;
        }

        let min_cam_dist = self.focused_body_index
            .map(|i| self.bodies[i].radius * 1.5)
            .unwrap_or(0.0001)
            .max(0.0001);
        if self.camera_distance < min_cam_dist {
            self.camera_distance = min_cam_dist;
            self.camera_target_distance = min_cam_dist;
        }

        // Smooth rotation: faster lerp so it feels responsive but still fluid
        let rot_speed = 1.0 - (-15.0_f32 * safe_dt as f32).exp();
        self.camera_rotation.0 += (self.camera_target_rotation.0 - self.camera_rotation.0) * rot_speed;
        self.camera_rotation.1 += (self.camera_target_rotation.1 - self.camera_rotation.1) * rot_speed;

        self.current_time += safe_dt * 1000.0 * self.time_scale as f64;

        if let Some(idx) = self.focused_body_index {
            if idx < self.bodies.len() {
                let speed_kmh = {
                    let body = &self.bodies[idx];
                    if body.orbit_radius > 0.0 {
                        let m = body.orbit_angle;
                        let e = body.eccentricity;
                        let big_e = m + e * m.sin();
                        let x_orb = body.orbit_radius * (big_e.cos() - e);
                        let z_orb = body.orbit_radius * (1.0 - e*e).sqrt() * big_e.sin();
                        let r = (x_orb*x_orb + z_orb*z_orb).sqrt();
                        let n = body.orbit_speed.abs();
                        let a = body.orbit_radius;
                        if r > 0.0 {
                            let v_sim = n * a * ((2.0 * a / r) - 1.0).abs().sqrt();
                            let scale = 6371.0 / 0.0042;
                            v_sim * scale * 3600.0
                        } else {
                            0.0
                        }
                    } else {
                        0.0
                    }
                };
                let text = format!("{:.0} km/h", speed_kmh);
                if text != self.last_speed_text {
                    if let Some(el) = &self.info_speed_element {
                        el.set_text_content(Some(&text));
                    }
                    self.last_speed_text = text;
                }
            }
        }

        let safe_dt_f = safe_dt as f32;
        for i in 0..self.bodies.len() {
            let body = &mut self.bodies[i];
            if body.orbit_speed.abs() > 0.0 {
                body.orbit_angle += body.orbit_speed * safe_dt_f * self.time_scale;
                body.orbit_angle %= 2.0 * std::f32::consts::PI;
            }

            if body.rotation_period != 0.0 {
                let period_seconds = body.rotation_period.abs() * 24.0 * 3600.0;
                let rotation_speed = (2.0 * std::f32::consts::PI) / period_seconds;
                body.current_rotation += rotation_speed * safe_dt_f * self.time_scale;
                body.current_rotation %= 2.0 * std::f32::consts::PI;
                if body.cloud_texture.is_some() || body.proc_clouds {
                    body.cloud_rotation += rotation_speed * 0.2 * safe_dt_f * self.time_scale;
                    body.cloud_rotation %= 2.0 * std::f32::consts::PI;
                }
            }
        }

        let belts_visible = self.camera_distance < 20_000_000.0;
        compute_positions(&self.bodies, &mut self.positions, belts_visible);

        let two_pi = 2.0 * std::f32::consts::PI;
        let angle_step = two_pi / 1000.0;
        for body in self.bodies.iter_mut() {
            if body.orbit_radius <= 0.0 || body.is_belt { continue; }

            let current_angle = body.orbit_angle % two_pi;
            let last_angle = body.last_trail_angle % two_pi;
            let mut diff = current_angle - last_angle;
            if diff < 0.0 {
                diff += two_pi;
            }

            if diff >= angle_step {
                let steps = (diff / angle_step).floor() as usize;
                let steps_to_add = steps.min(1000);

                for k in 1..=steps_to_add {
                    let a_angle = body.last_trail_angle + (k as f32 * angle_step);
                    let pos = orbital_position(body, a_angle);
                    body.trail.push(pos.x);
                    body.trail.push(pos.y);
                    body.trail.push(pos.z);
                }

                body.last_trail_angle += steps as f32 * angle_step;
                body.last_trail_angle %= two_pi;

                if body.trail.len() > 4000 * 3 {
                    let excess = body.trail.len() - 3000 * 3;
                    body.trail.drain(0..excess);
                }
            }
        }
    }

    pub fn render(&mut self, width: i32, height: i32) {
        let dpr = web_sys::window().map(|w| w.device_pixel_ratio() as f32).unwrap_or(1.0).max(1.0);
        self.renderer.clear(0.0, 0.0, 0.0);
        self.renderer.resize((width as f32 * dpr) as i32, (height as f32 * dpr) as i32);
        self.renderer.enable_depth_test();

        let positions = &self.positions;

        let target = if let Some(idx) = self.focused_body_index {
            positions[idx]
        } else {
            Vector3::new(0.0, 0.0, 0.0)
        };

        let aspect = width as f32 / height as f32;
        let near_plane = (self.camera_distance * 0.02).clamp(1e-5, 0.5);
        let far_plane = if self.camera_distance > 2_000_000.0 {
            300_000_000_000.0
        } else {
            (self.camera_distance * 200.0).clamp(20_000.0, 400_000_000.0)
        };
        let projection = Matrix4::new_perspective(aspect, 45.0 * std::f32::consts::PI / 180.0, near_plane, far_plane);
        




        
        let rel_cam_x = self.camera_distance * self.camera_rotation.0.cos() * self.camera_rotation.1.sin();
        let rel_cam_y = self.camera_distance * self.camera_rotation.0.sin();
        let rel_cam_z = self.camera_distance * self.camera_rotation.0.cos() * self.camera_rotation.1.cos();

        let view = Matrix4::look_at_rh(
            &Point3::new(rel_cam_x, rel_cam_y, rel_cam_z),
            &Point3::new(0.0, 0.0, 0.0),
            &Vector3::y(),
        );




        let star_rel = positions[0] - target;
        self.renderer.set_light_position(star_rel.x, star_rel.y, star_rel.z);

        let stars_fade = if self.camera_distance <= 20_000_000.0 {
            1.0
        } else {
            (1.0 - (self.camera_distance - 20_000_000.0) / 60_000_000.0).max(0.0)
        };

        self.renderer.gl.disable(web_sys::WebGl2RenderingContext::DEPTH_TEST);

        self.renderer.gl.uniform1i(Some(&self.renderer.u_use_lighting_location), 0);

        if stars_fade > 0.003 {
            self.renderer.set_global_alpha(stars_fade);
            self.renderer.gl.enable(web_sys::WebGl2RenderingContext::BLEND);
            self.renderer.gl.blend_func(web_sys::WebGl2RenderingContext::SRC_ALPHA, web_sys::WebGl2RenderingContext::ONE_MINUS_SRC_ALPHA);
            self.renderer.draw_mesh(
                &self.background_mesh,
                rel_cam_x, rel_cam_y, rel_cam_z,
                5000.0, 5000.0, 5000.0,
                0.0, 0.0, 0.0,
                &projection,
                &view,
                self.background_texture.as_ref(),
                None,
                None,
                false,
                None,
                false,
                false,
                false,
                None,
                None,
                None,
                None,
                false
            );
            self.renderer.gl.disable(web_sys::WebGl2RenderingContext::BLEND);
            self.renderer.set_global_alpha(1.0);
        }
        self.renderer.gl.uniform1i(Some(&self.renderer.u_use_lighting_location), 1);
        
        self.renderer.gl.disable(web_sys::WebGl2RenderingContext::DEPTH_TEST);
        self.renderer.gl.depth_mask(false);
        for (i, body) in self.bodies.iter().enumerate() {
            if !body.trail.is_empty() && self.camera_distance <= 5_000_000.0 && !body.is_belt {
                let offset = if let Some(pidx) = body.parent {
                    positions[pidx] - target
                } else {
                    Vector3::new(0.0, 0.0, 0.0) - target
                };
                self.renderer.draw_lines(
                    &body.trail,
                    body.color.0 * 0.5,
                    body.color.1 * 0.5,
                    body.color.2 * 0.5,
                    (offset.x, offset.y, offset.z),
                    &projection,
                    &view
                );
            }
        }
        self.renderer.gl.enable(web_sys::WebGl2RenderingContext::DEPTH_TEST);
        self.renderer.gl.depth_mask(true);

        self.instance_data.clear();
        let mut asteroid_count = 0;

        let belt_alpha = if self.camera_distance <= 2_000_000.0 {
            1.0
        } else {
            (1.0 - (self.camera_distance - 2_000_000.0) / 18_000_000.0).max(0.0)
        };

        self.screen_data.clear();

        for (i, body) in self.bodies.iter().enumerate() {
            let abs_pos = positions[i];
            let pos = abs_pos - target;
            
            let dx = rel_cam_x - pos.x;
            let dy = rel_cam_y - pos.y;
            let dz = rel_cam_z - pos.z;
            let dist = (dx*dx + dy*dy + dz*dz).sqrt();
            
            if body.is_belt {
                if belt_alpha < 0.02 { continue; }
                let scale_factor = 0.0004;
                let min_size = (dist * scale_factor).min(300.0);
                let render_radius = if min_size > body.radius { min_size } else { body.radius };

                self.instance_data.push(pos.x);
                self.instance_data.push(pos.y);
                self.instance_data.push(pos.z);
                self.instance_data.push(render_radius);
                self.instance_data.push(body.color.0);
                self.instance_data.push(body.color.1);
                self.instance_data.push(body.color.2);
                self.instance_data.push(1.0);
                asteroid_count += 1;
                continue;
            }

            let scale_factor = 0.002;
            let min_size = dist * scale_factor; 
            
            let (render_radius, use_texture) = if min_size > body.radius && body.radius >= 0.001 {
                (min_size, false)
            } else {
                (body.radius, true)
            };
            
            let texture_to_use = if use_texture {
                body.texture.as_ref()
            } else {
                None
            };

            let night_texture_to_use = if use_texture {
                body.night_texture.as_ref()
            } else {
                None
            };
            
            let is_star = body.name == "Sun" || body.name == "Sirius A" || body.name == "Sirius B" || body.name == "PSR B1620-26";

            if self.camera_distance > 5_000_000.0 && !is_star && body.name != "Black Hole" {
                continue;
            }

            let color_override = if texture_to_use.is_none() || is_star {
                Some(body.color)
            } else {
                None
            };

            let should_use_lighting = use_texture && body.name != "Sun" && body.name != "Black Hole" && body.name != "Sirius A";
            let is_black_hole = body.name == "Black Hole";
            

            let final_render_radius = if is_black_hole { 0.3 } else { render_radius };

            let body_shadow_list = if should_use_lighting {
                collect_shadow_occluders(&self.bodies, positions, &self.occluder_indices, target, star_rel, i, 4)
            } else {
                Vec::new()
            };
            self.renderer.set_shadow_occluders(&body_shadow_list);

            let ring_shadow_params: Option<((f32, f32, f32), (f32, f32, f32), f32, f32)> = if body.ring_texture.is_some() && use_texture {
                let inner_uv = body.ring_inner_radius.unwrap_or(0.15);
                Some(((0.0, body.axial_tilt.cos(), body.axial_tilt.sin()), (pos.x, pos.y, pos.z), inner_uv * 2.0 * body.ring_radius, body.ring_radius))
            } else {
                None
            };
            match &ring_shadow_params {
                Some((n, c, i, o)) => self.renderer.set_ring_shadow(true, *n, *c, *i, *o),
                None => self.renderer.set_ring_shadow(false, (0.0, 1.0, 0.0), (0.0, 0.0, 0.0), 0.0, 0.0),
            }

            if is_star {
                if let Some(loc) = &self.renderer.u_time_location {
                    self.renderer.gl.uniform1f(Some(loc), (self.current_time / 1000.0) as f32);
                }
            }

            if body.name == "PSR B1620-26" {
                let (st, ct) = body.axial_tilt.sin_cos();
                let (sp, cp) = body.current_rotation.sin_cos();
                self.renderer.set_magnetic_axis((st * sp, ct, st * cp));
            }

            self.renderer.draw_mesh(
                &body.mesh,
                pos.x, pos.y, pos.z,
                final_render_radius, final_render_radius, final_render_radius,
                body.axial_tilt, body.current_rotation, 0.0,
                &projection,
                &view,
                texture_to_use,
                night_texture_to_use,
                color_override,
                false,
                None,
                should_use_lighting,
                is_black_hole,
                body.is_frozen,
                Some((rel_cam_x, rel_cam_y, rel_cam_z)),
                if is_black_hole { self.background_texture.as_ref() } else { None },
                photometry_preset(&body.name),
                atmosphere_preset(&body.name),
                is_star
            );
            self.renderer.set_magnetic_axis((0.0, 0.0, 0.0));

            if use_texture {
                if let Some(ring_tex) = &body.ring_texture {
                    let mut ring_shadow_list: Vec<[f32; 4]> = Vec::with_capacity(4);
                    ring_shadow_list.push([pos.x, pos.y, pos.z, final_render_radius]);
                    ring_shadow_list.extend(body_shadow_list.iter().cloned().take(3));
                    self.renderer.set_shadow_occluders(&ring_shadow_list);
                    self.renderer.set_ring_shadow(false, (0.0, 1.0, 0.0), (0.0, 0.0, 0.0), 0.0, 0.0);

                    self.renderer.gl.enable(web_sys::WebGl2RenderingContext::BLEND);
                    self.renderer.gl.blend_func(web_sys::WebGl2RenderingContext::SRC_ALPHA, web_sys::WebGl2RenderingContext::ONE_MINUS_SRC_ALPHA);
                    
                    
                    self.renderer.draw_mesh(
                        &self.ring_mesh,
                        pos.x, pos.y, pos.z,
                        body.ring_radius, body.ring_radius, body.ring_radius,
                        body.axial_tilt + std::f32::consts::FRAC_PI_2, 0.0, 0.0,
                        &projection,
                        &view,
                        Some(ring_tex),
                        None,
                        None,
                        true,
                        body.ring_inner_radius,
                        true,
                        false,
                        body.is_frozen,
                        None,
                        None,
                        None,
                        None,
                        false
                    );
                    
                    self.renderer.gl.disable(web_sys::WebGl2RenderingContext::BLEND);

                    if let Some((n, c, i, o)) = &ring_shadow_params {
                        self.renderer.set_ring_shadow(true, *n, *c, *i, *o);
                    }
                }

                if let Some(cloud_tex) = &body.cloud_texture {
                    self.renderer.set_shadow_occluders(&body_shadow_list);
                    self.renderer.gl.enable(web_sys::WebGl2RenderingContext::BLEND);
                    self.renderer.gl.blend_func(web_sys::WebGl2RenderingContext::ONE, web_sys::WebGl2RenderingContext::ONE);
                    self.renderer.draw_mesh(
                        &body.mesh,
                        pos.x, pos.y, pos.z,
                        render_radius * 1.02, render_radius * 1.02, render_radius * 1.02,
                        body.axial_tilt, body.current_rotation + body.cloud_rotation, 0.0,
                        &projection,
                        &view,
                        Some(cloud_tex),
                        None,
                        None,
                        false,
                        None,
                        true,
                        false,
                        body.is_frozen,
                        None,
                        None,
                        None,
                        None,
                        false
                    );
                    self.renderer.gl.disable(web_sys::WebGl2RenderingContext::BLEND);
                } else if body.proc_clouds {
                    if let Some(loc) = &self.renderer.u_is_cloud_location {
                        self.renderer.gl.uniform1i(Some(loc), 1);
                    }
                    if let Some(loc) = &self.renderer.u_time_location {
                        self.renderer.gl.uniform1f(Some(loc), body.cloud_rotation);
                    }
                    if let Some(loc) = &self.renderer.u_cloud_rot_offset {
                        self.renderer.gl.uniform1f(Some(loc), body.cloud_rotation);
                    }
                    self.renderer.gl.enable(web_sys::WebGl2RenderingContext::BLEND);
                    self.renderer.gl.blend_func(
                        web_sys::WebGl2RenderingContext::SRC_ALPHA,
                        web_sys::WebGl2RenderingContext::ONE_MINUS_SRC_ALPHA,
                    );
                    self.renderer.draw_mesh(
                        &body.mesh,
                        pos.x, pos.y, pos.z,
                        render_radius * 1.025, render_radius * 1.025, render_radius * 1.025,
                        body.axial_tilt, body.current_rotation + body.cloud_rotation, 0.0,
                        &projection,
                        &view,
                        None,
                        None,
                        None,
                        false,
                        None,
                        true,
                        false,
                        body.is_frozen,
                        Some((rel_cam_x, rel_cam_y, rel_cam_z)),
                        texture_to_use,
                        None,
                        None,
                        false
                    );
                    self.renderer.gl.disable(web_sys::WebGl2RenderingContext::BLEND);
                    if let Some(loc) = &self.renderer.u_is_cloud_location {
                        self.renderer.gl.uniform1i(Some(loc), 0);
                    }
                }
            }
            
            if let Some(element) = &body.label_element {
                let center_world = Vector4::new(pos.x, pos.y, pos.z, 1.0);
                let view_pos = view * center_world;

                let top_view = view_pos + Vector4::new(0.0, body.radius, 0.0, 0.0);
                
                let clip_center = projection * view_pos;
                let clip_top = projection * top_view;
                
                if clip_center.w > 0.0 {
                    let ndc_center_x = clip_center.x / clip_center.w;
                    let ndc_center_y = clip_center.y / clip_center.w;
                    let ndc_top_y = clip_top.y / clip_top.w;
                    
                    if ndc_center_x >= -1.0 && ndc_center_x <= 1.0 && ndc_center_y >= -1.0 && ndc_center_y <= 1.0 {
                        let screen_x = (ndc_center_x + 1.0) * width as f32 / 2.0;
                        let screen_cy = (1.0 - ndc_center_y) * height as f32 / 2.0;
                        let screen_ty = (1.0 - ndc_top_y) * height as f32 / 2.0;
                        
                        let radius_px = (screen_cy - screen_ty).abs();
                        let label_y = screen_cy - radius_px - 20.0;
                        
                        self.screen_data.push(BodyScreenData {
                            index: i,
                            screen_x,
                            screen_y: screen_cy,
                            label_y,
                            radius_px,
                            depth: dist,
                        });
                    } else {
                        hide_label(element);
                    }
                } else {
                    hide_label(element);
                }
            }
        }

        if self.system_type == SystemType::PsrB1620 {
            let ppos = positions[0] - target;
            let pulsar = &self.bodies[0];
            let beam_len = 300.0;
            self.renderer.gl.enable(web_sys::WebGl2RenderingContext::BLEND);
            self.renderer.gl.blend_func(web_sys::WebGl2RenderingContext::SRC_ALPHA, web_sys::WebGl2RenderingContext::ONE);
            self.renderer.set_global_alpha(0.30);
            self.renderer.gl.depth_mask(false);
            let (sp, cp) = pulsar.current_rotation.sin_cos();
            for flip in [0.0f32, std::f32::consts::PI] {
                let (st, ct) = (pulsar.axial_tilt + flip).sin_cos();
                let rot_x = (st * cp).asin();
                let rot_z = (-st * sp).atan2(ct);
                for mesh in [&self.beam_mesh, &self.beam_core_mesh] {
                    self.renderer.draw_mesh(
                        mesh,
                        ppos.x, ppos.y, ppos.z,
                        beam_len, beam_len, beam_len,
                        rot_x, 0.0, rot_z,
                        &projection,
                        &view,
                        None,
                        None,
                        None,
                        false,
                        None,
                        false,
                        false,
                        false,
                        Some((rel_cam_x, rel_cam_y, rel_cam_z)),
                        None,
                        None,
                        None,
                        false,
                    );
                }
            }
            self.renderer.set_global_alpha(1.0);
            self.renderer.gl.depth_mask(true);
            self.renderer.gl.disable(web_sys::WebGl2RenderingContext::BLEND);
        }

        for data in &self.screen_data {
            let mut is_occluded = false;
            for other in &self.screen_data {
                if data.index == other.index { continue; }
                
                if other.depth < data.depth {
                    let dx = data.screen_x - other.screen_x;
                    let dy = data.screen_y - other.screen_y;
                    let dist_sq = dx*dx + dy*dy;
                    if dist_sq < (other.radius_px * other.radius_px) {
                        is_occluded = true;
                        break;
                    }
                }
            }
            
            let hide_near_parent = {
                let parent_idx_opt = self.bodies[data.index].parent;
                if let Some(parent_idx) = parent_idx_opt {
                    if self.bodies[parent_idx].parent.is_some() {
                        self.screen_data.iter().any(|d| {
                            if d.index != parent_idx { return false; }
                            let dx = data.screen_x - d.screen_x;
                            let dy = data.label_y - d.label_y;
                            dx*dx + dy*dy < 40.0*40.0
                        })
                    } else { false }
                } else { false }
            };

            let oort_mode = self.camera_distance > 30_000.0;
            if let Some(element) = &self.bodies[data.index].label_element {
                let body_name = &self.bodies[data.index].name;
                let is_sun = body_name == "Sun" && self.system_type == SystemType::Solar;
                if oort_mode {
                    if is_sun {
                        element.set_text_content(Some("Solar System"));
                        place_label(element, data.screen_x, data.label_y, "-50%,-100%");
                    } else {
                        hide_label(element);
                    }
                } else {
                    if is_sun { element.set_text_content(Some("Sun")); }
                    if is_occluded || hide_near_parent {
                        hide_label(element);
                    } else {
                        place_label(element, data.screen_x, data.label_y, "-50%,-100%");
                    }
                }
            }
        }

        for (belt_radius, min_dist, max_dist, label_ref) in [
            (270.0f32,    150.0f32,      2_500.0f32,      self.asteroid_belt_label.as_ref()),
            (4000.0f32,   1_500.0f32,   30_000.0f32,      self.kuiper_belt_label.as_ref()),
            (600_000.0f32, 40_000.0f32, f32::MAX,           self.oort_cloud_label.as_ref()),
        ] {
            if let Some(element) = label_ref {
                if self.camera_distance < min_dist || self.camera_distance > max_dist {
                    hide_label(element);
                    continue;
                }
                let mut best_sx = 0.0f32;
                let mut best_sy = f32::MAX;
                let mut found = false;
                for k in 0..8u32 {
                    let angle = k as f32 * std::f32::consts::PI / 4.0;
                    let wx = belt_radius * angle.cos();
                    let wz = belt_radius * angle.sin();
                    let world_pt = Vector4::new(wx, 0.0f32, wz, 1.0);
                    let view_pt = view * world_pt;
                    let clip_pt = projection * view_pt;
                    if clip_pt.w <= 0.0 { continue; }
                    let ndcx = clip_pt.x / clip_pt.w;
                    let ndcy = clip_pt.y / clip_pt.w;
                    if ndcx < -0.95 || ndcx > 0.95 || ndcy < -0.95 || ndcy > 0.95 { continue; }
                    let sx = (ndcx + 1.0) * width as f32 / 2.0;
                    let sy = (1.0 - ndcy) * height as f32 / 2.0;
                    if sy < best_sy { best_sy = sy; best_sx = sx; found = true; }
                }
                if found {
                    place_label(element, best_sx, best_sy - 20.0, "-50%,-100%");
                } else {
                    hide_label(element);
                }
            }
        }

        if let Some(ei) = self.earth_body_index {
            let earth_rel_pos = positions[ei] - target;
            let cam_ex = rel_cam_x - earth_rel_pos.x;
            let cam_ey = rel_cam_y - earth_rel_pos.y;
            let cam_ez = rel_cam_z - earth_rel_pos.z;
            let dist_to_earth = (cam_ex*cam_ex + cam_ey*cam_ey + cam_ez*cam_ez).sqrt();
            let earth_radius = self.bodies[ei].radius;
            let show = dist_to_earth < earth_radius * 20.0;
            if show {
                self.countries_visible = true;
                let cr = self.bodies[ei].current_rotation;
                let at = self.bodies[ei].axial_tilt;
                let (scr, ccr) = cr.sin_cos();
                let (sat, cat) = at.sin_cos();
                for (lat, lon, element) in &self.country_labels {
                    let px = -(lat.cos() * lon.cos());
                    let py = lat.sin();
                    let pz = lat.cos() * lon.sin();
                    let x1 = px * ccr + pz * scr;
                    let y1 = py;
                    let z1 = -px * scr + pz * ccr;
                    let x2 = x1;
                    let y2 = y1 * cat - z1 * sat;
                    let z2 = y1 * sat + z1 * cat;
                    let dot = x2 * cam_ex + y2 * cam_ey + z2 * cam_ez;
                    if dot < earth_radius * 1.5 {
                        hide_label(element);
                        continue;
                    }
                    let wx = earth_rel_pos.x + earth_radius * x2;
                    let wy = earth_rel_pos.y + earth_radius * y2;
                    let wz = earth_rel_pos.z + earth_radius * z2;
                    let clip_pt = projection * view * Vector4::new(wx, wy, wz, 1.0);
                    if clip_pt.w <= 0.0 {
                        hide_label(element);
                        continue;
                    }
                    let ndcx = clip_pt.x / clip_pt.w;
                    let ndcy = clip_pt.y / clip_pt.w;
                    if ndcx < -1.0 || ndcx > 1.0 || ndcy < -1.0 || ndcy > 1.0 {
                        hide_label(element);
                        continue;
                    }
                    let sx = (ndcx + 1.0) * width as f32 / 2.0;
                    let sy = (1.0 - ndcy) * height as f32 / 2.0;
                    place_label(element, sx, sy, "-50%,-50%");
                }
            } else if self.countries_visible {
                self.countries_visible = false;
                for (_, _, element) in &self.country_labels {
                    hide_label(element);
                }
            }
        }

        let mut galaxy_label_state: Option<((f32, f32), f32, f32)> = None;
        if let Some(galaxy_tex) = &self.galaxy_texture {
            let t = ((self.camera_distance - 30_000_000.0) / 190_000_000.0).clamp(0.0, 1.0);
            let eased = t * t * (3.0 - 2.0 * t);
            let galaxy_fade = eased;
            if galaxy_fade > 0.005 {
                let star_clip = projection * view * Vector4::new(star_rel.x, star_rel.y, star_rel.z, 1.0);
                if star_clip.w > 0.0 {
                    let ndc_x = star_clip.x / star_clip.w;
                    let ndc_y = star_clip.y / star_clip.w;
                    if ndc_x >= -1.3 && ndc_x <= 1.3 && ndc_y >= -1.3 && ndc_y <= 1.3 {
                        let sun_px = ((ndc_x + 1.0) * width as f32 / 2.0, (ndc_y + 1.0) * height as f32 / 2.0);
                        let radius_px = height as f32 * (1.8 - 0.7 * eased);
                        let center = (sun_px.0 + radius_px * 0.094, sun_px.1 + radius_px * 0.264);
                        self.renderer.gl.enable(web_sys::WebGl2RenderingContext::BLEND);
                        self.renderer.gl.blend_func(web_sys::WebGl2RenderingContext::SRC_ALPHA, web_sys::WebGl2RenderingContext::ONE);
                        self.renderer.draw_screen_texture(galaxy_tex, (center.0 * dpr, center.1 * dpr), radius_px * dpr, 1.3, 0.2, galaxy_fade);
                        self.renderer.gl.disable(web_sys::WebGl2RenderingContext::BLEND);
                        galaxy_label_state = Some((center, radius_px, galaxy_fade));
                    }
                }
            }
        }

        if let Some((gc, gr, gf)) = galaxy_label_state {
            let q = 1.3f32;
            let rot = 0.2f32;
            let (rc, rs) = (rot.cos(), rot.sin());
            for (el, uv) in &self.galaxy_labels {
                let prx = (uv.0 - 0.5) * 2.0;
                let pry = -(uv.1 - 0.5) * 2.0;
                let px = prx * rc + (pry / q) * rs;
                let py = -prx * rs + (pry / q) * rc;
                let sx = gc.0 + gr * px;
                let sy = height as f32 - (gc.1 + gr * py);
                let style = el.style();
                style.set_property("display", "block").unwrap();
                style.set_property("left", &format!("{}px", sx)).unwrap();
                style.set_property("top", &format!("{}px", sy)).unwrap();
                style.set_property("opacity", &format!("{:.2}", gf)).unwrap();
            }
        } else {
            for (el, _) in &self.galaxy_labels {
                el.style().set_property("display", "none").unwrap();
            }
        }

        if asteroid_count > 0 {
            self.renderer.gl.enable(web_sys::WebGl2RenderingContext::BLEND);
            self.renderer.gl.blend_func(web_sys::WebGl2RenderingContext::SRC_ALPHA, web_sys::WebGl2RenderingContext::ONE_MINUS_SRC_ALPHA);
            self.renderer.draw_instanced_billboards(
                &self.belt_mesh,
                &self.instance_data,
                asteroid_count,
                &projection,
                &view,
                belt_alpha,
            );
            self.renderer.gl.disable(web_sys::WebGl2RenderingContext::BLEND);
        }

        if self.system_type != SystemType::BlackHole {
            let mut glow_occluded = false;
            if let Some(idx) = self.focused_body_index {
                if idx != 0 && idx < self.bodies.len() {
                    let fb = &self.bodies[idx];
                    if fb.texture.is_some() && self.camera_distance <= fb.radius * 500.0 {
                        let cam = Vector3::new(rel_cam_x, rel_cam_y, rel_cam_z);
                        let to_sun = star_rel - cam;
                        let sun_dist = to_sun.norm();
                        if sun_dist > 1e-6 {
                            let dir = to_sun / sun_dist;
                            let b = cam.dot(&dir);
                            let c = cam.dot(&cam) - fb.radius * fb.radius;
                            let disc = b * b - c;
                            if disc >= 0.0 {
                                let t = -b - disc.sqrt();
                                if t > 0.0 && t < sun_dist {
                                    glow_occluded = true;
                                }
                            }
                        }
                    }
                }
            }
            if !glow_occluded {
                let t = ((self.camera_distance - 2_000_000.0) / 148_000_000.0).clamp(0.0, 1.0);
                let far_fade = 1.0 - t * t * (3.0 - 2.0 * t);
                if far_fade > 0.01 {
                    let base = if self.system_type == SystemType::Sirius || self.system_type == SystemType::PsrB1620 {
                        (0.65, 0.78, 1.0)
                    } else {
                        (1.0, 0.93, 0.72)
                    };
                    let primary_color = (base.0 * far_fade, base.1 * far_fade, base.2 * far_fade);
                    self.star_glow(star_rel, self.bodies[0].radius, primary_color, 9.0, 2.0, &projection, &view, width, height, dpr);
                }
            }
        }
    }

    fn star_glow(&self, rel: Vector3<f32>, radius: f32, color: (f32, f32, f32), glow_scale: f32, min_px: f32, projection: &Matrix4<f32>, view: &Matrix4<f32>, width: i32, height: i32, dpr: f32) {
        let clip = projection * view * Vector4::new(rel.x, rel.y, rel.z, 1.0);
        if clip.w <= 0.0 { return; }
        let ndc_x = clip.x / clip.w;
        let ndc_y = clip.y / clip.w;
        if ndc_x < -1.3 || ndc_x > 1.3 || ndc_y < -1.3 || ndc_y > 1.3 { return; }
        let gx = (ndc_x + 1.0) * width as f32 / 2.0;
        let gy = (ndc_y + 1.0) * height as f32 / 2.0;
        let top = projection * view * Vector4::new(rel.x, rel.y + radius, rel.z, 1.0);
        let rpx = if top.w > 0.0 {
            ((top.y / top.w - ndc_y).abs() * height as f32 / 2.0).max(2.0)
        } else {
            2.0
        };
        let atten = (48.0 / rpx).clamp(0.12, 1.0);
        let color = (color.0 * atten, color.1 * atten, color.2 * atten);
        self.renderer.draw_screen_glow((gx * dpr, gy * dpr), (rpx * glow_scale).max(min_px) * dpr, color);
    }

    pub fn handle_input(&mut self, key: &str) {
        match key {
            "ArrowUp" => {
                let f = if self.camera_target_distance > 50.0 { 1.0 / 1.35 } else { 0.9 };
                self.camera_target_distance *= f;
                self.camera_target_distance = self.camera_target_distance.max(0.0001);
            },
            "ArrowDown" => {
                let f = if self.camera_target_distance > 50.0 { 1.35 } else { 1.1 };
                self.camera_target_distance *= f;
                self.camera_target_distance = self.camera_target_distance.min(50000000000.0);
            },
            "ArrowLeft" => self.camera_target_rotation.1 -= 0.1,
            "ArrowRight" => self.camera_target_rotation.1 += 0.1,
            _ => {}
        }
    }

    pub fn handle_mouse_down(&mut self, x: i32, y: i32) {
        self.is_dragging = true;
        self.last_mouse_pos = (x, y);
    }

    pub fn handle_mouse_up(&mut self) {
        self.is_dragging = false;
    }

    pub fn handle_mouse_move(&mut self, x: i32, y: i32) {
        if self.is_dragging {
            let dx = x - self.last_mouse_pos.0;
            let dy = y - self.last_mouse_pos.1;

            if self.camera_distance <= 20_000_000.0 {
                let zoom_factor = 1.0 + self.camera_distance.max(1.0).log10().max(0.0) * 0.7;
                let sensitivity = 0.01 / zoom_factor;
                self.camera_target_rotation.1 += dx as f32 * sensitivity;
                self.camera_target_rotation.0 += dy as f32 * sensitivity;
                self.camera_target_rotation.0 = self.camera_target_rotation.0.max(-1.5).min(1.5);
            }

            self.last_mouse_pos = (x, y);
        }
    }

    pub fn handle_wheel(&mut self, delta: f32) {
        let zoom_sensitivity = if self.camera_target_distance > 50.0 { 0.004 } else { 0.0012 };
        let factor = (delta * zoom_sensitivity).exp();
        self.camera_target_distance *= factor;
        self.camera_target_distance = self.camera_target_distance.max(0.0001).min(50000000000.0);
    }

    pub fn pick_body(&self, x: i32, y: i32, width: i32, height: i32) -> i32 {
        let positions = &self.positions;

        let target = if let Some(idx) = self.focused_body_index {
            positions[idx]
        } else {
            nalgebra::Vector3::zeros()
        };

        let rel_cam_x = self.camera_distance * self.camera_rotation.0.cos() * self.camera_rotation.1.sin();
        let rel_cam_y = self.camera_distance * self.camera_rotation.0.sin();
        let rel_cam_z = self.camera_distance * self.camera_rotation.0.cos() * self.camera_rotation.1.cos();
        let cam_origin = nalgebra::Vector3::new(rel_cam_x, rel_cam_y, rel_cam_z);

        let aspect = width as f32 / height as f32;
        let fov_y = 45.0_f32.to_radians();
        let near_plane = (self.camera_distance * 0.02).clamp(1e-5, 0.5);
        let far_plane = if self.camera_distance > 2_000_000.0 {
            300_000_000_000.0
        } else {
            (self.camera_distance * 200.0).clamp(20_000.0, 400_000_000.0)
        };
        let projection = nalgebra::Matrix4::new_perspective(aspect, fov_y, near_plane, far_plane);
        let view = nalgebra::Matrix4::look_at_rh(
            &nalgebra::Point3::new(rel_cam_x, rel_cam_y, rel_cam_z),
            &nalgebra::Point3::new(0.0, 0.0, 0.0),
            &nalgebra::Vector3::y(),
        );

        let ndc_x = (2.0 * x as f32 / width as f32) - 1.0;
        let ndc_y = 1.0 - (2.0 * y as f32 / height as f32);

        let inv_proj = projection.try_inverse().unwrap();
        let inv_view = view.try_inverse().unwrap();

        let clip = nalgebra::Vector4::new(ndc_x, ndc_y, -1.0, 1.0);
        let mut eye = inv_proj * clip;
        eye.z = -1.0;
        eye.w = 0.0;
        let world = inv_view * eye;
        let ray_dir = nalgebra::Vector3::new(world.x, world.y, world.z).normalize();

        let mut best_t = f32::MAX;
        let mut best_idx: i32 = -1;

        for (i, body) in self.bodies.iter().enumerate() {
            if body.is_belt {
                continue;
            }
            let center = positions[i] - target;
            let oc = cam_origin - center;

            let dist_to_cam = oc.norm();
            let pick_radius = (body.radius).max(dist_to_cam * 0.002) * 3.0;

            let b = 2.0 * oc.dot(&ray_dir);
            let c = oc.dot(&oc) - pick_radius * pick_radius;
            let discriminant = b * b - 4.0 * c;

            if discriminant >= 0.0 {
                let t = (-b - discriminant.sqrt()) * 0.5;
                if t > 0.001 && t < best_t {
                    best_t = t;
                    best_idx = i as i32;
                }
            }
        }

        best_idx
    }

    pub fn load_satellite(&mut self, bytes: &[u8]) {
        let mesh = Mesh::from_gltf(bytes).unwrap_or_else(|e| {
            web_sys::console::error_1(&format!("GLTF Load Error: {}", e).into());
            Mesh::sphere(1.0, 10, 10, 0.8, 0.8, 0.9)
        });

        let window = web_sys::window().unwrap();
        let document = window.document().unwrap();
        let labels_container = document.get_element_by_id("solar-labels");

        let label_element = if let Some(container) = &labels_container {
            let el = document.create_element("div").unwrap();
            el.set_class_name("solar-label");
            el.set_text_content(Some("Voyager"));
            container.append_child(&el).unwrap();
            el.dyn_into::<HtmlElement>().ok()
        } else {
            None
        };

        let idx = self.bodies.len();

        if let Ok(Some(list)) = document.query_selector(".body-list") {
            let li = document.create_element("li").unwrap();
            let icon_svg = r#"<svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><rect x="9" y="9" width="6" height="6" rx="1"/><line x1="3" y1="12" x2="9" y2="12"/><line x1="15" y1="12" x2="21" y2="12"/><line x1="12" y1="3" x2="12" y2="9"/><line x1="12" y1="15" x2="12" y2="21"/></svg>"#;
            li.set_inner_html(&format!("{}<span>Voyager</span>", icon_svg));
            li.set_attribute("data-category", "satellite").unwrap();
            li.set_attribute("onclick", &format!("selectSolarBody({})", idx)).unwrap();
            list.append_child(&li).unwrap();
        }

        let earth_idx = self.earth_body_index.unwrap_or(3);

        let p_days = 0.068056_f32;
        let orbit_speed = (2.0 * std::f32::consts::PI) / (p_days * 86400.0);
        let orbit_radius = 0.00470_f32;

        let now_ms = Date::now();
        let j2000_ms = 946728000000.0_f64;
        let days_since_j2000 = ((now_ms - j2000_ms) / (1000.0 * 60.0 * 60.0 * 24.0)) as f32;
        let orbit_angle = (orbit_speed * 86400.0 * days_since_j2000) % (2.0 * std::f32::consts::PI);

        self.bodies.push(Body {
            mesh: Rc::new(mesh),
            is_belt: false,
            radius: 0.0003,
            orbit_radius,
            orbit_speed,
            orbit_angle,
            mean_longitude_at_epoch: 0.0,
            color: (0.8, 0.8, 0.9),
            parent: Some(earth_idx),
            name: "Voyager".to_string(),
            trail: Vec::new(),
            label_element,
            texture: None,
            night_texture: None,
            cloud_texture: None,
            cloud_rotation: 0.0,
            proc_clouds: false,
            rotation_period: p_days,
            axial_tilt: 0.0,
            current_rotation: 0.0,
            orbit_inclination: 98.0_f32.to_radians(),
            longitude_of_ascending_node: 0.0,
            argument_of_periapsis: 0.0,
            last_trail_angle: orbit_angle,
            eccentricity: 0.0001,
            mass: "722 kg".to_string(),
            temperature: 260.0,
            description: "A space probe tasked with studying the outer Solar System. Using it instead of Aquarius because the Aquarius model is Draco compressed.".to_string(),
            ring_texture: None,
            ring_radius: 0.0,
            ring_inner_radius: None,
            is_frozen: false,
        });
    }
}
