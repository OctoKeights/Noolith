//! Converted textures (`.ntex`) as Bevy images.

use bevy::asset::RenderAssetUsages;
use bevy::image::{Image, ImageAddressMode, ImageSampler, ImageSamplerDescriptor};
use bevy::render::render_resource::{
    Extent3d, TextureDataOrder, TextureDimension, TextureFormat, TextureViewDescriptor,
    TextureViewDimension,
};
use noolith_data::texture::{Ntex, PixelFormat, TextureKind};

/// The GPU format of a `.ntex`'s pixels, sRGB where the file says so.
pub fn gpu_format(format: PixelFormat, srgb: bool) -> Option<TextureFormat> {
    let (linear, srgb_format) = match format {
        PixelFormat::Bc1 => (TextureFormat::Bc1RgbaUnorm, TextureFormat::Bc1RgbaUnormSrgb),
        PixelFormat::Bc2 => (TextureFormat::Bc2RgbaUnorm, TextureFormat::Bc2RgbaUnormSrgb),
        PixelFormat::Bc3 => (TextureFormat::Bc3RgbaUnorm, TextureFormat::Bc3RgbaUnormSrgb),
        PixelFormat::Bc7 => (TextureFormat::Bc7RgbaUnorm, TextureFormat::Bc7RgbaUnormSrgb),
        PixelFormat::Rgba8 => (TextureFormat::Rgba8Unorm, TextureFormat::Rgba8UnormSrgb),
        PixelFormat::Bgra8 => (TextureFormat::Bgra8Unorm, TextureFormat::Bgra8UnormSrgb),
        // One or two channels, or floats: never sRGB.
        PixelFormat::Bc4 => return Some(TextureFormat::Bc4RUnorm),
        PixelFormat::Bc5 => return Some(TextureFormat::Bc5RgUnorm),
        PixelFormat::G8 => return Some(TextureFormat::R8Unorm),
        PixelFormat::Rgba16F => return Some(TextureFormat::Rgba16Float),
        PixelFormat::Unknown => return None,
    };
    Some(if srgb { srgb_format } else { linear })
}

/// The bytes of one mip of the format: whole 4x4 blocks for BC, or pixels.
fn mip_bytes(format: PixelFormat, width: u32, height: u32) -> u64 {
    let blocks = u64::from(width.div_ceil(4)) * u64::from(height.div_ceil(4));
    let pixels = u64::from(width) * u64::from(height);
    match format {
        PixelFormat::Bc1 | PixelFormat::Bc4 => blocks * 8,
        PixelFormat::Bc2 | PixelFormat::Bc3 | PixelFormat::Bc5 | PixelFormat::Bc7 => blocks * 16,
        PixelFormat::Rgba8 | PixelFormat::Bgra8 => pixels * 4,
        PixelFormat::G8 => pixels,
        PixelFormat::Rgba16F => pixels * 8,
        PixelFormat::Unknown => 0,
    }
}

