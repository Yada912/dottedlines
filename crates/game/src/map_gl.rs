//! Draws the ground: one mesh for the whole world, shaded from per-cell textures.
//!
//! The mesh never changes after a world loads. Land ownership and highlights
//! live in a small texture that is uploaded again when they change.

use crate::view::{Projection, Uniforms, wrap};
use dl_sim::grid::lon_lat;
use dl_sim::{Content, NONE, World};
use eframe::egui_glow::ShaderVersion;
use eframe::glow::{self, HasContext as _};
use glam::Vec3;
use std::f32::consts::{PI, TAU};

/// Cells per texture row. The shader relies on this being 1024.
const ROW: usize = 1024;
pub const MAX_NATIONS: usize = 32;
/// Weather systems the shader can draw.
pub const MAX_SKIES: usize = 48;

/// What the ground shows besides itself.
pub struct Land<'a> {
    pub owner: &'a [u8],
    /// The province of each cell, by its seat.
    pub province: &'a [u32],
    pub marked: &'a [u32],
    pub seen: &'a [bool],
    pub chosen: Option<u32>,
    /// 0 to 31.
    pub snow: &'a [u8],
}

/// Colours and weather for one frame.
pub struct Paint {
    /// How strongly nations colour their land.
    pub tint: f32,
    /// The ground shows a chart from [`MapGl::set_ground`].
    pub chart: bool,
    pub nations: Vec<f32>,
    pub skies: Skies,
    pub sun: Sun,
}

/// Day and night for the shader.
#[derive(Clone, Copy, Default)]
pub struct Sun {
    /// How dark the night is, 0 to 1.
    pub dark: f32,
    /// Longitude and latitude where it is noon, in radians.
    pub at: [f32; 2],
    /// Turns flat coordinates into longitude and latitude: scale, then offset.
    pub flat: [f32; 4],
}

/// The weather in view, as the shader takes it.
#[derive(Default)]
pub struct Skies {
    /// Place in map units and radius in cells.
    pub at: Vec<[f32; 4]>,
    /// Colour, and the look plus the force as a fraction.
    pub look: Vec<[f32; 4]>,
    pub time: f32,
}

pub struct MapGl {
    program: glow::Program,
    vao: glow::VertexArray,
    buffer: glow::Buffer,
    count: i32,
    height: glow::Texture,
    ground: glow::Texture,
    land: glow::Texture,
    rows: usize,
}

#[repr(C)]
#[derive(Clone, Copy)]
struct Vertex {
    pos: [f32; 3],
    flat: [f32; 2],
    cells: [u32; 3],
    info: [u8; 4],
}

impl MapGl {
    pub fn new(gl: &glow::Context, world: &World, content: &Content) -> Result<Self, String> {
        let vertices = mesh(world);
        // SAFETY: plain OpenGL calls on the current context. The vertex slice
        // outlives the upload, and `Vertex` is `repr(C)` without padding.
        unsafe {
            let program = program(gl)?;
            let vao = gl.create_vertex_array()?;
            gl.bind_vertex_array(Some(vao));
            let buffer = gl.create_buffer()?;
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(buffer));
            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, bytes(&vertices), glow::STATIC_DRAW);
            let stride = size_of::<Vertex>() as i32;
            for i in 0..4 {
                gl.enable_vertex_attrib_array(i);
            }
            gl.vertex_attrib_pointer_f32(0, 3, glow::FLOAT, false, stride, 0);
            gl.vertex_attrib_pointer_f32(1, 2, glow::FLOAT, false, stride, 12);
            gl.vertex_attrib_pointer_i32(2, 3, glow::UNSIGNED_INT, stride, 20);
            gl.vertex_attrib_pointer_i32(3, 4, glow::UNSIGNED_BYTE, stride, 32);
            gl.bind_vertex_array(None);
            gl.bind_buffer(glow::ARRAY_BUFFER, None);

