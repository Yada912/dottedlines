in vec3 v_corner;
in vec3 v_place;
in vec2 v_flat;
in float v_facing;
flat in uvec3 v_cells;
flat in vec3 v_river;

uniform sampler2D u_height;   // metres
uniform sampler2D u_ground;   // terrain colour
uniform highp usampler2D u_land; // owner, province (2 bytes), highlight, fog and selection bits
uniform vec3 u_nations[32];
uniform int u_projection;
uniform float u_cell_size;    // points on screen
uniform float u_pixels;       // pixels per point
uniform float u_tint;         // how strongly nations colour their land
uniform int u_skies;
uniform vec4 u_sky_at[48];    // place and radius, in cells
uniform vec4 u_sky_look[48];  // colour; look (0 cloud, 1 swirl, 2 haze, 3 snow) + force
uniform float u_time;
uniform float u_dark;         // how dark the night is
uniform vec2 u_sun;           // where it is noon
uniform vec4 u_sun_flat;      // scale and offset from v_flat to longitude and latitude
uniform int u_chart;          // the ground texture holds a chart, not terrain

out vec4 color;

ivec2 at(uint cell) { return ivec2(int(cell & 1023u), int(cell >> 10)); }

float hash(vec3 p) {
    p = fract(p * vec3(0.1031, 0.1030, 0.0973));
    p += dot(p, p.yxz + 33.33);
    return fract((p.x + p.y) * p.z);
}
float noise(vec3 p) {
    vec3 i = floor(p), f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(
        mix(mix(hash(i), hash(i + vec3(1, 0, 0)), f.x),
            mix(hash(i + vec3(0, 1, 0)), hash(i + vec3(1, 1, 0)), f.x), f.y),
        mix(mix(hash(i + vec3(0, 0, 1)), hash(i + vec3(1, 0, 1)), f.x),
            mix(hash(i + vec3(0, 1, 1)), hash(i + vec3(1, 1, 1)), f.x), f.y),
        f.z) * 2.0 - 1.0;
}

// How strongly the winner of three votes beats the others, and who wins. It is
// 0 on a border and stays smooth across triangles, so lines can follow it.
float contest(vec3 w, uvec3 id, out uint winner) {
    vec3 s = vec3(
        w.x + (id.y == id.x ? w.y : 0.0) + (id.z == id.x ? w.z : 0.0),
        w.y + (id.x == id.y ? w.x : 0.0) + (id.z == id.y ? w.z : 0.0),
        w.z + (id.x == id.z ? w.x : 0.0) + (id.y == id.z ? w.y : 0.0));
    float best = max(s.x, max(s.y, s.z));
    winner = s.x == best ? id.x : (s.y == best ? id.y : id.z);
    float rest = 0.0;
    if (id.x != winner) rest = max(rest, s.x);
    if (id.y != winner) rest = max(rest, s.y);
    if (id.z != winner) rest = max(rest, s.z);
    return best - rest;
}

// 1 on a line where `d` is 0, fading out `width` points away.
float line(float d, float width) {
    float w = max(fwidth(d), 1e-6);
    return 1.0 - smoothstep(width * u_pixels - 0.6, width * u_pixels + 0.6, abs(d) / w);
}

