in vec3 a_pos;
in vec2 a_flat;
in uvec3 a_cells;
in uvec4 a_info; // corner, then the river size on the edge opposite each corner

uniform int u_projection; // 0 globe, 1 unrolled globe, 2 plane
uniform mat3 u_axes;      // east, north, up
uniform float u_distance;
uniform vec2 u_focal;
uniform vec2 u_center;
uniform vec2 u_scale;
uniform float u_offset;   // draws an unrolled globe again to the east or west
uniform float u_cell;

out vec3 v_corner;
out vec3 v_place;         // position in cells, for noise
out vec2 v_flat;
out float v_facing;
flat out uvec3 v_cells;
flat out vec3 v_river;

void main() {
    v_corner = vec3(a_info.x == 0u, a_info.x == 1u, a_info.x == 2u);
    v_river = vec3(a_info.yzw);
    v_cells = a_cells;
    v_place = a_pos / u_cell;
    v_flat = a_flat;
    v_facing = 1.0;
    if (u_projection == 0) {
        vec3 p = a_pos * u_axes;
        v_facing = dot(a_pos, normalize(u_axes[2] * u_distance - a_pos));
        gl_Position = vec4(p.xy * u_focal, 0.0, u_distance - p.z);
    } else {
        vec2 p = a_flat + vec2(u_offset, 0.0) - u_center;
        gl_Position = vec4(p * u_scale, 0.0, 1.0);
    }
}
