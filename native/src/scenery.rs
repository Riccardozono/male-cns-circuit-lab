use bevy::{
    asset::RenderAssetUsages,
    mesh::{Indices, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::AsBindGroup,
    shader::ShaderRef,
};
use flate2::read::GzDecoder;
use serde::Deserialize;
use std::io::{self, Read};

pub struct Layer {
    pub mesh: Mesh,
    pub role: u32,
    pub style: u32,
}
pub struct Scenery {
    pub layers: Vec<Layer>,
    pub cover: Image,
    pub scale: f32,
}

pub(crate) type TrackMaterial = ExtendedMaterial<StandardMaterial, SurfaceDetail>;

#[derive(Asset, AsBindGroup, Reflect, Clone, Debug)]
pub(crate) struct SurfaceDetail {
    #[texture(101)]
    #[sampler(102)]
    pub pigment: Handle<Image>,
    #[texture(103)]
    pub relief: Handle<Image>,
    #[texture(104)]
    #[sampler(105)]
    pub cover: Handle<Image>,
    #[uniform(100)]
    pub style: u32,
    #[uniform(100)]
    pub scale: f32,
}

impl MaterialExtension for SurfaceDetail {
    fn fragment_shader() -> ShaderRef {
        "embedded://track_surface.wgsl".into()
    }
}

#[derive(Deserialize)]
pub struct Layout {
    pub props: Vec<Prop>,
    pub landmarks: Vec<crate::engine::Landmark>,
}

#[derive(Deserialize)]
pub struct Prop {
    pub asset: String,
    pub shrub: bool,
    pub meshes: [Vec<usize>; 2],
    pub position: [f32; 3],
    pub yaw: f32,
    pub scale: f32,
}

pub fn layout(id: &str) -> crate::engine::Result<Layout> {
    let bytes: &[u8] = match id {
        "monza" => include_bytes!(concat!(env!("OUT_DIR"), "/monza.layout.json.gz")),
        "monaco" => include_bytes!(concat!(env!("OUT_DIR"), "/monaco.layout.json.gz")),
        "le-mans" => include_bytes!(concat!(env!("OUT_DIR"), "/le-mans.layout.json.gz")),
        _ => include_bytes!(concat!(env!("OUT_DIR"), "/lab.layout.json.gz")),
    };
    Ok(serde_json::from_reader(GzDecoder::new(bytes))?)
}

fn take_u32(input: &mut &[u8]) -> io::Result<u32> {
    let mut value = [0; 4];
    input.read_exact(&mut value)?;
    Ok(u32::from_le_bytes(value))
}
fn take_f32(input: &mut &[u8]) -> io::Result<f32> {
    Ok(f32::from_bits(take_u32(input)?))
}

pub fn load(id: &str) -> io::Result<Scenery> {
    let bytes: &[u8] = match id {
        "monza" => include_bytes!(concat!(env!("OUT_DIR"), "/monza.mle.gz")),
        "monaco" => include_bytes!(concat!(env!("OUT_DIR"), "/monaco.mle.gz")),
        "le-mans" => include_bytes!(concat!(env!("OUT_DIR"), "/le-mans.mle.gz")),
        _ => include_bytes!(concat!(env!("OUT_DIR"), "/lab.mle.gz")),
    };
    let mut uncompressed = Vec::new();
    GzDecoder::new(bytes).read_to_end(&mut uncompressed)?;
    let mut input = uncompressed.as_slice();
    if !input.starts_with(b"MLE6") {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Dati scena non riconosciuti",
        ));
    }
    input = &input[4..];
    let count = take_u32(&mut input)?;
    let scale = take_f32(&mut input)?;
    let mut layers = Vec::with_capacity(count as usize);
    for _ in 0..count {
        let size = take_u32(&mut input)?;
        let indexed = take_u32(&mut input)?;
        let flags = take_u32(&mut input)?;
        let role = flags & 255;
        let style = flags >> 16;
        let topology = if flags & 256 != 0 {
            PrimitiveTopology::LineList
        } else {
            PrimitiveTopology::TriangleList
        };
        let mut points = Vec::with_capacity(size as usize);
        let mut normals = Vec::with_capacity(size as usize);
        let mut colors = Vec::with_capacity(size as usize);
        for _ in 0..size {
            let [x, y, z, nx, ny, nz, r, g, b, water] = read_vector::<10>(&mut input)?;
            points.push([x, y - if role == 1 { 0.13 } else { 0.0 }, z]);
            normals.push([nx, ny, nz]);
            colors.push([r, g, b, if style == 1 { water } else { 1. }]);
        }
        let mut mesh = Mesh::new(topology, RenderAssetUsages::RENDER_WORLD);
        mesh.insert_attribute(Mesh::ATTRIBUTE_POSITION, points);
        mesh.insert_attribute(Mesh::ATTRIBUTE_NORMAL, normals);
        mesh.insert_attribute(Mesh::ATTRIBUTE_COLOR, colors);
        if (role == 0 && style == 2) || style == 8 {
            let uv = (0..size)
                .map(|_| read_vector::<2>(&mut input))
                .collect::<io::Result<Vec<_>>>()?;
            mesh.insert_attribute(Mesh::ATTRIBUTE_UV_0, uv);
        }
        if indexed > 0 {
            mesh.insert_indices(Indices::U32(
                (0..indexed)
                    .map(|_| take_u32(&mut input))
                    .collect::<io::Result<_>>()?,
            ));
        }
        layers.push(Layer { mesh, role, style });
    }
    use bevy::image::{ImageSampler, ImageSamplerDescriptor};
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    let width = take_u32(&mut input)?;
    let height = take_u32(&mut input)?;
    if !(1..=8192).contains(&width)
        || !(1..=8192).contains(&height)
        || input.len() != (width * height * 2) as usize
    {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Invalid landscape mask",
        ));
    }
    let mut cover = Image::new(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        input.to_vec(),
        TextureFormat::Rg8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    cover.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor::linear());
    Ok(Scenery {
        layers,
        scale,
        cover,
    })
}