// Clouds over the ground. Their pattern belongs to the system and moves with it.
vec3 weather(vec3 c) {
    for (int i = 0; i < u_skies; i++) {
        vec4 sky = u_sky_at[i];
        vec3 to = v_place - sky.xyz;
        float far = dot(to, to) / (sky.w * sky.w);
        if (far > 1.7) continue;
        far = sqrt(far);
        vec4 look = u_sky_look[i];
        int kind = int(look.w);
        float force = fract(look.w);
        vec3 p = to / sky.w;
        float cover;
        if (kind == 1) {
            // Arms that wind around an eye.
            vec3 up = u_projection == 2 ? vec3(0, 0, 1) : normalize(sky.xyz);
            vec3 e = normalize(cross(vec3(0.31, 0.95, 0.02), up));
            vec3 n = cross(up, e);
            float turn = atan(dot(p, n), dot(p, e));
            float side = u_projection == 2 || up.y > 0.0 ? 1.0 : -1.0;
            float arms = 0.5 + 0.5 * sin(turn * 2.0 + side * (far * 9.0 + u_time * 0.35));
            float grain = noise(p * 7.0 + float(i)) * 0.3;
            cover = smoothstep(1.05, 0.25, far) * (0.35 + 0.75 * smoothstep(0.25, 0.8, arms + grain));
            cover *= smoothstep(0.03, 0.09, far);
        } else {
            vec3 q = p * 2.2 + float(i) * 7.3;
            float n = noise(q) * 0.55 + noise(q * 2.3 + u_time * 0.02) * 0.3 + noise(q * 5.1) * 0.15;
            float soft = kind == 2 ? 0.55 : 0.3;
            cover = smoothstep(-soft, soft, 0.62 - far + n * 0.75);
            cover *= kind == 2 ? 0.8 : 0.75 + 0.35 * n;
        }
        // Clear enough to read the map through, more so from close by.
        float most = kind == 2 ? 0.42 : 0.5;
        most *= mix(1.0, 0.6, smoothstep(12.0, 40.0, u_cell_size));
        cover = clamp(cover, 0.0, 1.0) * force * most;
        c = mix(c, look.rgb * 0.78, cover);
        // Rain and snow fall when you look closely.
        if (kind != 2 && u_cell_size > 13.0) {
            vec2 s = gl_FragCoord.xy / u_pixels;
            float fall;
            if (kind == 3) {
                vec2 cell = floor((s + vec2(0.0, u_time * 14.0)) / 13.0);
                vec2 at = fract((s + vec2(0.0, u_time * 14.0)) / 13.0) - 0.5;
                float roll = hash(vec3(cell, 3.0));
                fall = step(0.55, roll) * (1.0 - smoothstep(0.05, 0.12, length(at - (roll - 0.75) * 0.8)));
            } else {
                s = vec2(s.x + s.y * 0.35, s.y + u_time * 90.0);
                vec2 cell = floor(s / vec2(9.0, 26.0));
                vec2 at = fract(s / vec2(9.0, 26.0));
                float roll = hash(vec3(cell, 1.0));
                fall = step(0.6, roll) * step(abs(at.x - 0.5), 0.07) * step(at.y, 0.45);
            }
            c = mix(c, vec3(0.80, 0.88, 0.95), fall * cover * 0.7);
        }
    }
    return c;
}

// Heights with ridges and gullies that the map is too coarse to hold.
// Turned, so that the ridges don't line up with the axes of the noise.
const mat3 TURN = mat3(0.36, 0.48, -0.8, -0.8, 0.6, 0.0, 0.48, 0.64, 0.6);

float relief(float height, vec3 place) {
    vec3 turned = TURN * place;
    float rugged = smoothstep(700.0, 2600.0, height);
    float a = 1.0 - abs(noise(turned * 1.9 + 5.0));
    float b = 1.0 - abs(noise(TURN * turned * 4.7 + 9.0));
    float carved = a * a * 0.7 + b * b * 0.35;
    if (u_cell_size > 40.0) carved += (1.0 - abs(noise(place * 12.0))) * 0.13;
    return height / 1000.0 + carved * (0.12 + 2.3 * rugged);
}