/// A 2D `.ntex` or a cube map as an image: its mips as the file has them,
/// a 2D texture repeating as X-Ray's textures do and a cube's faces meeting
/// at their edges. `None` for volumes (not drawn yet), and for mips whose
/// sizes aren't what the GPU takes for them (`read_ntex` has already seen
/// that a block compressed texture is whole blocks).
pub fn image(ntex: Ntex) -> Option<Image> {
    let source = ntex.image;
    let cube = match source.kind {
        TextureKind::Texture2D => false,
        TextureKind::Cube if source.faces == 6 && source.width == source.height => true,
        _ => return None,
    };
    let layers: u32 = if cube { 6 } else { 1 };
    let format = gpu_format(source.format, ntex.srgb)?;
    // Each mip halves the one before it, as the GPU takes the data, with a
    // cube's six faces one after another.
    let mut expected = 0;
    for (level, mip) in source.mips.iter().enumerate() {
        let width = (source.width >> level).max(1);
        let height = (source.height >> level).max(1);
        let bytes = mip_bytes(source.format, width, height) * u64::from(layers);
        if (mip.width, mip.height) != (width, height) || mip.data_size != bytes {
            return None;
        }
        expected += bytes;
    }
    if expected != source.data.len() as u64 {
        return None;
    }
    let size = Extent3d {
        width: source.width,
        height: source.height,
        depth_or_array_layers: layers,
    };
    let mut image = Image::new_uninit(
        size,
        TextureDimension::D2,
        format,
        RenderAssetUsages::RENDER_WORLD,
    );
    image.texture_descriptor.mip_level_count = source.mips.len() as u32;
    image.data = Some(source.data);
    let address_mode = if cube {
        // The .ntex keeps each mip's faces together.
        image.data_order = TextureDataOrder::MipMajor;
        image.texture_view_descriptor = Some(TextureViewDescriptor {
            dimension: Some(TextureViewDimension::Cube),
            ..TextureViewDescriptor::default()
        });
        ImageAddressMode::ClampToEdge
    } else {
        ImageAddressMode::Repeat
    };
    image.sampler = ImageSampler::Descriptor(ImageSamplerDescriptor {
        address_mode_u: address_mode,
        address_mode_v: address_mode,
        address_mode_w: address_mode,
        anisotropy_clamp: 16,
        ..ImageSamplerDescriptor::linear()
    });
    Some(image)
}

#[cfg(test)]
mod tests {
    use super::*;
    use noolith_data::texture::{NtexMip, TextureImage};

    /// A BC1 texture of a side, with every mip down to 1x1.
    fn bc1(side: u32) -> Ntex {
        let mut image = TextureImage {
            format: PixelFormat::Bc1,
            width: side,
            height: side,
            ..TextureImage::default()
        };
        let mut size = side;
        while size > 0 {
            let bytes = mip_bytes(PixelFormat::Bc1, size, size);
            image.mips.push(NtexMip {
                width: size,
                height: size,
                depth: 1,
                reserved: 0,
                data_size: bytes,
            });
            image.data.resize(image.data.len() + bytes as usize, 0);
            size /= 2;
        }
        Ntex {
            image,
            srgb: true,
            ..Ntex::default()
        }
    }

    #[test]
    fn mips_become_an_image() {
        let image = image(bc1(64)).unwrap();
        assert_eq!(image.texture_descriptor.mip_level_count, 7);
        assert_eq!(
            image.texture_descriptor.format,
            TextureFormat::Bc1RgbaUnormSrgb
        );
        // 16x16 blocks, then 8x8, 4x4, 2x2 and three of one block.
        assert_eq!(
            image.data.map(|data| data.len()),
            Some((256 + 64 + 16 + 4 + 3) * 8)
        );
    }

    #[test]
    fn data_that_doesnt_add_up_is_left_out() {
        let mut short = bc1(16);
        short.image.data.pop();
        assert!(image(short).is_none());
        let mut odd = bc1(16);
        odd.image.mips[1].width = 7;
        assert!(image(odd).is_none());
        let mut volume = bc1(16);
        volume.image.kind = TextureKind::Volume;
        assert!(image(volume).is_none());
    }

    #[test]
    fn a_cube_map_keeps_its_faces_mip_by_mip() {
        let mut cube = bc1(16);
        cube.image.kind = TextureKind::Cube;
        cube.image.faces = 6;
        // One face's data isn't a cube's.
        assert!(image(cube.clone()).is_none());
        for mip in &mut cube.image.mips {
            mip.data_size *= 6;
        }
        let bytes = cube.image.data.len();
        cube.image.data.resize(bytes * 6, 0);
        let image = image(cube).unwrap();
        assert_eq!(image.texture_descriptor.size.depth_or_array_layers, 6);
        assert_eq!(image.data_order, TextureDataOrder::MipMajor);
        assert_eq!(
            image
                .texture_view_descriptor
                .and_then(|view| view.dimension),
            Some(TextureViewDimension::Cube)
        );
    }
}
