//! Having a game drawn by the graphics card that is chosen for it (ADR-0118).

use hub_core::GraphicsCard;
use hub_traits::LaunchPlan;

/// Where Mesa says that it can do EGL: in the sandbox, and elsewhere. What is not there is left out.
const EGL_OF_MESA: &str = "/usr/lib/x86_64-linux-gnu/GL/glvnd/egl_vendor.d/50_mesa.json:\
                           /usr/share/glvnd/egl_vendor.d/50_mesa.json";

/// A card, and what the drivers tell it by.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Card {
    /// What the user chooses. Its id is its place on the PCI bus, such as `0000:01:00.0`.
    pub shown: GraphicsCard,
    /// Its maker and model in numbers, such as `10de:1fb8`.
    pub model: String,
    /// Whether it has the driver that NVIDIA makes, and not one of Mesa.
    pub is_nvidias: bool,
}

/// Has what `plan` starts draw with `card`, by OpenGL and by Vulkan. Programs that take the first card there
/// is get this one, as Vulkan tells them of no other.
pub fn draw_on(plan: LaunchPlan, card: &Card) -> LaunchPlan {
    let plan = plan.env("MESA_VK_DEVICE_SELECT", format!("{}!", card.model));
    if card.is_nvidias {
        return plan
            .env("__NV_PRIME_RENDER_OFFLOAD", "1")
            .env("__GLX_VENDOR_LIBRARY_NAME", "nvidia");
    }
    let place = card.shown.id.replace([':', '.'], "_");
    plan.env("DRI_PRIME", format!("pci-{place}"))
        .env("__NV_PRIME_RENDER_OFFLOAD", "0")
        .env("__GLX_VENDOR_LIBRARY_NAME", "mesa")
        .env("__EGL_VENDOR_LIBRARY_FILENAMES", EGL_OF_MESA)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(id: &str, model: &str, is_nvidias: bool) -> Vec<String> {
        let shown = GraphicsCard {
            id: id.into(),
            name: "A card".into(),
        };
        let card = Card {
            shown,
            model: model.into(),
            is_nvidias,
        };
        let plan = draw_on(LaunchPlan::new("/bin/true"), &card);
        let all = plan.env_slice().iter();
        all.map(|(name, value)| format!("{name}={value}")).collect()
    }

    #[test]
    fn each_driver_is_told_in_its_own_way() {
        assert_eq!(
            told("0000:01:00.0", "10de:1fb8", true),
            [
                "MESA_VK_DEVICE_SELECT=10de:1fb8!",
                "__NV_PRIME_RENDER_OFFLOAD=1",
                "__GLX_VENDOR_LIBRARY_NAME=nvidia",
            ]
        );
        let of_mesa = told("0000:00:02.0", "8086:9bc4", false);
        assert_eq!(
            of_mesa[..4],
            [
                "MESA_VK_DEVICE_SELECT=8086:9bc4!",
                "DRI_PRIME=pci-0000_00_02_0",
                "__NV_PRIME_RENDER_OFFLOAD=0",
                "__GLX_VENDOR_LIBRARY_NAME=mesa",
            ]
        );
        assert!(!of_mesa[4].contains(' '), "{}", of_mesa[4]);
    }
}
