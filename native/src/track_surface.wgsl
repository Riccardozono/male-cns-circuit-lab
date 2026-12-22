#import bevy_pbr::{
    forward_io::{VertexOutput, FragmentOutput},
    mesh_view_bindings::view,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
}

struct SurfaceStyle {
    style: u32,
    scale: f32,
}
@group(#{MATERIAL_BIND_GROUP}) @binding(100) var<uniform> surface: SurfaceStyle;

@group(#{MATERIAL_BIND_GROUP}) @binding(101) var pigment: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(102) var tiles: sampler;
@group(#{MATERIAL_BIND_GROUP}) @binding(103) var relief: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(104) var cover_map: texture_2d<f32>;
@group(#{MATERIAL_BIND_GROUP}) @binding(105) var cover_sampler: sampler;

fn hash(p: vec2<f32>) -> f32 {
    var v = fract(p.xyx * 0.1031);
    v += vec3(dot(v, v.yzx + 33.33));
    return fract((v.x + v.y) * v.z);
}

fn noise(p: vec2<f32>) -> f32 {
    let cell = floor(p);
    var f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    let x = mix(hash(cell), hash(cell + vec2(1.0, 0.0)), f.x);
    let y = mix(hash(cell + vec2(0.0, 1.0)), hash(cell + vec2(1.0)), f.x);
    return mix(x, y, f.y);
}

fn seawater(position: vec3<f32>, metres: vec2<f32>) -> vec3<f32> {
    let sight = view.world_position - position;
    let eye = normalize(sight);
    let fade = 1.0 - smoothstep(65.0, 850.0, length(sight) / surface.scale);
    let swell = cos(dot(metres, vec2(0.24, 0.11)) + sin(metres.y * 0.09));
    let wave = cos(dot(metres, vec2(-0.41, 0.85)) + cos(metres.x * 0.17));
    let normal = normalize(vec3((swell * 0.038 - wave * 0.019) * fade, 1.0,
        (wave * 0.049 + swell * 0.018) * fade));
    let grazing = pow(1.0 - clamp(dot(eye, normal), 0.0, 1.0), 4.0);
    let sun = normalize(vec3(-0.43, 0.67, 0.49));
    let glint = pow(max(0.0, dot(normal, normalize(eye + sun))), 48.0);
    let base = mix(vec3(0.017, 0.113, 0.151), vec3(0.027, 0.145, 0.185), noise(metres * 0.018));
    return mix(base, vec3(0.34, 0.53, 0.69), grazing)
        + vec3(0.36, 0.27, 0.17) * glint
        + (swell + wave) * fade * vec3(0.004, 0.010, 0.012);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var input = pbr_input_from_standard_material(in, is_front);
    let metres = in.world_position.xz / surface.scale;
    // Map in metres, independent of track resolution. Project retaining
    // walls vertically so the aggregate does not stretch into stripes.
    var tangent = vec3(1.,0.,0.);
    var bitangent = vec3(0.,0.,-1.);
    let normal = input.N;
    if abs(normal.y) < 0.55 {
        tangent = normalize(cross(vec3(0.,1.,0.),normal));
        bitangent = vec3(0.,1.,0.);
    }
    let position = in.world_position.xyz / surface.scale;
    let planar = vec2(dot(position,tangent),-dot(position,bitangent));
    // Tile size, average source brightness, contrast and bump strength.
    var params = vec4(3.2,0.28,0.84,0.58);
    switch surface.style {
        case 2u: { params = vec4(3.6,0.46,1.55,0.74); }
        case 3u: { params = vec4(1.7,0.84,1.45,0.9); }
        case 5u, 8u, 9u: { params = vec4(3.0,0.76,1.4,0.7); }
        case 6u: { params = vec4(1.2,0.76,1.7,0.64); }
        case 7u: { params = vec4(3.6,0.46,1.1,0.5); }
        default: {}
    }
    let dims = vec2<f32>(textureDimensions(pigment,0));
    let uv = planar / params.x * dims.x / dims;
    let albedo = textureSample(pigment,tiles,uv).rgb;
    let sample_map = textureSample(relief,tiles,uv).rgb;
    let luma = dot(albedo,vec3(0.299,0.587,0.114));
    let distance_m = length(view.world_position-position*surface.scale)/surface.scale;
    let close = 1.0-smoothstep(42.,260.,distance_m);
    let response = clamp(1.+(luma-params.y)*params.z,0.46,1.6);
    let tint = (albedo-vec3(luma))*0.48;
    var grain = mix(vec3(1.),vec3(response)+tint,close);
    grain *= 1.+(noise(metres*0.125)-0.5)*0.18;
    if surface.style == 1u || surface.style == 4u {
        grain *= 1.+(noise(metres*0.027)-0.5)*0.25;
    }
    if surface.style == 2u {
        grain *= vec3(0.74,0.71,0.69);
    }
    let bump = (sample_map.rg*2.-1.)*params.w*close;
    input.N = normalize(normal + bump.x*tangent + bump.y*bitangent);
    input.material.perceptual_roughness = mix(0.93,clamp(sample_map.b,0.46,1.),close);
    input.material.base_color = vec4(input.material.base_color.rgb * grain, 1.0);
    if surface.style == 1u || surface.style == 4u {
        // RG mask follows real mesh coordinates, independent of the camera.
        let mask_uv = .5 + metres / (2.*vec2<f32>(textureDimensions(cover_map,0)));
        let cover = textureSample(cover_map,cover_sampler,mask_uv).rg;
        let meadow = noise(metres*.019 + vec2(noise(metres*.067)*.53));
        let clump = noise(metres*.24);
        let zone = smoothstep(.18,.83,meadow*.8+clump*.2);
        let canopy = cover.x;
        let edge_mask = (cover.y*255.-128.)/127.;
        let verge = smoothstep(.1,.79,edge_mask);
        let fine = 1.-smoothstep(.15,.83,max(length(dpdx(metres)),length(dpdy(metres))));
        let row = metres.x*.81 + metres.y*.586;
        let swath = sin(row*.94 + noise(metres*.035)*.48);
        let mown = 1. + .085*swath*verge*fine;
        // A second, rotated read avoids obvious repetition on the verges.
        let rotated = vec2(metres.x*.8-metres.y*.6,metres.x*.6+metres.y*.8);
        let blades = textureSample(pigment,tiles,rotated*.57).rgb;
        let variation = clamp(1.+(blades.g-.28)*1.46,.58,1.52);
        let mottling = mix(1.,variation,close*.8);
        let dry = smoothstep(.52,.96,zone*.63+clump*.23+.14*luma);
        var lawn = input.material.base_color.rgb * mix(vec3(.40,.54,.32),vec3(.75,.79,.53),zone);
        lawn = mix(lawn,lawn*vec3(1.37,1.04,.81),dry);
        let detail = (noise(metres*1.6)-.5)*fine;
        lawn *= .92 + (clump-.5)*.37 + detail*.5;
        let worn = smoothstep(.955,.999,edge_mask+.027*(clump-.5));
        lawn = mix(lawn,vec3(.18,.123,.064)*grain,worn*.58);
        let humus = lawn*vec3(.69,.51,.49);
        lawn = mix(lawn,humus,canopy);
        let rock = smoothstep(.22,.58,1.-abs(normal.y));
        lawn = mix(lawn,vec3(.19,.168,.132)*grain,rock);
        let apron = smoothstep(.25,.55,-edge_mask+.075*(clump-.5));
        let slabs = abs(fract(metres*.83)-.5);
        let joint = (1.-smoothstep(.0,.038,min(slabs.x,slabs.y)))*fine;
        let paving = vec3(.245,.224,.19)*grain*(1.-joint*.28);
        let soil = mix(lawn*mown*mottling,paving,apron);
        input.material.base_color = vec4(soil,1.);
        // Diffuse sky fill on the shaded forest floor.
        input.material.emissive = vec4(soil*vec3(.18,.21,.23),0.);
        input.material.perceptual_roughness = .96;
    }
    if surface.style == 9u {
        // Tile courses and seams gradually merge into the roof pigment.
        let tile = planar * vec2(5.,3.2);
        let fade = 1.-smoothstep(.19,.62,max(fwidth(tile.x),fwidth(tile.y)));
        let ridges = cos(tile.x*6.28318);
        let horizontal = smoothstep(.83,1.,fract(tile.y));
        input.material.base_color *= vec4(vec3(1.+fade*(.135*ridges-.35*horizontal)),1.);
        input.N = normalize(input.N + tangent*.18*fade*sin(tile.x*6.28318));
    }
#ifdef VERTEX_UVS_A
    if surface.style == 8u {
        // UVs in window bays / floors, aligned with the mesh terraces.
        let cell = floor(in.uv);
        let q = fract(in.uv);
        let variant = hash(vec2(floor(in.uv.x/64.),.71));
        let seed = hash(cell);
        let edge = clamp(max(fwidth(in.uv.x),fwidth(in.uv.y))*.52,.001,.36);
        let width = .209 + .074*variant;
        let door = cell.y == 0. && (cell.x % 64. == 1. || seed > .86);
        let x = abs(q.x-.5);
        let bottom = select(.246,.009,door);
        let dist = max(x-width,max(bottom-q.y,q.y-.837));
        let opening = 1.-smoothstep(-edge,edge,dist);
        let frame = 1.-smoothstep(.024-edge,.024+edge,dist);
        let sill = 1.-smoothstep(-edge,edge,max(x-width-.041,abs(q.y-bottom+.014)-.023));
        let crossbar = min(x-.009,abs(q.y-.655)-.011);
        let rail = 1.-smoothstep(-edge,edge,crossbar);
        let plaster = input.material.base_color.rgb;
        let trim = mix(vec3(.096,.115,.122),vec3(.76,.71,.61),smoothstep(.28,.65,variant));
        // Upper sky reflection, interior tint and a variable roller blind.
        let look = normalize(view.world_position-in.world_position.xyz);
        let sheen = pow(1.-clamp(abs(dot(look,normal)),0.,1.),3.);
        let sky = smoothstep(-.45,.64,q.y-.3-look.y+seed*.12);
        var pane = mix(vec3(.016,.033,.05),vec3(.15,.26,.34),sky)*(.54+seed*.75);
        pane += vec3(.24,.31,.38)*sheen;
        let blind = smoothstep(.4+seed*.86-edge,.4+seed*.86+edge,q.y);
        pane = mix(pane,vec3(.47,.415,.325)*(.92+.08*cos(q.y*154.)),blind);
        pane *= .54+.46*smoothstep(-.071,0.,.77-q.y);
        let jamb = smoothstep(.016,.075,dist);
        var wall = plaster*(.84+.16*jamb)*(.77+.23*smoothstep(0.,.12,1.-q.y));
        let plinth = 1.-smoothstep(.07,.105,in.uv.y);
        wall *= 1.-plinth*.32;
        wall = mix(wall,trim,frame);
        wall = mix(wall,mix(pane,trim,rail),opening);
        wall = mix(wall,vec3(.63,.59,.52),sill);
        let detail = (1.-smoothstep(.067,.27,edge))*select(0.,1.,in.uv.x>.5);
        input.material.base_color = vec4(mix(plaster*.8,wall,detail),1.);
        let glass = opening*(1.-rail)*(1.-blind)*detail;
        input.N = normalize(mix(input.N,normal,glass));
        input.material.perceptual_roughness = mix(.87,.22,glass);
    } else {
        // Only the road carries circuit coordinates. Filter paint edges against
        // the screen footprint to avoid flicker at grazing angles.
        let road = in.uv;
        let aa = clamp(fwidth(road)*0.55,vec2(0.005),vec2(0.6));
        let lane = road.x - (noise(metres*0.018)-0.5)*1.6;
        let rubber = noise(vec2(lane*13.,dot(metres,vec2(0.11,0.07))));
        let tyres = 1.-smoothstep(0.08,0.41+aa.x,abs(abs(lane)-0.84));
        let wear = (1.-smoothstep(0.8,2.95,abs(lane)))*0.18 + tyres*rubber*0.29;
        var asphalt = input.material.base_color.rgb * (1.-wear*close);
        input.material.perceptual_roughness = mix(input.material.perceptual_roughness,0.61,wear*close);

        // Staggered grid boxes with an open rear and a yellow stopping mark.
        let offset = select(0.,8.,road.x>0.);
        let grid = -road.y-5.-offset;
        let gap = fract((grid+1.)/16.)*16.-1.;
        let dx = abs(abs(road.x)-2.5);
        let box = max(dx-1.36,max(-gap,gap-4.9));
        let stripe = min(abs(dx-1.31)-0.055,abs(gap-0.05)-0.055);
        let edge = max(aa.x,aa.y);
        let active_grid = select(0.,1.,grid > -1. && grid < 151.);
        let white = (1.-smoothstep(-edge,edge,max(box,stripe)))*active_grid;
        let yellow = (1.-smoothstep(-edge,edge,max(dx-0.55,abs(gap+0.33)-0.06)))*active_grid;
        let opacity = (1.-smoothstep(0.1,0.55,edge))*clamp(0.84+(luma-0.46)*1.6,0.38,1.);
        asphalt = mix(asphalt,vec3(0.72,0.72,0.67),white*opacity);
        asphalt = mix(asphalt,vec3(0.91,0.54,0.03),yellow*opacity);

        let finish = 1.-smoothstep(0.45-aa.y,0.45+aa.y,abs(road.y));
        let parity = sin(road.x*5.236)*sin(road.y*6.981);
        let checks = smoothstep(-edge*4.,edge*4.,parity);
        let paint = mix(vec3(0.016),vec3(0.82,0.81,0.76),checks);
        input.material.base_color = vec4(mix(asphalt,paint,finish*clamp(0.91+luma-0.46,0.6,1.)),1.);
    }
#endif
    var color = apply_pbr_lighting(input);
#ifdef VERTEX_COLORS
    if surface.style == 1u {
        let wet = smoothstep(0.30, 0.76, in.color.a);
        if wet > 0.0 {
            color = vec4(mix(color.rgb, seawater(in.world_position.xyz, metres), wet), color.a);
        }
    }
#endif
    var out: FragmentOutput;
    out.color = main_pass_post_lighting_processing(input, color);
    return out;
}