            let rows = world.grid.len().div_ceil(ROW);
            let mut heights = world.height.clone();
            heights.resize(rows * ROW, -1.0);
            let mut ground = vec![0u8; rows * ROW * 4];
            for (to, c) in ground
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(terrain_colors(world, content))
            {
                to[..3].copy_from_slice(&c);
            }
            let height = texture(
                gl,
                rows,
                glow::R32F,
                glow::RED,
                glow::FLOAT,
                bytes(&heights),
            )?;
            let ground = texture(
                gl,
                rows,
                glow::RGBA8,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                &ground,
            )?;
            // Nobody owns anything, and nothing is marked or in fog.
            let empty = [255u8, 255, 255, 0].repeat(rows * ROW);
            let land = texture(
                gl,
                rows,
                glow::RGBA8UI,
                glow::RGBA_INTEGER,
                glow::UNSIGNED_BYTE,
                &empty,
            )?;
            Ok(Self {
                program,
                vao,
                buffer,
                count: vertices.len() as i32,
                height,
                ground,
                land,
                rows,
            })
        }
    }

    /// Replaces the colours of the ground, one for each cell.
    pub fn set_ground(&self, gl: &glow::Context, colors: &[[u8; 3]]) {
        let mut data = vec![0u8; self.rows * ROW * 4];
        for (to, c) in data.as_chunks_mut::<4>().0.iter_mut().zip(colors) {
            to[..3].copy_from_slice(c);
        }
        // SAFETY: `data` holds exactly `ROW * rows` texels of 4 bytes.
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(self.ground));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_sub_image_2d(
                glow::TEXTURE_2D,
                0,
                0,
                0,
                ROW as i32,
                self.rows as i32,
                glow::RGBA,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(&data)),
            );
            gl.bind_texture(glow::TEXTURE_2D, None);
        }
    }

    /// Uploads who owns what, and which cells to highlight.
    pub fn set_land(&self, gl: &glow::Context, land: &Land) {
        let mut data = vec![0u8; self.rows * ROW * 4];
        for (i, (o, p)) in land.owner.iter().zip(land.province).enumerate() {
            let p = if *p == NONE { 65535 } else { *p % 65535 };
            data[i * 4..i * 4 + 3].copy_from_slice(&[*o, p as u8, (p >> 8) as u8]);
            data[i * 4 + 3] = if land.chosen == Some(p) { 4 } else { 0 };
        }
        for &c in land.marked {
            data[c as usize * 4 + 3] |= 1;
        }
        // The second bit is the fog.
        for (i, seen) in land.seen.iter().enumerate() {
            data[i * 4 + 3] |= if *seen { 0 } else { 2 };
        }
        // The upper bits are snow, 0 to 31.
        for (i, snow) in land.snow.iter().enumerate() {
            data[i * 4 + 3] |= snow.min(&31) << 3;
        }
        // SAFETY: `data` holds exactly `ROW * rows` texels of 4 bytes.
        unsafe {
            gl.bind_texture(glow::TEXTURE_2D, Some(self.land));
            gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
            gl.tex_sub_image_2d(
                glow::TEXTURE_2D,
                0,
                0,
                0,
                ROW as i32,
                self.rows as i32,
                glow::RGBA_INTEGER,
                glow::UNSIGNED_BYTE,
                glow::PixelUnpackData::Slice(Some(&data)),
            );
            gl.bind_texture(glow::TEXTURE_2D, None);
        }
    }

    pub fn paint(
        &self,
        gl: &glow::Context,
        view: &Uniforms,
        cell: f32,
        pixels: f32,
        paint: &Paint,
    ) {
        let skies = &paint.skies;
        // SAFETY: plain OpenGL calls on objects this struct owns.
        unsafe {
            gl.use_program(Some(self.program));
            gl.bind_vertex_array(Some(self.vao));
            let at = |name: &str| gl.get_uniform_location(self.program, name);
            for (i, (name, tex)) in [
                ("u_height", self.height),
                ("u_ground", self.ground),
                ("u_land", self.land),
            ]
            .into_iter()
            .enumerate()
            {
                gl.active_texture(glow::TEXTURE0 + i as u32);
                gl.bind_texture(glow::TEXTURE_2D, Some(tex));
                gl.uniform_1_i32(at(name).as_ref(), i as i32);
            }
            let projection = match view.projection {
                Projection::Globe => 0,
                Projection::Unrolled => 1,
                Projection::Plane => 2,
            };
            gl.uniform_1_i32(at("u_projection").as_ref(), projection);
            let axes: Vec<f32> = view.axes.iter().flat_map(|a| a.to_array()).collect();
            gl.uniform_matrix_3_f32_slice(at("u_axes").as_ref(), false, &axes);
            gl.uniform_1_f32(at("u_distance").as_ref(), view.distance);
            gl.uniform_2_f32(at("u_focal").as_ref(), view.focal.x, view.focal.y);
            gl.uniform_2_f32(at("u_center").as_ref(), view.center.x, view.center.y);
            gl.uniform_2_f32(at("u_scale").as_ref(), view.scale.x, view.scale.y);
            gl.uniform_1_f32(at("u_cell").as_ref(), cell);
            gl.uniform_1_f32(at("u_cell_size").as_ref(), view.cell_size);
            gl.uniform_1_f32(at("u_pixels").as_ref(), pixels);
            gl.uniform_1_f32(at("u_tint").as_ref(), paint.tint);
            gl.uniform_1_f32(at("u_dark").as_ref(), paint.sun.dark);
            gl.uniform_2_f32_slice(at("u_sun").as_ref(), &paint.sun.at);
            gl.uniform_4_f32_slice(at("u_sun_flat").as_ref(), &paint.sun.flat);
            gl.uniform_1_i32(at("u_chart").as_ref(), paint.chart as i32);
            gl.uniform_3_f32_slice(at("u_nations").as_ref(), &paint.nations);
            let n = skies.at.len().min(MAX_SKIES);
            gl.uniform_1_i32(at("u_skies").as_ref(), n as i32);
            gl.uniform_1_f32(at("u_time").as_ref(), skies.time);
            if n > 0 {
                let (places, looks) =
                    (skies.at[..n].as_flattened(), skies.look[..n].as_flattened());
                gl.uniform_4_f32_slice(at("u_sky_at").as_ref(), places);
                gl.uniform_4_f32_slice(at("u_sky_look").as_ref(), looks);
            }
            gl.disable(glow::BLEND);
            if projection == 0 {
                gl.enable(glow::CULL_FACE);
                gl.cull_face(glow::BACK);
                gl.front_face(glow::CCW);
            }
            let copies: &[f32] = if projection == 1 {
                &[-TAU, 0.0, TAU]
            } else {
                &[0.0]
            };
            for offset in copies {
                gl.uniform_1_f32(at("u_offset").as_ref(), *offset);
                gl.draw_arrays(glow::TRIANGLES, 0, self.count);
            }
            gl.disable(glow::CULL_FACE);
            gl.enable(glow::BLEND);
            for i in (0..3).rev() {
                gl.active_texture(glow::TEXTURE0 + i);
                gl.bind_texture(glow::TEXTURE_2D, None);
            }
            gl.bind_vertex_array(None);
            gl.use_program(None);
        }
    }

    pub fn destroy(&self, gl: &glow::Context) {
        // SAFETY: these objects are ours and are not used again.
        unsafe {
            gl.delete_program(self.program);
            gl.delete_vertex_array(self.vao);
            gl.delete_buffer(self.buffer);
            for t in [self.height, self.ground, self.land] {
                gl.delete_texture(t);
            }
        }
    }
}