fn read_vector<const N: usize>(input: &mut &[u8]) -> io::Result<[f32; N]> {
    let mut values = [0.; N];
    for value in &mut values {
        *value = take_f32(input)?;
    }
    Ok(values)
}

// Keep one set of maps per surface across circuit changes. Normal XY and
// roughness share a linear texture so only two fetches are needed per pixel.
type Maps = (Handle<Image>, Handle<Image>);
#[derive(Resource)]
pub(crate) struct Materials([Maps; 4]);

impl Materials {
    pub fn for_style(&self, style: u32) -> Maps {
        self.0[match style {
            2 | 7 => 0,
            3 => 1,
            5 | 6 | 8 | 9 => 2,
            _ => 3,
        }]
        .clone()
    }
}

impl FromWorld for Materials {
    fn from_world(world: &mut World) -> Self {
        let mut images = world.resource_mut::<Assets<Image>>();
        macro_rules! maps {
            ($id:literal) => {
                load_maps(
                    &mut images,
                    include_bytes!(concat!("../materials/", $id, "_1K-JPG_Color.jpg")),
                    include_bytes!(concat!("../materials/", $id, "_1K-JPG_NormalGL.jpg")),
                    include_bytes!(concat!("../materials/", $id, "_1K-JPG_Roughness.jpg")),
                )
            };
        }
        Self([
            maps!("Asphalt009"),
            maps!("Gravel023"),
            maps!("Concrete034"),
            maps!("Grass001"),
        ])
    }
}

fn load_maps(images: &mut Assets<Image>, color: &[u8], normal: &[u8], rough: &[u8]) -> Maps {
    let decode =
        |bytes: &[u8]| ::image::load_from_memory(bytes).expect("Invalid embedded material");
    let pigment = decode(color).into_rgba8();
    let mut relief = decode(normal).into_rgba8();
    let rough = decode(rough).into_luma8();
    assert_eq!(pigment.dimensions(), relief.dimensions());
    assert_eq!(pigment.dimensions(), rough.dimensions());
    for (n, r) in relief.pixels_mut().zip(rough.pixels()) {
        n[2] = r[0];
    }
    (images.add(tiled(pigment)), images.add(tiled(relief)))
}

