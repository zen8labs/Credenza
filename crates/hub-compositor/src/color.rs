//! What the colors of a player mean: the protocol `color-management`, which only players find here
//! (ADR-0112). Smithay does nothing of it.
//!
//! There are two ways to write a color. The usual one is that of every screen; the other is that of films
//! with a high dynamic range, HDR10: BT.2020 with the curve PQ, by which each value is a brightness. A
//! player asks which of them is best now, and says with each window which one it took.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use smithay::reexports::wayland_protocols::wp::color_management::v1::server::{
    wp_color_management_output_v1::{self, WpColorManagementOutputV1},
    wp_color_management_surface_feedback_v1::{self, WpColorManagementSurfaceFeedbackV1},
    wp_color_management_surface_v1::{self, WpColorManagementSurfaceV1},
    wp_color_manager_v1::{
        self, Feature, Primaries, RenderIntent, TransferFunction, WpColorManagerV1,
    },
    wp_image_description_creator_params_v1::{self, WpImageDescriptionCreatorParamsV1},
    wp_image_description_info_v1::{self, WpImageDescriptionInfoV1},
    wp_image_description_v1::{self, Cause, WpImageDescriptionV1},
};
use smithay::reexports::wayland_server::backend::ClientId;
use smithay::reexports::wayland_server::protocol::wl_surface::WlSurface;
use smithay::reexports::wayland_server::{
    Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum, Weak,
};
use smithay::wayland::compositor::{Cacheable, with_states};

use hub_pipe::compositor::Layer;

use crate::hdr::{Brightness, WHITE};
use crate::screen::{Screen, layer_of};

/// Where red, green, blue and white are, in millionths, as (x, y) of CIE 1931.
type Places = [(i32, i32); 4];
const BT709: Places = [
    (640_000, 330_000),
    (300_000, 600_000),
    (150_000, 60_000),
    (312_700, 329_000),
];
const BT2020: Places = [
    (708_000, 292_000),
    (170_000, 797_000),
    (131_000, 46_000),
    (312_700, 329_000),
];
/// The brightest that PQ can say.
const MOST: u32 = 10_000;
/// How dark and how bright a usual screen is, the first in ten thousandths, and how bright white is there.
const USUAL: (u32, u32, u32) = (2_000, 80, 80);

/// How the colors of a window are written.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub enum Encoding {
    #[default]
    Usual,
    /// PQ and BT.2020.
    Hdr,
}

impl Encoding {
    /// The one with this curve and these primaries, if it is one of ours.
    fn of(curve: TransferFunction, primaries: Primaries) -> Option<Self> {
        match (curve, primaries) {
            (TransferFunction::St2084Pq, Primaries::Bt2020) => Some(Self::Hdr),
            (TransferFunction::Srgb | TransferFunction::Gamma22, Primaries::Srgb) => {
                Some(Self::Usual)
            }
            _ => None,
        }
    }
}

/// It is one with the frame that it is about.
impl Cacheable for Encoding {
    fn commit(&mut self, _: &DisplayHandle) -> Self {
        *self
    }

    fn merge_into(self, into: &mut Self, _: &DisplayHandle) {
        *into = self;
    }
}

/// How the colors of this `surface` are written.
pub fn encoding_of(surface: &WlSurface) -> Encoding {
    with_states(surface, |states| {
        *states.cached_state.get::<Encoding>().current()
    })
}

/// What suits the screen best.
#[derive(Clone, Copy, PartialEq, Default, Debug)]
pub enum Best {
    #[default]
    Usual,
    /// HDR, on a display that can be so bright.
    Hdr(Brightness),
}

/// Who wants to know what is best, and what that is.
#[derive(Default)]
pub struct Colors {
    best: Best,
    /// Which one that is, for programs that want to know whether it is still the same.
    number: u32,
    asking: Vec<WpColorManagementSurfaceFeedbackV1>,
    outputs: Vec<WpColorManagementOutputV1>,
    /// Those that are to be told all, which ends them. That cannot be done while they are made.
    curious: Vec<(WpImageDescriptionInfoV1, Best)>,
}

impl Colors {
    /// Has it offered on `display`.
    pub fn offer(display: &DisplayHandle) {
        // Later versions have more to tell in return for nothing that is needed here.
        display.create_global::<Screen, WpColorManagerV1, ()>(1, ());
    }