/// What the ground looks like, cell by cell.
pub fn terrain_colors(world: &World, content: &Content) -> Vec<[u8; 3]> {
    let of = |(i, t): (usize, &u8)| {
        let t = content.terrain.get(*t as usize);
        t.map_or([0; 3], |t| tone(t.color, world, i))
    };
    world.terrain.iter().enumerate().map(of).collect()
}

/// The colour of the ground: drier places a little sandier, wetter ones greener.
fn tone(color: [u8; 3], world: &World, cell: usize) -> [u8; 3] {
    let rain = world.rain[cell] as f32 / 100.0;
    let cold = (-(world.temp[cell] as f32) / 10.0).clamp(0.0, 1.0);
    let (to, much) = if rain < 0.4 {
        ([150.0, 132.0, 92.0], (0.4 - rain) * 0.9)
    } else {
        ([44.0, 98.0, 60.0], (rain - 0.4).min(0.8) * 0.45)
    };
    let much = much * (1.0 - cold);
    std::array::from_fn(|i| (color[i] as f32 * (1.0 - much) + to[i] * much) as u8)
}

fn mesh(world: &World) -> Vec<Vertex> {
    let grid = &world.grid;
    let globe = grid.is_globe();
    let mut out = Vec::with_capacity(grid.tris.len() * 3 + 36);
    for t in &grid.tris {
        // A river runs along an edge when it flows from one end to the other.
        let river = |a: u32, b: u32| {
            for (from, to) in [(a, b), (b, a)] {
                if world.river_to[from as usize] == to {
                    return world.river[from as usize];
                }
            }
            0
        };
        let rivers = [river(t[1], t[2]), river(t[2], t[0]), river(t[0], t[1])];
        let pos = t.map(|c| grid.pos[c as usize]);
        let vertex = |corner: usize, p: Vec3, flat: [f32; 2]| Vertex {
            pos: p.to_array(),
            flat,
            cells: *t,
            info: [corner as u8, rivers[0], rivers[1], rivers[2]],
        };
        if !globe {
            for (i, p) in pos.into_iter().enumerate() {
                out.push(vertex(i, p, [p.x, p.y]));
            }
            continue;
        }
        let mut lon = pos.map(|p| lon_lat(p).0);
        let lat = pos.map(|p| lon_lat(p).1);
        // Keep triangles whole where the map wraps around.
        for i in 1..3 {
            if lon[i] - lon[0] > PI {
                lon[i] -= TAU;
            } else if lon[i] - lon[0] < -PI {
                lon[i] += TAU;
            }
        }
        // Going around the triangle that covers a pole goes once around the
        // world. It becomes a strip between its edges and the top of the map.
        let around = |i: usize| (lon[(i + 1) % 3] - lon[i]).abs() > PI;
        if !(0..3).any(around) {
            for i in 0..3 {
                out.push(vertex(i, pos[i], [lon[i], lat[i]]));
            }
            continue;
        }
        for i in 0..3 {
            let j = (i + 1) % 3;
            let end = lon[i] + wrap(lon[j] - lon[i]);
            let pole = lat[i].signum() * PI / 2.0;
            let (a, b) = ([lon[i], lat[i]], [end, lat[j]]);
            let (c, d) = ([lon[i], pole], [end, pole]);
            for (corner, flat) in [(i, a), (j, b), (j, d), (i, a), (j, d), (i, c)] {
                out.push(vertex(corner, pos[corner], flat));
            }
        }
        // The globe still needs the triangle itself, which the flat map skips.
        for (i, p) in pos.into_iter().enumerate() {
            out.push(vertex(i, p, [0.0, 9.0]));
        }
    }
    out
}