fn tiled(mut level: ::image::RgbaImage) -> Image {
    use bevy::image::{ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
    use bevy::render::render_resource::{Extent3d, TextureDimension, TextureFormat};
    let (width, height) = level.dimensions();
    assert!(width.is_power_of_two() && height.is_power_of_two());
    let mut image = Image::new_uninit(
        Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        TextureFormat::Rgba8Unorm,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = width.max(height).ilog2() + 1;
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        anisotropy_clamp: 8,
        ..ImageSamplerDescriptor::linear()
    });
    let mut bytes = Vec::with_capacity((width * height * 16 / 3) as usize);
    loop {
        bytes.extend_from_slice(level.as_raw());
        let (w, h) = level.dimensions();
        if w == 1 && h == 1 {
            break;
        }
        level = ::image::imageops::resize(
            &level,
            (w / 2).max(1),
            (h / 2).max(1),
            ::image::imageops::FilterType::Triangle,
        );
    }
    image.data = Some(bytes);
    image
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn mip_chain_reaches_single_texel() {
        let map = tiled(::image::RgbaImage::from_pixel(
            8,
            8,
            ::image::Rgba([1, 2, 3, 255]),
        ));
        assert_eq!(map.texture_descriptor.mip_level_count, 4);
        let bytes = map.data.unwrap();
        assert_eq!(bytes.len(), (64 + 16 + 4 + 1) * 4);
        assert!(bytes.chunks_exact(4).all(|p| p == [1, 2, 3, 255]));
    }
    #[test]
    fn rectangular_concrete_mips() {
        let map = tiled(::image::RgbaImage::new(8, 4));
        assert_eq!(map.texture_descriptor.mip_level_count, 4);
        assert_eq!(map.data.unwrap().len(), (32 + 8 + 2 + 1) * 4);
    }
    #[test]
    fn forest_and_verges() {
        for id in ["monza", "monaco", "le-mans", "lab"] {
            let layout = layout(id).unwrap();
            let trees: Vec<_> = layout
                .props
                .iter()
                .filter(|p| matches!(p.asset.as_str(), "tree" | "oak" | "european"))
                .collect();
            assert!(trees.iter().all(|p| p.scale.is_finite()
                && p.scale > 0.
                && p.position.iter().all(|v| v.is_finite())));
            assert!(trees.iter().any(|p| p.shrub), "Missing shrubs on {id}");
            if matches!(id, "monza" | "le-mans") {
                assert!(trees.len() > 9000, "Missing woodland on {id}");
            }
            let scene = load(id).unwrap();
            let map = scene.cover.data.as_ref().unwrap();
            assert!(map.chunks_exact(2).any(|p| p[0] > 160));
            assert!(map.chunks_exact(2).any(|p| p[1] > 235));
            if id != "lab" {
                assert!(
                    map.chunks_exact(2).any(|p| p[1] < 40),
                    "Missing paving on {id}"
                );
            }
            assert!(
                scene
                    .layers
                    .iter()
                    .any(|l| l.role == 4 && l.mesh.count_vertices() > 0)
            );
        }
    }
    #[test]
    fn circuit_materials() {
        for id in ["monza", "monaco", "le-mans", "lab"] {
            let scene = load(id).unwrap();
            if id != "lab" {
                let walls = scene.layers.iter().find(|l| l.style == 8).unwrap();
                let Some(bevy::mesh::VertexAttributeValues::Float32x2(bays)) =
                    walls.mesh.attribute(Mesh::ATTRIBUTE_UV_0)
                else {
                    panic!("Missing facade bays for {id}");
                };
                assert!(bays.iter().flatten().all(|v| v.is_finite()));
                assert!(bays.iter().any(|v| v[1] >= 1.0 && v[0] > 0.0));
                assert!(scene.layers.iter().any(|l| l.style == 9));
            }
            let road = scene
                .layers
                .iter()
                .find(|l| l.role == 0 && l.style == 2)
                .unwrap();
            let Some(bevy::mesh::VertexAttributeValues::Float32x2(uv)) =
                road.mesh.attribute(Mesh::ATTRIBUTE_UV_0)
            else {
                panic!("missing road coordinates")
            };
            assert!(uv.iter().flatten().all(|v| v.is_finite()));
            assert!(uv.iter().any(|v| v[1] < 0.) && uv.iter().any(|v| v[1] > 0.));
            assert!(
                uv.chunks_exact(3)
                    .all(|tri| (0..3).all(|i| (tri[i][1] - tri[(i + 1) % 3][1]).abs() <= 40.)),
                "{id}"
            );
            let styles = scene.layers.iter().map(|l| l.style).collect::<Vec<_>>();
            assert!(
                styles.contains(&2) && styles.contains(&7),
                "{id} {styles:?}"
            );
            if id != "lab" {
                assert_eq!(
                    styles.iter().filter(|s| **s == 6).count(),
                    2,
                    "{id} {styles:?}"
                );
            }
        }
    }
}