    /// Takes in what is `best` now, and tells it to all who asked.
    pub fn prefer(&mut self, best: Best) {
        if best == self.best {
            return;
        }
        tracing::info!(?best, "the colors for players");
        self.best = best;
        self.number += 1;
        for asking in &self.asking {
            asking.preferred_changed(self.number + FIRST_NUMBER);
        }
        for output in &self.outputs {
            output.image_description_changed();
        }
    }

    /// Answers those that asked for all there is to know.
    pub fn answer(&mut self) {
        for (information, best) in self.curious.drain(..) {
            tell(&information, best);
        }
    }

    fn best(&self) -> Description {
        Description {
            number: self.number + FIRST_NUMBER,
            known: Some(self.best),
            encoding: match self.best {
                Best::Usual => Encoding::Usual,
                Best::Hdr(_) => Encoding::Hdr,
            },
        }
    }
}

/// Those before it are for what programs describe themselves, by [`Encoding`].
const FIRST_NUMBER: u32 = 10;

/// What a description says.
#[derive(Clone, Copy, Debug)]
pub struct Description {
    number: u32,
    encoding: Encoding,
    /// All about it, if it is from here. Programs know their own.
    known: Option<Best>,
}

/// What a program said of its colors so far.
#[derive(Clone, Copy, Default, Debug)]
pub struct Parts {
    curve: Option<TransferFunction>,
    primaries: Option<Primaries>,
}

/// What is set on a window, which can be gone.
pub struct OnSurface(Weak<WlSurface>);

/// Whether something sets the colors of a window already. Two could not both be right.
#[derive(Default)]
struct IsTaken(AtomicBool);

fn is_taken(surface: &WlSurface, taken: bool) -> bool {
    with_states(surface, |states| {
        states
            .data_map
            .insert_if_missing_threadsafe(IsTaken::default);
        let is = states.data_map.get::<IsTaken>();
        is.is_some_and(|is| is.0.swap(taken, Ordering::Relaxed))
    })
}

fn set(surface: &WlSurface, encoding: Encoding) {
    with_states(surface, |states| {
        *states.cached_state.get::<Encoding>().pending() = encoding;
    });
}

/// Makes a description, which is there at once.
fn describe(
    new: New<WpImageDescriptionV1>,
    description: Description,
    init: &mut DataInit<'_, Screen>,
) {
    init.init(new, Some(description)).ready(description.number);
}

impl GlobalDispatch<WpColorManagerV1, ()> for Screen {
    fn bind(
        _: &mut Self,
        _: &DisplayHandle,
        _: &Client,
        manager: New<WpColorManagerV1>,
        (): &(),
        init: &mut DataInit<'_, Self>,
    ) {
        let manager = init.init(manager, ());
        manager.supported_intent(RenderIntent::Perceptual);
        for feature in [Feature::Parametric, Feature::SetMasteringDisplayPrimaries] {
            manager.supported_feature(feature);
        }
        for curve in [
            TransferFunction::Srgb,
            TransferFunction::Gamma22,
            TransferFunction::St2084Pq,
        ] {
            manager.supported_tf_named(curve);
        }
        for primaries in [Primaries::Srgb, Primaries::Bt2020] {
            manager.supported_primaries_named(primaries);
        }
        manager.done();
    }

    /// Whether it is a player. What Hub draws has the usual colors.
    fn can_view(client: Client, (): &()) -> bool {
        layer_of(&client) == Layer::Player
    }
}

impl Dispatch<WpColorManagerV1, ()> for Screen {
    fn request(
        screen: &mut Self,
        _: &Client,
        manager: &WpColorManagerV1,
        request: wp_color_manager_v1::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        use wp_color_manager_v1::{Error, Request};
        match request {
            Request::GetOutput { id, .. } => screen.colors.outputs.push(init.init(id, ())),
            Request::GetSurface { id, surface } => {
                if is_taken(&surface, true) {
                    let what = "something sets the colors of this window already";
                    manager.post_error(Error::SurfaceExists, what);
                }
                init.init(id, OnSurface(surface.downgrade()));
            }
            Request::GetSurfaceFeedback { id, surface } => {
                let asking = init.init(id, OnSurface(surface.downgrade()));
                screen.colors.asking.push(asking);
            }
            Request::CreateParametricCreator { obj } => {
                init.init(obj, Mutex::default());
            }
            Request::CreateIccCreator { .. } | Request::CreateWindowsScrgb { .. } => {
                manager.post_error(Error::UnsupportedFeature, "nobody said that this is there");
            }
            _ => {}
        }
    }
}