fn bytes<T: Copy>(v: &[T]) -> &[u8] {
    // SAFETY: only called with slices of numbers and of `Vertex`, none of which
    // have padding, and any byte pattern is a valid `u8`.
    unsafe { std::slice::from_raw_parts(v.as_ptr().cast(), size_of_val(v)) }
}

unsafe fn texture(
    gl: &glow::Context,
    rows: usize,
    internal: u32,
    format: u32,
    kind: u32,
    data: &[u8],
) -> Result<glow::Texture, String> {
    unsafe {
        let t = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(t));
        for (key, value) in [
            (glow::TEXTURE_MIN_FILTER, glow::NEAREST),
            (glow::TEXTURE_MAG_FILTER, glow::NEAREST),
            (glow::TEXTURE_WRAP_S, glow::CLAMP_TO_EDGE),
            (glow::TEXTURE_WRAP_T, glow::CLAMP_TO_EDGE),
        ] {
            gl.tex_parameter_i32(glow::TEXTURE_2D, key, value as i32);
        }
        gl.pixel_store_i32(glow::UNPACK_ALIGNMENT, 1);
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            internal as i32,
            ROW as i32,
            rows as i32,
            0,
            format,
            kind,
            glow::PixelUnpackData::Slice(Some(data)),
        );
        gl.bind_texture(glow::TEXTURE_2D, None);
        Ok(t)
    }
}

unsafe fn program(gl: &glow::Context) -> Result<glow::Program, String> {
    let version = ShaderVersion::get(gl);
    if !version.is_new_shader_interface() {
        return Err("This computer's graphics driver is too old. OpenGL 3.1 is needed.".into());
    }
    let head = format!(
        "{}\nprecision highp float;\nprecision highp int;\n",
        version.version_declaration()
    );
    unsafe {
        let program = gl.create_program()?;
        let mut shaders = Vec::new();
        for (kind, source) in [
            (glow::VERTEX_SHADER, include_str!("map.vert")),
            (glow::FRAGMENT_SHADER, include_str!("map.frag")),
        ] {
            let s = gl.create_shader(kind)?;
            gl.shader_source(s, &format!("{head}{source}"));
            gl.compile_shader(s);
            if !gl.get_shader_compile_status(s) {
                return Err(gl.get_shader_info_log(s));
            }
            gl.attach_shader(program, s);
            shaders.push(s);
        }
        for (i, name) in ["a_pos", "a_flat", "a_cells", "a_info"].iter().enumerate() {
            gl.bind_attrib_location(program, i as u32, name);
        }
        gl.link_program(program);
        if !gl.get_program_link_status(program) {
            return Err(gl.get_program_info_log(program));
        }
        for s in shaders {
            gl.detach_shader(program, s);
            gl.delete_shader(s);
        }
        Ok(program)
    }
}
