//! Which graphics adapter draws the window. Like wgpu's own choice (a dedicated card before a
//! built-in one, Vulkan, Metal or DirectX before OpenGL), except on a computer with only software
//! drawing: there OpenGL comes before Vulkan. Mesa's software Vulkan (lavapipe) in older versions,
//! such as Ubuntu 22.04's Mesa 23.2, leaves the window black without an error, while its software
//! OpenGL (llvmpipe) draws it. Virtual machines and test machines without a graphics card have
//! only those.

use egui_wgpu::wgpu;
use std::sync::Arc;

/// The adapter to draw the window with, of those that can show on its surface.
pub fn selector() -> egui_wgpu::NativeAdapterSelectorMethod {
    Arc::new(|adapters: &[wgpu::Adapter], surface: Option<&wgpu::Surface<'_>>| {
        let usable: Vec<&wgpu::Adapter> = adapters.iter().filter(|a| surface.is_none_or(|s| a.is_surface_supported(s))).collect();
        let kinds: Vec<(wgpu::DeviceType, wgpu::Backend)> = usable.iter().map(|a| (a.get_info().device_type, a.get_info().backend)).collect();
        best(&kinds).map(|i| usable[i].clone()).ok_or_else(|| "no graphics adapter can show the window".to_owned())
    })
}

/// The best of these adapters, by kind and way of drawing.
fn best(kinds: &[(wgpu::DeviceType, wgpu::Backend)]) -> Option<usize> {
    (0..kinds.len()).min_by_key(|&i| rank(kinds[i]))
}

/// Lower is better.
fn rank((device, backend): (wgpu::DeviceType, wgpu::Backend)) -> (u8, u8) {
    use wgpu::{Backend, DeviceType};
    let device = match device {
        DeviceType::DiscreteGpu => 0,
        DeviceType::IntegratedGpu => 1,
        DeviceType::VirtualGpu => 2,
        DeviceType::Other => 3,
        DeviceType::Cpu => 4,
    };
    let backend = match (device, backend) {
        (4, Backend::Gl) => 0,
        (4, Backend::Vulkan) => 2,
        (_, Backend::Gl) => 2,
        _ => 1,
    };
    (device, backend)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wgpu::{Backend, DeviceType};

    #[test]
    fn software_drawing_takes_opengl_and_a_graphics_card_comes_first() {
        // The test machine of the AppImage catalogue: Mesa's software Vulkan and OpenGL.
        assert_eq!(best(&[(DeviceType::Cpu, Backend::Vulkan), (DeviceType::Cpu, Backend::Gl)]), Some(1));
        // With a graphics card, its Vulkan, not OpenGL and not the software drivers.
        let card = [(DeviceType::Cpu, Backend::Vulkan), (DeviceType::IntegratedGpu, Backend::Gl), (DeviceType::IntegratedGpu, Backend::Vulkan), (DeviceType::Cpu, Backend::Gl)];
        assert_eq!(best(&card), Some(2));
        // A dedicated card before a built-in one.
        assert_eq!(best(&[(DeviceType::IntegratedGpu, Backend::Vulkan), (DeviceType::DiscreteGpu, Backend::Vulkan)]), Some(1));
        // Windows' software DirectX stays the choice over software Vulkan, and software Vulkan
        // still draws when it is all there is.
        assert_eq!(best(&[(DeviceType::Cpu, Backend::Vulkan), (DeviceType::Cpu, Backend::Dx12)]), Some(1));
        assert_eq!(best(&[(DeviceType::Cpu, Backend::Vulkan)]), Some(0));
        assert_eq!(best(&[]), None);
    }
}