impl Dispatch<WpColorManagementOutputV1, ()> for Screen {
    fn request(
        screen: &mut Self,
        _: &Client,
        _: &WpColorManagementOutputV1,
        request: wp_color_management_output_v1::Request,
        (): &(),
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        if let wp_color_management_output_v1::Request::GetImageDescription { image_description } =
            request
        {
            describe(image_description, screen.colors.best(), init);
        }
    }

    fn destroyed(screen: &mut Self, _: ClientId, output: &WpColorManagementOutputV1, (): &()) {
        screen.colors.outputs.retain(|other| other != output);
    }
}

impl Dispatch<WpColorManagementSurfaceFeedbackV1, OnSurface> for Screen {
    fn request(
        screen: &mut Self,
        _: &Client,
        feedback: &WpColorManagementSurfaceFeedbackV1,
        request: wp_color_management_surface_feedback_v1::Request,
        surface: &OnSurface,
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        use wp_color_management_surface_feedback_v1::{Error, Request};
        match request {
            Request::GetPreferred { image_description }
            | Request::GetPreferredParametric { image_description } => {
                if surface.0.upgrade().is_err() {
                    feedback.post_error(Error::Inert, "the window is gone");
                }
                describe(image_description, screen.colors.best(), init);
            }
            _ => {}
        }
    }

    fn destroyed(
        screen: &mut Self,
        _: ClientId,
        feedback: &WpColorManagementSurfaceFeedbackV1,
        _: &OnSurface,
    ) {
        screen.colors.asking.retain(|other| other != feedback);
    }
}

impl Dispatch<WpColorManagementSurfaceV1, OnSurface> for Screen {
    fn request(
        _: &mut Self,
        _: &Client,
        own: &WpColorManagementSurfaceV1,
        request: wp_color_management_surface_v1::Request,
        surface: &OnSurface,
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
        use wp_color_management_surface_v1::{Error, Request};
        let surface = surface.0.upgrade();
        let encoding = match request {
            Request::SetImageDescription {
                image_description,
                render_intent,
            } => {
                if render_intent != WEnum::Value(RenderIntent::Perceptual) {
                    return own.post_error(Error::RenderIntent, "there is only the perceptual one");
                }
                let said = image_description.data::<Option<Description>>();
                let Some(said) = said.copied().flatten() else {
                    let what = "it is no description that can be used";
                    return own.post_error(Error::ImageDescription, what);
                };
                said.encoding
            }
            Request::UnsetImageDescription => Encoding::Usual,
            Request::Destroy => {
                if let Ok(surface) = surface {
                    set(&surface, Encoding::Usual);
                    is_taken(&surface, false);
                }
                return;
            }
            _ => return,
        };
        match surface {
            Ok(surface) => set(&surface, encoding),
            Err(_) => own.post_error(Error::Inert, "the window is gone"),
        }
    }
}

impl Dispatch<WpImageDescriptionCreatorParamsV1, Mutex<Parts>> for Screen {
    fn request(
        _: &mut Self,
        _: &Client,
        creator: &WpImageDescriptionCreatorParamsV1,
        request: wp_image_description_creator_params_v1::Request,
        parts: &Mutex<Parts>,
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        use wp_image_description_creator_params_v1::{Error, Request};
        let Ok(mut parts) = parts.lock() else { return };
        match request {
            Request::SetTfNamed { tf } => match tf {
                WEnum::Value(curve) if parts.curve.is_none() => parts.curve = Some(curve),
                WEnum::Value(_) => creator.post_error(Error::AlreadySet, "there is a curve"),
                WEnum::Unknown(_) => creator.post_error(Error::InvalidTf, "no such curve"),
            },
            Request::SetPrimariesNamed { primaries } => match primaries {
                WEnum::Value(primaries) if parts.primaries.is_none() => {
                    parts.primaries = Some(primaries);
                }
                WEnum::Value(_) => creator.post_error(Error::AlreadySet, "there are primaries"),
                WEnum::Unknown(_) => {
                    creator.post_error(Error::InvalidPrimariesNamed, "no such primaries");
                }
            },
            Request::SetTfPower { .. }
            | Request::SetPrimaries { .. }
            | Request::SetLuminances { .. } => {
                creator.post_error(Error::UnsupportedFeature, "nobody said that this is there");
            }
            // How bright a film gets is up to its player, which knows how bright the display does. What makes no
            // sense here is no reason to end it, as the protocol has it: NVIDIA's driver passes on whatever
            // it is given.
            Request::SetMasteringDisplayPrimaries { .. }
            | Request::SetMasteringLuminance { .. }
            | Request::SetMaxCll { .. }
            | Request::SetMaxFall { .. } => {}
            Request::Create { image_description } => {
                let (Some(curve), Some(primaries)) = (parts.curve, parts.primaries) else {
                    init.init(image_description, None);
                    let what = "it takes a curve and primaries";
                    return creator.post_error(Error::IncompleteSet, what);
                };
                let Some(encoding) = Encoding::of(curve, primaries) else {
                    let failed = init.init(image_description, None);
                    let what = format!("{curve:?} with {primaries:?} is not shown");
                    return failed.failed(Cause::Unsupported, what);
                };
                let description = Description {
                    number: 1 + encoding as u32,
                    encoding,
                    known: None,
                };
                describe(image_description, description, init);
            }
            _ => {}
        }
    }
}