void main() {
    vec3 b = v_corner;
    vec3 h = vec3(
        texelFetch(u_height, at(v_cells.x), 0).r,
        texelFetch(u_height, at(v_cells.y), 0).r,
        texelFetch(u_height, at(v_cells.z), 0).r);
    vec3 isle = step(0.0, h);

    // Coasts run between land and water cells. Noise makes them natural.
    float rough = noise(v_place * 1.7) * 0.42 + noise(v_place * 4.3) * 0.2;
    if (u_cell_size > 14.0) rough += noise(v_place * 10.0) * 0.09;
    if (u_cell_size > 60.0) rough += noise(v_place * 23.0) * 0.045 * smoothstep(60.0, 120.0, u_cell_size);
    if (u_cell_size > 150.0) rough += noise(v_place * 55.0) * 0.02 * smoothstep(150.0, 250.0, u_cell_size);
    float shore = dot(b, isle * 2.0 - 1.0);
    float mixed = isle.x + isle.y + isle.z;
    if (mixed > 0.5 && mixed < 2.5) shore += rough * 0.75;

    uvec4 l0 = texelFetch(u_land, at(v_cells.x), 0);
    uvec4 l1 = texelFetch(u_land, at(v_cells.y), 0);
    uvec4 l2 = texelFetch(u_land, at(v_cells.z), 0);
    float fog = dot(b, vec3((uvec3(l0.w, l1.w, l2.w) >> 1) & 1u));
    float snow = dot(b, vec3(uvec3(l0.w, l1.w, l2.w) >> 3)) / 31.0;

    vec3 c;
    if (shore < 0.0) {
        vec3 sea = 1.0 - isle;
        float depth = dot(b * sea, -h) / max(dot(b, sea), 0.001) + rough * 250.0;
        float steps = 0.0;
        steps += smoothstep(180.0, 260.0, depth);
        steps += smoothstep(1500.0, 1600.0, depth);
        steps += smoothstep(3300.0, 3400.0, depth);
        c = mix(vec3(0.098, 0.192, 0.255), vec3(0.035, 0.078, 0.122), steps / 3.0);
        c += vec3(0.035, 0.06, 0.065) * smoothstep(-0.7, 0.0, shore) * step(0.5, mixed);
        // Pack ice: floes with dark cracks between them.
        float crack = abs(noise(v_place * 1.6)) + 0.12 * smoothstep(-0.1, 0.5, noise(v_place * 0.7 + 4.0));
        float near = smoothstep(9.0, 26.0, u_cell_size);
        float ice = smoothstep(0.28, 0.6, snow + rough * 0.45);
        c = mix(c, vec3(0.47, 0.56, 0.61) + 0.05 * rough, ice * (0.82 - 0.4 * near * (1.0 - smoothstep(0.0, 0.05, crack))));
        if (u_chart > 0) {
            vec3 chart = b.x * texelFetch(u_ground, at(v_cells.x), 0).rgb
                + b.y * texelFetch(u_ground, at(v_cells.y), 0).rgb
                + b.z * texelFetch(u_ground, at(v_cells.z), 0).rgb;
            c = mix(c, chart * 0.72, 0.85);
        }
    } else {
        // Only land cells compete for the land between them.
        vec3 w = b * isle;
        uvec3 cell = v_cells;
        vec3 r = w + isle * 0.35 * vec3(
            noise(v_place * 2.3 + 11.0), noise(v_place * 2.3 + 47.0), noise(v_place * 2.3 + 83.0));
        uint ground = r.x >= r.y && r.x >= r.z ? cell.x : (r.y >= r.z ? cell.y : cell.z);
        c = texelFetch(u_ground, at(ground), 0).rgb;
        if (u_chart > 0)
            c = (w.x * texelFetch(u_ground, at(v_cells.x), 0).rgb
                + w.y * texelFetch(u_ground, at(v_cells.y), 0).rgb
                + w.z * texelFetch(u_ground, at(v_cells.z), 0).rgb) / max(w.x + w.y + w.z, 0.001) * 1.25;
        float height = dot(w, h) / max(w.x + w.y + w.z, 0.001);
        c *= 0.72 + 0.16 * smoothstep(0.0, 3500.0, height) + 0.05 * rough;
        // Light from the upper left, and bare white peaks.
        float top = relief(height, v_place);
        // Two more samples instead of dFdx(top), which would show blocks.
        float right = relief(height + dFdx(height), v_place + dFdx(v_place));
        float below = relief(height - dFdy(height), v_place - dFdy(v_place));
        float lit = (right + below - 2.0 * top) * u_cell_size * u_pixels;
        float clear = smoothstep(4.0, 11.0, u_cell_size);
        if (u_chart == 0) {
            c *= 1.0 + clamp(lit * 0.11, -0.38, 0.42) * clear;
            float peak = smoothstep(3.9, 4.9, top + rough * 0.4);
            c = mix(c, vec3(0.70, 0.74, 0.77) * (1.0 + clamp(lit * 0.08, -0.3, 0.2)), peak * 0.8);
        }

        // Snow lies in patches first.
        float white = smoothstep(0.15, 0.75, snow + rough * 0.45 * step(0.01, snow));
        if (u_chart == 0) c = mix(c, vec3(0.56, 0.61, 0.65) * (1.0 + clamp(lit * 0.07, -0.25, 0.2) * clear), white * 0.8);

        uint owner, province, mark, chosen;
        float border = contest(w, uvec3(l0.x, l1.x, l2.x), owner);
        float edge = contest(w,
            uvec3(l0.y + l0.z * 256u, l1.y + l1.z * 256u, l2.y + l2.z * 256u), province);
        contest(w, uvec3(l0.w, l1.w, l2.w) & 1u, mark);
        float rim = contest(w, (uvec3(l0.w, l1.w, l2.w) >> 2) & 1u, chosen);

        for (int i = 0; i < 3; i++) {
            if (v_river[i] > 0.0) {
                // Bends swing to both sides, but always meet at the cells.
                int j = (i + 1) % 3, k = (i + 2) % 3;
                float side = v_cells[j] < v_cells[k] ? 1.0 : -1.0;
                float ends = min(1.0, 5.0 * b[j] * b[k]);
                float bend = (noise(v_place * 2.7 + 3.0) * 0.30 + noise(v_place * 6.5) * 0.12) * ends;
                float wide = v_river[i] * clamp(u_cell_size / 20.0, 0.3, 2.2) * 0.8;
                float water = line(b[i] * side + bend, wide);
                float bank = line(b[i] * side + bend, wide + 1.2 * clamp(u_cell_size / 30.0, 0.0, 1.5));
                c = mix(c, vec3(0.10, 0.17, 0.17), bank * 0.45);
                c = mix(c, vec3(0.20, 0.42, 0.56), water * 0.95);
            }
        }
        if (owner != 255u) {
            vec3 flag = u_nations[owner & 31u];
            c = mix(c, flag * 0.62, u_chart == 0 ? u_tint : 0.0);
            if (u_cell_size > 5.0)
                c = mix(c, flag * 0.5 + 0.45, line(edge, 0.55) * 0.55);
            c = mix(c, flag * 1.05, 0.5 * (1.0 - smoothstep(0.0, 0.8, border)));
            c = mix(c, min(flag * 1.25 + 0.05, vec3(1.0)), line(border, 1.1));
        }
        if (chosen == 1u) {
            c = mix(c, vec3(0.75, 0.92, 1.0), 0.13);
            c = mix(c, vec3(0.92, 0.98, 1.0), line(rim, 1.3) * 0.9);
        }
        if (mark == 1u) {
            float stripe = mod(gl_FragCoord.x + gl_FragCoord.y, 9.0 * u_pixels);
            c = mix(c, vec3(0.95, 0.85, 0.55), stripe < 3.0 * u_pixels ? 0.55 : 0.18);
        }
    }
    // Out of sight: darker and greyer, so the watched area stands out.
    float veil = smoothstep(0.25, 0.75, fog + rough * 0.12);
    if (u_chart > 0) veil = 0.0;
    c = mix(c, vec3(dot(c, vec3(0.3, 0.55, 0.15))) * vec3(0.78, 0.92, 1.05), veil * 0.45);
    c *= 1.0 - 0.36 * veil;
    if (mixed > 0.5 && mixed < 2.5)
        c = mix(c, vec3(0.50, 0.66, 0.70), line(shore, 0.65) * 0.85);

    // A faint grid every 15 degrees.
    if (u_projection != 2) {
        vec2 g = v_flat / 0.2617994;
        vec2 d = abs(fract(g - 0.5) - 0.5);
        vec2 px = max(fwidth(g), 1e-6);
        vec2 l = 1.0 - smoothstep(vec2(0.0), vec2(1.2 * u_pixels), d / px);
        if (px.x < 0.2) c += vec3(0.05, 0.08, 0.09) * max(l.x, l.y);
    }
    c = weather(c);
    if (u_dark > 0.0) {
        vec2 p = v_flat * u_sun_flat.xy + u_sun_flat.zw;
        float high = sin(p.y) * sin(u_sun.y) + cos(p.y) * cos(u_sun.y) * cos(p.x - u_sun.x);
        float day = smoothstep(-0.16, 0.14, high);
        vec3 night = c * vec3(0.44, 0.50, 0.70) + vec3(0.0, 0.004, 0.014);
        vec3 dusk = vec3(1.10, 0.92, 0.80);
        vec3 light = mix(night, c * mix(dusk, vec3(1.0), smoothstep(0.0, 0.3, high)), day);
        c = mix(c, light, u_dark);
    }
    if (u_projection == 0) c *= 0.45 + 0.55 * smoothstep(0.0, 0.55, v_facing);
    color = vec4(c, 1.0);
}