impl Dispatch<WpImageDescriptionV1, Option<Description>> for Screen {
    fn request(
        screen: &mut Self,
        _: &Client,
        image: &WpImageDescriptionV1,
        request: wp_image_description_v1::Request,
        said: &Option<Description>,
        _: &DisplayHandle,
        init: &mut DataInit<'_, Self>,
    ) {
        use wp_image_description_v1::{Error, Request};
        let Request::GetInformation { information } = request else {
            return;
        };
        let information = init.init(information, ());
        match said.map(|said| said.known) {
            Some(Some(best)) => screen.colors.curious.push((information, best)),
            Some(None) => image.post_error(Error::NoInformation, "it is from the program itself"),
            None => image.post_error(Error::NotReady, "it is none"),
        }
    }
}

/// Tells all about what is `best`.
fn tell(to: &WpImageDescriptionInfoV1, best: Best) {
    let (curve, primaries, places) = match best {
        Best::Usual => (TransferFunction::Srgb, Primaries::Srgb, BT709),
        Best::Hdr(_) => (TransferFunction::St2084Pq, Primaries::Bt2020, BT2020),
    };
    let ((least, most, white), (darkest, brightest)) = match best {
        Best::Usual => (USUAL, (USUAL.0, USUAL.1)),
        Best::Hdr(Brightness { most, least }) => {
            // One that does not say how bright it gets makes the best of all there is.
            let most = most.unwrap_or(MOST);
            ((0, MOST, WHITE), (least.min(most * 10_000 - 1), most))
        }
    };
    let [red, green, blue, middle] = places;
    let all = |tell: &dyn Fn(i32, i32, i32, i32, i32, i32, i32, i32)| {
        tell(
            red.0, red.1, green.0, green.1, blue.0, blue.1, middle.0, middle.1,
        );
    };
    all(&|a, b, c, d, e, f, g, h| to.primaries(a, b, c, d, e, f, g, h));
    to.primaries_named(primaries);
    to.tf_named(curve);
    to.luminances(least, most, white);
    all(&|a, b, c, d, e, f, g, h| to.target_primaries(a, b, c, d, e, f, g, h));
    to.target_luminance(darkest, brightest);
    to.done();
}

impl Dispatch<WpImageDescriptionInfoV1, ()> for Screen {
    fn request(
        _: &mut Self,
        _: &Client,
        _: &WpImageDescriptionInfoV1,
        _: wp_image_description_info_v1::Request,
        (): &(),
        _: &DisplayHandle,
        _: &mut DataInit<'_, Self>,
    ) {
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_two_ways_to_write_colors_are_known() {
        let of = Encoding::of;
        let hdr = of(TransferFunction::St2084Pq, Primaries::Bt2020);
        assert_eq!(hdr, Some(Encoding::Hdr));
        for curve in [TransferFunction::Srgb, TransferFunction::Gamma22] {
            assert_eq!(of(curve, Primaries::Srgb), Some(Encoding::Usual));
            assert_eq!(of(curve, Primaries::Bt2020), None);
        }
        assert_eq!(of(TransferFunction::St2084Pq, Primaries::Srgb), None);
        assert_eq!(of(TransferFunction::Hlg, Primaries::Bt2020), None);
    }

    #[test]
    fn what_is_best_has_another_number_each_time() {
        let mut colors = Colors::default();
        let usual = colors.best();
        assert_eq!(usual.encoding, Encoding::Usual);
        colors.prefer(Best::Usual);
        assert_eq!(colors.best().number, usual.number);
        let bright = Brightness {
            most: Some(600),
            least: 500,
        };
        colors.prefer(Best::Hdr(bright));
        assert_eq!(colors.best().encoding, Encoding::Hdr);
        assert_ne!(colors.best().number, usual.number);
    }
}
